(function () {
  'use strict';

  const tauri = window.__TAURI__;
  const invoke = tauri && tauri.core && tauri.core.invoke ? tauri.core.invoke : null;
  const eventApi = tauri && tauri.event ? tauri.event : null;

  const MAX_HISTORY = 25;
  const LASER_TTL_MS = 900;
  const MAX_LASER_POINTS = 240;
  const HOLD_DELAY_MS = 450;
  const HOLD_MOVE_TOLERANCE = 5;
  const SMART_MIN_PATH_LEN = 28;
  const SETTINGS_STORAGE_KEY = 'yks-studio-settings-v1';

  const stage = document.getElementById('overlayStage');
  const boardCanvas = document.getElementById('boardCanvas');
  const inkCanvas = document.getElementById('inkCanvas');
  const liveCanvas = document.getElementById('liveCanvas');
  const boardCtx = boardCanvas.getContext('2d');
  const inkCtx = inkCanvas.getContext('2d');
  const liveCtx = liveCanvas.getContext('2d');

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
    smartShape: true,
    passthrough: false,
    open: false
  };

  let viewW = Math.max(1, window.innerWidth);
  let viewH = Math.max(1, window.innerHeight);
  let dpr = Math.max(1, window.devicePixelRatio || 1);

  // History snapshots (offscreen canvases matching inkCanvas pixel size)
  const history = [];
  let historyIndex = -1;
  let hasInk = false;
  let pdfAreas = [], pdfArea, localTarget = false;

  // Active pointer stroke state
  let isDrawing = false;
  let activePointerId = null;
  let strokePoints = [];
  let rawStrokePoints = [];
  let emaPoint = null;
  let liveRafId = 0;
  let holdTimer = 0;
  let holdAnchor = null;
  let snappedShape = null;
  let shapeStart = null;
  let shapeCurrent = null;
  let lastEraserPos = null;
  let shiftPressed = false;

  // Laser trail
  const laserTrail = [];
  let laserRafId = 0;

  // Active text placement
  let pendingTextPos = null;
  let pendingTextFontSize = 20;
  let textSessionId = 0;
  let overlayFocusableActive = false;
  let toastTimer = 0;

  function applyTheme(settings) {
    if (!settings || typeof settings !== 'object') return;
    if (typeof settings.theme === 'string' && settings.theme.trim()) {
      document.documentElement.dataset.theme = settings.theme.trim();
    }
    if (typeof settings.drawSmoothing === 'number' && Number.isFinite(settings.drawSmoothing)) {
      state.smoothing = Math.max(0, Math.min(200, Math.round(settings.drawSmoothing)));
    }
    if (typeof settings.drawSmartShape === 'boolean') {
      state.smartShape = settings.drawSmartShape;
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

  function activePdf() {
    if (state.boardMode === 'transparent' && !localTarget) return pdfAreas.find(a=>a.active) || pdfAreas[0];
  }

  function emitHistory() {
    if (eventApi && typeof eventApi.emit === 'function') {
      const area=activePdf();
      eventApi.emit('overlay:history', area ? {canUndo:area.canUndo,canRedo:area.canRedo} : {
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

  // Snapshots share immutable tiles. A short stroke only copies touched pixels.
  const TILE = 256;
  let dirtyBounds;
  function recordStroke(points,width) {
    const pad=width*.5+3;
    const r=dirtyBounds??={left:Infinity,top:Infinity,right:0,bottom:0};
    for(const {x,y} of points){
      r.left=Math.min(r.left,x-pad); r.top=Math.min(r.top,y-pad);
      r.right=Math.max(r.right,x+pad); r.bottom=Math.max(r.bottom,y+pad);
    }
  }
  function pushHistory() {
    history.length=historyIndex+1;
    const tiles=new Map(hasInk && dirtyBounds ? history[historyIndex]?.tiles : undefined);
    if(hasInk){
      const rect=dirtyBounds||{left:0,top:0,right:viewW,bottom:viewH};
      const left=Math.max(0,Math.floor(rect.left*dpr/TILE)*TILE);
      const top=Math.max(0,Math.floor(rect.top*dpr/TILE)*TILE);
      const right=Math.min(inkCanvas.width,Math.ceil(rect.right*dpr));
      const bottom=Math.min(inkCanvas.height,Math.ceil(rect.bottom*dpr));
      for(let y=top;y<bottom;y+=TILE) for(let x=left;x<right;x+=TILE){
        const tile=document.createElement('canvas');
        tile.width=Math.min(TILE,inkCanvas.width-x);
        tile.height=Math.min(TILE,inkCanvas.height-y);
        tile.getContext('2d').drawImage(inkCanvas,x,y,tile.width,tile.height,0,0,tile.width,tile.height);
        tiles.set(x+','+y,{x,y,tile});
      }
    }
    dirtyBounds=null;
    history.push({tiles,hasInk});
    if(history.length>MAX_HISTORY) history.shift();
    historyIndex=history.length-1;
    emitHistory();
  }
  function restoreHistoryAt(index) {
    if(index<0 || index>=history.length) return;
    const prev=history[historyIndex],snap=history[index];
    inkCtx.save();
    inkCtx.setTransform(1,0,0,1,0,0);
    inkCtx.globalCompositeOperation='source-over';
    inkCtx.globalAlpha=1;
    for(const [key,old] of prev.tiles) if(snap.tiles.get(key)!==old)
      inkCtx.clearRect(old.x,old.y,TILE,TILE);
    for(const [key,part] of snap.tiles) if(prev.tiles.get(key)!==part)
      inkCtx.drawImage(part.tile,part.x,part.y);
    inkCtx.restore();
    historyIndex=index;
    hasInk=snap.hasInk;
    dirtyBounds=null;
    emitHistory();
  }

  function pdfAction(action) {
    const area=activePdf();
    if (!area) return false;
    eventApi.emit('pdf:action',{action,id:area.id,page:area.page}).catch(()=>showToast('PDF güncellenemedi'));
    return true;
  }

  function undo() {
    if(isDrawing) finishStroke();
    if (pdfAction('undo')) return;
    if (historyIndex > 0) {
      restoreHistoryAt(historyIndex - 1);
    }
  }

  function redo() {
    if(isDrawing) finishStroke();
    if (pdfAction('redo')) return;
    if (historyIndex < history.length - 1) {
      restoreHistoryAt(historyIndex + 1);
    }
  }

  function clearInk() {
    if(isDrawing) finishStroke();
    if (state.boardMode==='transparent' && pdfAreas.length && !hasInk) localTarget=false;
    if (pdfAction('clear')) return;
    commitTextEditor(false);
    if (!hasInk) {
      showToast('Tahta zaten temiz');
      return;
    }
    inkCtx.save();
    inkCtx.setTransform(1, 0, 0, 1, 0, 0);
    inkCtx.clearRect(0, 0, inkCanvas.width, inkCanvas.height);
    inkCtx.restore();
    hasInk = false;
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

  function cancelHoldTimer() {
    if (holdTimer) {
      clearTimeout(holdTimer);
      holdTimer = 0;
    }
  }

  function resetActiveDrawing() {
    pdfArea=null;
    cancelHoldTimer();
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
    rawStrokePoints = [];
    emaPoint = null;
    holdAnchor = null;
    snappedShape = null;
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
    if (hasInk && inkCanvas.width > 0 && inkCanvas.height > 0 && history.length > 0) {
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
      inkCtx.drawImage(prevInk, 0, 0);
      inkCtx.restore();
    }

    renderBoard();
    if (!history.length) pushHistory();
    else if (prevInk) {
      // Refresh edge tiles after a resize without consuming an undo step.
      dirtyBounds=null;
      const redo=history.slice(historyIndex+1);
      historyIndex--;
      pushHistory();
      history.push(...redo);
      emitHistory();
      prevInk.width=0;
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

  // Her çizgi yeni bir diziyle başlar ve yalnızca sonuna nokta eklenir.
  // Her geçişte yeni noktalar bir komşu daha geriye etki eder.
  const strokePasses = new WeakMap();
  function relaxStrokePoints(points, passes = 2) {
    if (!points || points.length < 3 || passes <= 0) return points;
    let layers = strokePasses.get(points);
    if (!layers) {
      layers = [];
      strokePasses.set(points, layers);
    }
    let current = points;
    for (let pass = 0; pass < passes; pass += 1) {
      const out = layers[pass] ??= [current[0]];
      const start = Math.max(1, out.length - 1 - pass);
      for (let i = start; i < current.length - 1; i += 1) {
        const prev = current[i - 1];
        const curr = current[i];
        const next = current[i + 1];
        out[i] = {
          x: prev.x * 0.24 + curr.x * 0.52 + next.x * 0.24,
          y: prev.y * 0.24 + curr.y * 0.52 + next.y * 0.24
        };
      }
      out[current.length - 1] = current[current.length - 1];
      current = out;
    }
    return current;
  }

  function drawSmoothStroke(ctx, points, options) {
    if (!points || points.length === 0) return;
    if(ctx===inkCtx) recordStroke(points,options.width);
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

  // =========================================================================
  // Hold-to-Snap Smart Shape Recognizer (Apple Pencil-style)
  // =========================================================================
  function smartPathLength(pts) {
    let total = 0;
    for (let i = 1; i < pts.length; i += 1) {
      total += Math.hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y);
    }
    return total;
  }

  function smartResamplePath(pts, n = 64) {
    if (!pts || pts.length < 2) return pts ? pts.slice() : [];
    const total = smartPathLength(pts);
    if (total <= 1e-6) return [pts[0]];
    const step = total / (n - 1);
    const out = [{ x: pts[0].x, y: pts[0].y }];
    let acc = 0;
    let prev = pts[0];
    let i = 1;
    while (i < pts.length && out.length < n) {
      const curr = pts[i];
      const seg = Math.hypot(curr.x - prev.x, curr.y - prev.y);
      if (acc + seg >= step && seg > 1e-6) {
        const t = (step - acc) / seg;
        const np = { x: prev.x + t * (curr.x - prev.x), y: prev.y + t * (curr.y - prev.y) };
        out.push(np);
        prev = np;
        acc = 0;
      } else {
        acc += seg;
        prev = curr;
        i += 1;
      }
    }
    while (out.length < n) {
      const last = pts[pts.length - 1];
      out.push({ x: last.x, y: last.y });
    }
    return out;
  }

  function smartPointToSegmentDist(p, a, b) {
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const lenSq = dx * dx + dy * dy;
    if (lenSq <= 1e-9) return Math.hypot(p.x - a.x, p.y - a.y);
    const t = Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / lenSq));
    return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
  }

  function smartRdpSimplify(pts, epsilon) {
    if (!pts || pts.length <= 2) return pts ? pts.slice() : [];
    let maxDist = -1;
    let splitIdx = 0;
    const first = pts[0];
    const last = pts[pts.length - 1];
    for (let i = 1; i < pts.length - 1; i += 1) {
      const d = smartPointToSegmentDist(pts[i], first, last);
      if (d > maxDist) {
        maxDist = d;
        splitIdx = i;
      }
    }
    if (maxDist > epsilon) {
      const left = smartRdpSimplify(pts.slice(0, splitIdx + 1), epsilon);
      const right = smartRdpSimplify(pts.slice(splitIdx), epsilon);
      return left.slice(0, -1).concat(right);
    }
    return [first, last];
  }

  function smartAngleBetween(a, b, c) {
    const v1x = a.x - b.x;
    const v1y = a.y - b.y;
    const v2x = c.x - b.x;
    const v2y = c.y - b.y;
    const l1 = Math.hypot(v1x, v1y);
    const l2 = Math.hypot(v2x, v2y);
    if (l1 < 1e-6 || l2 < 1e-6) return 180;
    const cos = Math.max(-1, Math.min(1, (v1x * v2x + v1y * v2y) / (l1 * l2)));
    return (Math.acos(cos) * 180) / Math.PI;
  }

  function levelLineEndpoints(p1, p2, degTol = 6) {
    const dx = p2.x - p1.x;
    const dy = p2.y - p1.y;
    const deg = (Math.atan2(dy, dx) * 180) / Math.PI;
    const absDeg = Math.abs(deg);
    if (absDeg <= degTol || Math.abs(absDeg - 180) <= degTol) {
      return { p1, p2: { x: p2.x, y: p1.y } };
    }
    if (Math.abs(absDeg - 90) <= degTol) {
      return { p1, p2: { x: p1.x, y: p2.y } };
    }
    return { p1, p2 };
  }

  function recognizeSmartShape(rawPts) {
    if (!rawPts || rawPts.length < 3) return null;
    const totalLen = smartPathLength(rawPts);
    if (totalLen < SMART_MIN_PATH_LEN) return null;

    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
    for (const p of rawPts) {
      if (p.x < minX) minX = p.x;
      if (p.x > maxX) maxX = p.x;
      if (p.y < minY) minY = p.y;
      if (p.y > maxY) maxY = p.y;
    }
    const diag = Math.hypot(maxX - minX, maxY - minY);
    if (diag < 18) return null;

    const start = rawPts[0];
    const end = rawPts[rawPts.length - 1];
    const directDist = Math.hypot(end.x - start.x, end.y - start.y);

    // 1. Straight line check
    if (directDist >= 18 && directDist / totalLen >= 0.90) {
      let maxDev = 0;
      for (const p of rawPts) {
        const d = smartPointToSegmentDist(p, start, end);
        if (d > maxDev) maxDev = d;
      }
      if (maxDev < Math.max(10, directDist * 0.08)) {
        const leveled = levelLineEndpoints(start, end, 6);
        return { kind: 'line', p1: leveled.p1, p2: leveled.p2 };
      }
    }

    // 2. Closed shape check (circle, ellipse, triangle, rectangle/square, quad, pentagon/hexagon)
    let isClosed = directDist <= Math.max(28, diag * 0.34);
    let closedPts = rawPts;
    if (!isClosed && rawPts.length > 10) {
      const checkStart = Math.floor(rawPts.length * 0.7);
      const closeThresh = Math.max(24, diag * 0.28);
      for (let i = rawPts.length - 1; i >= checkStart; i -= 1) {
        if (Math.hypot(rawPts[i].x - start.x, rawPts[i].y - start.y) <= closeThresh) {
          isClosed = true;
          closedPts = rawPts.slice(0, i + 1);
          break;
        }
      }
    }

    if (isClosed && totalLen >= 40 && diag >= 24) {
      const sampled = smartResamplePath([...closedPts, closedPts[0]], 64);
      const bodyPts = sampled.slice(0, -1);

      // Fit circle / ellipse via PCA on centroid-centered points
      let cx = 0, cy = 0;
      for (const p of bodyPts) { cx += p.x; cy += p.y; }
      cx /= bodyPts.length;
      cy /= bodyPts.length;

      let sxx = 0, syy = 0, sxy = 0;
      for (const p of bodyPts) {
        const dx = p.x - cx;
        const dy = p.y - cy;
        sxx += dx * dx;
        syy += dy * dy;
        sxy += dx * dy;
      }
      sxx /= bodyPts.length;
      syy /= bodyPts.length;
      sxy /= bodyPts.length;

      let angle = 0.5 * Math.atan2(2 * sxy, sxx - syy);
      const angleDegMod = ((angle * 180) / Math.PI) % 90;
      if (Math.abs(angleDegMod) <= 10 || Math.abs(Math.abs(angleDegMod) - 90) <= 10) {
        angle = 0;
      }
      const cosA = Math.cos(angle);
      const sinA = Math.sin(angle);

      let sumU2 = 0, sumV2 = 0;
      let minU = Infinity, maxUVal = -Infinity, minV = Infinity, maxVVal = -Infinity;
      for (const p of bodyPts) {
        const dx = p.x - cx;
        const dy = p.y - cy;
        const u = dx * cosA + dy * sinA;
        const v = -dx * sinA + dy * cosA;
        if (u < minU) minU = u;
        if (u > maxUVal) maxUVal = u;
        if (v < minV) minV = v;
        if (v > maxVVal) maxVVal = v;
        sumU2 += u * u;
        sumV2 += v * v;
      }
      const midU = (minU + maxUVal) / 2;
      const midV = (minV + maxVVal) / 2;
      cx += midU * cosA - midV * sinA;
      cy += midU * sinA + midV * cosA;
      let rx = Math.max(4, (maxUVal - minU) / 2);
      let ry = Math.max(4, (maxVVal - minV) / 2);
      const rmsU = Math.sqrt(2 * (sumU2 / bodyPts.length));
      const rmsV = Math.sqrt(2 * (sumV2 / bodyPts.length));
      if (rmsU > 4 && rmsV > 4) {
        rx = rx * 0.55 + rmsU * 0.45;
        ry = ry * 0.55 + rmsV * 0.45;
      }

      const ratio = Math.min(rx, ry) / Math.max(rx, ry);
      const isCircle = ratio >= 0.80;
      const fitRx = isCircle ? (rx + ry) / 2 : rx;
      const fitRy = isCircle ? (rx + ry) / 2 : ry;
      const fitAngle = isCircle ? 0 : angle;
      const fCos = Math.cos(fitAngle);
      const fSin = Math.sin(fitAngle);

      let ellipseErrSum = 0;
      for (const p of bodyPts) {
        const dx = p.x - cx;
        const dy = p.y - cy;
        const u = (dx * fCos + dy * fSin) / fitRx;
        const v = (-dx * fSin + dy * fCos) / fitRy;
        ellipseErrSum += Math.abs(Math.hypot(u, v) - 1);
      }
      const ellipseErr = ellipseErrSum / bodyPts.length;

      // Fit polygon via RDP on closed loop split at farthest point from start
      let farIdx = 0;
      let farDist = -1;
      for (let i = 1; i < bodyPts.length; i += 1) {
        const d = Math.hypot(bodyPts[i].x - bodyPts[0].x, bodyPts[i].y - bodyPts[0].y);
        if (d > farDist) { farDist = d; farIdx = i; }
      }
      const eps = Math.max(6, diag * 0.055);
      const half1 = smartRdpSimplify(bodyPts.slice(0, farIdx + 1), eps);
      const half2 = smartRdpSimplify([...bodyPts.slice(farIdx), bodyPts[0]], eps);
      let verts = half1.slice(0, -1).concat(half2.slice(0, -1));

      const mergeTol = Math.max(10, diag * 0.12);
      let merged = true;
      while (merged && verts.length > 3) {
        merged = false;
        for (let i = 0; i < verts.length; i += 1) {
          const j = (i + 1) % verts.length;
          if (Math.hypot(verts[i].x - verts[j].x, verts[i].y - verts[j].y) < mergeTol) {
            const avg = { x: (verts[i].x + verts[j].x) / 2, y: (verts[i].y + verts[j].y) / 2 };
            if (j === 0) {
              verts[0] = avg;
              verts.pop();
            } else {
              verts[i] = avg;
              verts.splice(j, 1);
            }
            merged = true;
            break;
          }
        }
      }

      let pruned = true;
      while (pruned && verts.length > 3) {
        pruned = false;
        for (let i = 0; i < verts.length; i += 1) {
          const prev = verts[(i - 1 + verts.length) % verts.length];
          const curr = verts[i];
          const next = verts[(i + 1) % verts.length];
          if (smartAngleBetween(prev, curr, next) > 158) {
            verts.splice(i, 1);
            pruned = true;
            break;
          }
        }
      }

      let polyErr = Infinity;
      const k = verts.length;
      if (k >= 3 && k <= 6) {
        let sumDist = 0;
        for (const p of bodyPts) {
          let best = Infinity;
          for (let i = 0; i < k; i += 1) {
            const d = smartPointToSegmentDist(p, verts[i], verts[(i + 1) % k]);
            if (d < best) best = d;
          }
          sumDist += best;
        }
        polyErr = (sumDist / bodyPts.length) / diag;
      }

      const buildCleanQuad = (qVerts) => {
        const angles = qVerts.map((_, i) => {
          const prev = qVerts[(i - 1 + 4) % 4];
          const curr = qVerts[i];
          const next = qVerts[(i + 1) % 4];
          return smartAngleBetween(prev, curr, next);
        });
        const isRectLike = angles.every((a) => a >= 65 && a <= 115);
        if (!isRectLike) return { kind: 'polygon', points: qVerts };

        const e1x = qVerts[1].x - qVerts[0].x;
        const e1y = qVerts[1].y - qVerts[0].y;
        let rectAngle = Math.atan2(e1y, e1x);
        const mod90 = ((rectAngle * 180) / Math.PI) % 90;
        if (Math.abs(mod90) <= 10 || Math.abs(Math.abs(mod90) - 90) <= 10) {
          rectAngle = 0;
        }
        const rc = Math.cos(rectAngle);
        const rs = Math.sin(rectAngle);
        let rMinU = Infinity, rMaxU = -Infinity, rMinV = Infinity, rMaxV = -Infinity;
        for (const p of bodyPts) {
          const dx = p.x - cx;
          const dy = p.y - cy;
          const u = dx * rc + dy * rs;
          const v = -dx * rs + dy * rc;
          if (u < rMinU) rMinU = u;
          if (u > rMaxU) rMaxU = u;
          if (v < rMinV) rMinV = v;
          if (v > rMaxV) rMaxV = v;
        }
        let w = rMaxU - rMinU;
        let h = rMaxV - rMinV;
        const rMidU = (rMinU + rMaxU) / 2;
        const rMidV = (rMinV + rMaxV) / 2;
        const rcx = cx + rMidU * rc - rMidV * rs;
        const rcy = cy + rMidU * rs + rMidV * rc;
        if (Math.min(w, h) / Math.max(w, h) >= 0.86) {
          const side = (w + h) / 2;
          w = side;
          h = side;
        }
        const hw = w / 2;
        const hh = h / 2;
        const toWorld = (u, v) => ({ x: rcx + u * rc - v * rs, y: rcy + u * rs + v * rc });
        return {
          kind: 'polygon',
          points: [toWorld(-hw, -hh), toWorld(hw, -hh), toWorld(hw, hh), toWorld(-hw, hh)]
        };
      };

      const buildCleanTriangle = (tVerts) => {
        const out = tVerts.map((p) => ({ x: p.x, y: p.y }));
        for (let i = 0; i < 3; i += 1) {
          const a = out[i];
          const b = out[(i + 1) % 3];
          const deg = (Math.atan2(b.y - a.y, b.x - a.x) * 180) / Math.PI;
          const absDeg = Math.abs(deg);
          if (absDeg <= 5 || Math.abs(absDeg - 180) <= 5) {
            const avgY = (a.y + b.y) / 2;
            a.y = avgY;
            b.y = avgY;
          } else if (Math.abs(absDeg - 90) <= 5) {
            const avgX = (a.x + b.x) / 2;
            a.x = avgX;
            b.x = avgX;
          }
        }
        return { kind: 'polygon', points: out };
      };

      if ((k === 3 || k === 4) && polyErr < 0.075 && polyErr < ellipseErr * 0.85) {
        return k === 3 ? buildCleanTriangle(verts) : buildCleanQuad(verts);
      }
      if (ellipseErr < 0.16) {
        return {
          kind: isCircle ? 'circle' : 'ellipse',
          cx,
          cy,
          rx: fitRx,
          ry: fitRy,
          angle: fitAngle
        };
      }
      if ((k === 5 || k === 6) && polyErr < 0.065 && polyErr < ellipseErr * 0.72) {
        return { kind: 'polygon', points: verts };
      }
    }

    // 3. Open circular arc fit via circumcircle through (start, mid, end)
    if (rawPts.length >= 6 && totalLen >= 30) {
      const mid = rawPts[Math.floor(rawPts.length / 2)];
      const ax = start.x, ay = start.y;
      const bx = mid.x, by = mid.y;
      const cx0 = end.x, cy0 = end.y;
      const d = 2 * (ax * (by - cy0) + bx * (cy0 - ay) + cx0 * (ay - by));
      if (Math.abs(d) > 1e-3) {
        const ux = ((ax * ax + ay * ay) * (by - cy0) + (bx * bx + by * by) * (cy0 - ay) + (cx0 * cx0 + cy0 * cy0) * (ay - by)) / d;
        const uy = ((ax * ax + ay * ay) * (cx0 - bx) + (bx * bx + by * by) * (ax - cx0) + (cx0 * cx0 + cy0 * cy0) * (bx - ax)) / d;
        const r = Math.hypot(ax - ux, ay - uy);
        if (r >= 14 && r <= diag * 4) {
          let errSum = 0;
          for (const p of rawPts) {
            errSum += Math.abs(Math.hypot(p.x - ux, p.y - uy) - r);
          }
          const arcErr = (errSum / rawPts.length) / r;
          const aStart = Math.atan2(ay - uy, ax - ux);
          const aMid = Math.atan2(by - uy, bx - ux);
          const aEnd = Math.atan2(cy0 - uy, cx0 - ux);
          const normAngle = (ang) => {
            let v = ang % (Math.PI * 2);
            if (v < 0) v += Math.PI * 2;
            return v;
          };
          const ccwSpan = normAngle(aEnd - aStart);
          const midCcw = normAngle(aMid - aStart);
          const anticlockwise = midCcw > ccwSpan;
          const sweep = anticlockwise ? (Math.PI * 2 - ccwSpan) : ccwSpan;
          const sweepDeg = (sweep * 180) / Math.PI;
          if (arcErr < 0.10 && sweepDeg >= 35 && sweepDeg <= 315) {
            return { kind: 'arc', cx: ux, cy: uy, r, startAngle: aStart, endAngle: aEnd, anticlockwise };
          }
        }
      }
    }

    // 4. Open 2-segment angle / polyline
    const openSimplified = smartRdpSimplify(rawPts, Math.max(6, diag * 0.055));
    if (openSimplified.length === 3) {
      const [p0, corner, p2] = openSimplified;
      const cornerDeg = smartAngleBetween(p0, corner, p2);
      if (cornerDeg >= 25 && cornerDeg <= 155) {
        let sumDist = 0;
        for (const p of rawPts) {
          sumDist += Math.min(smartPointToSegmentDist(p, p0, corner), smartPointToSegmentDist(p, corner, p2));
        }
        const polyErr = (sumDist / rawPts.length) / diag;
        if (polyErr < 0.055) {
          const l1 = levelLineEndpoints(corner, p0, 6);
          const l2 = levelLineEndpoints(corner, p2, 6);
          let end1 = l1.p2;
          let end2 = l2.p2;
          const curDeg = smartAngleBetween(end1, corner, end2);
          if (Math.abs(curDeg - 90) <= 7) {
            const dx1 = end1.x - corner.x;
            const dy1 = end1.y - corner.y;
            const len2 = Math.hypot(end2.x - corner.x, end2.y - corner.y);
            const len1 = Math.hypot(dx1, dy1);
            if (len1 > 1e-3 && len2 > 1e-3) {
              const cross = dx1 * (end2.y - corner.y) - dy1 * (end2.x - corner.x);
              const sign = cross >= 0 ? 1 : -1;
              end2 = {
                x: corner.x + (-dy1 / len1) * len2 * sign,
                y: corner.y + (dx1 / len1) * len2 * sign
              };
            }
          }
          return { kind: 'polyline', points: [end1, corner, end2] };
        }
      }
    }

    return null;
  }

  function drawRecognizedShape(ctx, shape, options) {
    if (!shape) return;
    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    ctx.strokeStyle = options.color;
    ctx.lineWidth = options.width;
    ctx.globalAlpha = options.alpha ?? 1;
    ctx.globalCompositeOperation = options.composite ?? 'source-over';
    ctx.beginPath();

    if (shape.kind === 'line') {
      ctx.moveTo(shape.p1.x, shape.p1.y);
      ctx.lineTo(shape.p2.x, shape.p2.y);
    } else if (shape.kind === 'circle') {
      ctx.arc(shape.cx, shape.cy, Math.max(1, shape.rx), 0, Math.PI * 2);
    } else if (shape.kind === 'ellipse') {
      ctx.ellipse(shape.cx, shape.cy, Math.max(1, shape.rx), Math.max(1, shape.ry), shape.angle || 0, 0, Math.PI * 2);
    } else if (shape.kind === 'arc') {
      ctx.arc(shape.cx, shape.cy, Math.max(1, shape.r), shape.startAngle, shape.endAngle, !!shape.anticlockwise);
    } else if (shape.kind === 'polygon' && shape.points.length >= 3) {
      ctx.moveTo(shape.points[0].x, shape.points[0].y);
      for (let i = 1; i < shape.points.length; i += 1) {
        ctx.lineTo(shape.points[i].x, shape.points[i].y);
      }
      ctx.closePath();
    } else if (shape.kind === 'polyline' && shape.points.length >= 2) {
      ctx.moveTo(shape.points[0].x, shape.points[0].y);
      for (let i = 1; i < shape.points.length; i += 1) {
        ctx.lineTo(shape.points[i].x, shape.points[i].y);
      }
    }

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

    // Axis labels (clamped inside viewport)
    ctx.font = '600 13px "Source Code Pro", monospace';
    ctx.textBaseline = 'middle';
    const xLabelPos = Math.min(viewW - 14, right + 6);
    const yLabelPos = Math.max(12, top + 6);
    ctx.fillText('x', xLabelPos, cy);
    ctx.fillText('y', cx + 8, yLabelPos);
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

  // Keep the light on the preview layer so exports and undo contain only the ink.
  function drawNib(point, radius, color, opacity) {
    const {x,y}=point;
    const spread=radius*3.6;
    const light=liveCtx.createRadialGradient(x,y,0,x,y,spread);
    light.addColorStop(0,'white');
    light.addColorStop(.12,'white');
    light.addColorStop(.24,color);
    light.addColorStop(1,'transparent');
    liveCtx.save();
    liveCtx.globalAlpha=opacity;
    liveCtx.fillStyle=light;
    liveCtx.fillRect(x-spread,y-spread,spread*2,spread*2);
    liveCtx.beginPath();
    liveCtx.arc(x,y,radius*.48,0,2*Math.PI);
    liveCtx.fillStyle='white';
    liveCtx.fill();
    liveCtx.lineWidth=1;
    liveCtx.strokeStyle=color;
    liveCtx.stroke();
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
      // Batch adjacent samples by age so dense stylus input does not brighten every joint.
      const bands = [];
      let band;
      for (let i=1; i<laserTrail.length; i++) {
        const a=laserTrail[i-1], b=laserTrail[i], c=laserTrail[i+1];
        if (b.breakBefore) { band=null; continue; }
        const life=Math.max(0,1-(now-b.t)/LASER_TTL_MS);
        const bucket=Math.floor(life*32);
        if (!band || band.bucket!==bucket || band.color!==b.color) {
          band={bucket,color:b.color,life,path:new Path2D()};
          bands.push(band);
          if (i===1 || a.breakBefore) band.path.moveTo(a.x,a.y);
          else {
            const prev=laserTrail[i-2];
            band.path.moveTo((prev.x+a.x)/2,(prev.y+a.y)/2);
          }
        }
        band.path.quadraticCurveTo(a.x,a.y,(a.x+b.x)/2,(a.y+b.y)/2);
        if (!c || c.breakBefore) band.path.lineTo(b.x,b.y);
      }
      const width=Math.max(4,state.size);
      for (const [scale,alpha,white] of [[5,.065],[3,.14],[1.75,.38],[1,.96],[.42,.96,true]]) {
        for (const {life,path,color} of bands) {
          liveCtx.strokeStyle=white?'white':color;
          liveCtx.globalAlpha=alpha*life*life*(3-2*life);
          liveCtx.lineWidth=Math.max(.5,width*scale*(.12+.88*life));
          liveCtx.stroke(path);
        }
      }
      const tip=laserTrail.at(-1);
      const life=Math.max(0,1-(now-tip.t)/LASER_TTL_MS);
      drawNib(tip,Math.max(6,width*1.35)*(.55+.45*life),tip.color,life*life);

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
    textSessionId += 1;

    const fontSize = Math.max(16, Math.min(48, state.size * 2 + 12));
    pendingTextFontSize = fontSize;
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

    textSessionId += 1;
    const text = textEditorInput.value.replace(/\r/g, '');
    const pos = pendingTextPos;
    const fontSize = pendingTextFontSize;
    pendingTextPos = null;
    textEditorWrap.hidden = true;
    textEditorInput.value = '';
    setOverlayFocusable(false);

    if (shouldDraw && pos && text.trim()) {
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
      hasInk = true;
      dirtyBounds=null;
      pushHistory();
    }
  }

  function handleTextEditorBlur() {
    const sessionAtBlur = textSessionId;
    requestAnimationFrame(() => {
      if (sessionAtBlur !== textSessionId) return;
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
    shiftPressed = false;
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
  eventApi?.listen('pdf:areas', e => {
    const previous=pdfAreas.find(a=>a.active);
    const active=e.payload.find(a=>a.active);
    if (!previous || !active || active.id!==previous.id || active.page!==previous.page || active.index!==previous.index) localTarget=false;
    pdfAreas = e.payload;
    emitHistory();
  });
  function getPoint(e) {
    return { x: e.clientX, y: e.clientY };
  }

  liveCanvas.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || state.passthrough) return;

    if (eventApi && typeof eventApi.emit === 'function') {
      eventApi.emit('overlay:pointerdown', { tool: state.tool }).catch(() => {});
    }

    if (isDrawing) return;

    if (pendingTextPos) {
      const hasText = textEditorInput && textEditorInput.value.trim().length > 0;
      commitTextEditor(hasText);
      if (state.tool !== 'text') return;
    }

    const pt = getPoint(e);
    if (state.tool === 'text') {
      localTarget = true;
      openTextEditor(pt.x, pt.y);
      return;
    }

    pdfArea = state.boardMode === 'transparent' && ['pen','highlighter','eraser'].includes(state.tool)
      && pdfAreas.find(a => e.screenX >= a.left && e.screenX < a.right && e.screenY >= a.top && e.screenY < a.bottom);
    if (state.tool !== 'laser') {
      localTarget = !pdfArea;
      emitHistory();
    }
    if (pdfArea) {
      pdfArea = {...pdfArea, dx:e.screenX-e.clientX, dy:e.screenY-e.clientY, gesture:crypto.randomUUID()};
    }
    isDrawing = true;
    activePointerId = e.pointerId;
    try {
      liveCanvas.setPointerCapture(e.pointerId);
    } catch {}

    if (state.tool === 'pen' || state.tool === 'highlighter') {
      clearLive();
      cancelHoldTimer();
      emaPoint = { x: pt.x, y: pt.y };
      strokePoints = [pt];
      rawStrokePoints = [pt];
      holdAnchor = pt;
      snappedShape = null;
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
      if (pdfArea) {
        strokePoints = [pt];
        renderEraserCursor(pt);
        return;
      }
      if (!hasInk) {
        localTarget=false;
        emitHistory();
        resetActiveDrawing();
        renderEraserCursor(pt);
        return;
      }
      lastEraserPos = pt;
      drawSmoothStroke(inkCtx, [pt], {
        color: '#000',
        width: Math.max(state.eraserSize, 8),
        alpha: 1,
        composite: 'destination-out'
      });
      hasInk = true;
      renderEraserCursor(pt);
    } else if (state.tool === 'laser') {
      laserTrail.push({ x: pt.x, y: pt.y, t: performance.now(), color: state.color, breakBefore: true });
      ensureLaserLoop();
    } else {
      shapeStart = pt;
      shapeCurrent = pt;
    }
  });

  function getSmoothingParams() {
    const s = Math.max(0, Math.min(200, state.smoothing));
    const baseFactor = s <= 100
      ? 0.90 - (s / 100) * 0.66
      : 0.24 - ((s - 100) / 100) * 0.16;
    const minDist = 1.2 + (s / 200) * 2.4;
    const relaxPasses = s >= 170 ? 4 : s >= 130 ? 3 : s >= 95 ? 2 : s >= 55 ? 1 : 0;
    return { s, baseFactor, minDist, relaxPasses };
  }

  function activeStrokeOptions() {
    if (state.tool === 'highlighter') {
      return { color: state.color, width: Math.max(state.size * 2.4, 14), alpha: 0.34 };
    }
    return { color: state.color, width: state.size, alpha: 1 };
  }

  function trySnapSmartShape() {
    holdTimer = 0;
    if (!isDrawing || !state.smartShape || snappedShape) return;
    if (state.tool !== 'pen' && state.tool !== 'highlighter') return;
    const recognized = recognizeSmartShape(rawStrokePoints);
    if (recognized) {
      snappedShape = recognized;
      clearLive();
      drawRecognizedShape(liveCtx, snappedShape, activeStrokeOptions());
    }
  }

  function scheduleLivePreview() {
    if (liveRafId) return;
    liveRafId = requestAnimationFrame(() => {
      liveRafId = 0;
      if (!isDrawing) return;
      clearLive();
      if (snappedShape && (state.tool === 'pen' || state.tool === 'highlighter')) {
        drawRecognizedShape(liveCtx, snappedShape, activeStrokeOptions());
      } else if (state.tool === 'pen') {
        const { relaxPasses } = getSmoothingParams();
        const previewPts = relaxStrokePoints(strokePoints, relaxPasses);
        drawSmoothStroke(liveCtx, previewPts, { color: state.color, width: state.size, alpha: 1 });
        if (previewPts.length) drawNib(previewPts.at(-1),Math.max(3,state.size*.65),state.color,.55);
      } else if (state.tool === 'highlighter') {
        const { relaxPasses } = getSmoothingParams();
        const previewPts = relaxStrokePoints(strokePoints, relaxPasses);
        drawSmoothStroke(liveCtx, previewPts, {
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
      if (snappedShape) {
        if (snappedShape.kind === 'line') {
          const endPt = (shiftPressed || e.shiftKey)
            ? applyShapeSnap(snappedShape.p1, pt, 'line', true)
            : levelLineEndpoints(snappedShape.p1, pt, 5).p2;
          snappedShape.p2 = endPt;
          scheduleLivePreview();
        }
        return;
      }

      const { baseFactor, minDist } = getSmoothingParams();
      const factor = state.tool === 'highlighter' ? Math.max(0.06, baseFactor - 0.04) : baseFactor;
      for (const p of pts) {
        const prevRaw = rawStrokePoints[rawStrokePoints.length - 1];
        if (!prevRaw || Math.hypot(p.x - prevRaw.x, p.y - prevRaw.y) >= 1.5) {
          rawStrokePoints.push({ x: p.x, y: p.y });
        }
        const sp = filterAndSmoothPoint(p, factor);
        const prev = strokePoints[strokePoints.length - 1];
        if (!prev || Math.hypot(sp.x - prev.x, sp.y - prev.y) >= minDist) {
          strokePoints.push({ x: sp.x, y: sp.y });
        }
      }
      if (state.smartShape) {
        if (!holdAnchor || Math.hypot(pt.x - holdAnchor.x, pt.y - holdAnchor.y) > HOLD_MOVE_TOLERANCE) {
          holdAnchor = pt;
          cancelHoldTimer();
          holdTimer = setTimeout(trySnapSmartShape, HOLD_DELAY_MS);
        }
      }
      scheduleLivePreview();
    } else if (state.tool === 'eraser') {
      if (pdfArea) {
        strokePoints.push(...pts);
        renderEraserCursor(pt);
        if (!liveRafId) liveRafId = requestAnimationFrame(() => {
          liveRafId = 0;
          if (pdfArea && strokePoints.length) {
            sendPdfStroke(strokePoints, true);
            strokePoints = strokePoints.slice(-1);
          }
        });
        return;
      }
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

  // Keep the saved PDF trace consistent with the snapped preview.
  function shapeTrace(shape){
    if(shape.kind==='line') return [shape.p1,shape.p2];
    if(shape.kind==='polygon') return [...shape.points,shape.points[0]];
    if(shape.kind==='polyline') return shape.points;
    const arc=shape.kind==='arc',tau=Math.PI*2;
    const rx=Math.max(1,arc?shape.r:shape.rx);
    const ry=shape.kind==='ellipse'?Math.max(1,shape.ry):rx;
    const angle=shape.angle||0,cos=Math.cos(angle),sin=Math.sin(angle);
    const start=arc?shape.startAngle:0;
    let sweep=arc?shape.endAngle-start:tau;
    if(arc && shape.anticlockwise && sweep>0) sweep-=tau;
    if(arc && !shape.anticlockwise && sweep<0) sweep+=tau;
    const steps=Math.min(512,Math.max(12,Math.ceil(Math.abs(sweep)*Math.sqrt(Math.max(rx,ry)))));
    return Array.from({length:steps+1},(_,i)=>{
      const a=start+sweep*i/steps,u=rx*Math.cos(a),v=ry*Math.sin(a);
      return {x:shape.cx+u*cos-v*sin,y:shape.cy+u*sin+v*cos};
    });
  }

  function sendPdfStroke(samples, erase) {
    const {x,y,w,h,index,id,page,dx,dy,gesture,turn} = pdfArea;
    const points = samples.map(p => [(p.x+dx-x)/w,(p.y+dy-y)/h].map(v =>
      erase ? v : Math.min(1,Math.max(0,v))));
    const {color,width,alpha} = activeStrokeOptions();
    const size = erase ? Math.max(state.eraserSize,8) : width;
    const line = {points,color,width:size/(turn%2 ? h : w),alpha};
    eventApi.emit('pdf:stroke',{index,id,page,turn,line,erase,gesture}).catch(()=>showToast('PDF güncellenemedi'));
  }

  function finishStroke(e) {
    if (!isDrawing) return;
    if (e && typeof e.pointerId === 'number' && activePointerId !== null && e.pointerId !== activePointerId) {
      return;
    }
    cancelHoldTimer();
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

    const { s: smoothVal, baseFactor, relaxPasses } = getSmoothingParams();
    if (pdfArea && strokePoints.length) {
      clearLive();
      const erase = state.tool === 'eraser';
      if (e?.type === 'pointerup') {
        const end = getPoint(e), last = strokePoints.at(-1);
        if (end.x !== last.x || end.y !== last.y) strokePoints.push(end);
      }
      const path=erase?strokePoints:snappedShape?shapeTrace(snappedShape):relaxStrokePoints(strokePoints,relaxPasses);
      sendPdfStroke(path,erase);
      if (erase && e) renderEraserCursor(getPoint(e));
      pdfArea = null;
    } else if (state.tool === 'pen' || state.tool === 'highlighter') {
      if (snappedShape) {
        clearLive();
        drawRecognizedShape(inkCtx, snappedShape, activeStrokeOptions());
        hasInk = true;
        pushHistory();
      } else {
        if (e?.type==='pointerup') {
          const endPt = getPoint(e);
          if (smoothVal > 100 && emaPoint) {
            const pullFactor = Math.max(0.35, baseFactor * 2);
            for (let step = 0; step < 2; step += 1) {
              const sp = filterAndSmoothPoint(endPt, pullFactor);
              const prev = strokePoints[strokePoints.length - 1];
              if (!prev || Math.hypot(sp.x - prev.x, sp.y - prev.y) >= 0.5) {
                strokePoints.push({ x: sp.x, y: sp.y });
              }
            }
          }
          const prev = strokePoints[strokePoints.length - 1];
          if (!prev || Math.hypot(endPt.x - prev.x, endPt.y - prev.y) >= 0.5) {
            strokePoints.push(endPt);
          }
        }
        clearLive();
        if (strokePoints.length > 0) {
          const smoothed = relaxStrokePoints(strokePoints, relaxPasses);
          drawSmoothStroke(inkCtx, smoothed, activeStrokeOptions());
          hasInk = true;
          pushHistory();
        }
      }
    } else if (state.tool === 'eraser') {
      hasInk = true;
      pushHistory();
      const inside = e && typeof e.clientX === 'number' && e.clientX >= 0 && e.clientX <= viewW && e.clientY >= 0 && e.clientY <= viewH;
      if (inside) {
        renderEraserCursor(getPoint(e));
      } else {
        clearLive();
      }
    } else if (state.tool === 'laser') {
      // Laser automatically fades out on liveCanvas; no ink commit
    } else if (shapeStart) {
      const end = e?.type==='pointerup' ? applyShapeSnap(shapeStart,getPoint(e),state.tool,shiftPressed||e.shiftKey) : shapeCurrent || shapeStart;
      const dist = Math.hypot(end.x - shapeStart.x, end.y - shapeStart.y);
      clearLive();
      if (state.tool === 'axes' || dist >= 3) {
        drawShape(inkCtx, state.tool, shapeStart, end, state.color, state.size);
        hasInk = true;
        pushHistory();
      }
    }

    strokePoints = [];
    rawStrokePoints = [];
    emaPoint = null;
    holdAnchor = null;
    snappedShape = null;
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
          if(isDrawing) finishStroke();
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
          if(isDrawing) finishStroke();
          state.boardMode = payload.boardMode;
          stage.dataset.board = state.boardMode;
          localTarget = false;
          emitHistory();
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
        if (textEditorInput && textEditorWrap && !textEditorWrap.hidden) {
          pendingTextFontSize = Math.max(16, Math.min(48, state.size * 2 + 12));
          textEditorInput.style.fontSize = `${pendingTextFontSize}px`;
          syncTextInputSize();
        }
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
        if(isDrawing) finishStroke();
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
        state.smoothing = Math.max(0, Math.min(200, Math.round(payload.drawSmoothing)));
      }
      if (payload && typeof payload.drawSmartShape === 'boolean') {
        state.smartShape = payload.drawSmartShape;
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
