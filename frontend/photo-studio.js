/* ==========================================================================
   YKS Studio v1.4.0 — Pro Photo Editing Studio Engine (photo-studio.js)
   Pure Canvas 2D + Pixel Shaders + Non-Destructive Pipeline + Undo/Redo
   ========================================================================== */
(() => {
  'use strict';

  const $ = (sel) => document.querySelector(sel);
  const $$ = (sel) => Array.from(document.querySelectorAll(sel));

  const MAX_HISTORY = 25;
  const PREVIEW_MAX_DIM = 1200;
  const INTERACTIVE_MAX_DIM = 560;
  const INTERACTIVE_SETTLE_MS = 140;

  const DEFAULT_ADJ = () => ({
    brightness: 100,
    contrast: 100,
    highlights: 0,
    shadows: 0,
    saturation: 100,
    vibrance: 0,
    temperature: 0,
    tint: 0,
    hue: 0,
    sharpen: 0,
    blur: 0,
    vignette: 0,
    grain: 0,
    sepia: 0,
    grayscale: false,
    invert: false,
    preset: 'original',
    presetIntensity: 100,
    frameWidth: 0,
    frameColor: '#fafafa',
    cornerRadius: 0,
    polaroid: false
  });

  const DEFAULT_TRANSFORM = () => ({
    rotate: 0,
    fineRotate: 0,
    flipH: 1,
    flipV: 1
  });

  const PRESETS = [
    { id: 'original', name: 'Orijinal', cfg: {} },
    { id: 'vivid', name: 'Canlı', cfg: { contrast: 12, saturation: 28, vibrance: 25, brightness: 4 } },
    { id: 'cinematic', name: 'Sinematik', cfg: { contrast: 18, saturation: -10, temperature: -10, vignette: 35, splitShadow: [-12, 6, 18], splitHigh: [18, 8, -10] } },
    { id: 'warmfilm', name: 'Sıcak Film', cfg: { brightness: 4, contrast: 8, temperature: 28, sepia: 16, grain: 18, vignette: 20, matte: 12 } },
    { id: 'nordic', name: 'Soğuk Nordik', cfg: { brightness: 5, contrast: 10, saturation: -22, temperature: -28, tint: 6 } },
    { id: 'noir', name: 'Noir', cfg: { grayscale: true, contrast: 42, brightness: -6, vignette: 45, grain: 22 } },
    { id: 'silver', name: 'Gümüş B&W', cfg: { grayscale: true, contrast: 14, brightness: 10, shadows: 18, sharpen: 18 } },
    { id: 'vintage70', name: 'Vintage 70s', cfg: { contrast: -8, saturation: -15, temperature: 24, sepia: 32, matte: 22, grain: 24, vignette: 28 } },
    { id: 'polaroid', name: 'Polaroid', cfg: { brightness: 6, contrast: -6, temperature: 14, tint: -8, matte: 18, splitShadow: [6, 10, 18] } },
    { id: 'cyberpunk', name: 'Siberpunk', cfg: { contrast: 24, saturation: 35, hue: -14, tint: 28, splitShadow: [10, -8, 28], splitHigh: [26, -6, 18] } },
    { id: 'golden', name: 'Altın Saat', cfg: { brightness: 8, contrast: 10, temperature: 40, vibrance: 24, vignette: 18 } },
    { id: 'matte', name: 'Mat Soluk', cfg: { contrast: -14, saturation: -18, matte: 28, shadows: 14 } },
    { id: 'dramatic', name: 'Dramatik', cfg: { contrast: 32, brightness: -8, saturation: -14, sharpen: 25, vignette: 42 } },
    { id: 'pastel', name: 'Pastel Rüya', cfg: { brightness: 14, contrast: -14, saturation: -10, tint: 14, matte: 20 } },
    { id: 'midnight', name: 'Gece Yarısı', cfg: { brightness: -14, contrast: 20, temperature: -34, saturation: 10, vignette: 40 } },
    { id: 'academia', name: 'Koyu Akademi', cfg: { brightness: -10, contrast: 16, sepia: 24, temperature: 16, saturation: -20, vignette: 48, grain: 16 } }
  ];

  const STICKERS = [
    '✨', '⭐', '🔥', '💡', '🎯', '📌', '✅', '❌',
    '❤️', '🎨', '📸', '🏆', '🚀', '💯', '⚡', '🎓'
  ];

  const ASPECT_RATIOS = [
    { id: 'free', label: 'Serbest', ratio: null },
    { id: '1:1', label: '1:1', ratio: 1 },
    { id: '4:3', label: '4:3', ratio: 4 / 3 },
    { id: '3:2', label: '3:2', ratio: 3 / 2 },
    { id: '16:9', label: '16:9', ratio: 16 / 9 },
    { id: '9:16', label: '9:16', ratio: 9 / 16 },
    { id: '4:5', label: '4:5', ratio: 4 / 5 }
  ];

  let hooks = {
    getGallery: () => [],
    addToGallery: () => 0,
    openBackdrop: () => {},
    closeBackdrop: () => {},
    notify: () => {},
    saveToPersistentGallery: null
  };

  // Core studio state
  const state = {
    index: -1,
    originalDataUrl: '',
    zoom: 1,
    panX: 0,
    panY: 0,
    format: 'png',
    quality: 92,
    activeTab: 'adjust',
    compareMode: false,
    compareSplit: 50,
    holdOriginal: false,
    adj: DEFAULT_ADJ(),
    transform: DEFAULT_TRANSFORM(),
    history: [],
    historyIndex: -1,
    // Crop
    cropping: false,
    cropRatio: null,
    cropRect: null, // normalized 0..1 on displayed canvas: { x, y, w, h }
    cropDrag: null,
    // Resize
    resizeLock: true,
    // Draw
    drawTool: 'brush',
    drawColor: '#818cf8',
    drawSize: 12,
    drawOpacity: 100,
    drawFill: false,
    drawStrokes: [],
    draftUndo: [],
    draftRedo: [],
    activeStroke: null,
    // Text
    text: {
      value: '',
      font: '"Red Hat Display", "Segoe UI", system-ui, sans-serif',
      size: 52,
      color: '#fafafa',
      align: 'center',
      x: 0.5,
      y: 0.5,
      rotation: 0,
      letterSpacing: 0,
      opacity: 100,
      bg: true,
      bold: true,
      italic: false,
      shadow: true,
      stroke: false
    },
    // Sticker
    sticker: {
      emoji: '',
      size: 96,
      x: 0.5,
      y: 0.5,
      rotation: 0,
      opacity: 100
    },
    // Watermark
    watermark: {
      text: '',
      mode: 'corner-br', // corner-br, corner-bl, center, tiled
      size: 28,
      opacity: 35,
      color: '#fafafa'
    }
  };

  // Offscreen canvases
  const baseCanvas = document.createElement('canvas');
  const baseCtx = baseCanvas.getContext('2d', { willReadFrequently: true });
  const previewSrcCanvas = document.createElement('canvas');
  const previewSrcCtx = previewSrcCanvas.getContext('2d', { willReadFrequently: true });
  const originalThumbCanvas = document.createElement('canvas');
  const originalThumbCtx = originalThumbCanvas.getContext('2d', { willReadFrequently: true });

  // Yeniden kullanılan ara tuvaller (her karede yeni canvas oluşturmayı önler)
  const workCanvas = document.createElement('canvas');
  const workCtx = workCanvas.getContext('2d', { willReadFrequently: true });
  const lowSrcCanvas = document.createElement('canvas');
  // Kaynak tuvaller de CPU tarafında tutulur: CPU'daki ara tuvale çizimde GPU→CPU geri okuması olmaz
  const lowSrcCtx = lowSrcCanvas.getContext('2d', { willReadFrequently: true });
  const lowOutCanvas = document.createElement('canvas');
  const strokeLayer = document.createElement('canvas');
  const thumbOutCanvas = document.createElement('canvas');

  let renderRaf = 0;
  let histRaf = 0;
  let initialized = false;
  let interactive = false;
  let interactiveTimer = 0;
  let baseVersion = 0;
  let baseVersionCounter = 0;
  let strokeLayerDirty = true;
  let activeStrokeRef = null;
  let presetThumbsDirty = true;
  let presetJob = 0;
  let beforeKey = '';
  let loadSeq = 0;

  const runIdle = typeof window.requestIdleCallback === 'function'
    ? (cb) => window.requestIdleCallback(cb, { timeout: 250 })
    : (cb) => setTimeout(cb, 16);

  // --- Utilities ---
  const clamp = (v, min, max) => (v < min ? min : v > max ? max : v);
  const cloneObj = (o) => JSON.parse(JSON.stringify(o));

  function rgbToHex(r, g, b) {
    return '#' + [r, g, b].map((c) => c.toString(16).padStart(2, '0')).join('');
  }

  function loadImageEl(src) {
    return new Promise((resolve, reject) => {
      const img = new Image();
      img.onload = () => resolve(img);
      img.onerror = reject;
      img.src = src;
    });
  }

  // Taban görüntü değiştiğinde önizleme kaynaklarını yeniden üretir.
  // keepVersion=true yalnızca geçmişten geri yüklemede kullanılır.
  function rebuildPreviewSource(keepVersion = false) {
    if (!keepVersion) baseVersion = ++baseVersionCounter;
    const bw = baseCanvas.width || 1;
    const bh = baseCanvas.height || 1;
    const scale = Math.min(1, PREVIEW_MAX_DIM / Math.max(bw, bh));
    previewSrcCanvas.width = Math.max(1, Math.round(bw * scale));
    previewSrcCanvas.height = Math.max(1, Math.round(bh * scale));
    previewSrcCtx.imageSmoothingQuality = 'high';
    previewSrcCtx.clearRect(0, 0, previewSrcCanvas.width, previewSrcCanvas.height);
    previewSrcCtx.drawImage(baseCanvas, 0, 0, previewSrcCanvas.width, previewSrcCanvas.height);

    // Sürükleme sırasında kullanılan düşük çözünürlüklü kaynak
    const lowScale = Math.min(1, INTERACTIVE_MAX_DIM / Math.max(bw, bh));
    lowSrcCanvas.width = Math.max(1, Math.round(bw * lowScale));
    lowSrcCanvas.height = Math.max(1, Math.round(bh * lowScale));
    lowSrcCtx.clearRect(0, 0, lowSrcCanvas.width, lowSrcCanvas.height);
    lowSrcCtx.drawImage(previewSrcCanvas, 0, 0, lowSrcCanvas.width, lowSrcCanvas.height);

    presetThumbsDirty = true;
    if (state.activeTab === 'presets') schedulePresetThumbnails();
  }

  // 16 filtre önizlemesini ana iş parçacığını kilitlemeden, boşta parça parça üretir.
  function schedulePresetThumbnails() {
    if (!presetThumbsDirty || !baseCanvas.width) return;
    const grid = $('#lbPresetGrid');
    if (!grid) return;
    presetThumbsDirty = false;
    const job = ++presetJob;

    const bw = baseCanvas.width || 1;
    const bh = baseCanvas.height || 1;
    const tw = 120;
    const th = 75;
    originalThumbCanvas.width = tw;
    originalThumbCanvas.height = th;
    const srcRatio = bw / bh;
    const dstRatio = tw / th;
    let sx = 0, sy = 0, sw = bw, sh = bh;
    if (srcRatio > dstRatio) {
      sw = bh * dstRatio;
      sx = (bw - sw) / 2;
    } else {
      sh = bw / dstRatio;
      sy = (bh - sh) / 2;
    }
    originalThumbCtx.clearRect(0, 0, tw, th);
    originalThumbCtx.drawImage(baseCanvas, sx, sy, sw, sh, 0, 0, tw, th);

    let i = 0;
    const step = () => {
      if (job !== presetJob) return;
      const t0 = performance.now();
      while (i < PRESETS.length && performance.now() - t0 < 10) {
        const p = PRESETS[i++];
        const imgEl = grid.querySelector(`[data-preset-thumb="${p.id}"]`);
        if (!imgEl) continue;
        const tmpAdj = { ...DEFAULT_ADJ(), preset: p.id, presetIntensity: 100 };
        renderPipeline(thumbOutCanvas, originalThumbCanvas, tmpAdj, DEFAULT_TRANSFORM(), false);
        imgEl.src = thumbOutCanvas.toDataURL('image/jpeg', 0.78);
      }
      if (i < PRESETS.length) runIdle(step);
    };
    runIdle(step);
  }

  // Kaydırıcı sürüklenirken düşük çözünürlükte önizler; bırakılınca tam kaliteye döner.
  function beginInteractive() {
    interactive = true;
    clearTimeout(interactiveTimer);
    interactiveTimer = setTimeout(() => {
      interactive = false;
      requestRender();
    }, INTERACTIVE_SETTLE_MS);
  }

  function outputDims(srcCanvas, adj, tr) {
    const sw = srcCanvas.width || 1;
    const sh = srcCanvas.height || 1;
    const rad90 = ((tr.rotate % 360) + 360) % 360;
    const swap = rad90 === 90 || rad90 === 270;
    const rotW = swap ? sh : sw;
    const rotH = swap ? sw : sh;
    const resScale = sw / (baseCanvas.width || sw);
    const framePx = Math.round((adj.frameWidth || 0) * resScale);
    const polaroidExtra = adj.polaroid ? Math.round(Math.max(rotW, rotH) * 0.14) : 0;
    const side = adj.polaroid ? Math.max(framePx, Math.round(Math.max(rotW, rotH) * 0.04)) : framePx;
    return {
      w: rotW + side * 2,
      h: rotH + side * 2 + polaroidExtra,
      sw, sh, rotW, rotH, side, polaroidExtra, resScale, rad90
    };
  }

  // --- Pixel & Filter Rendering Pipeline ---
  function getEffectiveParams(adj) {
    const presetObj = PRESETS.find((p) => p.id === adj.preset) || PRESETS[0];
    const cfg = presetObj.cfg || {};
    const k = clamp((adj.presetIntensity ?? 100) / 100, 0, 1);

    return {
      brightness: clamp(adj.brightness + (cfg.brightness || 0) * k, 20, 240),
      contrast: clamp(adj.contrast + (cfg.contrast || 0) * k, 20, 240),
      saturation: clamp(adj.saturation + (cfg.saturation || 0) * k, 0, 260),
      hue: adj.hue + (cfg.hue || 0) * k,
      sepia: clamp(adj.sepia + (cfg.sepia || 0) * k, 0, 100),
      grayscale: adj.grayscale ? 100 : (cfg.grayscale ? Math.round(100 * k) : 0),
      invert: adj.invert ? 100 : 0,
      blur: adj.blur,
      highlights: clamp(adj.highlights + (cfg.highlights || 0) * k, -100, 100),
      shadows: clamp(adj.shadows + (cfg.shadows || 0) * k, -100, 100),
      vibrance: clamp(adj.vibrance + (cfg.vibrance || 0) * k, -100, 100),
      temperature: clamp(adj.temperature + (cfg.temperature || 0) * k, -100, 100),
      tint: clamp(adj.tint + (cfg.tint || 0) * k, -100, 100),
      sharpen: clamp(adj.sharpen + (cfg.sharpen || 0) * k, 0, 100),
      vignette: clamp(adj.vignette + (cfg.vignette || 0) * k, 0, 100),
      grain: clamp(adj.grain + (cfg.grain || 0) * k, 0, 100),
      matte: (cfg.matte || 0) * k,
      splitShadow: cfg.splitShadow ? cfg.splitShadow.map((v) => v * k) : null,
      splitHigh: cfg.splitHigh ? cfg.splitHigh.map((v) => v * k) : null
    };
  }

  // Keskinleştirmede üst satır değiştirildiği için orijinalini sakla.
  // Alt satır henüz işlenmediğinden doğrudan okunabilir.
  function sharpenPixels(d, width, height, sharpen) {
    if (width < 3 || height < 3) return;
    const amount = (sharpen / 100) * 1.15;
    const stride = width * 4;
    let above = d.slice(0, stride);
    let current = new Uint8ClampedArray(stride);
    for (let y = 1; y < height - 1; y++) {
      const row = y * stride;
      current.set(d.subarray(row, row + stride));
      for (let x = 4; x < stride - 4; x += 4) {
        for (let c = 0; c < 3; c++) {
          const i = x + c;
          const center = current[i];
          const blur4 = (current[i - 4] + current[i + 4] + above[i] + d[row + stride + i]) * 0.25;
          const val = center + (center - blur4) * amount * 2.2;
          d[row + i] = val < 0 ? 0 : val > 255 ? 255 : val;
        }
      }
      const tmp = above;
      above = current;
      current = tmp;
    }
  }

  function renderPipeline(outCanvas, srcCanvas, adj, tr, drawHistogram = false) {
    const dims = outputDims(srcCanvas, adj, tr);
    const { sw, sh, rotW, rotH, polaroidExtra, resScale, rad90 } = dims;
    const polaroidSide = dims.side;
    const totalW = dims.w;
    const totalH = dims.h;

    if (outCanvas.width !== totalW || outCanvas.height !== totalH) {
      outCanvas.width = totalW;
      outCanvas.height = totalH;
    }
    const ctx = outCanvas.getContext('2d');
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, totalW, totalH);

    // Draw frame background if enabled
    if (polaroidSide > 0 || polaroidExtra > 0) {
      ctx.fillStyle = adj.polaroid ? '#f4f4f5' : (adj.frameColor || '#fafafa');
      ctx.fillRect(0, 0, totalW, totalH);
    }

    // Yeniden kullanılan ara tuval (GC baskısı ve bellek tahsisi olmadan)
    const imgCanvas = workCanvas;
    const ictx = workCtx;
    if (imgCanvas.width !== rotW || imgCanvas.height !== rotH) {
      imgCanvas.width = rotW;
      imgCanvas.height = rotH;
    } else {
      ictx.setTransform(1, 0, 0, 1, 0, 0);
      ictx.globalAlpha = 1;
      ictx.globalCompositeOperation = 'source-over';
      ictx.clearRect(0, 0, rotW, rotH);
    }

    const p = getEffectiveParams(adj);
    const filters = [];
    if (p.brightness !== 100) filters.push(`brightness(${p.brightness.toFixed(1)}%)`);
    if (p.contrast !== 100) filters.push(`contrast(${p.contrast.toFixed(1)}%)`);
    if (p.saturation !== 100) filters.push(`saturate(${p.saturation.toFixed(1)}%)`);
    if (p.hue !== 0) filters.push(`hue-rotate(${p.hue.toFixed(1)}deg)`);
    if (p.sepia > 0) filters.push(`sepia(${p.sepia.toFixed(1)}%)`);
    if (p.grayscale > 0) filters.push(`grayscale(${p.grayscale}%)`);
    if (p.invert > 0) filters.push(`invert(${p.invert}%)`);
    if (p.blur > 0) filters.push(`blur(${(p.blur * resScale).toFixed(2)}px)`);
    ictx.filter = filters.length ? filters.join(' ') : 'none';

    ictx.save();
    ictx.translate(rotW / 2, rotH / 2);
    const totalDeg = rad90 + (tr.fineRotate || 0);
    if (tr.fineRotate) {
      // Auto zoom slightly to cover corners during fine straighten
      const a = Math.abs(tr.fineRotate) * Math.PI / 180;
      const coverScale = Math.cos(a) + Math.sin(a) * Math.max(rotW / rotH, rotH / rotW);
      ictx.scale(coverScale, coverScale);
    }
    ictx.rotate((totalDeg * Math.PI) / 180);
    ictx.scale(tr.flipH || 1, tr.flipV || 1);
    ictx.drawImage(srcCanvas, -sw / 2, -sh / 2, sw, sh);
    ictx.restore();
    ictx.filter = 'none';

    // Pixel-level pass (only when needed)
    const needsColor =
      p.highlights !== 0 ||
      p.shadows !== 0 ||
      p.vibrance !== 0 ||
      p.temperature !== 0 ||
      p.tint !== 0 ||
      p.grain > 0 ||
      p.matte > 0 ||
      p.splitShadow ||
      p.splitHigh;
    const needsPixel = needsColor || p.sharpen > 0;

    let imgData = null;
    if (needsPixel || drawHistogram) {
      imgData = ictx.getImageData(0, 0, rotW, rotH);
    }

    if (needsColor && imgData) {
      const d = imgData.data;
      const len = d.length;
      const tempR = p.temperature * 0.42;
      const tempB = -p.temperature * 0.42;
      const tintG = -p.tint * 0.34;
      const tintRB = p.tint * 0.18;
      const hiAmt = p.highlights * 0.7;
      const shAmt = p.shadows * 0.7;
      const vib = p.vibrance * 0.01;
      const matteLift = p.matte;
      const grainAmt = p.grain * 0.65;
      const ss = p.splitShadow;
      const shSplit = p.splitHigh;

      let seed = 1337;
      for (let i = 0; i < len; i += 4) {
        let r = d[i];
        let g = d[i + 1];
        let b = d[i + 2];

        // Temperature & Tint
        if (p.temperature !== 0 || p.tint !== 0) {
          r += tempR + tintRB;
          g += tintG;
          b += tempB + tintRB;
        }

        // Highlights & Shadows + Split Toning
        if (hiAmt !== 0 || shAmt !== 0 || ss || shSplit) {
          const luma = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
          if (shAmt !== 0) {
            const wSh = (1 - luma) * (1 - luma);
            const delta = shAmt * wSh;
            r += delta; g += delta; b += delta;
          }
          if (hiAmt !== 0) {
            const wHi = luma * luma;
            const delta = hiAmt * wHi;
            r += delta; g += delta; b += delta;
          }
          if (ss) {
            const wSh = 1 - luma;
            r += ss[0] * wSh; g += ss[1] * wSh; b += ss[2] * wSh;
          }
          if (shSplit) {
            r += shSplit[0] * luma; g += shSplit[1] * luma; b += shSplit[2] * luma;
          }
        }

        // Vibrance (smart saturation)
        if (vib !== 0) {
          const maxC = r > g ? (r > b ? r : b) : (g > b ? g : b);
          const avg = (r + g + b) / 3;
          const amt = ((Math.abs(maxC - avg) * 2) / 255) * -vib + vib;
          r += (maxC - r) * amt * 0.65;
          g += (maxC - g) * amt * 0.65;
          b += (maxC - b) * amt * 0.65;
        }

        // Matte black lift
        if (matteLift > 0) {
          const f = 1 - matteLift / 255;
          r = r * f + matteLift;
          g = g * f + matteLift;
          b = b * f + matteLift;
        }

        // Film grain
        if (grainAmt > 0) {
          seed = (seed * 1664525 + 1013904223) | 0;
          const n = (((seed >>> 16) & 0xff) / 127.5 - 1) * grainAmt;
          r += n; g += n; b += n;
        }

        d[i] = r < 0 ? 0 : r > 255 ? 255 : r;
        d[i + 1] = g < 0 ? 0 : g > 255 ? 255 : g;
        d[i + 2] = b < 0 ? 0 : b > 255 ? 255 : b;
      }

    }

    if (p.sharpen > 0) sharpenPixels(imgData.data, rotW, rotH, p.sharpen);
    if (needsPixel) ictx.putImageData(imgData, 0, 0);

    // Vignette
    if (p.vignette > 0) {
      const cx = rotW / 2;
      const cy = rotH / 2;
      const radius = Math.hypot(cx, cy);
      const grad = ictx.createRadialGradient(cx, cy, radius * 0.34, cx, cy, radius);
      grad.addColorStop(0, 'rgba(0,0,0,0)');
      grad.addColorStop(1, `rgba(0,0,0,${(p.vignette / 100) * 0.82})`);
      ictx.fillStyle = grad;
      ictx.fillRect(0, 0, rotW, rotH);
    }

    // Composite onto output canvas with optional rounded corners
    const radiusPx = Math.round((adj.cornerRadius || 0) * resScale);
    ctx.save();
    if (radiusPx > 0) {
      ctx.beginPath();
      if (typeof ctx.roundRect === 'function') {
        ctx.roundRect(polaroidSide, polaroidSide, rotW, rotH, radiusPx);
      } else {
        ctx.rect(polaroidSide, polaroidSide, rotW, rotH);
      }
      ctx.clip();
    }
    ctx.drawImage(imgCanvas, polaroidSide, polaroidSide, rotW, rotH);
    ctx.restore();

    if (drawHistogram && imgData) {
      scheduleHistogram(imgData);
    }
  }

  function scheduleHistogram(imgData) {
    if (histRaf) cancelAnimationFrame(histRaf);
    histRaf = requestAnimationFrame(() => {
      histRaf = 0;
      const hCanvas = $('#lbHistogram');
      if (!hCanvas) return;
      const ctx = hCanvas.getContext('2d');
      const w = hCanvas.width;
      const h = hCanvas.height;
      ctx.clearRect(0, 0, w, h);

      const binsR = new Uint32Array(64);
      const binsG = new Uint32Array(64);
      const binsB = new Uint32Array(64);
      const binsL = new Uint32Array(64);
      const d = imgData.data;
      // Stride sample for speed
      const step = Math.max(4, Math.floor(d.length / 4 / 12000) * 4);
      let maxVal = 1;
      for (let i = 0; i < d.length; i += step) {
        const r = d[i] >> 2;
        const g = d[i + 1] >> 2;
        const b = d[i + 2] >> 2;
        const l = Math.min(63, ((d[i] * 77 + d[i + 1] * 150 + d[i + 2] * 29) >> 10));
        binsR[r]++; binsG[g]++; binsB[b]++; binsL[l]++;
      }
      for (let i = 1; i < 63; i++) {
        if (binsR[i] > maxVal) maxVal = binsR[i];
        if (binsG[i] > maxVal) maxVal = binsG[i];
        if (binsB[i] > maxVal) maxVal = binsB[i];
      }

      const drawCurve = (bins, fillStyle, strokeStyle) => {
        ctx.beginPath();
        ctx.moveTo(0, h);
        for (let i = 0; i < 64; i++) {
          const x = (i / 63) * w;
          const y = h - Math.min(1, bins[i] / maxVal) * (h - 4);
          ctx.lineTo(x, y);
        }
        ctx.lineTo(w, h);
        ctx.closePath();
        ctx.fillStyle = fillStyle;
        ctx.fill();
        ctx.strokeStyle = strokeStyle;
        ctx.lineWidth = 1;
        ctx.stroke();
      };

      ctx.globalCompositeOperation = 'screen';
      drawCurve(binsR, 'rgba(244, 63, 94, 0.32)', 'rgba(244, 63, 94, 0.78)');
      drawCurve(binsG, 'rgba(16, 185, 129, 0.30)', 'rgba(16, 185, 129, 0.78)');
      drawCurve(binsB, 'rgba(99, 102, 241, 0.35)', 'rgba(129, 140, 248, 0.85)');
      ctx.globalCompositeOperation = 'source-over';
      drawCurve(binsL, 'rgba(255, 255, 255, 0.08)', 'rgba(255, 255, 255, 0.32)');
    });
  }

  function requestRender() {
    if (renderRaf) return;
    renderRaf = requestAnimationFrame(() => {
      renderRaf = 0;
      const mainCanvas = $('#lbMainCanvas');
      if (!mainCanvas || !previewSrcCanvas.width) return;

      if (state.holdOriginal) {
        renderPipeline(mainCanvas, previewSrcCanvas, DEFAULT_ADJ(), DEFAULT_TRANSFORM(), false);
      } else if (interactive && lowSrcCanvas.width > 1 && lowSrcCanvas.width < previewSrcCanvas.width) {
        // Hızlı yol: düşük çözünürlükte işle, ekrandaki boyuta ölçekle
        renderPipeline(lowOutCanvas, lowSrcCanvas, state.adj, state.transform, false);
        const dims = outputDims(previewSrcCanvas, state.adj, state.transform);
        if (mainCanvas.width !== dims.w || mainCanvas.height !== dims.h) {
          mainCanvas.width = dims.w;
          mainCanvas.height = dims.h;
        }
        const mctx = mainCanvas.getContext('2d');
        mctx.setTransform(1, 0, 0, 1, 0, 0);
        mctx.imageSmoothingEnabled = true;
        mctx.imageSmoothingQuality = 'low';
        mctx.clearRect(0, 0, dims.w, dims.h);
        mctx.drawImage(lowOutCanvas, 0, 0, dims.w, dims.h);
      } else {
        renderPipeline(mainCanvas, previewSrcCanvas, state.adj, state.transform, state.activeTab === 'adjust');
      }

      syncDrawCanvasSize();
      updateBeforeCanvas();
      updateResolutionUI();
      updateZoomTransform();
      if (state.activeTab === 'text') updateTextOverlay();
      if (state.activeTab === 'decorate') {
        updateStickerOverlay();
        updateWatermarkOverlay();
      }
      if (state.cropping) renderCropBox();
    });
  }

  function getDisplayedBaseWidth() {
    const rad = ((state.transform.rotate % 360) + 360) % 360;
    return (rad === 90 || rad === 270) ? baseCanvas.height : baseCanvas.width;
  }

  function updateZoomTransform() {
    const wrap = $('#lbImgWrap');
    if (!wrap) return;
    wrap.style.transform = `translate3d(${state.panX}px, ${state.panY}px, 0) scale(${state.zoom})`;
    const pill = $('#lbZoomPill');
    if (pill) pill.textContent = `${Math.round(state.zoom * 100)}%`;
    if (state.activeTab === 'text') updateTextOverlay();
    if (state.activeTab === 'decorate') updateStickerOverlay();
    if (state.cropping) renderCropBox();
  }

  function updateBeforeCanvas() {
    const ov = $('#lbCompareOverlay');
    const beforeCanvas = $('#lbBeforeCanvas');
    const mainCanvas = $('#lbMainCanvas');
    if (!ov || !beforeCanvas || !mainCanvas) return;
    ov.hidden = !state.compareMode;
    if (!state.compareMode) return;
    // Orijinal görseli yalnızca boyut/kaynak/yükleme değiştiğinde yeniden çiz (oranı koruyarak)
    const key = `${loadSeq}|${mainCanvas.width}x${mainCanvas.height}|${state.originalDataUrl.length}|${state.index}`;
    if (key !== beforeKey) {
      beforeKey = key;
      if (beforeCanvas.width !== mainCanvas.width || beforeCanvas.height !== mainCanvas.height) {
        beforeCanvas.width = mainCanvas.width;
        beforeCanvas.height = mainCanvas.height;
      }
      const ctx = beforeCanvas.getContext('2d');
      ctx.clearRect(0, 0, beforeCanvas.width, beforeCanvas.height);
      if (state.originalImgEl && state.originalImgEl.naturalWidth > 0 && state.originalImgEl.naturalHeight > 0) {
        const iw = state.originalImgEl.naturalWidth;
        const ih = state.originalImgEl.naturalHeight;
        const scale = Math.min(beforeCanvas.width / iw, beforeCanvas.height / ih);
        const dw = iw * scale;
        const dh = ih * scale;
        const dx = (beforeCanvas.width - dw) / 2;
        const dy = (beforeCanvas.height - dh) / 2;
        ctx.drawImage(state.originalImgEl, dx, dy, dw, dh);
      }
    }
    const clip = $('#lbCompareBeforeClip');
    const divider = $('#lbCompareDivider');
    if (clip) clip.style.clipPath = `inset(0 ${100 - state.compareSplit}% 0 0)`;
    if (divider) {
      divider.style.left = `${state.compareSplit}%`;
      divider.setAttribute('aria-valuenow', String(Math.round(state.compareSplit)));
    }
  }

  function updateResolutionUI() {
    const rad = ((state.transform.rotate % 360) + 360) % 360;
    const swap = rad === 90 || rad === 270;
    const w = swap ? baseCanvas.height : baseCanvas.width;
    const h = swap ? baseCanvas.width : baseCanvas.height;
    const resPill = $('#lbResPill');
    if (resPill && w && h) resPill.textContent = `${w} × ${h}`;
    const infoRes = $('#lbInfoRes');
    if (infoRes && w && h) infoRes.textContent = `${w} × ${h} px`;
    const rw = $('#lbResizeW'), rh = $('#lbResizeH');
    if (rw && document.activeElement !== rw) rw.value = String(w || 0);
    if (rh && document.activeElement !== rh) rh.value = String(h || 0);
  }

  // --- Undo / Redo History ---
  // Geçmiş: PNG kodlaması yerine taban tuvalin kopyası tutulur; taban değişmediyse
  // (yalnızca ayar/filtre değişikliği) önceki kopya paylaşılır — kopyalama maliyeti sıfır.
  function pushHistory(label = '') {
    const prev = state.history[state.historyIndex];
    let baseSnap;
    if (prev && prev.baseVersion === baseVersion) {
      baseSnap = prev.base;
    } else {
      baseSnap = document.createElement('canvas');
      baseSnap.width = baseCanvas.width;
      baseSnap.height = baseCanvas.height;
      baseSnap.getContext('2d').drawImage(baseCanvas, 0, 0);
    }
    const snap = {
      base: baseSnap,
      baseVersion,
      adj: cloneObj(state.adj),
      transform: cloneObj(state.transform),
      label
    };
    if (state.historyIndex < state.history.length - 1) {
      state.history = state.history.slice(0, state.historyIndex + 1);
    }
    state.history.push(snap);
    if (state.history.length > MAX_HISTORY) {
      state.history.shift();
    }
    state.historyIndex = state.history.length - 1;
    updateHistoryButtons();
  }

  function resetDraft(){
    state.drawStrokes=[];
    state.draftUndo=[];
    state.draftRedo=[];
    state.activeStroke=null;
    activeStrokeRef=null;
    strokeLayerDirty=true;
  }

  // History entries reference the original stroke objects, never pixel copies.
  function changeDraft(redo){
    const source=redo?state.draftRedo:state.draftUndo;
    if(state.activeTab!=='draw' || !source.length) return false;
    const edit=source.pop();
    if(edit.clear) state.drawStrokes=redo?[]:edit.clear;
    else if(redo) state.drawStrokes.push(edit.stroke);
    else state.drawStrokes.pop();
    (redo?state.draftUndo:state.draftRedo).push(edit);
    strokeLayerDirty=true;
    redrawStrokes();
    updateHistoryButtons();
    return true;
  }

  function stepHistory(redo){
    if(state.activeStroke || changeDraft(redo)) return;
    restoreHistory(state.historyIndex+(redo?1:-1));
    if(state.cropping) renderCropBox();
  }

  function updateHistoryButtons() {
    const undoBtn = $('#lbUndoBtn');
    const redoBtn = $('#lbRedoBtn');
    const countEl = $('#lbHistoryCount');
    const drawing=state.activeTab==='draw';
    const back=drawing?state.draftUndo.length:0, forward=drawing?state.draftRedo.length:0;
    if (undoBtn) undoBtn.disabled = !back && state.historyIndex <= 0;
    if (redoBtn) redoBtn.disabled = !forward && state.historyIndex >= state.history.length - 1;
    if (countEl) countEl.textContent = Math.max(1,state.historyIndex+1+back)+'/'+Math.max(1,state.history.length+back+forward);
    const last=$('#lbDrawUndo');
    if(last) last.disabled=!state.drawStrokes.length;
  }

  function restoreHistory(idx) {
    if (idx < 0 || idx >= state.history.length) return;
    const snap = state.history[idx];
    state.historyIndex = idx;
    state.adj = cloneObj(snap.adj);
    state.transform = cloneObj(snap.transform);
    if (snap.baseVersion !== baseVersion) {
      baseCanvas.width = snap.base.width;
      baseCanvas.height = snap.base.height;
      baseCtx.clearRect(0, 0, baseCanvas.width, baseCanvas.height);
      baseCtx.drawImage(snap.base, 0, 0);
      baseVersion = snap.baseVersion;
      rebuildPreviewSource(true);
    }
    syncControlsFromState();
    updateHistoryButtons();
    requestRender();
  }

  // --- Auto Enhance ---
  function autoEnhance() {
    const w = previewSrcCanvas.width;
    const h = previewSrcCanvas.height;
    if (!w || !h) return;
    const data = previewSrcCtx.getImageData(0, 0, w, h).data;
    let sumLuma = 0;
    let minL = 255, maxL = 0;
    let sumSat = 0;
    let count = 0;
    const step = Math.max(4, Math.floor(data.length / 4 / 8000) * 4);
    for (let i = 0; i < data.length; i += step) {
      const r = data[i], g = data[i + 1], b = data[i + 2];
      const l = 0.299 * r + 0.587 * g + 0.114 * b;
      const mx = Math.max(r, g, b), mn = Math.min(r, g, b);
      sumLuma += l;
      sumSat += mx > 0 ? (mx - mn) / mx : 0;
      if (l < minL) minL = l;
      if (l > maxL) maxL = l;
      count++;
    }
    const avgL = sumLuma / Math.max(1, count);
    const avgSat = sumSat / Math.max(1, count);
    const spread = maxL - minL;

    state.adj.brightness = clamp(Math.round(100 + (128 - avgL) * 0.28), 85, 128);
    state.adj.contrast = clamp(Math.round(100 + (spread < 210 ? (220 - spread) * 0.22 : 8)), 104, 132);
    state.adj.vibrance = avgSat < 0.35 ? 28 : 14;
    state.adj.shadows = avgL < 110 ? 18 : 6;
    state.adj.highlights = avgL > 155 ? -14 : 4;
    state.adj.sharpen = 18;

    syncControlsFromState();
    pushHistory('Otomatik İyileştir');
    requestRender();
    hooks.notify('Otomatik ışık ve renk iyileştirmesi uygulandı.');
  }

  // --- Drawing Engine ---
  function syncDrawCanvasSize() {
    const mainCanvas = $('#lbMainCanvas');
    const drawCanvas = $('#lbDrawCanvas');
    if (!mainCanvas || !drawCanvas) return;
    if (drawCanvas.width !== mainCanvas.width || drawCanvas.height !== mainCanvas.height) {
      drawCanvas.width = mainCanvas.width;
      drawCanvas.height = mainCanvas.height;
      strokeLayerDirty = true;
      if (state.activeTab === 'draw') redrawStrokes();
    }
  }

  // Mozaik için referans pikselleri tek seferde okur (blok başına getImageData yerine)
  function readRefPixels(canvas) {
    if (!canvas || !canvas.width || !canvas.height) return null;
    const ctx = canvas.getContext('2d');
    return { data: ctx.getImageData(0, 0, canvas.width, canvas.height).data, width: canvas.width, height: canvas.height };
  }

  // Tamamlanan çizgiler önbellek katmanında tutulur; fare hareketinde yalnızca aktif çizgi çizilir.
  function redrawStrokes(previewStroke = null) {
    const drawCanvas = $('#lbDrawCanvas');
    if (!drawCanvas) return;
    const w = drawCanvas.width;
    const h = drawCanvas.height;
    const mainCanvas = $('#lbMainCanvas');

    if (strokeLayerDirty || strokeLayer.width !== w || strokeLayer.height !== h) {
      if (strokeLayer.width !== w || strokeLayer.height !== h) {
        strokeLayer.width = w;
        strokeLayer.height = h;
      }
      const lctx = strokeLayer.getContext('2d');
      lctx.clearRect(0, 0, w, h);
      const ref = state.drawStrokes.some((s) => s.tool === 'mosaic') ? readRefPixels(mainCanvas) : null;
      state.drawStrokes.forEach((s) => renderSingleStroke(lctx, s, ref, w, h));
      strokeLayerDirty = false;
    }

    const ctx = drawCanvas.getContext('2d');
    ctx.clearRect(0, 0, w, h);
    ctx.drawImage(strokeLayer, 0, 0);
    if (previewStroke) {
      let ref = null;
      if (previewStroke.tool === 'mosaic') {
        if (!activeStrokeRef) activeStrokeRef = readRefPixels(mainCanvas);
        ref = activeStrokeRef;
      }
      renderSingleStroke(ctx, previewStroke, ref, w, h);
    }
  }

  function renderSingleStroke(ctx, s, ref, cw, ch) {
    ctx.save();
    ctx.globalAlpha = clamp(s.opacity / 100, 0.05, 1);
    const lw = Math.max(1, s.size);
    ctx.lineWidth = lw;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    ctx.strokeStyle = s.color;
    ctx.fillStyle = s.color;

    if (s.tool === 'eraser') {
      ctx.globalCompositeOperation = 'destination-out';
      ctx.globalAlpha = 1;
    } else if (s.tool === 'highlighter') {
      ctx.globalAlpha = Math.min(0.42, (s.opacity / 100) * 0.45);
      ctx.lineWidth = lw * 2.2;
    }

    if (s.tool === 'brush' || s.tool === 'highlighter' || s.tool === 'eraser') {
      if (s.points.length === 1) {
        ctx.beginPath();
        ctx.arc(s.points[0].x * cw, s.points[0].y * ch, ctx.lineWidth / 2, 0, Math.PI * 2);
        ctx.fill();
      } else if (s.points.length > 1) {
        ctx.beginPath();
        ctx.moveTo(s.points[0].x * cw, s.points[0].y * ch);
        for (let i = 1; i < s.points.length - 1; i++) {
          const xc = ((s.points[i].x + s.points[i + 1].x) / 2) * cw;
          const yc = ((s.points[i].y + s.points[i + 1].y) / 2) * ch;
          ctx.quadraticCurveTo(s.points[i].x * cw, s.points[i].y * ch, xc, yc);
        }
        const last = s.points[s.points.length - 1];
        ctx.lineTo(last.x * cw, last.y * ch);
        ctx.stroke();
      }
    } else if (s.tool === 'mosaic' && ref) {
      const block = Math.max(8, Math.round(lw * 0.9));
      const brushR = Math.max(block, lw * 1.4);
      const visited = new Set();
      s.points.forEach((pt) => {
        const px = pt.x * cw;
        const py = pt.y * ch;
        const x0 = Math.max(0, Math.floor((px - brushR) / block) * block);
        const y0 = Math.max(0, Math.floor((py - brushR) / block) * block);
        const x1 = Math.min(cw, px + brushR);
        const y1 = Math.min(ch, py + brushR);
        for (let bx = x0; bx < x1; bx += block) {
          for (let by = y0; by < y1; by += block) {
            const key = `${bx},${by}`;
            if (visited.has(key)) continue;
            visited.add(key);
            const sx = clamp(Math.round((bx + block / 2) * (ref.width / cw)), 0, ref.width - 1);
            const sy = clamp(Math.round((by + block / 2) * (ref.height / ch)), 0, ref.height - 1);
            const o = (sy * ref.width + sx) * 4;
            ctx.fillStyle = `rgb(${ref.data[o]},${ref.data[o + 1]},${ref.data[o + 2]})`;
            ctx.fillRect(bx, by, block, block);
          }
        }
      });
    } else if (s.tool === 'line' && s.points.length >= 2) {
      const p0 = s.points[0], p1 = s.points[s.points.length - 1];
      ctx.beginPath();
      ctx.moveTo(p0.x * cw, p0.y * ch);
      ctx.lineTo(p1.x * cw, p1.y * ch);
      ctx.stroke();
    } else if (s.tool === 'arrow' && s.points.length >= 2) {
      const p0 = s.points[0], p1 = s.points[s.points.length - 1];
      const x1 = p0.x * cw, y1 = p0.y * ch, x2 = p1.x * cw, y2 = p1.y * ch;
      const headLen = Math.max(12, lw * 3.2);
      const angle = Math.atan2(y2 - y1, x2 - x1);
      ctx.beginPath();
      ctx.moveTo(x1, y1);
      ctx.lineTo(x2, y2);
      ctx.stroke();
      ctx.beginPath();
      ctx.moveTo(x2, y2);
      ctx.lineTo(x2 - headLen * Math.cos(angle - Math.PI / 6), y2 - headLen * Math.sin(angle - Math.PI / 6));
      ctx.moveTo(x2, y2);
      ctx.lineTo(x2 - headLen * Math.cos(angle + Math.PI / 6), y2 - headLen * Math.sin(angle + Math.PI / 6));
      ctx.stroke();
    } else if (s.tool === 'rect' && s.points.length >= 2) {
      const p0 = s.points[0], p1 = s.points[s.points.length - 1];
      const rx = Math.min(p0.x, p1.x) * cw;
      const ry = Math.min(p0.y, p1.y) * ch;
      const rw = Math.abs(p1.x - p0.x) * cw;
      const rh = Math.abs(p1.y - p0.y) * ch;
      if (s.fill) ctx.fillRect(rx, ry, rw, rh);
      else ctx.strokeRect(rx, ry, rw, rh);
    } else if (s.tool === 'ellipse' && s.points.length >= 2) {
      const p0 = s.points[0], p1 = s.points[s.points.length - 1];
      const cx = ((p0.x + p1.x) / 2) * cw;
      const cy = ((p0.y + p1.y) / 2) * ch;
      const rx = Math.abs(p1.x - p0.x) * cw / 2;
      const ry = Math.abs(p1.y - p0.y) * ch / 2;
      ctx.beginPath();
      ctx.ellipse(cx, cy, Math.max(1, rx), Math.max(1, ry), 0, 0, Math.PI * 2);
      if (s.fill) ctx.fill();
      else ctx.stroke();
    }
    ctx.restore();
  }

  function bakeDrawingToBase() {
    if (!state.drawStrokes.length) {
      hooks.notify('Önce görsel üzerine bir çizim yap.');
      return;
    }
    // First bake current transforms if any, or composite directly onto a full-res copy
    const full = document.createElement('canvas');
    renderPipeline(full, baseCanvas, DEFAULT_ADJ(), state.transform, false);
    const fctx = full.getContext('2d');

    const drawFull = document.createElement('canvas');
    drawFull.width = full.width;
    drawFull.height = full.height;
    const dctx = drawFull.getContext('2d');
    const scaleFactor = full.width / Math.max(1, $('#lbMainCanvas')?.width || full.width);
    const ref = state.drawStrokes.some((s) => s.tool === 'mosaic') ? readRefPixels(full) : null;
    state.drawStrokes.forEach((s) => {
      const scaled = { ...s, size: s.size * scaleFactor };
      renderSingleStroke(dctx, scaled, ref, full.width, full.height);
    });
    fctx.drawImage(drawFull, 0, 0);

    baseCanvas.width = full.width;
    baseCanvas.height = full.height;
    baseCtx.clearRect(0, 0, full.width, full.height);
    baseCtx.drawImage(full, 0, 0);
    state.transform = DEFAULT_TRANSFORM();
    resetDraft();
    strokeLayerDirty = true;
    redrawStrokes();
    rebuildPreviewSource();
    releaseWorkCanvas();
    pushHistory('Çizim');
    syncControlsFromState();
    requestRender();
    hooks.notify('Çizim görsele uygulandı.');
  }

  // --- Pro Crop Tool ---
  function startCrop() {
    state.zoom = 1;
    state.panX = 0;
    state.panY = 0;
    updateZoomTransform();
    state.cropping = true;
    $('#lbCropOverlay').hidden = false;
    $('#lbCropActions').hidden = false;
    $('#lbImgWrap')?.classList.add('is-crop');
    initDefaultCropRect();
    renderCropBox();
  }

  function exitCrop() {
    state.cropping = false;
    state.cropDrag = null;
    state.cropRect = null;
    const ov = $('#lbCropOverlay'); if (ov) ov.hidden = true;
    const rc = $('#lbCropRect'); if (rc) rc.hidden = true;
    const ac = $('#lbCropActions'); if (ac) ac.hidden = true;
    $('#lbImgWrap')?.classList.remove('is-crop');
  }

  function initDefaultCropRect() {
    const main = $('#lbMainCanvas');
    if (!main) return;
    const r = main.getBoundingClientRect();
    const imgAspect = r.width / Math.max(1, r.height);
    let w = 0.8, h = 0.8;
    if (state.cropRatio) {
      if (imgAspect > state.cropRatio) {
        h = 0.8;
        w = (h * state.cropRatio) / imgAspect;
      } else {
        w = 0.8;
        h = (w * imgAspect) / state.cropRatio;
      }
    }
    state.cropRect = { x: (1 - w) / 2, y: (1 - h) / 2, w, h };
  }

  function renderCropBox() {
    const ov = $('#lbCropOverlay');
    const rc = $('#lbCropRect');
    const main = $('#lbMainCanvas');
    if (!ov || !rc || !main || !state.cropRect) return;
    const ovR = ov.getBoundingClientRect();
    const imgR = main.getBoundingClientRect();
    const ox = imgR.left - ovR.left;
    const oy = imgR.top - ovR.top;
    const cr = state.cropRect;

    rc.hidden = false;
    rc.style.left = `${ox + cr.x * imgR.width}px`;
    rc.style.top = `${oy + cr.y * imgR.height}px`;
    rc.style.width = `${cr.w * imgR.width}px`;
    rc.style.height = `${cr.h * imgR.height}px`;

    const rad = ((state.transform.rotate % 360) + 360) % 360;
    const swap = rad === 90 || rad === 270;
    const natW = swap ? baseCanvas.height : baseCanvas.width;
    const natH = swap ? baseCanvas.width : baseCanvas.height;
    const dims = $('#lbCropDims');
    if (dims) dims.textContent = `${Math.round(cr.w * natW)} × ${Math.round(cr.h * natH)} px`;
  }

  function applyCrop() {
    if (!state.cropRect || state.cropRect.w < 0.02 || state.cropRect.h < 0.02) {
      hooks.notify('Önce geçerli bir kırpma alanı seç.');
      return;
    }
    // Render baseCanvas with current transform (without color adjustments so adjustments stay non-destructive!)
    const transformed = document.createElement('canvas');
    renderPipeline(transformed, baseCanvas, DEFAULT_ADJ(), state.transform, false);

    const cr = state.cropRect;
    const sx = Math.round(cr.x * transformed.width);
    const sy = Math.round(cr.y * transformed.height);
    const sw = Math.max(16, Math.round(cr.w * transformed.width));
    const sh = Math.max(16, Math.round(cr.h * transformed.height));

    baseCanvas.width = sw;
    baseCanvas.height = sh;
    baseCtx.clearRect(0, 0, sw, sh);
    baseCtx.drawImage(transformed, sx, sy, sw, sh, 0, 0, sw, sh);
    state.transform = DEFAULT_TRANSFORM();
    exitCrop();
    rebuildPreviewSource();
    releaseWorkCanvas();
    pushHistory('Kırpma');
    syncControlsFromState();
    requestRender();
    hooks.notify(`Görsel kırpıldı (${sw} × ${sh} px).`);
  }

  // --- Resize ---
  function applyResize(targetW, targetH) {
    const w = clamp(Math.round(Number(targetW) || 0), 32, 4096);
    const h = clamp(Math.round(Number(targetH) || 0), 32, 4096);
    const src = document.createElement('canvas');
    const hasTransform = state.transform.rotate !== 0 || state.transform.fineRotate !== 0 || state.transform.flipH !== 1 || state.transform.flipV !== 1;
    if (hasTransform) {
      renderPipeline(src, baseCanvas, DEFAULT_ADJ(), state.transform, false);
      state.transform = DEFAULT_TRANSFORM();
    } else {
      src.width = baseCanvas.width;
      src.height = baseCanvas.height;
      src.getContext('2d').drawImage(baseCanvas, 0, 0);
    }
    const temp = document.createElement('canvas');
    temp.width = w;
    temp.height = h;
    const tctx = temp.getContext('2d');
    tctx.imageSmoothingEnabled = true;
    tctx.imageSmoothingQuality = 'high';
    tctx.drawImage(src, 0, 0, w, h);

    baseCanvas.width = w;
    baseCanvas.height = h;
    baseCtx.clearRect(0, 0, w, h);
    baseCtx.drawImage(temp, 0, 0);
    rebuildPreviewSource();
    releaseWorkCanvas();
    pushHistory('Yeniden Boyutlandır');
    syncControlsFromState();
    requestRender();
    hooks.notify(`Boyut güncellendi: ${w} × ${h} px.`);
  }

  // --- Draggable Text Overlay & Bake ---
  function updateTextOverlay() {
    const box = $('#lbTextDragOverlay');
    const span = $('#lbTextPreviewSpan');
    const main = $('#lbMainCanvas');
    const stage = $('#lbStage');
    if (!box || !span || !main || !stage) return;

    const val = state.text.value.trim();
    if (state.activeTab !== 'text' || !val || $('#lbEditPopover')?.hidden) {
      box.hidden = true;
      return;
    }

    const stageR = stage.getBoundingClientRect();
    const imgR = main.getBoundingClientRect();
    if (imgR.width < 10 || imgR.height < 10) { box.hidden = true; return; }

    const natW = getDisplayedBaseWidth() || imgR.width;
    const scale = imgR.width / natW;
    const px = Math.max(10, Math.round(state.text.size * scale));

    box.style.left = `${imgR.left - stageR.left + state.text.x * imgR.width}px`;
    box.style.top = `${imgR.top - stageR.top + state.text.y * imgR.height}px`;
    box.style.transform = `translate(-50%, -50%) rotate(${state.text.rotation}deg)`;
    box.style.maxWidth = `${Math.round(imgR.width * 0.9)}px`;

    span.textContent = val;
    span.style.fontFamily = state.text.font;
    span.style.fontSize = `${px}px`;
    span.style.color = state.text.color;
    span.style.fontWeight = state.text.bold ? '700' : '500';
    span.style.fontStyle = state.text.italic ? 'italic' : 'normal';
    span.style.textAlign = state.text.align;
    span.style.letterSpacing = `${(state.text.letterSpacing * scale).toFixed(1)}px`;
    span.style.opacity = String(state.text.opacity / 100);
    span.style.webkitTextStroke = state.text.stroke ? `${Math.max(1, Math.round(px * 0.045))}px #09090b` : '0';

    if (state.text.bg) {
      span.style.background = 'rgba(9, 9, 11, 0.72)';
      span.style.backdropFilter = 'blur(8px)';
      span.style.padding = `${Math.max(3, Math.round(px * 0.22))}px ${Math.max(6, Math.round(px * 0.44))}px`;
      span.style.borderRadius = `${Math.max(4, Math.round(px * 0.22))}px`;
      span.style.textShadow = 'none';
    } else {
      span.style.background = 'transparent';
      span.style.backdropFilter = 'none';
      span.style.padding = '0';
      span.style.borderRadius = '0';
      span.style.textShadow = state.text.shadow ? '0 3px 12px rgba(0, 0, 0, 0.85)' : 'none';
    }
    box.hidden = false;
  }

  function bakeTextToBase() {
    const val = state.text.value.trim();
    if (!val) { hooks.notify('Önce eklenecek yazıyı gir.'); $('#lbTextInput')?.focus(); return; }

    const full = document.createElement('canvas');
    renderPipeline(full, baseCanvas, DEFAULT_ADJ(), state.transform, false);
    const ctx = full.getContext('2d');
    const w = full.width, h = full.height;

    const fontSize = Math.max(14, state.text.size);
    const style = `${state.text.italic ? 'italic ' : ''}${state.text.bold ? '700' : '500'}`;
    ctx.save();
    ctx.globalAlpha = clamp(state.text.opacity / 100, 0.05, 1);
    ctx.font = `${style} ${fontSize}px ${state.text.font}`;
    ctx.textAlign = state.text.align;
    ctx.textBaseline = 'middle';
    if ('letterSpacing' in ctx) ctx.letterSpacing = `${state.text.letterSpacing}px`;

    const rawLines = val.split('\n');
    const maxWidth = w * 0.88;
    const lines = [];
    rawLines.forEach((rl) => {
      const words = rl.split(/\s+/);
      let line = '';
      for (const word of words) {
        const test = line ? `${line} ${word}` : word;
        if (ctx.measureText(test).width > maxWidth && line) {
          lines.push(line);
          line = word;
        } else {
          line = test;
        }
      }
      if (line || rl === '') lines.push(line);
    });

    const lineHeight = fontSize * 1.24;
    const blockH = lines.length * lineHeight;
    const maxLineW = Math.max(...lines.map((l) => ctx.measureText(l).width), fontSize);

    const cx = state.text.x * w;
    const cy = state.text.y * h;
    ctx.translate(cx, cy);
    ctx.rotate((state.text.rotation * Math.PI) / 180);

    if (state.text.bg) {
      const padX = Math.max(12, fontSize * 0.44);
      const padY = Math.max(8, fontSize * 0.24);
      const rw = maxLineW + padX * 2;
      const rh = blockH + padY * 2;
      const rad = Math.max(6, fontSize * 0.22);
      ctx.fillStyle = 'rgba(9, 9, 11, 0.72)';
      ctx.beginPath();
      if (typeof ctx.roundRect === 'function') ctx.roundRect(-rw / 2, -rh / 2, rw, rh, rad);
      else ctx.rect(-rw / 2, -rh / 2, rw, rh);
      ctx.fill();
    } else if (state.text.shadow) {
      ctx.shadowColor = 'rgba(0, 0, 0, 0.82)';
      ctx.shadowBlur = Math.max(6, fontSize * 0.24);
      ctx.shadowOffsetY = Math.max(2, fontSize * 0.06);
    }

    const textX = state.text.align === 'left' ? -maxLineW / 2 : (state.text.align === 'right' ? maxLineW / 2 : 0);
    lines.forEach((l, i) => {
      const ly = -blockH / 2 + lineHeight * (i + 0.5);
      if (state.text.stroke) {
        ctx.lineWidth = Math.max(2, fontSize * 0.09);
        ctx.strokeStyle = '#09090b';
        ctx.lineJoin = 'round';
        ctx.strokeText(l, textX, ly);
      }
      ctx.fillStyle = state.text.color;
      ctx.fillText(l, textX, ly);
    });
    ctx.restore();

    baseCanvas.width = w;
    baseCanvas.height = h;
    baseCtx.clearRect(0, 0, w, h);
    baseCtx.drawImage(full, 0, 0);
    state.transform = DEFAULT_TRANSFORM();
    state.text.value = '';
    const inp = $('#lbTextInput'); if (inp) inp.value = '';
    updateTextOverlay();
    rebuildPreviewSource();
    releaseWorkCanvas();
    pushHistory('Yazı');
    syncControlsFromState();
    requestRender();
    hooks.notify('Yazı görsele uygulandı.');
  }

  // --- Sticker & Watermark ---
  function updateStickerOverlay() {
    const box = $('#lbStickerDragOverlay');
    const span = $('#lbStickerPreviewSpan');
    const main = $('#lbMainCanvas');
    const stage = $('#lbStage');
    if (!box || !span || !main || !stage) return;

    if (state.activeTab !== 'decorate' || !state.sticker.emoji || $('#lbEditPopover')?.hidden) {
      box.hidden = true;
      return;
    }
    const stageR = stage.getBoundingClientRect();
    const imgR = main.getBoundingClientRect();
    const scale = imgR.width / (getDisplayedBaseWidth() || imgR.width);
    const px = Math.max(20, Math.round(state.sticker.size * scale));

    box.style.left = `${imgR.left - stageR.left + state.sticker.x * imgR.width}px`;
    box.style.top = `${imgR.top - stageR.top + state.sticker.y * imgR.height}px`;
    box.style.transform = `translate(-50%, -50%) rotate(${state.sticker.rotation}deg)`;
    span.textContent = state.sticker.emoji;
    span.style.fontSize = `${px}px`;
    span.style.opacity = String(state.sticker.opacity / 100);
    box.hidden = false;
  }

  function bakeStickerToBase() {
    if (!state.sticker.emoji) { hooks.notify('Önce bir çıkartma seç.'); return; }
    const full = document.createElement('canvas');
    renderPipeline(full, baseCanvas, DEFAULT_ADJ(), state.transform, false);
    const ctx = full.getContext('2d');
    ctx.save();
    ctx.globalAlpha = clamp(state.sticker.opacity / 100, 0.05, 1);
    ctx.translate(state.sticker.x * full.width, state.sticker.y * full.height);
    ctx.rotate((state.sticker.rotation * Math.PI) / 180);
    ctx.font = `${state.sticker.size}px "Segoe UI Emoji", "Apple Color Emoji", sans-serif`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(state.sticker.emoji, 0, 0);
    ctx.restore();

    baseCanvas.width = full.width;
    baseCanvas.height = full.height;
    baseCtx.clearRect(0, 0, full.width, full.height);
    baseCtx.drawImage(full, 0, 0);
    state.transform = DEFAULT_TRANSFORM();
    state.sticker.emoji = '';
    $$('.lb-sticker-btn').forEach((b) => b.classList.remove('is-active'));
    updateStickerOverlay();
    rebuildPreviewSource();
    releaseWorkCanvas();
    pushHistory('Çıkartma');
    syncControlsFromState();
    requestRender();
    hooks.notify('Çıkartma görsele eklendi.');
  }

  function updateWatermarkOverlay() {
    const drawCanvas = $('#lbDrawCanvas');
    if (!drawCanvas || state.activeTab !== 'decorate') return;
    const ctx = drawCanvas.getContext('2d');
    ctx.clearRect(0, 0, drawCanvas.width, drawCanvas.height);
    const txt = state.watermark.text.trim();
    if (!txt) return;
    const scale = drawCanvas.width / (getDisplayedBaseWidth() || drawCanvas.width);
    drawWatermarkOnCtx(ctx, drawCanvas.width, drawCanvas.height, scale);
  }

  function drawWatermarkOnCtx(ctx, w, h, scale = 1) {
    const txt = state.watermark.text.trim();
    if (!txt) return;
    const size = Math.max(10, Math.round(state.watermark.size * scale));
    ctx.save();
    ctx.globalAlpha = clamp(state.watermark.opacity / 100, 0.05, 1);
    ctx.font = `700 ${size}px "Red Hat Display", "Segoe UI", system-ui, sans-serif`;
    ctx.fillStyle = state.watermark.color;
    ctx.shadowColor = 'rgba(0,0,0,0.5)';
    ctx.shadowBlur = Math.max(2, size * 0.14);

    if (state.watermark.mode === 'tiled') {
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      const stepX = Math.max(ctx.measureText(txt).width + size * 2.4, size * 5);
      const stepY = size * 4.2;
      ctx.translate(w / 2, h / 2);
      ctx.rotate(-Math.PI / 6);
      const diag = Math.hypot(w, h);
      for (let y = -diag; y <= diag; y += stepY) {
        for (let x = -diag; x <= diag; x += stepX) {
          ctx.fillText(txt, x, y);
        }
      }
    } else if (state.watermark.mode === 'center') {
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(txt, w / 2, h / 2);
    } else if (state.watermark.mode === 'corner-bl') {
      ctx.textAlign = 'left';
      ctx.textBaseline = 'bottom';
      ctx.fillText(txt, Math.round(w * 0.035), Math.round(h * 0.965));
    } else {
      ctx.textAlign = 'right';
      ctx.textBaseline = 'bottom';
      ctx.fillText(txt, Math.round(w * 0.965), Math.round(h * 0.965));
    }
    ctx.restore();
  }

  function bakeWatermarkToBase() {
    if (!state.watermark.text.trim()) { hooks.notify('Önce filigran metni gir.'); $('#lbWatermarkInput')?.focus(); return; }
    const full = document.createElement('canvas');
    renderPipeline(full, baseCanvas, DEFAULT_ADJ(), state.transform, false);
    const ctx = full.getContext('2d');
    drawWatermarkOnCtx(ctx, full.width, full.height, 1);

    baseCanvas.width = full.width;
    baseCanvas.height = full.height;
    baseCtx.clearRect(0, 0, full.width, full.height);
    baseCtx.drawImage(full, 0, 0);
    state.transform = DEFAULT_TRANSFORM();
    state.watermark.text = '';
    const inp = $('#lbWatermarkInput'); if (inp) inp.value = '';
    const dctx = $('#lbDrawCanvas')?.getContext('2d');
    if (dctx) dctx.clearRect(0, 0, dctx.canvas.width, dctx.canvas.height);
    rebuildPreviewSource();
    releaseWorkCanvas();
    pushHistory('Filigran');
    syncControlsFromState();
    requestRender();
    hooks.notify('Filigran görsele uygulandı.');
  }

  // --- Export Full-Resolution Image ---
  function exportFullDataUrl(format = state.format) {
    const out = document.createElement('canvas');
    renderPipeline(out, baseCanvas, state.adj, state.transform, false);
    releaseWorkCanvas();
    const mime = format === 'jpeg' ? 'image/jpeg' : (format === 'webp' ? 'image/webp' : 'image/png');
    const q = clamp(state.quality / 100, 0.5, 1);
    return out.toDataURL(mime, format === 'png' ? 1 : q);
  }

  // Tam çözünürlüklü işlemden sonra büyük ara tuval belleğini serbest bırak
  function releaseWorkCanvas() {
    if (workCanvas.width * workCanvas.height > PREVIEW_MAX_DIM * PREVIEW_MAX_DIM) {
      workCanvas.width = 1;
      workCanvas.height = 1;
    }
  }

  // --- Sync UI Controls from State ---
  function syncControlsFromState() {
    const a = state.adj;
    const t = state.transform;
    const setRange = (id, val, fmt) => {
      const el = $(`#${id}`);
      if (el) el.value = String(val);
      const valEl = $(`#${id}Val`);
      if (valEl) valEl.textContent = fmt(val);
    };

    setRange('lbBright', a.brightness, (v) => `%${v}`);
    setRange('lbContrast', a.contrast, (v) => `%${v}`);
    setRange('lbHighlights', a.highlights, (v) => (v > 0 ? `+${v}` : `${v}`));
    setRange('lbShadows', a.shadows, (v) => (v > 0 ? `+${v}` : `${v}`));
    setRange('lbSaturate', a.saturation, (v) => `%${v}`);
    setRange('lbVibrance', a.vibrance, (v) => (v > 0 ? `+${v}` : `${v}`));
    setRange('lbTemp', a.temperature, (v) => (v > 0 ? `+${v}` : `${v}`));
    setRange('lbTint', a.tint, (v) => (v > 0 ? `+${v}` : `${v}`));
    setRange('lbHue', a.hue, (v) => `${v}°`);
    setRange('lbSharpen', a.sharpen, (v) => `%${v}`);
    setRange('lbBlur', a.blur, (v) => `${v} px`);
    setRange('lbVignette', a.vignette, (v) => `%${v}`);
    setRange('lbGrain', a.grain, (v) => `%${v}`);
    setRange('lbSepia', a.sepia, (v) => `%${v}`);
    setRange('lbPresetIntensity', a.presetIntensity, (v) => `%${v}`);
    setRange('lbFineRotate', t.fineRotate, (v) => `${v}°`);
    setRange('lbFrameWidth', a.frameWidth, (v) => `${v} px`);
    setRange('lbCornerRadius', a.cornerRadius, (v) => `${v} px`);

    const setSwitch = (id, on) => {
      const el = $(`#${id}`);
      if (!el) return;
      el.classList.toggle('is-active', !!on);
      el.setAttribute('aria-checked', String(!!on));
    };
    setSwitch('lbGrayscale', a.grayscale);
    setSwitch('lbInvert', a.invert);
    setSwitch('lbPolaroid', a.polaroid);

    $('#lbFlipH')?.classList.toggle('is-active', t.flipH === -1);
    $('#lbFlipV')?.classList.toggle('is-active', t.flipV === -1);

    $$('.lb-preset-card').forEach((c) => c.classList.toggle('is-active', c.dataset.presetId === a.preset));
  }

  // --- Tab Switching ---
  function switchTab(tab) {
    const valid = ['adjust', 'presets', 'transform', 'draw', 'text', 'decorate'];
    state.activeTab = valid.includes(tab) ? tab : 'adjust';
    updateHistoryButtons();

    $$('[data-lb-tab]').forEach((btn) => {
      const active = btn.dataset.lbTab === state.activeTab;
      btn.classList.toggle('is-active', active);
      btn.setAttribute('aria-selected', String(active));
    });

    valid.forEach((t) => {
      const panel = $(`#lbTab-${t}`);
      if (panel) panel.hidden = t !== state.activeTab;
    });

    if (state.activeTab !== 'transform') exitCrop();
    if (state.activeTab === 'presets') schedulePresetThumbnails();

    // Update drawing canvas interactivity
    const drawCanvas = $('#lbDrawCanvas');
    if (drawCanvas) {
      drawCanvas.classList.toggle('is-active', state.activeTab === 'draw' && state.drawTool !== 'eyedropper');
      drawCanvas.classList.toggle('is-eyedropper', state.activeTab === 'draw' && state.drawTool === 'eyedropper');
      if (state.activeTab === 'draw') {
        strokeLayerDirty = true;
        redrawStrokes();
      } else if (state.activeTab === 'decorate') {
        updateWatermarkOverlay();
      } else {
        drawCanvas.getContext('2d').clearRect(0, 0, drawCanvas.width, drawCanvas.height);
      }
    }

    const eyeBadge = $('#lbEyedropperBadge');
    if (eyeBadge) eyeBadge.hidden = true;

    updateTextOverlay();
    updateStickerOverlay();
    if (state.activeTab === 'adjust') requestRender();
  }

  // --- Load Image into Studio ---
  async function loadAtGalleryIndex(index) {
    const gallery = hooks.getGallery();
    const entry = gallery[index];
    if (!entry) return;

    const seq = ++loadSeq;
    state.index = index;
    state.originalDataUrl = entry.dataUrl;
    state.zoom = 1;
    state.panX = 0;
    state.panY = 0;
    state.adj = DEFAULT_ADJ();
    state.transform = DEFAULT_TRANSFORM();
    resetDraft();
    state.activeStroke = null;
    activeStrokeRef = null;
    state.compareMode = false;
    state.compareSplit = 50;
    state.holdOriginal = false;
    $('#lbHoldOrigBtn')?.classList.remove('is-active');
    state.text.value = '';
    state.sticker.emoji = '';
    state.watermark.text = '';
    strokeLayerDirty = true;
    beforeKey = '';
    const drawCanvas = $('#lbDrawCanvas');
    if (drawCanvas) drawCanvas.getContext('2d').clearRect(0, 0, drawCanvas.width, drawCanvas.height);
    exitCrop();

    let img;
    try {
      img = await loadImageEl(entry.dataUrl);
    } catch {
      if (loadSeq === seq) hooks.notify('Görsel yüklenemedi.');
      return;
    }
    if (loadSeq !== seq || state.index !== index) return; // Bu arada başka görsele geçildi
    state.originalImgEl = img;
    baseCanvas.width = img.naturalWidth;
    baseCanvas.height = img.naturalHeight;
    baseCtx.clearRect(0, 0, baseCanvas.width, baseCanvas.height);
    baseCtx.drawImage(img, 0, 0);
    rebuildPreviewSource();

    state.history = [];
    state.historyIndex = -1;
    pushHistory('Orijinal');

    // Update header/footer metadata
    const pEl = $('#lbPromptText');
    if (pEl) {
      pEl.textContent = entry.prompt || '—';
      pEl.title = entry.prompt || '';
    }
    const multi = gallery.length > 1;
    const prev = $('#lbPrevBtn'), next = $('#lbNextBtn'), ctr = $('#lbCounter');
    if (prev) { prev.hidden = !multi; prev.disabled = index <= 0; }
    if (next) { next.hidden = !multi; next.disabled = index >= gallery.length - 1; }
    if (ctr) { ctr.hidden = !multi; ctr.textContent = `${index + 1} / ${gallery.length}`; }

    const mEl = $('#lbInfoModel'); if (mEl) mEl.textContent = entry.model || 'Görsel';
    const tEl = $('#lbInfoTime'); if (tEl) tEl.textContent = entry.createdAt || '—';
    const fEl = $('#lbInfoFmt'); if (fEl) fEl.textContent = state.format.toUpperCase();

    const tInp = $('#lbTextInput'); if (tInp) tInp.value = '';
    const wInp = $('#lbWatermarkInput'); if (wInp) wInp.value = '';
    $('#lbCompareBtn')?.classList.remove('is-active');
    $('#lbCompareBtn')?.setAttribute('aria-pressed', 'false');

    syncControlsFromState();
    requestRender();
  }

  function open(indexOrUrl) {
    const gallery = hooks.getGallery();
    let idx = -1;
    if (typeof indexOrUrl === 'number') {
      idx = indexOrUrl;
    } else if (typeof indexOrUrl === 'string') {
      idx = gallery.findIndex((g) => g.dataUrl === indexOrUrl);
      if (idx < 0) {
        idx = hooks.addToGallery({ dataUrl: indexOrUrl, prompt: 'Yerel Görsel', model: 'Dosya', createdAt: new Date().toLocaleTimeString('tr-TR', { hour: '2-digit', minute: '2-digit' }) });
      }
    }
    if (idx < 0) return;

    $('#lbEditPopover').hidden = false;
    $('#lbShell')?.classList.remove('is-panel-hidden');
    $('#lbInfoPopover').hidden = true;
    $('#lbEditToggle')?.classList.add('is-active');
    $('#lbEditToggle')?.setAttribute('aria-pressed', 'true');
    $('#lbInfoBtn')?.classList.remove('is-active');
    hooks.openBackdrop($('#imgLightbox'));
    switchTab('adjust');
    loadAtGalleryIndex(idx);
  }

  function openLocalFile(file) {
    if (!file || !file.type.startsWith('image/')) {
      hooks.notify('Lütfen geçerli bir görsel dosyası seç (PNG, JPG, WEBP).');
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      const dataUrl = String(reader.result || '');
      if (!dataUrl) return;
      const idx = hooks.addToGallery({
        dataUrl,
        prompt: file.name,
        model: 'Yerel Dosya',
        createdAt: new Date().toLocaleTimeString('tr-TR', { hour: '2-digit', minute: '2-digit' })
      });
      open(idx);
      hooks.notify(`"${file.name}" stüdyoda açıldı.`);
    };
    reader.onerror = () => {
      hooks.notify('Görsel dosyası okunamadı.');
    };
    reader.readAsDataURL(file);
  }

  function close() {
    clearTimeout(interactiveTimer);
    if (renderRaf) { cancelAnimationFrame(renderRaf); renderRaf = 0; }
    if (histRaf) { cancelAnimationFrame(histRaf); histRaf = 0; }
    loadSeq += 1;
    presetJob += 1;
    interactive = false;
    state.holdOriginal = false;
    $('#lbHoldOrigBtn')?.classList.remove('is-active');
    state.activeStroke = null;
    activeStrokeRef = null;
    state.history = [];
    state.historyIndex = -1;
    resetDraft();
    state.originalImgEl = null;
    state.originalDataUrl = '';
    for(const canvas of [baseCanvas,workCanvas,lowOutCanvas,thumbOutCanvas,
      $('#lbMainCanvas'),$('#lbBeforeCanvas'),$('#lbDrawCanvas')]){
      if(canvas) {canvas.width=0;canvas.height=0;}
    }
    if (typeof previewSrcCanvas !== 'undefined' && previewSrcCanvas) { previewSrcCanvas.width = 0; previewSrcCanvas.height = 0; }
    if (typeof lowSrcCanvas !== 'undefined' && lowSrcCanvas) { lowSrcCanvas.width = 0; lowSrcCanvas.height = 0; }
    if (typeof strokeLayer !== 'undefined' && strokeLayer) { strokeLayer.width = 0; strokeLayer.height = 0; }
    releaseWorkCanvas();
    exitCrop();
    const boxT = $('#lbTextDragOverlay'); if (boxT) boxT.hidden = true;
    const boxS = $('#lbStickerDragOverlay'); if (boxS) boxS.hidden = true;
    if (document.fullscreenElement === $('#lbShell')) {
      document.exitFullscreen?.().catch(() => {});
    }
    $('#lbInfoPopover').hidden = true;
    hooks.closeBackdrop($('#imgLightbox'));
  }

  function isOpen() {
    const el = $('#imgLightbox');
    return !!el && !el.classList.contains('is-hidden');
  }

  // --- Wire All Events ---
  function wireStudioEvents() {
    if (initialized) return;
    initialized = true;

    // Populate Presets Grid
    const presetGrid = $('#lbPresetGrid');
    if (presetGrid) {
      presetGrid.innerHTML = PRESETS.map((p) => `
        <button type="button" class="lb-preset-card${p.id === 'original' ? ' is-active' : ''}" data-preset-id="${p.id}">
          <img class="lb-preset-thumb" data-preset-thumb="${p.id}" alt="${p.name}"/>
          <span class="lb-preset-name">${p.name}</span>
        </button>
      `).join('');
      presetGrid.addEventListener('click', (e) => {
        const card = e.target.closest('.lb-preset-card');
        if (!card) return;
        state.adj.preset = card.dataset.presetId;
        $$('.lb-preset-card').forEach((c) => c.classList.toggle('is-active', c === card));
        pushHistory('Filtre');
        requestRender();
      });
    }

    // Populate Aspect Ratio Pills
    const ratioWrap = $('#lbCropRatios');
    if (ratioWrap) {
      ratioWrap.innerHTML = ASPECT_RATIOS.map((r, i) => `
        <button type="button" class="lb-mini-pill${i === 0 ? ' is-active' : ''}" data-crop-ratio="${r.id}">${r.label}</button>
      `).join('');
      ratioWrap.addEventListener('click', (e) => {
        const btn = e.target.closest('[data-crop-ratio]');
        if (!btn) return;
        const found = ASPECT_RATIOS.find((r) => r.id === btn.dataset.cropRatio);
        state.cropRatio = found ? found.ratio : null;
        $$('[data-crop-ratio]').forEach((b) => b.classList.toggle('is-active', b === btn));
        if (!state.cropping) startCrop();
        else { initDefaultCropRect(); renderCropBox(); }
      });
    }

    // Populate Sticker Grid
    const stickerGrid = $('#lbStickerGrid');
    if (stickerGrid) {
      stickerGrid.innerHTML = STICKERS.map((em) => `
        <button type="button" class="lb-sticker-btn" data-sticker="${em}">${em}</button>
      `).join('');
      stickerGrid.addEventListener('click', (e) => {
        const btn = e.target.closest('.lb-sticker-btn');
        if (!btn) return;
        state.sticker.emoji = btn.dataset.sticker;
        state.sticker.x = 0.5;
        state.sticker.y = 0.5;
        $$('.lb-sticker-btn').forEach((b) => b.classList.toggle('is-active', b === btn));
        updateStickerOverlay();
      });
    }

    // Header Controls
    $('#imgLightboxClose')?.addEventListener('click', close);
    $('#imgLightbox')?.addEventListener('click', (e) => { if (e.target.id === 'imgLightbox') close(); });
    $('#lbPrevBtn')?.addEventListener('click', () => { if (state.index > 0) loadAtGalleryIndex(state.index - 1); });
    $('#lbNextBtn')?.addEventListener('click', () => { if (state.index < hooks.getGallery().length - 1) loadAtGalleryIndex(state.index + 1); });

    $('#lbUndoBtn')?.addEventListener('click', () => stepHistory(false));
    $('#lbRedoBtn')?.addEventListener('click', () => stepHistory(true));

    $('#lbZoomIn')?.addEventListener('click', () => { state.zoom = Math.min(5, +(state.zoom + 0.25).toFixed(2)); updateZoomTransform(); });
    $('#lbZoomOut')?.addEventListener('click', () => {
      state.zoom = Math.max(0.25, +(state.zoom - 0.25).toFixed(2));
      if (state.zoom <= 1) { state.panX = 0; state.panY = 0; }
      updateZoomTransform();
    });
    $('#lbReset')?.addEventListener('click', () => { state.zoom = 1; state.panX = 0; state.panY = 0; updateZoomTransform(); });

    // Compare Split & Hold Original
    $('#lbCompareBtn')?.addEventListener('click', (e) => {
      state.compareMode = !state.compareMode;
      e.currentTarget.setAttribute('aria-pressed', String(state.compareMode));
      e.currentTarget.classList.toggle('is-active', state.compareMode);
      updateBeforeCanvas();
    });
    const holdBtn = $('#lbHoldOrigBtn');
    if (holdBtn) {
      const startHold = () => { state.holdOriginal = true; holdBtn.classList.add('is-active'); requestRender(); };
      const endHold = () => { if (!state.holdOriginal) return; state.holdOriginal = false; holdBtn.classList.remove('is-active'); requestRender(); };
      holdBtn.addEventListener('keydown', e => {
        if (e.key !== ' ' && e.key !== 'Enter') return;
        e.preventDefault();
        if (!e.repeat) startHold();
      });
      holdBtn.addEventListener('keyup', e => {
        if (e.key === ' ' || e.key === 'Enter') endHold();
      });
      holdBtn.addEventListener('blur', endHold);
      holdBtn.addEventListener('pointerdown', startHold);
      window.addEventListener('pointerup', endHold);
      window.addEventListener('pointercancel', endHold);
      window.addEventListener('blur', endHold);
      holdBtn.addEventListener('pointerleave', endHold);
    }

    // Compare Divider Drag
    let draggingCompare = false;
    const divider = $('#lbCompareDivider');
    divider?.addEventListener('dblclick', () => {
      state.compareSplit = 50;
      updateBeforeCanvas();
    });
    divider?.addEventListener('keydown', e => {
      const step = e.shiftKey ? 10 : 1;
      if (e.key === 'ArrowLeft') state.compareSplit = Math.max(2, state.compareSplit - step);
      else if (e.key === 'ArrowRight') state.compareSplit = Math.min(98, state.compareSplit + step);
      else if (e.key === 'Home') state.compareSplit = 2;
      else if (e.key === 'End') state.compareSplit = 98;
      else return;
      e.preventDefault();
      e.stopPropagation();
      updateBeforeCanvas();
    });
    $('#lbCompareDivider')?.addEventListener('pointerdown', (e) => {
      e.stopPropagation();
      draggingCompare = true;
    });
    window.addEventListener('pointermove', (e) => {
      if (!draggingCompare) return;
      const ov = $('#lbCompareOverlay');
      if (!ov) return;
      const r = ov.getBoundingClientRect();
      state.compareSplit = clamp(((e.clientX - r.left) / Math.max(1, r.width)) * 100, 2, 98);
      updateBeforeCanvas();
    });
    window.addEventListener('pointerup', () => { draggingCompare = false; });
    window.addEventListener('pointercancel', () => { draggingCompare = false; });
    window.addEventListener('blur', () => { draggingCompare = false; });

    // Open Local File
    $('#lbOpenFileBtn')?.addEventListener('click', () => $('#lbLocalFileInput')?.click());
    $('#lbLocalFileInput')?.addEventListener('change', (e) => {
      const f = e.target.files?.[0];
      if (f) openLocalFile(f);
      e.target.value = '';
    });

    // Drag-and-drop image file onto stage
    const stage = $('#lbStage');
    if (stage) {
      stage.addEventListener('dragover', (e) => { e.preventDefault(); stage.classList.add('is-dragover'); });
      stage.addEventListener('dragleave', () => stage.classList.remove('is-dragover'));
      stage.addEventListener('drop', (e) => {
        e.preventDefault();
        stage.classList.remove('is-dragover');
        const f = e.dataTransfer?.files?.[0];
        if (f && f.type.startsWith('image/')) openLocalFile(f);
      });
    }

    // Panel Toggle & Info & Fullscreen
    $('#lbEditToggle')?.addEventListener('click', () => {
      const pop = $('#lbEditPopover');
      const opening = pop.hidden;
      pop.hidden = !opening;
      $('#lbShell')?.classList.toggle('is-panel-hidden', !opening);
      $('#lbEditToggle').classList.toggle('is-active', opening);
      $('#lbEditToggle').setAttribute('aria-pressed', String(opening));
      if (opening) { $('#lbInfoPopover').hidden = true; $('#lbInfoBtn')?.classList.remove('is-active'); }
      requestAnimationFrame(() => { updateTextOverlay(); updateStickerOverlay(); });
    });
    $('#lbInfoBtn')?.addEventListener('click', () => {
      const pop = $('#lbInfoPopover');
      const opening = pop.hidden;
      pop.hidden = !opening;
      $('#lbInfoBtn').classList.toggle('is-active', opening);
    });
    $('#lbFullscreen')?.addEventListener('click', () => {
      const shell = $('#lbShell');
      if (document.fullscreenElement === shell) document.exitFullscreen?.().catch(() => {});
      else shell?.requestFullscreen?.().catch(() => {});
    });

    // Tabs
    $$('[data-lb-tab]').forEach((btn) => btn.addEventListener('click', () => switchTab(btn.dataset.lbTab)));

    // Auto Enhance & Full Reset
    $('#lbAutoEnhance')?.addEventListener('click', autoEnhance);
    $('#lbEditReset')?.addEventListener('click', async () => {
      if (!state.originalDataUrl) return;
      const seq = loadSeq;
      state.adj = DEFAULT_ADJ();
      state.transform = DEFAULT_TRANSFORM();
      resetDraft();
      state.text.value = '';
      state.sticker.emoji = '';
      state.watermark.text = '';
      const tInp = $('#lbTextInput'); if (tInp) tInp.value = '';
      const wInp = $('#lbWatermarkInput'); if (wInp) wInp.value = '';
      exitCrop();
      const img = await loadImageEl(state.originalDataUrl);
      if (loadSeq !== seq) return;
      baseCanvas.width = img.naturalWidth;
      baseCanvas.height = img.naturalHeight;
      baseCtx.clearRect(0, 0, baseCanvas.width, baseCanvas.height);
      baseCtx.drawImage(img, 0, 0);
      strokeLayerDirty = true;
      redrawStrokes();
      rebuildPreviewSource();
      syncControlsFromState();
      pushHistory('Sıfırla');
      requestRender();
      hooks.notify('Tüm düzenlemeler sıfırlandı.');
    });

    // Helper for binding adjustment sliders (with double-click to reset!)
    const bindAdjSlider = (id, key, defVal, fmt) => {
      const el = $(`#${id}`);
      if (!el) return;
      el.addEventListener('input', () => {
        state.adj[key] = Number(el.value);
        const valEl = $(`#${id}Val`);
        if (valEl) valEl.textContent = fmt(state.adj[key]);
        beginInteractive();
        requestRender();
      });
      el.addEventListener('change', () => pushHistory(key));
      el.addEventListener('dblclick', () => {
        state.adj[key] = defVal;
        el.value = String(defVal);
        const valEl = $(`#${id}Val`);
        if (valEl) valEl.textContent = fmt(defVal);
        pushHistory(key);
        requestRender();
      });
    };

    bindAdjSlider('lbBright', 'brightness', 100, (v) => `%${v}`);
    bindAdjSlider('lbContrast', 'contrast', 100, (v) => `%${v}`);
    bindAdjSlider('lbHighlights', 'highlights', 0, (v) => (v > 0 ? `+${v}` : `${v}`));
    bindAdjSlider('lbShadows', 'shadows', 0, (v) => (v > 0 ? `+${v}` : `${v}`));
    bindAdjSlider('lbSaturate', 'saturation', 100, (v) => `%${v}`);
    bindAdjSlider('lbVibrance', 'vibrance', 0, (v) => (v > 0 ? `+${v}` : `${v}`));
    bindAdjSlider('lbTemp', 'temperature', 0, (v) => (v > 0 ? `+${v}` : `${v}`));
    bindAdjSlider('lbTint', 'tint', 0, (v) => (v > 0 ? `+${v}` : `${v}`));
    bindAdjSlider('lbHue', 'hue', 0, (v) => `${v}°`);
    bindAdjSlider('lbSharpen', 'sharpen', 0, (v) => `%${v}`);
    bindAdjSlider('lbBlur', 'blur', 0, (v) => `${v} px`);
    bindAdjSlider('lbVignette', 'vignette', 0, (v) => `%${v}`);
    bindAdjSlider('lbGrain', 'grain', 0, (v) => `%${v}`);
    bindAdjSlider('lbSepia', 'sepia', 0, (v) => `%${v}`);
    bindAdjSlider('lbPresetIntensity', 'presetIntensity', 100, (v) => `%${v}`);
    bindAdjSlider('lbFrameWidth', 'frameWidth', 0, (v) => `${v} px`);
    bindAdjSlider('lbCornerRadius', 'cornerRadius', 0, (v) => `${v} px`);

    // Switches
    $('#lbGrayscale')?.addEventListener('click', () => {
      state.adj.grayscale = !state.adj.grayscale;
      syncControlsFromState();
      pushHistory('Siyah-Beyaz');
      requestRender();
    });
    $('#lbInvert')?.addEventListener('click', () => {
      state.adj.invert = !state.adj.invert;
      syncControlsFromState();
      pushHistory('Ters Çevir');
      requestRender();
    });
    $('#lbPolaroid')?.addEventListener('click', () => {
      state.adj.polaroid = !state.adj.polaroid;
      syncControlsFromState();
      pushHistory('Polaroid');
      requestRender();
    });

    // Frame Color Swatches
    $$('[data-frame-color]').forEach((btn) => btn.addEventListener('click', () => {
      state.adj.frameColor = btn.dataset.frameColor;
      $$('[data-frame-color]').forEach((b) => b.classList.toggle('is-active', b === btn));
      const p = $('#lbFrameColor'); if (p) p.value = state.adj.frameColor;
      pushHistory('Çerçeve Rengi');
      requestRender();
    }));
    $('#lbFrameColor')?.addEventListener('input', (e) => {
      state.adj.frameColor = e.target.value;
      $$('[data-frame-color]').forEach((b) => b.classList.remove('is-active'));
      beginInteractive();
      requestRender();
    });
    $('#lbFrameColor')?.addEventListener('change', () => pushHistory('Çerçeve Rengi'));

    // Transform Actions
    $('#lbFlipH')?.addEventListener('click', () => { state.transform.flipH *= -1; syncControlsFromState(); pushHistory('Yatay Çevir'); requestRender(); });
    $('#lbFlipV')?.addEventListener('click', () => { state.transform.flipV *= -1; syncControlsFromState(); pushHistory('Dikey Çevir'); requestRender(); });
    $('#lbRotateLeft')?.addEventListener('click', () => {
      state.transform.rotate = (state.transform.rotate + 270) % 360;
      if (state.cropping) initDefaultCropRect();
      pushHistory('Sola Döndür');
      requestRender();
      if (state.cropping) requestAnimationFrame(renderCropBox);
    });
    $('#lbRotateRight')?.addEventListener('click', () => {
      state.transform.rotate = (state.transform.rotate + 90) % 360;
      if (state.cropping) initDefaultCropRect();
      pushHistory('Sağa Döndür');
      requestRender();
      if (state.cropping) requestAnimationFrame(renderCropBox);
    });

    const fineRot = $('#lbFineRotate');
    if (fineRot) {
      fineRot.addEventListener('input', () => {
        state.transform.fineRotate = Number(fineRot.value);
        const v = $('#lbFineRotateVal'); if (v) v.textContent = `${state.transform.fineRotate}°`;
        $('#lbStraightenGrid')?.classList.add('is-visible');
        beginInteractive();
        requestRender();
      });
      fineRot.addEventListener('change', () => {
        $('#lbStraightenGrid')?.classList.remove('is-visible');
        pushHistory('Açı');
      });
      fineRot.addEventListener('dblclick', () => {
        state.transform.fineRotate = 0;
        fineRot.value = '0';
        const v = $('#lbFineRotateVal'); if (v) v.textContent = '0°';
        pushHistory('Açı Sıfırla');
        requestRender();
      });
    }

    // Pro Crop Interactions
    $('#lbCropStart')?.addEventListener('click', () => {
      if (state.cropping) exitCrop();
      else startCrop();
    });
    $('#lbCropCancel')?.addEventListener('click', exitCrop);
    $('#lbCropApply')?.addEventListener('click', applyCrop);

    const cropOv = $('#lbCropOverlay');
    cropOv?.addEventListener('pointerdown', (e) => {
      if (!state.cropping) return;
      const main = $('#lbMainCanvas');
      if (!main) return;
      const imgR = main.getBoundingClientRect();
      const nx = clamp((e.clientX - imgR.left) / Math.max(1, imgR.width), 0, 1);
      const ny = clamp((e.clientY - imgR.top) / Math.max(1, imgR.height), 0, 1);
      const handleEl = e.target.closest('.lb-crop-handle');
      const rectEl = e.target.closest('#lbCropRect');

      if (handleEl) {
        state.cropDrag = { mode: handleEl.dataset.handle, startX: nx, startY: ny, orig: { ...state.cropRect }, imgAspect: imgR.width / Math.max(1, imgR.height) };
      } else if (rectEl && state.cropRect) {
        state.cropDrag = { mode: 'move', startX: nx, startY: ny, orig: { ...state.cropRect } };
      } else {
        state.cropRect = { x: nx, y: ny, w: 0.01, h: 0.01 };
        state.cropDrag = { mode: 'new', startX: nx, startY: ny, imgAspect: imgR.width / Math.max(1, imgR.height) };
      }
    });

    window.addEventListener('pointermove', (e) => {
      if (!state.cropping || !state.cropDrag) return;
      const main = $('#lbMainCanvas');
      if (!main) return;
      const imgR = main.getBoundingClientRect();
      const nx = clamp((e.clientX - imgR.left) / Math.max(1, imgR.width), 0, 1);
      const ny = clamp((e.clientY - imgR.top) / Math.max(1, imgR.height), 0, 1);
      const d = state.cropDrag;
      const minS = 0.04;

      if (d.mode === 'move') {
        const dx = nx - d.startX;
        const dy = ny - d.startY;
        state.cropRect.x = clamp(d.orig.x + dx, 0, 1 - d.orig.w);
        state.cropRect.y = clamp(d.orig.y + dy, 0, 1 - d.orig.h);
      } else if (d.mode === 'new') {
        let x = Math.min(d.startX, nx), y = Math.min(d.startY, ny);
        let w = Math.max(minS, Math.abs(nx - d.startX));
        let h = Math.max(minS, Math.abs(ny - d.startY));
        if (state.cropRatio) {
          h = (w * d.imgAspect) / state.cropRatio;
          if (y + h > 1) { h = 1 - y; w = (h * state.cropRatio) / d.imgAspect; }
        }
        state.cropRect = { x: clamp(x, 0, 1 - w), y: clamp(y, 0, 1 - h), w: Math.min(w, 1), h: Math.min(h, 1) };
      } else {
        let { x, y, w, h } = d.orig;
        const dx = nx - d.startX, dy = ny - d.startY;
        if (d.mode.includes('e')) w = clamp(d.orig.w + dx, minS, 1 - x);
        if (d.mode.includes('s')) h = clamp(d.orig.h + dy, minS, 1 - y);
        if (d.mode.includes('w')) {
          const newX = clamp(d.orig.x + dx, 0, d.orig.x + d.orig.w - minS);
          w = d.orig.w + (d.orig.x - newX);
          x = newX;
        }
        if (d.mode.includes('n')) {
          const newY = clamp(d.orig.y + dy, 0, d.orig.y + d.orig.h - minS);
          h = d.orig.h + (d.orig.y - newY);
          y = newY;
        }
        if (state.cropRatio) {
          const origRight = d.orig.x + d.orig.w;
          const origBottom = d.orig.y + d.orig.h;
          if (d.mode === 'n' || d.mode === 's') {
            w = (h * state.cropRatio) / d.imgAspect;
            x = d.orig.x + (d.orig.w - w) / 2;
            if (x < 0) { x = 0; w = Math.min(1, d.orig.w + d.orig.x * 2); h = (w * d.imgAspect) / state.cropRatio; }
            if (x + w > 1) { w = 1 - x; h = (w * d.imgAspect) / state.cropRatio; }
            if (d.mode === 'n') y = origBottom - h;
          } else {
            h = (w * d.imgAspect) / state.cropRatio;
            if (d.mode.includes('n')) {
              y = origBottom - h;
              if (y < 0) { y = 0; h = origBottom; w = (h * state.cropRatio) / d.imgAspect; if (d.mode.includes('w')) x = origRight - w; }
            } else if (y + h > 1) {
              h = 1 - y;
              w = (h * state.cropRatio) / d.imgAspect;
              if (d.mode.includes('w')) x = origRight - w;
            }
          }
          x = clamp(x, 0, Math.max(0, 1 - w));
          y = clamp(y, 0, Math.max(0, 1 - h));
          w = Math.min(w, 1 - x);
          h = Math.min(h, 1 - y);
        }
        state.cropRect = { x, y, w, h };
      }
      renderCropBox();
    });
    window.addEventListener('pointerup', () => { state.cropDrag = null; });
    window.addEventListener('pointercancel', () => { state.cropDrag = null; });
    window.addEventListener('blur', () => { state.cropDrag = null; });

    // Resize Controls
    $('#lbResizeLock')?.addEventListener('click', (e) => {
      state.resizeLock = !state.resizeLock;
      e.currentTarget.classList.toggle('is-active', state.resizeLock);
    });
    $('#lbResizeW')?.addEventListener('input', (e) => {
      if (!state.resizeLock || !baseCanvas.width) return;
      const w = Number(e.target.value) || 0;
      const ratio = baseCanvas.height / baseCanvas.width;
      const rh = $('#lbResizeH');
      if (rh && w > 0) rh.value = String(Math.max(1, Math.round(w * ratio)));
    });
    $('#lbResizeH')?.addEventListener('input', (e) => {
      if (!state.resizeLock || !baseCanvas.height) return;
      const h = Number(e.target.value) || 0;
      const ratio = baseCanvas.width / baseCanvas.height;
      const rw = $('#lbResizeW');
      if (rw && h > 0) rw.value = String(Math.max(1, Math.round(h * ratio)));
    });
    $$('[data-resize-scale]').forEach((btn) => btn.addEventListener('click', () => {
      const f = Number(btn.dataset.resizeScale) || 1;
      const rw = $('#lbResizeW'), rh = $('#lbResizeH');
      if (rw) rw.value = String(Math.round(baseCanvas.width * f));
      if (rh) rh.value = String(Math.round(baseCanvas.height * f));
    }));
    $('#lbResizeApply')?.addEventListener('click', () => {
      applyResize($('#lbResizeW')?.value, $('#lbResizeH')?.value);
    });

    // Drawing Tool Controls
    $$('[data-draw-tool]').forEach((btn) => btn.addEventListener('click', () => {
      state.drawTool = btn.dataset.drawTool;
      $$('[data-draw-tool]').forEach((b) => b.classList.toggle('is-active', b === btn));
      const dc = $('#lbDrawCanvas');
      if (dc && state.activeTab === 'draw') {
        dc.classList.toggle('is-active', state.drawTool !== 'eyedropper');
        dc.classList.toggle('is-eyedropper', state.drawTool === 'eyedropper');
      }
    }));
    $('#lbDrawSize')?.addEventListener('input', (e) => {
      state.drawSize = Number(e.target.value);
      const v = $('#lbDrawSizeVal'); if (v) v.textContent = `${state.drawSize} px`;
    });
    $('#lbDrawOpacity')?.addEventListener('input', (e) => {
      state.drawOpacity = Number(e.target.value);
      const v = $('#lbDrawOpacityVal'); if (v) v.textContent = `%${state.drawOpacity}`;
    });
    $('#lbDrawFillToggle')?.addEventListener('click', (e) => {
      state.drawFill = !state.drawFill;
      e.currentTarget.classList.toggle('is-active', state.drawFill);
      e.currentTarget.setAttribute('aria-pressed', String(state.drawFill));
    });
    $$('[data-draw-color]').forEach((btn) => btn.addEventListener('click', () => {
      state.drawColor = btn.dataset.drawColor;
      const p = $('#lbDrawColor'); if (p) p.value = state.drawColor;
      $$('[data-draw-color]').forEach((b) => b.classList.toggle('is-active', b === btn));
    }));
    $('#lbDrawColor')?.addEventListener('input', (e) => {
      state.drawColor = e.target.value;
      $$('[data-draw-color]').forEach((b) => b.classList.remove('is-active'));
    });
    $('#lbDrawUndo')?.addEventListener('click', () => {
      if(!state.activeStroke && state.drawStrokes.length) changeDraft(false);
    });
    $('#lbDrawClear')?.addEventListener('click', () => {
      if(state.activeStroke || !state.drawStrokes.length) return;
      state.draftUndo.push({clear:state.drawStrokes});
      state.draftRedo=[];
      state.drawStrokes=[];
      strokeLayerDirty=true;
      redrawStrokes();
      updateHistoryButtons();
    });
    $('#lbDrawApply')?.addEventListener('click', bakeDrawingToBase);

    // Drawing Canvas Pointer Events
    const drawCanvas = $('#lbDrawCanvas');
    drawCanvas?.addEventListener('pointerdown', (e) => {
      if (state.activeTab !== 'draw' || state.activeStroke || e.button!==0 || !e.isPrimary) return;
      e.stopPropagation();
      const r = drawCanvas.getBoundingClientRect();
      const nx = clamp((e.clientX - r.left) / Math.max(1, r.width), 0, 1);
      const ny = clamp((e.clientY - r.top) / Math.max(1, r.height), 0, 1);

      if (state.drawTool === 'eyedropper') {
        const main = $('#lbMainCanvas');
        if (!main) return;
        const mctx = main.getContext('2d');
        const px = mctx.getImageData(
          clamp(Math.round(nx * main.width), 0, main.width - 1),
          clamp(Math.round(ny * main.height), 0, main.height - 1),
          1, 1
        ).data;
        const hex = rgbToHex(px[0], px[1], px[2]);
        state.drawColor = hex;
        state.text.color = hex;
        const dp = $('#lbDrawColor'); if (dp) dp.value = hex;
        const tp = $('#lbTextColor'); if (tp) tp.value = hex;
        const badge = $('#lbEyedropperBadge');
        if (badge) {
          badge.hidden = false;
          $('#lbEyedropperSwatch').style.background = hex;
          $('#lbEyedropperHex').textContent = hex.toUpperCase();
        }
        hooks.notify(`Renk seçildi: ${hex.toUpperCase()}`);
        return;
      }

      drawCanvas.setPointerCapture?.(e.pointerId);
      activeStrokeRef = null;
      state.activeStroke = {
        pointerId:e.pointerId,
        tool: state.drawTool,
        color: state.drawColor,
        size: state.drawSize,
        opacity: state.drawOpacity,
        fill: state.drawFill,
        points: [{ x: nx, y: ny }]
      };
      redrawStrokes(state.activeStroke);
    });

    function extendStroke(e) {
      if (state.activeStroke?.pointerId!==e.pointerId) return;
      const r = drawCanvas.getBoundingClientRect();
      const nx = clamp((e.clientX - r.left) / Math.max(1, r.width), 0, 1);
      const ny = clamp((e.clientY - r.top) / Math.max(1, r.height), 0, 1);
      const last=state.activeStroke.points.at(-1);
      if(nx===last.x && ny===last.y) return;
      if (['line', 'arrow', 'rect', 'ellipse'].includes(state.activeStroke.tool)) {
        state.activeStroke.points = [state.activeStroke.points[0], { x: nx, y: ny }];
      } else {
        state.activeStroke.points.push({ x: nx, y: ny });
      }
      redrawStrokes(state.activeStroke);
    }
    drawCanvas?.addEventListener('pointermove',extendStroke);
    const finishStroke = e => {
      if (state.activeStroke?.pointerId!==e.pointerId) return;
      const done=state.activeStroke;
      if(e.type==='pointerup') extendStroke(e);
      state.activeStroke=null;
      const first=done.points[0],last=done.points.at(-1);
      if(e.type!=='pointerup' || (['line','arrow','rect','ellipse'].includes(done.tool) &&
        first.x===last.x && first.y===last.y)){
        activeStrokeRef=null;
        redrawStrokes();
        return;
      }
      state.drawStrokes.push(done);
      state.draftUndo.push({stroke:done});
      state.draftRedo=[];
      updateHistoryButtons();
      // Yeni çizgiyi yalnızca önbellek katmanına ekle (tümünü yeniden çizmeden)
      if (!strokeLayerDirty && strokeLayer.width === drawCanvas.width && strokeLayer.height === drawCanvas.height) {
        renderSingleStroke(strokeLayer.getContext('2d'), done, done.tool === 'mosaic' ? activeStrokeRef : null, strokeLayer.width, strokeLayer.height);
      } else {
        strokeLayerDirty = true;
      }
      activeStrokeRef = null;
      redrawStrokes();
    };
    drawCanvas?.addEventListener('pointerup', finishStroke);
    drawCanvas?.addEventListener('pointercancel', finishStroke);
    drawCanvas?.addEventListener('lostpointercapture', finishStroke);

    // Typography Controls
    $('#lbTextInput')?.addEventListener('input', (e) => { state.text.value = e.target.value; updateTextOverlay(); });
    $('#lbTextFont')?.addEventListener('change', (e) => { state.text.font = e.target.value; updateTextOverlay(); });
    $$('[data-lb-pos]').forEach((btn) => btn.addEventListener('click', () => {
      const pos = btn.dataset.lbPos;
      state.text.x = 0.5;
      state.text.y = pos === 'top' ? 0.14 : (pos === 'bottom' ? 0.86 : 0.5);
      $$('[data-lb-pos]').forEach((b) => b.classList.toggle('is-active', b === btn));
      updateTextOverlay();
    }));
    $$('[data-lb-align]').forEach((btn) => btn.addEventListener('click', () => {
      state.text.align = btn.dataset.lbAlign;
      $$('[data-lb-align]').forEach((b) => b.classList.toggle('is-active', b === btn));
      updateTextOverlay();
    }));
    $('#lbTextSize')?.addEventListener('input', (e) => {
      state.text.size = Number(e.target.value);
      const v = $('#lbTextSizeVal'); if (v) v.textContent = `${state.text.size} px`;
      updateTextOverlay();
    });
    $('#lbTextRot')?.addEventListener('input', (e) => {
      state.text.rotation = Number(e.target.value);
      const v = $('#lbTextRotVal'); if (v) v.textContent = `${state.text.rotation}°`;
      updateTextOverlay();
    });
    $('#lbTextSpacing')?.addEventListener('input', (e) => {
      state.text.letterSpacing = Number(e.target.value);
      const v = $('#lbTextSpacingVal'); if (v) v.textContent = `${state.text.letterSpacing} px`;
      updateTextOverlay();
    });
    $('#lbTextOpacity')?.addEventListener('input', (e) => {
      state.text.opacity = Number(e.target.value);
      const v = $('#lbTextOpacityVal'); if (v) v.textContent = `%${state.text.opacity}`;
      updateTextOverlay();
    });
    $$('[data-lb-color]').forEach((btn) => btn.addEventListener('click', () => {
      state.text.color = btn.dataset.lbColor;
      const p = $('#lbTextColor'); if (p) p.value = state.text.color;
      $$('[data-lb-color]').forEach((b) => b.classList.toggle('is-active', b === btn));
      updateTextOverlay();
    }));
    $('#lbTextColor')?.addEventListener('input', (e) => {
      state.text.color = e.target.value;
      $$('[data-lb-color]').forEach((b) => b.classList.remove('is-active'));
      updateTextOverlay();
    });
    const bindTextToggle = (id, key) => {
      $(`#${id}`)?.addEventListener('click', (e) => {
        state.text[key] = !state.text[key];
        e.currentTarget.classList.toggle('is-active', state.text[key]);
        e.currentTarget.setAttribute('aria-pressed', String(state.text[key]));
        updateTextOverlay();
      });
    };
    bindTextToggle('lbTextBgToggle', 'bg');
    bindTextToggle('lbTextBoldToggle', 'bold');
    bindTextToggle('lbTextItalicToggle', 'italic');
    bindTextToggle('lbTextShadowToggle', 'shadow');
    bindTextToggle('lbTextStrokeToggle', 'stroke');
    $('#lbTextApply')?.addEventListener('click', bakeTextToBase);

    // Drag Text & Sticker Overlays directly on Stage
    const wireDraggableOverlay = (elId, targetObj, updater) => {
      const el = $(`#${elId}`);
      if (!el) return;
      let dragging = false;
      el.addEventListener('pointerdown', (e) => {
        e.stopPropagation();
        dragging = true;
        el.setPointerCapture?.(e.pointerId);
      });
      window.addEventListener('pointermove', (e) => {
        if (!dragging) return;
        const main = $('#lbMainCanvas');
        if (!main) return;
        const imgR = main.getBoundingClientRect();
        targetObj.x = clamp((e.clientX - imgR.left) / Math.max(1, imgR.width), 0.04, 0.96);
        targetObj.y = clamp((e.clientY - imgR.top) / Math.max(1, imgR.height), 0.04, 0.96);
        updater();
      });
      window.addEventListener('pointerup', () => { dragging = false; });
      window.addEventListener('pointercancel', () => { dragging = false; });
      window.addEventListener('blur', () => { dragging = false; });
    };
    wireDraggableOverlay('lbTextDragOverlay', state.text, updateTextOverlay);
    wireDraggableOverlay('lbStickerDragOverlay', state.sticker, updateStickerOverlay);

    // Sticker Sliders & Apply
    $('#lbStickerSize')?.addEventListener('input', (e) => {
      state.sticker.size = Number(e.target.value);
      const v = $('#lbStickerSizeVal'); if (v) v.textContent = `${state.sticker.size} px`;
      updateStickerOverlay();
    });
    $('#lbStickerRot')?.addEventListener('input', (e) => {
      state.sticker.rotation = Number(e.target.value);
      const v = $('#lbStickerRotVal'); if (v) v.textContent = `${state.sticker.rotation}°`;
      updateStickerOverlay();
    });
    $('#lbStickerOpacity')?.addEventListener('input', (e) => {
      state.sticker.opacity = Number(e.target.value);
      const v = $('#lbStickerOpacityVal'); if (v) v.textContent = `%${state.sticker.opacity}`;
      updateStickerOverlay();
    });
    $('#lbStickerApply')?.addEventListener('click', bakeStickerToBase);

    // Watermark Controls & Apply
    $('#lbWatermarkInput')?.addEventListener('input', (e) => { state.watermark.text = e.target.value; updateWatermarkOverlay(); });
    $$('[data-wm-mode]').forEach((btn) => btn.addEventListener('click', () => {
      state.watermark.mode = btn.dataset.wmMode;
      $$('[data-wm-mode]').forEach((b) => b.classList.toggle('is-active', b === btn));
      updateWatermarkOverlay();
    }));
    $('#lbWmSize')?.addEventListener('input', (e) => {
      state.watermark.size = Number(e.target.value);
      const v = $('#lbWmSizeVal'); if (v) v.textContent = `${state.watermark.size} px`;
      updateWatermarkOverlay();
    });
    $('#lbWmOpacity')?.addEventListener('input', (e) => {
      state.watermark.opacity = Number(e.target.value);
      const v = $('#lbWmOpacityVal'); if (v) v.textContent = `%${state.watermark.opacity}`;
      updateWatermarkOverlay();
    });
    $('#lbWmColor')?.addEventListener('input', (e) => { state.watermark.color = e.target.value; updateWatermarkOverlay(); });
    $('#lbWatermarkApply')?.addEventListener('click', bakeWatermarkToBase);

    // Format & Quality & Export Actions
    $$('[data-lb-fmt]').forEach((btn) => btn.addEventListener('click', () => {
      state.format = btn.dataset.lbFmt;
      $$('[data-lb-fmt]').forEach((b) => b.classList.toggle('is-active', b === btn));
      const qWrap = $('#lbQualityWrap');
      if (qWrap) qWrap.hidden = state.format === 'png';
      const fEl = $('#lbInfoFmt'); if (fEl) fEl.textContent = state.format.toUpperCase();
    }));
    $('#lbQualitySlider')?.addEventListener('input', (e) => {
      state.quality = Number(e.target.value);
      const v = $('#lbQualityVal'); if (v) v.textContent = `%${state.quality}`;
    });

    $('#lbCopyImg')?.addEventListener('click', async () => {
      try {
        const dataUrl = exportFullDataUrl('png');
        const res = await fetch(dataUrl);
        const blob = await res.blob();
        await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
        hooks.notify('Görsel panoya kopyalandı.');
      } catch {
        hooks.notify('Görsel kopyalanamadı.');
      }
    });

    $('#lbSaveGalleryBtn')?.addEventListener('click', async () => {
      if (!hooks.saveToPersistentGallery) return;
      try {
        const dataUrl = exportFullDataUrl('png');
        const entry = hooks.getGallery()[state.index];
        await hooks.saveToPersistentGallery({
          dataUrl,
          prompt: `${entry?.prompt || 'Düzenlenmiş Görsel'} (Stüdyo)`,
          model: 'Fotoğraf Stüdyosu'
        });
        hooks.notify('Düzenlenmiş görsel kalıcı galeriye eklendi.');
      } catch {
        hooks.notify('Galeriye kaydedilemedi.');
      }
    });

    $('#imgLightboxSave')?.addEventListener('click', async () => {
      if (!window.desktopAI?.saveImage) return;
      try {
        const dataUrl = exportFullDataUrl(state.format);
        const ext = state.format === 'jpeg' ? 'jpg' : state.format;
        const r = await window.desktopAI.saveImage(dataUrl, `yks-studio-${Date.now()}.${ext}`);
        if (r?.ok) hooks.notify(`Görsel ${state.format.toUpperCase()} olarak kaydedildi.`);
      } catch {
        hooks.notify('Görsel kaydedilemedi.');
      }
    });

    // Wheel Zoom & Stage Panning
    let panning = false, startX = 0, startY = 0;
    stage?.addEventListener('wheel', (e) => {
      if (!isOpen()) return;
      e.preventDefault();
      const delta = e.deltaY < 0 ? 0.15 : -0.15;
      state.zoom = clamp(+(state.zoom + delta).toFixed(2), 0.25, 5);
      if (state.zoom <= 1) { state.panX = 0; state.panY = 0; }
      updateZoomTransform();
    }, { passive: false });

    $('#lbImgWrap')?.addEventListener('pointerdown', (e) => {
      if (state.cropping || state.activeTab === 'draw' || state.zoom <= 1) return;
      panning = true;
      startX = e.clientX - state.panX;
      startY = e.clientY - state.panY;
      $('#lbImgWrap').classList.add('is-dragging');
      $('#lbImgWrap').setPointerCapture?.(e.pointerId);
    });
    window.addEventListener('pointermove', (e) => {
      if (!panning) return;
      state.panX = e.clientX - startX;
      state.panY = e.clientY - startY;
      updateZoomTransform();
    });
    const stopPan = () => {
      if (!panning) return;
      panning = false;
      $('#lbImgWrap')?.classList.remove('is-dragging');
    };
    window.addEventListener('pointerup', stopPan);
    window.addEventListener('pointercancel', stopPan);
    window.addEventListener('blur', stopPan);

    // Resize listener for overlay alignment
    window.addEventListener('resize', () => {
      if (!isOpen()) return;
      if (state.activeTab === 'text') updateTextOverlay();
      if (state.activeTab === 'decorate') updateStickerOverlay();
      if (state.cropping) renderCropBox();
    });

    // Keyboard Shortcuts
    document.addEventListener('keydown', (e) => {
      if (!isOpen() || e.isComposing) return;
      const tag = (document.activeElement?.tagName || '').toLowerCase();
      const typing = tag === 'input' || tag === 'textarea' || tag === 'select';

      if ((e.ctrlKey || e.metaKey) && !typing) {
        const k = e.key.toLowerCase();
        if (k==='z' || k==='y') {
          e.preventDefault();
          stepHistory(k==='y'||e.shiftKey);
          return;
        }
      }

      if (e.key === 'Escape') {
        if (state.cropping) { exitCrop(); return; }
        close();
        return;
      }

      if (typing) return;
      if (e.key === 'ArrowLeft' && state.index > 0) { loadAtGalleryIndex(state.index - 1); return; }
      if (e.key === 'ArrowRight' && state.index < hooks.getGallery().length - 1) { loadAtGalleryIndex(state.index + 1); return; }
      if (e.key === '+' || e.key === '=') { state.zoom = Math.min(5, +(state.zoom + 0.25).toFixed(2)); updateZoomTransform(); return; }
      if (e.key === '-') { state.zoom = Math.max(0.25, +(state.zoom - 0.25).toFixed(2)); if (state.zoom <= 1) { state.panX = 0; state.panY = 0; } updateZoomTransform(); return; }
      if (e.key === '0') { state.zoom = 1; state.panX = 0; state.panY = 0; updateZoomTransform(); return; }
    });
  }

  window.PhotoStudio = {
    init(cb) {
      hooks = { ...hooks, ...cb };
      wireStudioEvents();
    },
    open,
    openLocalFile,
    close,
    isOpen
  };
})();
