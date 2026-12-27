(function () {
  'use strict';

  const tauri = window.__TAURI__;
  const invoke = tauri && tauri.core && tauri.core.invoke ? tauri.core.invoke : null;
  const eventApi = tauri && tauri.event ? tauri.event : null;

  const MAX_HISTORY = 25;
  const LASER_TTL_MS = 900;
  const MAX_LASER_POINTS = 120;
  const SETTINGS_STORAGE_KEY = 'yks-studio-settings-v1';

  const stage = document.getElementById('overlayStage');
  const boardCanvas = document.getElementById('boardCanvas');
  const inkCanvas = document.getElementById('inkCanvas');
  const liveCanvas = document.getElementById('liveCanvas');
  const boardCtx = boardCanvas.getContext('2d', { willReadFrequently: true });
  const inkCtx = inkCanvas.getContext('2d', { willReadFrequently: true });
  const liveCtx = liveCanvas.getContext('2d', { willReadFrequently: true });

  const textEditorWrap = document.getElementById('textEditorWrap');
  const textEditorInput = document.getElementById('textEditorInput');
  const textCancelBtn = document.getElementById('textCancelBtn');
  const textCommitBtn = document.getElementById('textCommitBtn');
  const overlayToast = document.getElementById('overlayToast');

  const state = {
    tool: 'pen',
    boardMode: 'transparent',
    color: '#10b981',
    size: 4,
    eraserSize: 24,
    smoothing: 72,
    passthrough: false,
    open: true
  };

  let viewW = Math.max(1, window.innerWidth);
  let viewH = Math.max(1, window.innerHeight);
  let dpr = Math.max(1, window.devicePixelRatio || 1);

  // History snapshots (offscreen canvases matching inkCanvas pixel size)
  const history = [];
  let historyIndex = -1;

  // Active pointer stroke state
  let isDrawing = false;
  let activePointerId = null;
  let strokePoints = [];
  let emaPoint = null;
  let liveRafId = 0;
  let shapeStart = null;
  let shapeCurrent = null;
  let lastEraserPos = null;
  let shiftPressed = false;

  // Laser trail
  const laserTrail = [];
  let laserRafId = 0;

  // Active text placement
  let pendingTextPos = null;
  let overlayFocusableActive = false;
  let toastTimer = 0;

  function applyTheme(settings) {
    if (!settings || typeof settings !== 'object') return;
    if (typeof settings.theme === 'string' && settings.theme.trim()) {
      document.documentElement.dataset.theme = settings.theme.trim();
    }
    if (typeof settings.drawSmoothing === 'number' && Number.isFinite(settings.drawSmoothing)) {
      state.smoothing = Math.max(0, Math.min(100, Math.round(settings.drawSmoothing)));
    }
  }

  function loadInitialTheme() {
    try {
      const raw = localStorage.getItem(SETTINGS_STORAGE_KEY);
      if (raw) applyTheme(JSON.parse(raw));
    } catch {}
    if (invoke) {
      invoke('settings_load').then(applyTheme).catch(() => {});
    }
  }

  function showToast(msg) {
    if (!overlayToast) return;
    overlayToast.textContent = msg;
    overlayToast.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      overlayToast.hidden = true;
    }, 2200);
  }

  function emitHistory() {
    if (eventApi && typeof eventApi.emit === 'function') {
      eventApi.emit('overlay:history', {
        canUndo: historyIndex > 0,
        canRedo: historyIndex < history.length - 1
      }).catch(() => {});
    }
  }

  function snapshotInk() {
    const snap = document.createElement('canvas');
    snap.width = inkCanvas.width;
    snap.height = inkCanvas.height;
    const ctx = snap.getContext('2d');
    if (ctx && inkCanvas.width > 0 && inkCanvas.height > 0) {
      ctx.drawImage(inkCanvas, 0, 0);
    }
    return snap;
  }

  function pushHistory() {
    if (historyIndex < history.length - 1) {
      history.length = historyIndex + 1;
    }
    history.push(snapshotInk());
    if (history.length > MAX_HISTORY) {
      history.shift();
    }
    historyIndex = history.length - 1;
    emitHistory();
  }

  function restoreHistoryAt(index) {
    if (index < 0 || index >= history.length) return;
    const snap = history[index];
    inkCtx.save();
    inkCtx.setTransform(1, 0, 0, 1, 0, 0);
    inkCtx.globalCompositeOperation = 'source-over';
    inkCtx.globalAlpha = 1;
    inkCtx.clearRect(0, 0, inkCanvas.width, inkCanvas.height);
    if (snap && snap.width > 0 && snap.height > 0) {
      inkCtx.drawImage(snap, 0, 0, inkCanvas.width, inkCanvas.height);
    }
    inkCtx.restore();
    historyIndex = index;
    emitHistory();
  }

  function undo() {
    if (historyIndex > 0) {
      restoreHistoryAt(historyIndex - 1);
    }
  }

  function redo() {
    if (historyIndex < history.length - 1) {
      restoreHistoryAt(historyIndex + 1);
    }
  }

  function clearInk() {
    commitTextEditor(false);
    inkCtx.save();
    inkCtx.setTransform(1, 0, 0, 1, 0, 0);
    inkCtx.clearRect(0, 0, inkCanvas.width, inkCanvas.height);
    inkCtx.restore();
    pushHistory();
    showToast('Tahta temizlendi');
  }

  function stopLaserLoop() {
    if (laserRafId) {
      cancelAnimationFrame(laserRafId);
      laserRafId = 0;
    }
    laserTrail.length = 0;
  }

  function resetActiveDrawing() {
    if (liveRafId) {
      cancelAnimationFrame(liveRafId);
      liveRafId = 0;
    }
    isDrawing = false;
    const capturedId = activePointerId;
    activePointerId = null;
    if (capturedId !== null) {
      try {
        liveCanvas.releasePointerCapture(capturedId);
      } catch {}
    }
    strokePoints = [];
    emaPoint = null;
    shapeStart = null;
    shapeCurrent = null;
    lastEraserPos = null;
  }

  // =========================================================================
  // Board Rendering (#boardCanvas)
  // =========================================================================
  function renderBoard() {
    if (state.boardMode === 'transparent') {
      boardCanvas.hidden = true;
      if (boardCanvas.width !== 1 || boardCanvas.height !== 1) {
        boardCanvas.width = 1;
        boardCanvas.height = 1;
      }
      return;
    }

    const targetPxW = Math.round(viewW * dpr);
    const targetPxH = Math.round(viewH * dpr);
    boardCanvas.hidden = false;
    if (boardCanvas.width !== targetPxW || boardCanvas.height !== targetPxH) {
      boardCanvas.width = targetPxW;
      boardCanvas.height = targetPxH;
    }

    boardCtx.save();
    boardCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
    boardCtx.clearRect(0, 0, viewW, viewH);

    if (state.boardMode === 'whiteboard') {
      boardCtx.fillStyle = '#f8faf8';
      boardCtx.fillRect(0, 0, viewW, viewH);
    } else if (state.boardMode === 'blackboard') {
      boardCtx.fillStyle = '#111413';
      boardCtx.fillRect(0, 0, viewW, viewH);
    } else if (state.boardMode === 'grid') {
      boardCtx.fillStyle = '#f8faf8';
      boardCtx.fillRect(0, 0, viewW, viewH);

      const step = 28;
      boardCtx.lineWidth = 1;
      boardCtx.strokeStyle = 'rgba(112, 122, 111, 0.2)';
      boardCtx.beginPath();
      for (let x = step; x < viewW; x += step) {
        boardCtx.moveTo(x + 0.5, 0);
        boardCtx.lineTo(x + 0.5, viewH);
      }
      for (let y = step; y < viewH; y += step) {
        boardCtx.moveTo(0, y + 0.5);
        boardCtx.lineTo(viewW, y + 0.5);
      }
      boardCtx.stroke();

      boardCtx.strokeStyle = 'rgba(0, 76, 34, 0.16)';
      boardCtx.beginPath();
      for (let x = step * 5; x < viewW; x += step * 5) {
        boardCtx.moveTo(x + 0.5, 0);
        boardCtx.lineTo(x + 0.5, viewH);
      }
      for (let y = step * 5; y < viewH; y += step * 5) {
        boardCtx.moveTo(0, y + 0.5);
        boardCtx.lineTo(viewW, y + 0.5);
      }
      boardCtx.stroke();
    } else if (state.boardMode === 'lined') {
      boardCtx.fillStyle = '#f8faf8';
      boardCtx.fillRect(0, 0, viewW, viewH);

      const rowH = 34;
      boardCtx.lineWidth = 1;
      boardCtx.strokeStyle = 'rgba(112, 122, 111, 0.24)';
      boardCtx.beginPath();
      for (let y = rowH * 2; y < viewH; y += rowH) {
        boardCtx.moveTo(0, y + 0.5);
        boardCtx.lineTo(viewW, y + 0.5);
      }
      boardCtx.stroke();

      boardCtx.strokeStyle = 'rgba(186, 26, 26, 0.26)';
      boardCtx.beginPath();
      boardCtx.moveTo(88.5, 0);
      boardCtx.lineTo(88.5, viewH);
      boardCtx.stroke();
    }

    boardCtx.restore();
  }

  // =========================================================================
  // Canvas Resize & DPR Alignment
  // =========================================================================
  function resizeCanvases() {
    const nextW = Math.max(1, window.innerWidth);
    const nextH = Math.max(1, window.innerHeight);
    const nextDpr = Math.max(1, window.devicePixelRatio || 1);
    const targetPxW = Math.round(nextW * nextDpr);
    const targetPxH = Math.round(nextH * nextDpr);

    if (
      inkCanvas.width === targetPxW &&
      inkCanvas.height === targetPxH &&
      viewW === nextW &&
      viewH === nextH
    ) {
      return;
    }

    let prevInk = null;
    if (inkCanvas.width > 0 && inkCanvas.height > 0 && history.length > 0) {
      prevInk = snapshotInk();
    }

    viewW = nextW;
    viewH = nextH;
    dpr = nextDpr;

    [inkCanvas, liveCanvas].forEach((cv) => {
      cv.width = targetPxW;
      cv.height = targetPxH;
    });
    if (state.boardMode !== 'transparent') {
      boardCanvas.hidden = false;
      boardCanvas.width = targetPxW;
      boardCanvas.height = targetPxH;
    } else {
      boardCanvas.hidden = true;
      boardCanvas.width = 1;
      boardCanvas.height = 1;
    }

    inkCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
    liveCtx.setTransform(dpr, 0, 0, dpr, 0, 0);

    if (prevInk) {
      inkCtx.save();
      inkCtx.setTransform(1, 0, 0, 1, 0, 0);
      inkCtx.drawImage(prevInk, 0, 0, targetPxW, targetPxH);
      inkCtx.restore();
    }

    renderBoard();
    if (history.length === 0) {
      pushHistory();
    }
  }

  // =========================================================================
  // Stroke & Shape Primitives (Apple Pencil-style Smoothing)
  // =========================================================================
  function filterAndSmoothPoint(rawPt, factor = 0.44) {
    if (!emaPoint) {
      emaPoint = { x: rawPt.x, y: rawPt.y };
      return emaPoint;
    }
    emaPoint = {
      x: emaPoint.x + (rawPt.x - emaPoint.x) * factor,
      y: emaPoint.y + (rawPt.y - emaPoint.y) * factor
    };
    return emaPoint;
  }

  function relaxStrokePoints(points, passes = 2) {
    if (!points || points.length < 3 || passes <= 0) return points;
    let current = points;
    for (let pass = 0; pass < passes; pass += 1) {
      const out = [current[0]];
      for (let i = 1; i < current.length - 1; i += 1) {
        const prev = current[i - 1];
        const curr = current[i];
        const next = current[i + 1];
        out.push({
          x: prev.x * 0.24 + curr.x * 0.52 + next.x * 0.24,
          y: prev.y * 0.24 + curr.y * 0.52 + next.y * 0.24
        });
      }
      out.push(current[current.length - 1]);
      current = out;
    }
    return current;
  }

  function drawSmoothStroke(ctx, points, options) {
    if (!points || points.length === 0) return;
    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    ctx.strokeStyle = options.color;
    ctx.fillStyle = options.color;
    ctx.lineWidth = options.width;
    ctx.globalAlpha = options.alpha ?? 1;
    ctx.globalCompositeOperation = options.composite ?? 'source-over';

    if (points.length === 1) {
      ctx.beginPath();
      ctx.arc(points[0].x, points[0].y, options.width / 2, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
      return;
    }

    if (points.length === 2) {
      ctx.beginPath();
      ctx.moveTo(points[0].x, points[0].y);
      ctx.lineTo(points[1].x, points[1].y);
      ctx.stroke();
      ctx.restore();
      return;
    }

    ctx.beginPath();
    ctx.moveTo(points[0].x, points[0].y);
    for (let i = 1; i < points.length - 1; i += 1) {
      const midX = (points[i].x + points[i + 1].x) / 2;
      const midY = (points[i].y + points[i + 1].y) / 2;
      ctx.quadraticCurveTo(points[i].x, points[i].y, midX, midY);
    }
    const last = points[points.length - 1];
    ctx.lineTo(last.x, last.y);
    ctx.stroke();
    ctx.restore();
  }

  function applyShapeSnap(start, current, tool, snap) {
    if (!snap) return current;
    const dx = current.x - start.x;
    const dy = current.y - start.y;
    if (tool === 'line' || tool === 'arrow') {
      const angle = Math.atan2(dy, dx);
      const snappedAngle = Math.round(angle / (Math.PI / 4)) * (Math.PI / 4);
      const len = Math.hypot(dx, dy);
      return {
        x: start.x + Math.cos(snappedAngle) * len,
        y: start.y + Math.sin(snappedAngle) * len
      };
    }
    if (tool === 'rect' || tool === 'ellipse') {
      const side = Math.max(Math.abs(dx), Math.abs(dy));
      return {
        x: start.x + (dx >= 0 ? side : -side),
        y: start.y + (dy >= 0 ? side : -side)
      };
    }
    return current;
  }

  function drawArrowHead(ctx, x1, y1, x2, y2, size) {
    const angle = Math.atan2(y2 - y1, x2 - x1);
    const headLen = Math.max(12, size * 3.1);
    const spread = Math.PI / 7;
    ctx.beginPath();
    ctx.moveTo(x2, y2);
    ctx.lineTo(x2 - headLen * Math.cos(angle - spread), y2 - headLen * Math.sin(angle - spread));
    ctx.lineTo(x2 - headLen * Math.cos(angle + spread), y2 - headLen * Math.sin(angle + spread));
    ctx.closePath();
    ctx.fill();
  }

  function drawCoordinateAxes(ctx, x1, y1, x2, y2, color, size) {
    let left = Math.min(x1, x2);
    let right = Math.max(x1, x2);
    let top = Math.min(y1, y2);
    let bottom = Math.max(y1, y2);

    if (Math.hypot(right - left, bottom - top) < 20) {
      const half = 110;
      left = x1 - half;
      right = x1 + half;
      top = y1 - half;
      bottom = y1 + half;
    }

    const cx = (left + right) / 2;
    const cy = (top + bottom) / 2;
    const strokeW = Math.max(1.5, Math.min(4, size * 0.65));

    ctx.lineWidth = strokeW;
    ctx.strokeStyle = color;
    ctx.fillStyle = color;

    // X & Y axis lines
    ctx.beginPath();
    ctx.moveTo(left, cy);
    ctx.lineTo(right, cy);
    ctx.moveTo(cx, bottom);
    ctx.lineTo(cx, top);
    ctx.stroke();

    // Arrowheads (+X and +Y)
    drawArrowHead(ctx, left, cy, right, cy, strokeW);
    drawArrowHead(ctx, cx, bottom, cx, top, strokeW);

    // Tick marks every 24px outward from origin
    const tickStep = 24;
    const tickHalf = 4;
    ctx.lineWidth = Math.max(1, strokeW * 0.75);
    ctx.beginPath();
    for (let x = cx + tickStep; x < right - 14; x += tickStep) {
      ctx.moveTo(x, cy - tickHalf);
      ctx.lineTo(x, cy + tickHalf);
    }
    for (let x = cx - tickStep; x > left + 8; x -= tickStep) {
      ctx.moveTo(x, cy - tickHalf);
      ctx.lineTo(x, cy + tickHalf);
    }
    for (let y = cy + tickStep; y < bottom - 8; y += tickStep) {
      ctx.moveTo(cx - tickHalf, y);
      ctx.lineTo(cx + tickHalf, y);
    }
    for (let y = cy - tickStep; y > top + 14; y -= tickStep) {
      ctx.moveTo(cx - tickHalf, y);
      ctx.lineTo(cx + tickHalf, y);
    }
    ctx.stroke();

    // Axis labels
    ctx.font = '600 13px "Source Code Pro", monospace';
    ctx.textBaseline = 'middle';
    ctx.fillText('x', right + 6, cy);
    ctx.fillText('y', cx + 8, top + 6);
    ctx.fillText('O', cx - 15, cy + 13);
  }

  function drawShape(ctx, tool, start, end, color, size) {
    if (!start || !end) return;
    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.strokeStyle = color;
    ctx.fillStyle = color;
    ctx.lineWidth = size;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';

    if (tool === 'line') {
      ctx.beginPath();
      ctx.moveTo(start.x, start.y);
      ctx.lineTo(end.x, end.y);
      ctx.stroke();
    } else if (tool === 'arrow') {
      ctx.beginPath();
      ctx.moveTo(start.x, start.y);
      ctx.lineTo(end.x, end.y);
      ctx.stroke();
      if (Math.hypot(end.x - start.x, end.y - start.y) > 4) {
        drawArrowHead(ctx, start.x, start.y, end.x, end.y, size);
      }
    } else if (tool === 'rect') {
      const x = Math.min(start.x, end.x);
      const y = Math.min(start.y, end.y);
      const w = Math.abs(end.x - start.x);
      const h = Math.abs(end.y - start.y);
      ctx.strokeRect(x, y, w, h);
    } else if (tool === 'ellipse') {
      const cx = (start.x + end.x) / 2;
      const cy = (start.y + end.y) / 2;
      const rx = Math.abs(end.x - start.x) / 2;
      const ry = Math.abs(end.y - start.y) / 2;
      ctx.beginPath();
      ctx.ellipse(cx, cy, Math.max(1, rx), Math.max(1, ry), 0, 0, Math.PI * 2);
      ctx.stroke();
    } else if (tool === 'axes') {
      drawCoordinateAxes(ctx, start.x, start.y, end.x, end.y, color, size);
    }

    ctx.restore();
  }

  // =========================================================================
  // Live Layer Rendering (Previews, Eraser Cursor & Laser Trail)
  // =========================================================================
  function clearLive() {
    liveCtx.save();
    liveCtx.setTransform(1, 0, 0, 1, 0, 0);
    liveCtx.clearRect(0, 0, liveCanvas.width, liveCanvas.height);
    liveCtx.restore();
  }

  function renderLaserFrame() {
    if (state.tool !== 'laser' || state.passthrough || !state.open) {
      stopLaserLoop();
      clearLive();
      return;
    }

    const now = performance.now();
    while (laserTrail.length > 0 && now - laserTrail[0].t > LASER_TTL_MS) {
      laserTrail.shift();
    }
    if (laserTrail.length > MAX_LASER_POINTS) {
      laserTrail.splice(0, laserTrail.length - MAX_LASER_POINTS);
    }

    clearLive();
    if (laserTrail.length > 0) {
      liveCtx.save();
      liveCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
      liveCtx.lineCap = 'round';
      liveCtx.lineJoin = 'round';
      // Zero shadowBlur per segment: use layered additive strokes for 10x smoother 60fps glow
      const baseGlow = Math.max(9, state.size * 2.8);
      const baseMid = Math.max(5, state.size * 1.5);
      const baseCore = Math.max(2, state.size * 0.52);

      for (let i = 1; i < laserTrail.length; i += 1) {
        const p0 = laserTrail[i - 1];
        const p1 = laserTrail[i];
        if (p1.breakBefore) continue;
        const alpha = Math.max(0, 1 - (now - p1.t) / LASER_TTL_MS);
        const eased = alpha * alpha;
        const scale = 0.35 + 0.65 * alpha;

        liveCtx.beginPath();
        liveCtx.moveTo(p0.x, p0.y);
        liveCtx.lineTo(p1.x, p1.y);

        liveCtx.globalAlpha = eased * 0.18;
        liveCtx.strokeStyle = p1.color;
        liveCtx.lineWidth = baseGlow * scale;
        liveCtx.stroke();

        liveCtx.globalAlpha = eased * 0.42;
        liveCtx.lineWidth = baseMid * scale;
        liveCtx.stroke();

        liveCtx.globalAlpha = eased * 0.92;
        liveCtx.strokeStyle = '#ffffff';
        liveCtx.lineWidth = baseCore * scale;
        liveCtx.stroke();
      }

      const tip = laserTrail[laserTrail.length - 1];
      const tipAlpha = Math.max(0, 1 - (now - tip.t) / LASER_TTL_MS);
      if (tipAlpha > 0.05) {
        const tipR = Math.max(5, state.size * 1.15);
        liveCtx.globalAlpha = tipAlpha * 0.25;
        liveCtx.fillStyle = tip.color;
        liveCtx.beginPath();
        liveCtx.arc(tip.x, tip.y, tipR * 1.9, 0, Math.PI * 2);
        liveCtx.fill();

        liveCtx.globalAlpha = tipAlpha * 0.85;
        liveCtx.beginPath();
        liveCtx.arc(tip.x, tip.y, tipR, 0, Math.PI * 2);
        liveCtx.fill();

        liveCtx.globalAlpha = tipAlpha;
        liveCtx.fillStyle = '#ffffff';
        liveCtx.beginPath();
        liveCtx.arc(tip.x, tip.y, Math.max(2.2, state.size * 0.45), 0, Math.PI * 2);
        liveCtx.fill();
      }

      liveCtx.restore();
    }

    if (laserTrail.length > 0) {
      laserRafId = requestAnimationFrame(renderLaserFrame);
    } else {
      laserRafId = 0;
    }
  }

  function ensureLaserLoop() {
    if (!laserRafId) {
      laserRafId = requestAnimationFrame(renderLaserFrame);
    }
  }

  function renderEraserCursor(pos) {
    if (state.tool !== 'eraser' || state.passthrough) return;
    clearLive();
    if (!pos) return;
    const radius = Math.max(state.eraserSize, 8) / 2;
    liveCtx.save();
    liveCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
    liveCtx.strokeStyle = state.boardMode === 'whiteboard' || state.boardMode === 'grid' || state.boardMode === 'lined'
      ? 'rgba(24, 24, 27, 0.72)'
      : 'rgba(255, 255, 255, 0.85)';
    liveCtx.lineWidth = 1.5;
    liveCtx.beginPath();
    liveCtx.arc(pos.x, pos.y, radius, 0, Math.PI * 2);
    liveCtx.stroke();
    liveCtx.restore();
  }

  // =========================================================================
  // Text Tool (Temporarily Focusable)
  // =========================================================================
  function setOverlayFocusable(focusable) {
    const next = !!focusable;
    if (!next && !overlayFocusableActive) return Promise.resolve();
    overlayFocusableActive = next;
    if (invoke) {
      return invoke('overlay_set_focusable', { focusable: next }).catch(() => {});
    }
    return Promise.resolve();
  }

  function syncTextInputSize() {
    if (!textEditorInput) return;
    textEditorInput.style.height = 'auto';
    textEditorInput.style.height = `${Math.min(220, Math.max(32, textEditorInput.scrollHeight))}px`;
  }

  function isDarkHexColor(hex) {
    if (typeof hex !== 'string') return false;
    const clean = hex.trim().replace(/^#/, '');
    if (clean.length !== 6) return false;
    const r = parseInt(clean.slice(0, 2), 16);
    const g = parseInt(clean.slice(2, 4), 16);
    const b = parseInt(clean.slice(4, 6), 16);
    if (!Number.isFinite(r) || !Number.isFinite(g) || !Number.isFinite(b)) return false;
    const luminance = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
    return luminance < 0.35;
  }

  function updateTextEditorContrast() {
    if (!textEditorWrap) return;
    textEditorWrap.classList.toggle('is-light-bg', isDarkHexColor(state.color));
  }

  function openTextEditor(x, y) {
    if (!textEditorWrap || !textEditorInput) return;
    if (pendingTextPos) {
      commitTextEditor(false);
    }

    const clampedX = Math.max(16, Math.min(viewW - 260, x));
    const clampedY = Math.max(16, Math.min(viewH - 110, y));
    pendingTextPos = { x: clampedX, y: clampedY };

    const fontSize = Math.max(16, Math.min(48, state.size * 2 + 12));
    textEditorWrap.style.left = `${clampedX}px`;
    textEditorWrap.style.top = `${clampedY}px`;
    textEditorInput.style.color = state.color;
    textEditorInput.style.fontSize = `${fontSize}px`;
    updateTextEditorContrast();
    textEditorInput.value = '';
    textEditorWrap.hidden = false;
    syncTextInputSize();

    setOverlayFocusable(true).finally(() => {
      requestAnimationFrame(() => {
        if (textEditorWrap && !textEditorWrap.hidden && textEditorInput) {
          textEditorInput.focus();
        }
      });
    });
  }

  function commitTextEditor(shouldDraw = true) {
    if (!textEditorWrap || !textEditorInput || textEditorWrap.hidden) {
      pendingTextPos = null;
      return;
    }

    const text = textEditorInput.value.replace(/\r/g, '');
    const pos = pendingTextPos;
    pendingTextPos = null;
    textEditorWrap.hidden = true;
    textEditorInput.value = '';
    setOverlayFocusable(false);

    if (shouldDraw && pos && text.trim()) {
      const fontSize = Math.max(16, Math.min(48, state.size * 2 + 12));
      const lineHeight = Math.round(fontSize * 1.28);
      const lines = text.split('\n');

      inkCtx.save();
      inkCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
      inkCtx.fillStyle = state.color;
      inkCtx.font = `600 ${fontSize}px "Commissioner", "Segoe UI", sans-serif`;
      inkCtx.textBaseline = 'top';
      lines.forEach((line, idx) => {
        inkCtx.fillText(line, pos.x + 10, pos.y + 8 + idx * lineHeight);
      });
      inkCtx.restore();
      pushHistory();
    }
  }

  function handleTextEditorBlur() {
    requestAnimationFrame(() => {
      if (!textEditorWrap || textEditorWrap.hidden) {
        if (overlayFocusableActive) setOverlayFocusable(false);
        return;
      }
      const focusInsideEditor =
        document.hasFocus() &&
        document.activeElement &&
        textEditorWrap.contains(document.activeElement);
      if (!focusInsideEditor) {
        const hasText = !!(textEditorInput && textEditorInput.value.trim().length > 0);
        commitTextEditor(hasText);
      }
    });
  }

  if (textEditorInput) {
    textEditorInput.addEventListener('input', syncTextInputSize);
    textEditorInput.addEventListener('blur', handleTextEditorBlur);
    textEditorInput.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.shiftKey) {
        e.preventDefault();
        commitTextEditor(true);
      } else if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        commitTextEditor(false);
      }
    });
  }
  if (textCancelBtn) {
    textCancelBtn.addEventListener('pointerdown', (e) => e.preventDefault());
    textCancelBtn.addEventListener('click', () => commitTextEditor(false));
  }
  if (textCommitBtn) {
    textCommitBtn.addEventListener('pointerdown', (e) => e.preventDefault());
    textCommitBtn.addEventListener('click', () => commitTextEditor(true));
  }

  window.addEventListener('blur', () => {
    if (isDrawing) {
      finishStroke();
    }
    if (textEditorWrap && !textEditorWrap.hidden) {
      handleTextEditorBlur();
    } else if (overlayFocusableActive) {
      setOverlayFocusable(false);
    }
  });

  window.addEventListener('contextmenu', (e) => {
    e.preventDefault();
  });

  // =========================================================================
  // Pointer Events on #liveCanvas
  // =========================================================================
  function getPoint(e) {
    return { x: e.clientX, y: e.clientY };
  }

  liveCanvas.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || state.passthrough) return;

    if (pendingTextPos) {
      const hasText = textEditorInput && textEditorInput.value.trim().length > 0;
      commitTextEditor(hasText);
      if (state.tool !== 'text') return;
    }

    const pt = getPoint(e);
    if (state.tool === 'text') {
      openTextEditor(pt.x, pt.y);
      return;
    }

    isDrawing = true;
    activePointerId = e.pointerId;
    try {
      liveCanvas.setPointerCapture(e.pointerId);
    } catch {}

    if (state.tool === 'pen' || state.tool === 'highlighter') {
      emaPoint = { x: pt.x, y: pt.y };
      strokePoints = [pt];
      if (state.tool === 'pen') {
        drawSmoothStroke(liveCtx, strokePoints, { color: state.color, width: state.size, alpha: 1 });
      } else {
        drawSmoothStroke(liveCtx, strokePoints, {
          color: state.color,
          width: Math.max(state.size * 2.4, 14),
          alpha: 0.34
        });
      }
    } else if (state.tool === 'eraser') {
      lastEraserPos = pt;
      drawSmoothStroke(inkCtx, [pt], {
        color: '#000',
        width: Math.max(state.eraserSize, 8),
        alpha: 1,
        composite: 'destination-out'
      });
      renderEraserCursor(pt);
    } else if (state.tool === 'laser') {
      laserTrail.push({ x: pt.x, y: pt.y, t: performance.now(), color: state.color, breakBefore: true });
      ensureLaserLoop();
    } else {
      shapeStart = pt;
      shapeCurrent = pt;
    }
  });

  function scheduleLivePreview() {
    if (liveRafId) return;
    liveRafId = requestAnimationFrame(() => {
      liveRafId = 0;
      if (!isDrawing) return;
      clearLive();
      if (state.tool === 'pen') {
        drawSmoothStroke(liveCtx, strokePoints, { color: state.color, width: state.size, alpha: 1 });
      } else if (state.tool === 'highlighter') {
        drawSmoothStroke(liveCtx, strokePoints, {
          color: state.color,
          width: Math.max(state.size * 2.4, 14),
          alpha: 0.34
        });
      } else if (shapeStart && shapeCurrent) {
        drawShape(liveCtx, state.tool, shapeStart, shapeCurrent, state.color, state.size);
      }
    });
  }

  liveCanvas.addEventListener('pointermove', (e) => {
    const pt = getPoint(e);

    if (!isDrawing) {
      if (state.tool === 'eraser') {
        renderEraserCursor(pt);
      }
      return;
    }
    if (activePointerId !== null && e.pointerId !== activePointerId) return;

    const events = typeof e.getCoalescedEvents === 'function' ? e.getCoalescedEvents() : [e];
    const pts = (events && events.length > 0 ? events : [e]).map(getPoint);

    if (state.tool === 'pen' || state.tool === 'highlighter') {
      const s = Math.max(0, Math.min(100, state.smoothing)) / 100;
      const baseFactor = 0.88 - s * 0.64; // 0 => 0.88 (crisp), 100 => 0.24 (very silky)
      const factor = state.tool === 'highlighter' ? Math.max(0.2, baseFactor - 0.06) : baseFactor;
      for (const p of pts) {
        const sp = filterAndSmoothPoint(p, factor);
        const prev = strokePoints[strokePoints.length - 1];
        if (!prev || Math.hypot(sp.x - prev.x, sp.y - prev.y) >= 1.2) {
          strokePoints.push({ x: sp.x, y: sp.y });
        }
      }
      scheduleLivePreview();
    } else if (state.tool === 'eraser') {
      const batch = [lastEraserPos || pt, ...pts];
      drawSmoothStroke(inkCtx, batch, {
        color: '#000',
        width: Math.max(state.eraserSize, 8),
        alpha: 1,
        composite: 'destination-out'
      });
      lastEraserPos = pts[pts.length - 1];
      renderEraserCursor(lastEraserPos);
    } else if (state.tool === 'laser') {
      const now = performance.now();
      for (const p of pts) {
        const last = laserTrail[laserTrail.length - 1];
        if (!last || last.breakBefore || Math.hypot(p.x - last.x, p.y - last.y) >= 2.5) {
          laserTrail.push({ x: p.x, y: p.y, t: now, color: state.color, breakBefore: false });
        }
      }
      if (laserTrail.length > MAX_LASER_POINTS) {
        laserTrail.splice(0, laserTrail.length - MAX_LASER_POINTS);
      }
      ensureLaserLoop();
    } else if (shapeStart) {
      shapeCurrent = applyShapeSnap(shapeStart, pt, state.tool, shiftPressed || e.shiftKey);
      scheduleLivePreview();
    }
  });

  function finishStroke(e) {
    if (!isDrawing) return;
    if (e && typeof e.pointerId === 'number' && activePointerId !== null && e.pointerId !== activePointerId) {
      return;
    }
    if (liveRafId) {
      cancelAnimationFrame(liveRafId);
      liveRafId = 0;
    }
    isDrawing = false;
    const capturedId = activePointerId;
    activePointerId = null;
    if (capturedId !== null) {
      try {
        liveCanvas.releasePointerCapture(capturedId);
      } catch {}
    }

    const relaxPasses = state.smoothing >= 65 ? 3 : state.smoothing >= 35 ? 2 : state.smoothing > 0 ? 1 : 0;
    if (state.tool === 'pen') {
      clearLive();
      if (strokePoints.length > 0) {
        const smoothed = relaxStrokePoints(strokePoints, relaxPasses);
        drawSmoothStroke(inkCtx, smoothed, { color: state.color, width: state.size, alpha: 1 });
        pushHistory();
      }
    } else if (state.tool === 'highlighter') {
      clearLive();
      if (strokePoints.length > 0) {
        const smoothed = relaxStrokePoints(strokePoints, relaxPasses);
        drawSmoothStroke(inkCtx, smoothed, {
          color: state.color,
          width: Math.max(state.size * 2.4, 14),
          alpha: 0.34
        });
        pushHistory();
      }
    } else if (state.tool === 'eraser') {
      pushHistory();
      renderEraserCursor(e ? getPoint(e) : lastEraserPos);
    } else if (state.tool === 'laser') {
      // Laser automatically fades out on liveCanvas; no ink commit
    } else if (shapeStart) {
      const end = shapeCurrent || shapeStart;
      const dist = Math.hypot(end.x - shapeStart.x, end.y - shapeStart.y);
      clearLive();
      if (state.tool === 'axes' || dist >= 3) {
        drawShape(inkCtx, state.tool, shapeStart, end, state.color, state.size);
        pushHistory();
      }
    }

    strokePoints = [];
    emaPoint = null;
    shapeStart = null;
    shapeCurrent = null;
    lastEraserPos = null;
  }

  liveCanvas.addEventListener('pointerup', finishStroke);
  liveCanvas.addEventListener('pointercancel', finishStroke);
  window.addEventListener('pointerup', finishStroke);
  window.addEventListener('pointercancel', finishStroke);
  liveCanvas.addEventListener('pointerleave', () => {
    if (!isDrawing && state.tool === 'eraser') {
      clearLive();
    }
  });

  // =========================================================================
  // Save Composite PNG
  // =========================================================================
  async function saveOverlayPng() {
    if (!invoke) return;
    commitTextEditor(true);
    try {
      const out = document.createElement('canvas');
      out.width = inkCanvas.width;
      out.height = inkCanvas.height;
      const outCtx = out.getContext('2d');
      if (!outCtx) return;

      if (state.boardMode !== 'transparent') {
        outCtx.drawImage(boardCanvas, 0, 0);
      }
      outCtx.drawImage(inkCanvas, 0, 0);

      const dataUrl = out.toDataURL('image/png');
      const now = new Date();
      const stamp = `${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, '0')}${String(now.getDate()).padStart(2, '0')}-${String(now.getHours()).padStart(2, '0')}${String(now.getMinutes()).padStart(2, '0')}${String(now.getSeconds()).padStart(2, '0')}`;
      const res = await invoke('save_image_file', {
        dataUrl,
        defaultName: `yks-ekran-cizimi-${stamp}.png`
      });
      if (res && res.ok) {
        showToast('Ekran çizimi PNG olarak kaydedildi');
      }
    } catch (err) {
      console.error('PNG kaydedilemedi:', err);
      showToast('Görsel kaydedilemedi');
    }
  }

  // =========================================================================
  // Keyboard Shortcuts (when overlay has focus, e.g. text editing)
  // =========================================================================
  window.addEventListener('keydown', (e) => {
    if (e.key === 'Shift') shiftPressed = true;

    const editingText = textEditorWrap && !textEditorWrap.hidden;
    if (e.key === 'Escape') {
      if (editingText) {
        e.preventDefault();
        commitTextEditor(false);
      } else if (invoke) {
        e.preventDefault();
        invoke('overlay_close').catch(() => {});
      }
      return;
    }

    if (editingText) return;

    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      if (e.shiftKey) redo();
      else undo();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'y') {
      e.preventDefault();
      redo();
    }
  });

  window.addEventListener('keyup', (e) => {
    if (e.key === 'Shift') shiftPressed = false;
  });

  // =========================================================================
  // Tauri Cross-Window Events
  // =========================================================================
  if (eventApi && typeof eventApi.listen === 'function') {
    eventApi.listen('overlay:tool', (ev) => {
      const payload = ev && ev.payload ? ev.payload : {};
      if (typeof payload.tool === 'string' && payload.tool) {
        if (state.tool !== payload.tool) {
          resetActiveDrawing();
          if (payload.tool !== 'laser') stopLaserLoop();
          clearLive();
        }
        state.tool = payload.tool;
        stage.dataset.tool = state.tool;
        if (state.tool !== 'text') {
          if (textEditorWrap && !textEditorWrap.hidden) {
            const hasText = !!(textEditorInput && textEditorInput.value.trim().length > 0);
            commitTextEditor(hasText);
          } else if (overlayFocusableActive) {
            setOverlayFocusable(false);
          }
        }
      }
      if (typeof payload.boardMode === 'string' && payload.boardMode) {
        if (state.boardMode !== payload.boardMode) {
          state.boardMode = payload.boardMode;
          stage.dataset.board = state.boardMode;
          renderBoard();
        }
      }
      if (typeof payload.color === 'string' && payload.color) {
        state.color = payload.color;
        if (textEditorInput && textEditorWrap && !textEditorWrap.hidden) {
          textEditorInput.style.color = state.color;
          updateTextEditorContrast();
        }
      }
      if (typeof payload.size === 'number' && Number.isFinite(payload.size)) {
        state.size = Math.min(48, Math.max(2, payload.size));
      }
      if (typeof payload.eraserSize === 'number' && Number.isFinite(payload.eraserSize)) {
        state.eraserSize = Math.min(96, Math.max(8, payload.eraserSize));
      }
    }).catch(() => {});

    eventApi.listen('overlay:action', (ev) => {
      const action = ev && ev.payload ? ev.payload.action : null;
      if (action === 'undo') undo();
      else if (action === 'redo') redo();
      else if (action === 'clear') clearInk();
      else if (action === 'save') saveOverlayPng();
    }).catch(() => {});

    eventApi.listen('overlay:state', (ev) => {
      const payload = ev && ev.payload ? ev.payload : null;
      if (!payload) return;
      state.open = !!payload.open;
      state.passthrough = !!payload.passthrough;
      stage.dataset.passthrough = state.passthrough ? 'true' : 'false';

      if (state.open) {
        resizeCanvases();
        requestAnimationFrame(resizeCanvases);
      }

      if (state.passthrough || !state.open) {
        commitTextEditor(false);
        resetActiveDrawing();
        stopLaserLoop();
        clearLive();
      }
    }).catch(() => {});

    eventApi.listen('settings:theme-changed', (ev) => {
      applyTheme(ev && ev.payload ? ev.payload : null);
    }).catch(() => {});

    eventApi.listen('settings:draw-changed', (ev) => {
      const payload = ev && ev.payload ? ev.payload : null;
      if (payload && typeof payload.drawSmoothing === 'number' && Number.isFinite(payload.drawSmoothing)) {
        state.smoothing = Math.max(0, Math.min(100, Math.round(payload.drawSmoothing)));
      }
    }).catch(() => {});
  }

  window.addEventListener('resize', resizeCanvases);
  loadInitialTheme();
  resizeCanvases();

  if (eventApi && typeof eventApi.emit === 'function') {
    eventApi.emit('overlay:ready', { ok: true }).catch(() => {});
  }
  if (invoke) {
    invoke('overlay_get_state')
      .then((s) => {
        if (!s) return;
        state.open = !!s.open;
        state.passthrough = !!s.passthrough;
        stage.dataset.passthrough = state.passthrough ? 'true' : 'false';
      })
      .catch(() => {});
  }
})();
