(function () {
  'use strict';

  const tauri = window.__TAURI__;
  const invoke = tauri && tauri.core && tauri.core.invoke ? tauri.core.invoke : null;
  const eventApi = tauri && tauri.event ? tauri.event : null;
  const currentWin =
    tauri && tauri.window && typeof tauri.window.getCurrentWindow === 'function'
      ? tauri.window.getCurrentWindow()
      : null;

  const EXPANDED_WIDTH = 836;
  const EXPANDED_HEIGHT = 102;
  const COLLAPSED_WIDTH = 56;
  const COLLAPSED_HEIGHT = 228;
  const POPOVER_OPEN_WIDTH = 122;
  const PEN_PRESETS = [2, 4, 8, 12];
  const ERASER_PRESETS = [16, 26, 38, 52];
  const SETTINGS_STORAGE_KEY = 'yks-studio-settings-v1';

  const root = document.getElementById('launcherRoot');
  const compactRail = document.getElementById('compactRail');
  const quickPenBtn = document.getElementById('quickPenBtn');
  const quickEraserBtn = document.getElementById('quickEraserBtn');
  const quickPassthroughBtn = document.getElementById('quickPassthroughBtn');
  const quickClearBtn = document.getElementById('quickClearBtn');
  const quickSizePopover = document.getElementById('quickSizePopover');
  const pillBtn = document.getElementById('pillBtn');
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
    color: localStorage.getItem('yks-pen-color') || '#10b981',
    penSize: 4,
    eraserSize: 26
  };
  let dockedSide = 'right';
  let activePopoverTool = null;

  const overlayState = {
    open: false,
    passthrough: false,
    focusable: false,
    launcherExpanded: false
  };

  let isExpandingOrCollapsing = false;
  let suppressAutoExpand = false;

  function applyThemeAndIcon(settings) {
    if (!settings || typeof settings !== 'object') return;
    if (settings.liquidGlass) window.studioOptics?.apply(settings.liquidGlass);
    if (typeof settings.theme === 'string' && settings.theme.trim()) {
      document.documentElement.dataset.theme = settings.theme.trim();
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

  function activeToolSize() {
    return drawState.tool === 'eraser' ? drawState.eraserSize : drawState.penSize;
  }

  function emitToolState() {
    try { localStorage.setItem('yks-pen-color',drawState.color); } catch {}
    if (eventApi && typeof eventApi.emit === 'function') {
      eventApi.emit('overlay:tool', {
        tool: drawState.tool,
        boardMode: drawState.boardMode,
        color: drawState.color,
        size: drawState.penSize,
        eraserSize: drawState.eraserSize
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
    if (quickPenBtn) {
      const active = overlayState.open && !overlayState.passthrough && drawState.tool === 'pen';
      quickPenBtn.classList.toggle('is-active', active);
      quickPenBtn.setAttribute('aria-pressed', active ? 'true' : 'false');
    }
    if (quickEraserBtn) {
      const active = overlayState.open && !overlayState.passthrough && drawState.tool === 'eraser';
      quickEraserBtn.classList.toggle('is-active', active);
      quickEraserBtn.setAttribute('aria-pressed', active ? 'true' : 'false');
    }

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

    const curSize = activeToolSize();
    const isEraser = drawState.tool === 'eraser';
    if (sizeSlider) {
      sizeSlider.min = isEraser ? '8' : '2';
      sizeSlider.max = isEraser ? '96' : '48';
      sizeSlider.value = String(curSize);
    }
    if (sizeReadout) {
      sizeReadout.textContent = `${curSize}px`;
    }
    sizeDots.forEach((btn, idx) => {
      const preset = isEraser ? ERASER_PRESETS[idx] || Number(btn.dataset.size) : Number(btn.dataset.size);
      const active = preset === curSize;
      btn.classList.toggle('is-active', active);
      btn.title = `${preset} px`;
    });
    if (activePopoverTool && quickSizePopover && !quickSizePopover.hidden) {
      renderQuickSizePopover(activePopoverTool);
    }
  }

  function renderQuickSizePopover(tool) {
    if (!quickSizePopover) return;
    const isEraser = tool === 'eraser';
    const presets = isEraser ? ERASER_PRESETS : PEN_PRESETS;
    const current = isEraser ? drawState.eraserSize : drawState.penSize;
    quickSizePopover.innerHTML = '';
    presets.forEach((sz) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = `fl-size-pop-btn${sz === current ? ' is-active' : ''}`;
      const dotSize = isEraser ? Math.min(14, Math.max(6, Math.round(sz / 4))) : Math.min(11, Math.max(3, sz));
      btn.innerHTML = `<span class="fl-size-pop-dot" style="width:${dotSize}px;height:${dotSize}px"></span><span>${sz}</span>`;
      btn.addEventListener('click', (e) => {
        e.stopPropagation();
        if (isEraser) drawState.eraserSize = sz;
        else drawState.penSize = sz;
        syncToolbarUI();
        emitToolState();
        closeQuickSizePopover();
      });
      quickSizePopover.appendChild(btn);
    });
  }

  function openQuickSizePopover(tool) {
    if (!quickSizePopover || root.classList.contains('is-expanded')) return;
    if (activePopoverTool === tool && !quickSizePopover.hidden) {
      closeQuickSizePopover();
      return;
    }
    activePopoverTool = tool;
    root.classList.toggle('is-dock-right', dockedSide === 'right');
    root.classList.toggle('is-dock-left', dockedSide === 'left');
    root.classList.add('has-popover');
    renderQuickSizePopover(tool);
    quickSizePopover.hidden = false;
    if (invoke) {
      invoke('launcher_set_popover', {
        dockedSide,
        width: POPOVER_OPEN_WIDTH,
        height: COLLAPSED_HEIGHT
      }).catch(() => {});
    }
  }

  function closeQuickSizePopover({ resize = true } = {}) {
    if (!quickSizePopover || quickSizePopover.hidden) return;
    activePopoverTool = null;
    quickSizePopover.hidden = true;
    root.classList.remove('has-popover');
    if (resize && invoke && !root.classList.contains('is-expanded')) {
      invoke('launcher_set_popover', {
        dockedSide,
        width: COLLAPSED_WIDTH,
        height: COLLAPSED_HEIGHT
      }).catch(() => {});
    }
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
    if (quickPassthroughBtn) {
      quickPassthroughBtn.disabled = !overlayState.open;
      quickPassthroughBtn.setAttribute('aria-pressed', overlayState.passthrough ? 'true' : 'false');
      quickPassthroughBtn.title = overlayState.passthrough
        ? 'Çizim Moduna Dön'
        : 'Fare Modu (Alttaki uygulamalara tıklamak için)';
    }
    if (quickClearBtn) {
      quickClearBtn.disabled = !overlayState.open;
    }
    if (passthroughLabel) {
      passthroughLabel.textContent = overlayState.passthrough ? 'Çizime Dön' : 'Fare Modu';
    }
    if (pillBtn) {
      pillBtn.title = overlayState.open
        ? 'Fatih Kalem Araç Çubuğunu Aç'
        : 'Ekran Çizimini Aç (Sürükleyerek taşı)';
    }
    syncToolbarUI();
  }

  function showExpandedView(expanded) {
    root.classList.toggle('is-collapsed', !expanded);
    root.classList.toggle('is-expanded', expanded);
    if (compactRail) compactRail.hidden = expanded;
    if (dockPanel) dockPanel.hidden = !expanded;
  }

  let requestedExpansion=false;
  async function setExpanded(expanded) {
    requestedExpansion=expanded;
    if (isExpandingOrCollapsing) return;
    isExpandingOrCollapsing=true;
    try {
      while (requestedExpansion!==root.classList.contains('is-expanded')) {
        const opening=requestedExpansion;
        if(opening) closeQuickSizePopover({resize:false});
        const outgoing=opening?compactRail:dockPanel;
        const motion=!matchMedia('(prefers-reduced-motion: reduce)').matches;
        // Animate inside the old native window before resizing it to the new shape.
        let exit;
        if(motion && !outgoing.hidden) {
          exit=root.animate([
            {opacity:1,scale:'1'},
            {opacity:0,scale:opening?'.88 .62':'.76 .88',filter:'blur(3px)'}
          ],{duration:150,easing:'cubic-bezier(.52,0,.78,.4)',fill:'forwards'});
          await exit.finished;
        }
        try {
          if(invoke) await invoke('launcher_set_expanded',{
            expanded:opening,width:opening?EXPANDED_WIDTH:COLLAPSED_WIDTH,
            height:opening?EXPANDED_HEIGHT:COLLAPSED_HEIGHT
          });
          showExpandedView(opening);
          if(opening) emitToolState();
        } finally {
          exit?.cancel();
        }
      }
    } catch (err) {
      console.error('Launcher boyutlandırma hatası:', err);
    } finally {
      isExpandingOrCollapsing=false;
    }
  }

  async function activateQuickTool(tool) {
    const alreadyActive = drawState.tool === tool && overlayState.open && !overlayState.passthrough;
    if (alreadyActive && (tool === 'pen' || tool === 'eraser')) {
      openQuickSizePopover(tool);
      return;
    }
    closeQuickSizePopover();
    drawState.tool = tool;
    suppressAutoExpand = true;
    try {
      if (invoke && !overlayState.open) {
        await invoke('overlay_open');
      } else if (invoke && overlayState.passthrough) {
        await invoke('overlay_set_passthrough', { passthrough: false });
      }
      syncToolbarUI();
      emitToolState();
    } catch (err) {
      console.error('Hızlı çizim aracı açılamadı:', err);
    } finally {
      setTimeout(() => { suppressAutoExpand = false; }, 250);
    }
  }

  async function openOverlayAndExpand() {
    suppressAutoExpand = true;
    try {
      if (invoke && !overlayState.open) {
        await invoke('overlay_open');
      }
      await setExpanded(true);
    } catch (err) {
      console.error('Ekran çizimi açılamadı:', err);
    } finally {
      setTimeout(() => { suppressAutoExpand = false; }, 250);
    }
  }

  // =========================================================================
  // Draggable Compact Vertical Rail (shared listener, click vs drag > 4px)
  // =========================================================================
  const railDrag = {
    activeEl: null,
    onClick: null,
    pointerDown: false,
    dragged: false,
    startX: 0,
    startY: 0
  };

  function resetRailDrag() {
    railDrag.activeEl = null;
    railDrag.onClick = null;
    railDrag.pointerDown = false;
    railDrag.dragged = false;
  }

  function bindRailDragAndClick(el, onClick) {
    if (!el) return;
    el.addEventListener('pointerdown', (e) => {
      if (e.button !== 0 || el.disabled) return;
      railDrag.activeEl = el;
      railDrag.onClick = onClick || null;
      railDrag.pointerDown = true;
      railDrag.dragged = false;
      railDrag.startX = e.screenX;
      railDrag.startY = e.screenY;
    });
  }

  if (compactRail) {
    compactRail.addEventListener('pointerdown', (e) => {
      if (e.button !== 0 || e.target.closest('button')) return;
      railDrag.activeEl = compactRail;
      railDrag.onClick = null;
      railDrag.pointerDown = true;
      railDrag.dragged = false;
      railDrag.startX = e.screenX;
      railDrag.startY = e.screenY;
    });
  }

  window.addEventListener('pointermove', (e) => {
    if (!railDrag.pointerDown || railDrag.dragged) return;
    const dist = Math.hypot(e.screenX - railDrag.startX, e.screenY - railDrag.startY);
    if (dist > 4) {
      railDrag.dragged = true;
      railDrag.pointerDown = false;
      closeQuickSizePopover({ resize: false });
      if (currentWin && typeof currentWin.startDragging === 'function') {
        currentWin.startDragging()
          .then(() => {
            railDrag.dragged = false;
          })
          .catch(() => {
            railDrag.dragged = false;
          });
      }
    }
  });

  window.addEventListener('pointercancel', resetRailDrag);
  window.addEventListener('blur', () => {
    resetRailDrag();
    closeQuickSizePopover();
  });

  window.addEventListener('pointerup', (e) => {
    if (railDrag.dragged) {
      resetRailDrag();
      return;
    }
    if (!railDrag.pointerDown) return;
    const targetEl = railDrag.activeEl;
    const handler = railDrag.onClick;
    resetRailDrag();
    if (!targetEl || typeof handler !== 'function') return;
    const rect = targetEl.getBoundingClientRect();
    const inside =
      e.clientX >= rect.left &&
      e.clientX <= rect.right &&
      e.clientY >= rect.top &&
      e.clientY <= rect.bottom;
    if (!inside) return;
    handler();
  });

  window.addEventListener('contextmenu', (e) => {
    e.preventDefault();
  });

  bindRailDragAndClick(pillBtn, () => openOverlayAndExpand());
  bindRailDragAndClick(quickPenBtn, () => activateQuickTool('pen'));
  bindRailDragAndClick(quickEraserBtn, () => activateQuickTool('eraser'));
  bindRailDragAndClick(quickPassthroughBtn, () => {
    if (!invoke || !overlayState.open) return;
    invoke('overlay_set_passthrough', { passthrough: !overlayState.passthrough }).catch((err) => {
      console.error('Geçiş modu değiştirilemedi:', err);
    });
  });
  bindRailDragAndClick(quickClearBtn, () => {
    if (!overlayState.open) return;
    emitAction('clear');
  });

  // =========================================================================
  // Draggable Expanded Dock (Grip or non-interactive dock background)
  // =========================================================================
  function startDockDrag() {
    if (currentWin && typeof currentWin.startDragging === 'function') {
      currentWin.startDragging().catch(() => {});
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

  sizeDots.forEach((btn, idx) => {
    btn.addEventListener('click', () => {
      const isEraser = drawState.tool === 'eraser';
      if (isEraser) {
        const sz = ERASER_PRESETS[idx] || 24;
        drawState.eraserSize = Math.min(96, Math.max(8, sz));
      } else {
        const sz = Number(btn.dataset.size);
        if (!Number.isFinite(sz)) return;
        drawState.penSize = Math.min(48, Math.max(2, sz));
      }
      syncToolbarUI();
      emitToolState();
    });
  });

  if (sizeSlider) {
    sizeSlider.addEventListener('input', () => {
      const sz = Number(sizeSlider.value);
      if (!Number.isFinite(sz)) return;
      if (drawState.tool === 'eraser') {
        drawState.eraserSize = Math.min(96, Math.max(8, sz));
      } else {
        drawState.penSize = Math.min(48, Math.max(2, sz));
      }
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
      if (root.classList.contains('is-expanded')) {
        await setExpanded(false);
      }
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

      if (payload.open && !wasOpen) {
        emitToolState();
      }

      if (!payload.open && (root.classList.contains('is-expanded') || requestedExpansion)) {
        setExpanded(false);
      } else if (payload.open && !wasOpen && !payload.launcherExpanded && !isExpandingOrCollapsing && !suppressAutoExpand) {
        setExpanded(true);
      }
    }).catch(() => {});

    eventApi.listen('overlay:pointerdown', () => {
      closeQuickSizePopover();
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

    eventApi.listen('launcher:docked-side', (ev) => {
      if (ev && (ev.payload === 'left' || ev.payload === 'right')) {
        dockedSide = ev.payload;
        root.classList.toggle('is-dock-right', dockedSide === 'right');
        root.classList.toggle('is-dock-left', dockedSide === 'left');
      }
    }).catch(() => {});
  }

  root.classList.add('is-dock-right');
  document.addEventListener('pointerdown', (e) => {
    if (quickSizePopover && !quickSizePopover.hidden && !e.target.closest('#quickSizePopover, #quickPenBtn, #quickEraserBtn')) {
      closeQuickSizePopover();
    }
  });

  loadInitialSettings();
  syncToolbarUI();

  if (invoke) {
    invoke('overlay_get_state')
      .then((state) => {
        syncOverlayUI(state);
        if (state && state.open && state.launcherExpanded) {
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
