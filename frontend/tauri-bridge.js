(function () {
  const tauri = window.__TAURI__;
  if (!tauri || !tauri.core || typeof tauri.core.invoke !== 'function') {
    return;
  }

  const invoke = tauri.core.invoke;
  const wrapError = (err, fallback) => {
    const msg = typeof err === 'string' ? err : (err && err.message) ? err.message : fallback;
    throw new Error(msg);
  };

  const api = {
    status: () => invoke('ai_status'),
    saveKey: (key, _provider) => invoke('ai_save_key', { key: String(key ?? '') }),
    deleteKey: (_provider) => invoke('ai_delete_key'),
    testKey: (key) => invoke('ai_test_key', { key: key ? String(key) : null }),
    listModels: (force = false) => invoke('ai_list_models', { force: !!force }),
    analyze: (payload) =>
      invoke('ai_analyze', { payload }).catch((e) => wrapError(e, 'AI analizi başarısız oldu.')),
    chat: (payload) =>
      invoke('ai_chat', { payload }).catch((e) => wrapError(e, 'AI sohbet isteği başarısız oldu.')),
    requestChat: (payload) =>
      invoke('ai_chat', { payload }).catch((e) => wrapError(e, 'AI sohbet isteği başarısız oldu.')),
    generateImage: (payload) =>
      invoke('ai_generate_image', { payload }).catch((e) => wrapError(e, 'Görsel oluşturulamadı.')),
    imageCooldown: () =>
      invoke('ai_image_cooldown').catch(() => ({ remainingSecs: 0, totalSecs: 0 })),
    enhancePrompt: (payload) =>
      invoke('ai_enhance_prompt', { payload }).catch((e) => wrapError(e, 'Prompt zenginleştirilemedi.')),
    galleryList: () =>
      invoke('gallery_list').catch(() => []),
    galleryListMeta: () =>
      invoke('gallery_list_meta').catch(() => null),
    galleryRead: (id) =>
      invoke('gallery_read', { id: String(id ?? '') }),
    gallerySave: ({ dataUrl, prompt, originalPrompt, model }) =>
      invoke('gallery_save', { dataUrl, prompt, originalPrompt: originalPrompt || null, model: model || 'Görsel' }),
    galleryDelete: (id) =>
      invoke('gallery_delete', { id: String(id ?? '') }),
    galleryClear: () =>
      invoke('gallery_clear'),
    translatePrompt: (text) =>
      invoke('ai_translate_prompt', { text: String(text ?? '') }),
    saveImage: (dataUrl, defaultName) =>
      invoke('save_image_file', { dataUrl, defaultName: defaultName || null })
  };

  window.desktopAI = api;
  window.electronAPI = api;

  // Birleştirilmiş (coalesced) ve sıralı disk kayıt kuyruğu
  let pendingSavePayload = null;
  let saveTimer = null;
  let saveInFlight = false;
  let inFlightPromise = null;

  const flushSave = (immediate = false) => {
    if (saveTimer && (immediate || !saveInFlight)) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    if (saveInFlight) {
      if (immediate && inFlightPromise) {
        return inFlightPromise.then(() => (pendingSavePayload || saveInFlight ? flushSave(true) : true));
      }
      return inFlightPromise || Promise.resolve(true);
    }
    if (!pendingSavePayload) {
      return Promise.resolve(true);
    }
    const payload = pendingSavePayload;
    pendingSavePayload = null;
    saveInFlight = true;
    inFlightPromise = invoke('storage_save', { data: payload })
      .catch((err) => {
        console.error('Disk depolama kaydı başarısız:', err);
        return false;
      })
      .finally(() => {
        saveInFlight = false;
        inFlightPromise = null;
        if (pendingSavePayload) {
          flushSave(true);
        }
      });
    return inFlightPromise;
  };

  let unloading = false;
  const flushOnUnload = () => {
    if (unloading) return;
    unloading = true;
    if (pendingSavePayload && !saveInFlight) {
      flushSave(true);
    }
  };
  window.addEventListener('pagehide', flushOnUnload);
  window.addEventListener('beforeunload', flushOnUnload);

  window.desktopStorage = {
    load: () => invoke('storage_load'),
    save: (exams, branches, mistakesMeta) => {
      pendingSavePayload = {
        exams: Array.isArray(exams) ? exams : [],
        branches: Array.isArray(branches) ? branches : [],
        ...(mistakesMeta && typeof mistakesMeta === 'object' ? { mistakesMeta } : {})
      };
      clearTimeout(saveTimer);
      saveTimer = setTimeout(() => flushSave(false), 150);
      return true;
    },
    flush: () => flushSave(true),
    exportBackup: (exams, branches, mistakesMeta) =>
      invoke('backup_export', {
        data: {
          exams: Array.isArray(exams) ? exams : [],
          branches: Array.isArray(branches) ? branches : [],
          ...(mistakesMeta && typeof mistakesMeta === 'object' ? { mistakesMeta } : {})
        }
      }),
    importBackup: () => invoke('backup_import')
  };

  window.desktopUpdater = {
    version: () => invoke('app_version'),
    check: () => invoke('update_check'),
    install: () =>
      invoke('update_install').catch((e) => wrapError(e, 'Güncelleme yüklenemedi.')),
    onProgress: (cb) => {
      if (tauri.event && typeof tauri.event.listen === 'function') {
        return tauri.event.listen('update-progress', (ev) => cb && cb(ev.payload));
      }
      return Promise.resolve(() => {});
    }
  };

  // Pencereyi DOM + statik CSS hazır olduğu an göster (sıfır boş ekran / HTML beklemesi)
  let shown = false;
  const revealWindow = () => {
    if (shown) return;
    shown = true;
    try {
      const win = tauri.window && typeof tauri.window.getCurrentWindow === 'function'
        ? tauri.window.getCurrentWindow()
        : null;
      if (win && typeof win.show === 'function') {
        const showAndFocus = () => {
          win.show().catch(() => {});
          if (typeof win.setFocus === 'function') win.setFocus().catch(() => {});
        };
        if (typeof win.isVisible === 'function') {
          win.isVisible().then((visible) => {
            if (!visible) showAndFocus();
          }).catch(showAndFocus);
        } else {
          showAndFocus();
        }
      }
    } catch {}
  };

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => requestAnimationFrame(revealWindow), { once: true });
  } else {
    requestAnimationFrame(revealWindow);
  }
  setTimeout(revealWindow, 180);

  // Harici target="_blank" linklerini varsayılan sistem tarayıcısında aç
  document.addEventListener('click', (event) => {
    const anchor = event.target && event.target.closest ? event.target.closest('a[target="_blank"]') : null;
    if (!anchor) return;
    const href = anchor.getAttribute('href');
    if (!href || !/^https?:\/\//i.test(href)) return;
    if (tauri.opener && typeof tauri.opener.openUrl === 'function') {
      event.preventDefault();
      tauri.opener.openUrl(href).catch((err) => console.error('Harici link açılamadı:', err));
    }
  });
})();
