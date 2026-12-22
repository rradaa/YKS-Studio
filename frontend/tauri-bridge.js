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
  const callInvoke = (cmd, args, fallback) =>
    invoke(cmd, args).catch((e) => wrapError(e, fallback));

  const api = {
    status: () => callInvoke('ai_status', undefined, 'AI durumu okunamadı.'),
    saveKey: (key, _provider) =>
      callInvoke('ai_save_key', { key: String(key ?? '') }, 'API anahtarı kaydedilemedi.'),
    deleteKey: (_provider) =>
      callInvoke('ai_delete_key', undefined, 'API anahtarı silinemedi.'),
    testKey: (key) =>
      callInvoke('ai_test_key', { key: key ? String(key) : null }, 'API anahtarı test edilemedi.'),
    listModels: (force = false) =>
      callInvoke('ai_list_models', { force: !!force }, 'Model listesi alınamadı.'),
    analyze: (payload) =>
      callInvoke('ai_analyze', { payload }, 'AI analizi başarısız oldu.'),
    chat: (payload) =>
      callInvoke('ai_chat', { payload }, 'AI sohbet isteği başarısız oldu.'),
    requestChat: (payload) =>
      callInvoke('ai_chat', { payload }, 'AI sohbet isteği başarısız oldu.'),
    generateImage: (payload) =>
      callInvoke('ai_generate_image', { payload }, 'Görsel oluşturulamadı.'),
    imageCooldown: () =>
      invoke('ai_image_cooldown').catch(() => ({ remainingSecs: 0, totalSecs: 0 })),
    enhancePrompt: (payload) =>
      callInvoke('ai_enhance_prompt', { payload }, 'Prompt zenginleştirilemedi.'),
    galleryList: () =>
      invoke('gallery_list').catch(() => []),
    galleryListMeta: () =>
      invoke('gallery_list_meta').catch(() => null),
    galleryRead: (id) =>
      callInvoke('gallery_read', { id: String(id ?? '') }, 'Galeri görseli okunamadı.'),
    gallerySave: ({ dataUrl, prompt, originalPrompt, model }) =>
      callInvoke(
        'gallery_save',
        { dataUrl, prompt, originalPrompt: originalPrompt || null, model: model || 'Görsel' },
        'Görsel galeriye kaydedilemedi.'
      ),
    galleryDelete: (id) =>
      callInvoke('gallery_delete', { id: String(id ?? '') }, 'Görsel galeriden silinemedi.'),
    galleryClear: () =>
      callInvoke('gallery_clear', undefined, 'Galeri temizlenemedi.'),
    translatePrompt: (text) =>
      callInvoke('ai_translate_prompt', { text: String(text ?? '') }, 'Prompt çevrilemedi.'),
    saveImage: (dataUrl, defaultName) =>
      callInvoke('save_image_file', { dataUrl, defaultName: defaultName || null }, 'Görsel kaydedilemedi.')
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
    load: () => callInvoke('storage_load', undefined, 'Disk verileri yüklenemedi.'),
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
      callInvoke(
        'backup_export',
        {
          data: {
            exams: Array.isArray(exams) ? exams : [],
            branches: Array.isArray(branches) ? branches : [],
            ...(mistakesMeta && typeof mistakesMeta === 'object' ? { mistakesMeta } : {})
          }
        },
        'Yedek dışa aktarılamadı.'
      ),
    importBackup: () =>
      callInvoke('backup_import', undefined, 'Yedek içe aktarılamadı.')
  };

  window.desktopSettings = {
    load: () => callInvoke('settings_load', undefined, 'Ayarlar yüklenemedi.'),
    save: (settings) => callInvoke('settings_save', { settings }, 'Ayarlar kaydedilemedi.'),
    setAppIcon: (variant) =>
      callInvoke('set_app_icon', { variant: String(variant || 'classic') }, 'Uygulama simgesi değiştirilemedi.')
  };

  window.desktopChatHistory = {
    load: () => callInvoke('chat_history_load', undefined, 'Sohbet geçmişi yüklenemedi.'),
    saveSession: (session, setActive = true) =>
      callInvoke('chat_history_save_session', { session, setActive: !!setActive }, 'Sohbet oturumu kaydedilemedi.'),
    setActive: (id) =>
      callInvoke('chat_history_set_active', { id: id ? String(id) : null }, 'Aktif sohbet oturumu güncellenemedi.'),
    deleteSession: (id) =>
      callInvoke('chat_history_delete_session', { id: String(id ?? '') }, 'Sohbet oturumu silinemedi.'),
    clear: () =>
      callInvoke('chat_history_clear', undefined, 'Sohbet geçmişi temizlenemedi.')
  };

  window.desktopOverlay = {
    open: () => callInvoke('overlay_open', undefined, 'Ekran çizim katmanı açılamadı.'),
    close: () => callInvoke('overlay_close', undefined, 'Ekran çizim katmanı kapatılamadı.'),
    toggle: () => callInvoke('overlay_toggle', undefined, 'Ekran çizim katmanı değiştirilemedi.'),
    setPassthrough: (passthrough) =>
      callInvoke('overlay_set_passthrough', { passthrough: !!passthrough }, 'Fare geçiş modu ayarlanamadı.'),
    setLauncherVisible: (visible) =>
      callInvoke('launcher_set_visible', { visible: !!visible }, 'Yüzen çizim düğmesi güncellenemedi.'),
    resetLauncherPosition: () =>
      callInvoke('launcher_reset_position', undefined, 'Yüzen çizim düğmesi konumu sıfırlanamadı.'),
    getState: () => callInvoke('overlay_get_state', undefined, 'Ekran çizim durumu alınamadı.')
  };

  window.desktopEvents = {
    emit: (eventName, payload) => {
      if (tauri.event && typeof tauri.event.emit === 'function') {
        return tauri.event.emit(eventName, payload).catch((e) => wrapError(e, 'Olay gönderilemedi.'));
      }
      return Promise.resolve();
    },
    listen: (eventName, cb) => {
      if (tauri.event && typeof tauri.event.listen === 'function') {
        return tauri.event.listen(eventName, (ev) => cb && cb(ev.payload, ev));
      }
      return Promise.resolve(() => {});
    }
  };

  window.desktopUpdater = {
    version: () => callInvoke('app_version', undefined, 'Sürüm bilgisi alınamadı.'),
    check: () => callInvoke('update_check', undefined, 'Güncelleme kontrolü başarısız oldu.'),
    install: () => callInvoke('update_install', undefined, 'Güncelleme yüklenemedi.'),
    onProgress: (cb) => {
      if (tauri.event && typeof tauri.event.listen === 'function') {
        return tauri.event.listen('update-progress', (ev) => cb && cb(ev.payload));
      }
      return Promise.resolve(() => {});
    }
  };

  // Pencereyi DOM + statik CSS hazır olduğu an göster (yalnızca 'main' penceresi için!)
  let shown = false;
  const getCurrentWin = () => {
    try {
      if (tauri.webviewWindow && typeof tauri.webviewWindow.getCurrentWebviewWindow === 'function') {
        return tauri.webviewWindow.getCurrentWebviewWindow();
      }
      if (tauri.window && typeof tauri.window.getCurrentWindow === 'function') {
        return tauri.window.getCurrentWindow();
      }
    } catch {}
    return null;
  };

  const revealWindow = () => {
    if (shown) return;
    shown = true;
    try {
      const win = getCurrentWin();
      if (!win || win.label !== 'main') return;
      if (typeof win.show === 'function') {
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
