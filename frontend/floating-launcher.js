(function () {
  'use strict';

  const tauri = window.__TAURI__;
  const invoke = tauri && tauri.core && tauri.core.invoke ? tauri.core.invoke : null;
  const eventApi = tauri && tauri.event ? tauri.event : null;
  const currentWin =
    tauri && tauri.window && typeof tauri.window.getCurrentWindow === 'function'
      ? tauri.window.getCurrentWindow()
      : null;

  const EXPANDED_WIDTH = 790;
  const EXPANDED_HEIGHT = 102;
  const COLLAPSED_SIZE = 64;
  const SETTINGS_STORAGE_KEY = 'yks-studio-settings-v1';
  const ICON_PATHS = {
    classic: 'icons/classic.png',
    emerald: 'icons/emerald.png',
    amber: 'icons/amber.png',
    crimson: 'icons/crimson.png',
    'mono-light': 'icons/mono-light.png'
  };

  const root = document.getElementById('launcherRoot');
  const pillBtn = document.getElementById('pillBtn');
  const pillIconImg = document.getElementById('pillIconImg');
  const dockPanel = document.getElementById('dockPanel');
  const dragGrip = document.getElementById('dragGrip');
  const passthroughBtn = document.getElementById('passthroughBtn');
  const passthroughLabel = document.getElementById('passthroughLabel');
  const collapseBtn = document.getElementById('collapseBtn');
  const closeBtn = document.getElementById('closeBtn');
  const customColorInput = document.getElementById('customColorInput');
  const sizeSlider = document.getElementById('sizeSlider');
  const sizeReadout = document.getElementById('sizeReadout');
  const undoBtn = document.getElementById('undoBtn');
  const redoBtn = document.getElementById('redoBtn');
  const clearBtn = document.getElementById('clearBtn');
  const saveBtn = document.getElementById('saveBtn');

  const toolButtons = Array.from(document.querySelectorAll('.fl-tool-btn[data-tool]'));
  const boardButtons = Array.from(document.querySelectorAll('.fl-board-btn[data-board]'));
  const swatchButtons = Array.from(document.querySelectorAll('.fl-swatch[data-color]'));
  const sizeDots = Array.from(document.querySelectorAll('.fl-size-dot[data-size]'));

  const drawState = {
    tool: 'pen',
    boardMode: 'transparent',
    color: '#10b981',
    size: 4
  };

  const overlayState = {
    open: false,
    passthrough: false,
    focusable: false,
    launcherExpanded: false
  };

  let isExpandingOrCollapsing = false;

  function applyThemeAndIcon(settings) {
    if (!settings || typeof settings !== 'object') return;
    if (typeof settings.theme === 'string' && settings.theme.trim()) {
      document.documentElement.dataset.theme = settings.theme.trim();
    }
    const variant = typeof settings.iconVariant === 'string' ? settings.iconVariant.trim() : 'classic';
    if (pillIconImg && ICON_PATHS[variant]) {
      pillIconImg.src = ICON_PATHS[variant];
    }
  }

  function loadInitialSettings() {
    try {
      const raw = localStorage.getItem(SETTINGS_STORAGE_KEY);
      if (raw) {
        applyThemeAndIcon(JSON.parse(raw));
      }
    } catch {}

    if (invoke) {
      invoke('settings_load')
        .then((settings) => applyThemeAndIcon(settings))
        .catch(() => {});
    }
  }

  function emitToolState() {
    if (eventApi && typeof eventApi.emit === 'function') {
      eventApi.emit('overlay:tool', {
        tool: drawState.tool,
        boardMode: drawState.boardMode,
        color: drawState.color,
        size: drawState.size
      }).catch(() => {});
    }
  }

  function emitAction(action) {
    if (eventApi && typeof eventApi.emit === 'function') {
      eventApi.emit('overlay:action', { action }).catch(() => {});
    }
  }

  function syncToolbarUI() {
    toolButtons.forEach((btn) => {
      const active = btn.dataset.tool === drawState.tool;
      btn.classList.toggle('is-active', active);
      btn.setAttribute('aria-pressed', active ? 'true' : 'false');
    });

    boardButtons.forEach((btn) => {
      const active = btn.dataset.board === drawState.boardMode;
      btn.classList.toggle('is-active', active);
      btn.setAttribute('aria-pressed', active ? 'true' : 'false');
    });

    const normalizedColor = drawState.color.toLowerCase();
    swatchButtons.forEach((btn) => {
      const active = (btn.dataset.color || '').toLowerCase() === normalizedColor;
      btn.classList.toggle('is-active', active);
    });
    if (customColorInput) {
      customColorInput.value = drawState.color;
    }

    if (sizeSlider) {
      sizeSlider.value = String(drawState.size);
    }
    if (sizeReadout) {
      sizeReadout.textContent = `${drawState.size}px`;
    }
    sizeDots.forEach((btn) => {
      const active = Number(btn.dataset.size) === drawState.size;
      btn.classList.toggle('is-active', active);
    });
  }

  function syncOverlayUI(next) {
    if (next && typeof next === 'object') {
      overlayState.open = !!next.open;
      overlayState.passthrough = !!next.passthrough;
      overlayState.focusable = !!next.focusable;
      overlayState.launcherExpanded = !!next.launcherExpanded;
    }

    root.dataset.overlayOpen = overlayState.open ? 'true' : 'false';
    root.dataset.passthrough = overlayState.passthrough ? 'true' : 'false';

    if (passthroughBtn) {
      passthroughBtn.setAttribute('aria-pressed', overlayState.passthrough ? 'true' : 'false');
    }
    if (passthroughLabel) {
      passthroughLabel.textContent = overlayState.passthrough ? 'Çizime Dön' : 'Fare Modu';
    }
    if (pillBtn) {
      pillBtn.title = overlayState.open
        ? 'Fatih Kalem Araç Çubuğunu Aç'
        : 'Ekran Çizimini Aç (Sürükleyerek taşı)';
    }
  }

  function showExpandedView(expanded) {
    root.classList.toggle('is-collapsed', !expanded);
    root.classList.toggle('is-expanded', expanded);
    if (pillBtn) pillBtn.hidden = expanded;
    if (dockPanel) dockPanel.hidden = !expanded;
  }

  async function setExpanded(expanded) {
    if (isExpandingOrCollapsing) return;
    isExpandingOrCollapsing = true;
    try {
      if (expanded) {
        if (invoke) {
          await invoke('launcher_set_expanded', {
            expanded: true,
            width: EXPANDED_WIDTH,
            height: EXPANDED_HEIGHT
          });
        }
        showExpandedView(true);
        emitToolState();
      } else {
        showExpandedView(false);
        if (invoke) {
          await invoke('launcher_set_expanded', {
            expanded: false,
            width: COLLAPSED_SIZE,
            height: COLLAPSED_SIZE
          });
        }
      }
    } catch (err) {
      console.error('Launcher boyutlandırma hatası:', err);
    } finally {
      isExpandingOrCollapsing = false;
    }
  }

  async function openOverlayAndExpand() {
    try {
      if (invoke && !overlayState.open) {
        await invoke('overlay_open');
      }
      await setExpanded(true);
    } catch (err) {
      console.error('Ekran çizimi açılamadı:', err);
    }
  }

  // =========================================================================
  // Draggable Pill (click vs drag > 4px)
  // =========================================================================
  if (pillBtn) {
    let pointerDown = false;
    let dragged = false;
    let startX = 0;
    let startY = 0;

    pillBtn.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      pointerDown = true;
      dragged = false;
      startX = e.screenX;
      startY = e.screenY;
    });

    window.addEventListener('pointermove', (e) => {
      if (!pointerDown || dragged) return;
      const dist = Math.hypot(e.screenX - startX, e.screenY - startY);
      if (dist > 4) {
        dragged = true;
        pointerDown = false;
        if (currentWin && typeof currentWin.startDragging === 'function') {
          currentWin.startDragging()
            .then(() => {
              dragged = false;
              if (invoke) invoke('launcher_clamp_bounds').catch(() => {});
            })
            .catch(() => {
              dragged = false;
            });
        }
      }
    });

    const resetPillPointer = () => {
      pointerDown = false;
      dragged = false;
    };
    window.addEventListener('pointercancel', resetPillPointer);
    window.addEventListener('blur', resetPillPointer);

    window.addEventListener('pointerup', () => {
      if (dragged) {
        dragged = false;
        if (invoke) {
          invoke('launcher_clamp_bounds').catch(() => {});
        }
        return;
      }
      if (!pointerDown) return;
      pointerDown = false;
      openOverlayAndExpand();
    });
  }

  // =========================================================================
  // Draggable Expanded Dock (Grip or non-interactive dock background)
  // =========================================================================
  function startDockDrag() {
    if (currentWin && typeof currentWin.startDragging === 'function') {
      currentWin.startDragging()
        .then(() => {
          if (invoke) invoke('launcher_clamp_bounds').catch(() => {});
        })
        .catch(() => {});
    }
  }

  if (dragGrip) {
    dragGrip.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      startDockDrag();
    });
  }

  if (dockPanel) {
    let bgDown = false;
    let bgDragged = false;
    let bgX = 0;
    let bgY = 0;

    dockPanel.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      if (e.target.closest('button, input, label, #dragGrip')) return;
      bgDown = true;
      bgDragged = false;
      bgX = e.screenX;
      bgY = e.screenY;
    });

    window.addEventListener('pointermove', (e) => {
      if (!bgDown || bgDragged) return;
      if (Math.hypot(e.screenX - bgX, e.screenY - bgY) > 4) {
        bgDragged = true;
        bgDown = false;
        startDockDrag();
      }
    });

    window.addEventListener('pointerup', () => {
      if (bgDragged) {
        bgDragged = false;
        if (invoke) invoke('launcher_clamp_bounds').catch(() => {});
      }
      bgDown = false;
    });
  }

  // =========================================================================
  // Tool, Board, Color, Size & Action Controls
  // =========================================================================
  toolButtons.forEach((btn) => {
    btn.addEventListener('click', () => {
      const tool = btn.dataset.tool;
      if (!tool) return;
      drawState.tool = tool;
      if (overlayState.passthrough && invoke) {
        invoke('overlay_set_passthrough', { passthrough: false }).catch(() => {});
      }
      syncToolbarUI();
      emitToolState();
    });
  });

  boardButtons.forEach((btn) => {
    btn.addEventListener('click', () => {
      const boardMode = btn.dataset.board;
      if (!boardMode) return;
      drawState.boardMode = boardMode;
      if (boardMode === 'whiteboard' || boardMode === 'grid' || boardMode === 'lined') {
        if (drawState.color.toLowerCase() === '#fafafa') {
          drawState.color = '#18181b';
        }
      } else if (boardMode === 'blackboard') {
        if (drawState.color.toLowerCase() === '#18181b') {
          drawState.color = '#fafafa';
        }
      }
      syncToolbarUI();
      emitToolState();
    });
  });

  swatchButtons.forEach((btn) => {
    btn.addEventListener('click', () => {
      const color = btn.dataset.color;
      if (!color) return;
      drawState.color = color;
      syncToolbarUI();
      emitToolState();
    });
  });

  if (customColorInput) {
    customColorInput.addEventListener('input', () => {
      drawState.color = customColorInput.value || '#10b981';
      syncToolbarUI();
      emitToolState();
    });
  }

  sizeDots.forEach((btn) => {
    btn.addEventListener('click', () => {
      const sz = Number(btn.dataset.size);
      if (!Number.isFinite(sz)) return;
      drawState.size = Math.min(48, Math.max(2, sz));
      syncToolbarUI();
      emitToolState();
    });
  });

  if (sizeSlider) {
    sizeSlider.addEventListener('input', () => {
      const sz = Number(sizeSlider.value);
      if (!Number.isFinite(sz)) return;
      drawState.size = Math.min(48, Math.max(2, sz));
      syncToolbarUI();
      emitToolState();
    });
  }

  if (passthroughBtn) {
    passthroughBtn.addEventListener('click', () => {
      if (!invoke) return;
      invoke('overlay_set_passthrough', { passthrough: !overlayState.passthrough }).catch((err) => {
        console.error('Geçiş modu değiştirilemedi:', err);
      });
    });
  }

  if (undoBtn) undoBtn.addEventListener('click', () => emitAction('undo'));
  if (redoBtn) redoBtn.addEventListener('click', () => emitAction('redo'));
  if (clearBtn) clearBtn.addEventListener('click', () => emitAction('clear'));
  if (saveBtn) saveBtn.addEventListener('click', () => emitAction('save'));

  if (collapseBtn) {
    collapseBtn.addEventListener('click', () => {
      setExpanded(false);
    });
  }

  if (closeBtn) {
    closeBtn.addEventListener('click', async () => {
      try {
        if (invoke) {
          await invoke('overlay_close');
        }
      } catch (err) {
        console.error('Overlay kapatılamadı:', err);
      }
      await setExpanded(false);
    });
  }

  // =========================================================================
  // Cross-Window Event Listeners & Initial State Sync
  // =========================================================================
  if (eventApi && typeof eventApi.listen === 'function') {
    eventApi.listen('overlay:state', (ev) => {
      const payload = ev && ev.payload ? ev.payload : null;
      if (!payload) return;
      const wasOpen = overlayState.open;
      syncOverlayUI(payload);

      if (!payload.open && root.classList.contains('is-expanded')) {
        setExpanded(false);
      } else if (payload.open && !wasOpen && !payload.launcherExpanded && !isExpandingOrCollapsing) {
        setExpanded(true);
      }
    }).catch(() => {});

    eventApi.listen('overlay:ready', () => {
      emitToolState();
    }).catch(() => {});

    eventApi.listen('overlay:history', (ev) => {
      const payload = ev && ev.payload ? ev.payload : {};
      if (undoBtn) undoBtn.disabled = !payload.canUndo;
      if (redoBtn) redoBtn.disabled = !payload.canRedo;
    }).catch(() => {});

    eventApi.listen('settings:theme-changed', (ev) => {
      applyThemeAndIcon(ev && ev.payload ? ev.payload : null);
    }).catch(() => {});
  }

  loadInitialSettings();
  syncToolbarUI();

  if (invoke) {
    invoke('overlay_get_state')
      .then((state) => {
        syncOverlayUI(state);
        if (state && state.open) {
          setExpanded(true);
        } else {
          showExpandedView(false);
        }
      })
      .catch(() => {
        showExpandedView(false);
      });
  }
})();
