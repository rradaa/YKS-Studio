// One transparent output per window. All islands share one scene texture.
// 4-stop progressive Dual-Kawase optical blur pyramid runs ONLY when pixels
// or blur settings change (0.00ms on scroll and envShift frames).
// Single instanced draw call rasterizes only the clipped island rectangles.
(() => {
  const fullscreenVS = `#version 300 es
    out vec2 vUv;
    void main(){
      vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
      vUv = p;
      gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
    }`;

  // Dual-Kawase downsample (5-tap weighted tent) + optional BGRA swizzle on level 0.
  const kawaseDownFS = `#version 300 es
    precision highp float;
    uniform sampler2D src;
    uniform vec2 halfTexel;
    uniform float bgra;
    in vec2 vUv;
    out vec4 frag;
    vec4 fetch(vec2 uv){
      vec4 c = texture(src, uv);
      if (bgra > 0.5) c.rgb = c.bgr;
      return c;
    }
    void main(){
      vec2 d = halfTexel;
      vec4 sum = fetch(vUv) * 4.0;
      sum += fetch(vUv - d);
      sum += fetch(vUv + d);
      sum += fetch(vUv + vec2(d.x, -d.y));
      sum += fetch(vUv + vec2(-d.x, d.y));
      frag = sum * 0.125;
    }`;

  // Dual-Kawase upsample (8-tap tent filter for buttery artifact-free satin frost).
  const kawaseUpFS = `#version 300 es
    precision highp float;
    uniform sampler2D src;
    uniform vec2 halfTexel;
    in vec2 vUv;
    out vec4 frag;
    void main(){
      vec2 d = halfTexel;
      vec4 sum = vec4(0.0);
      sum += texture(src, vUv + vec2(-d.x * 2.0, 0.0));
      sum += texture(src, vUv + vec2(-d.x,  d.y)) * 2.0;
      sum += texture(src, vUv + vec2(0.0,   d.y * 2.0));
      sum += texture(src, vUv + vec2( d.x,  d.y)) * 2.0;
      sum += texture(src, vUv + vec2( d.x * 2.0, 0.0));
      sum += texture(src, vUv + vec2( d.x, -d.y)) * 2.0;
      sum += texture(src, vUv + vec2(0.0,  -d.y * 2.0));
      sum += texture(src, vUv + vec2(-d.x, -d.y)) * 2.0;
      frag = sum * (1.0 / 12.0);
    }`;

  const vertex = `#version 300 es
    layout(location=0) in vec4 aBox;
    layout(location=1) in vec4 aClip;
    layout(location=2) in vec3 aMeta;
    uniform vec2 invSize;
    out vec2 vPos;
    flat out vec4 vBox;
    flat out vec3 vMeta;
    void main(){
      vec2 corner = vec2(gl_VertexID & 1, (gl_VertexID >> 1) & 1);
      vec2 minP = max(aBox.xy, aClip.xy);
      vec2 maxP = min(aBox.xy + aBox.zw, aClip.zw);
      vec2 p = mix(minP, maxP, corner);
      vPos = p;
      vBox = aBox;
      vMeta = aMeta;
      gl_Position = vec4(p.x * invSize.x * 2.0 - 1.0, 1.0 - p.y * invSize.y * 2.0, 0.0, 1.0);
    }`;

  const fragment = `#version 300 es
    precision highp float;
    uniform sampler2D uEnvSharp;
    uniform sampler2D uEnvFocus1;
    uniform sampler2D uEnvFocus2;
    uniform sampler2D uEnvFocus3;
    uniform vec2 invSize, scale, envShift;
    uniform float theme, bgra, preSwizzled, envMix;
    uniform vec4 optics;
    in vec2 vPos;
    flat in vec4 vBox;
    flat in vec3 vMeta;
    out vec4 pixel;

    const vec3 LUMA = vec3(0.2126, 0.7152, 0.0722);
    const vec3 BASE_SLATE = vec3(0.078, 0.082, 0.092);

    vec3 unpackSharp(vec4 c){
      if (theme >= 0.0) {
        return bgra > 0.5 ? c.bgr : c.rgb;
      }
      return c.rgb * c.a + vec3(0.057, 0.064, 0.092) * (1.0 - c.a);
    }

    vec3 unpackBlur(vec4 c){
      if (theme >= 0.0) {
        return (bgra > 0.5 && preSwizzled < 0.5) ? c.bgr : c.rgb;
      }
      return c.rgb * c.a + vec3(0.057, 0.064, 0.092) * (1.0 - c.a);
    }

    vec2 toUv(vec2 p){
      return clamp((p + envShift) * invSize, vec2(0.001), vec2(0.999));
    }

    vec3 sampleSharp(vec2 p){
      if (theme >= 0.0 && envMix <= 0.0) return BASE_SLATE;
      return unpackSharp(texture(uEnvSharp, toUv(p)));
    }

    vec3 sampleFocus1(vec2 p){
      if (theme >= 0.0 && envMix <= 0.0) return BASE_SLATE;
      return unpackBlur(texture(uEnvFocus1, toUv(p)));
    }

    vec3 sampleFocus2(vec2 p){
      if (theme >= 0.0 && envMix <= 0.0) return BASE_SLATE;
      return unpackBlur(texture(uEnvFocus2, toUv(p)));
    }

    vec3 sampleFocus3(vec2 p){
      if (theme >= 0.0 && envMix <= 0.0) return BASE_SLATE;
      return unpackBlur(texture(uEnvFocus3, toUv(p)));
    }

    // Continuous 4-stop rack-focus across Sharp -> Focus1 (~2px) -> Focus2 (~7px) -> Focus3 (~16px+).
    // Linear segment blending across logarithmic blur radii avoids flat plateaus and needs <= 2 fetches.
    vec3 sampleOptical(vec2 p, float focus){
      if (theme >= 0.0 && envMix <= 0.0) return BASE_SLATE;
      if (focus <= 0.002) return sampleSharp(p);
      vec2 uv = toUv(p);
      if (focus < 0.34) {
        return mix(
          unpackSharp(texture(uEnvSharp, uv)),
          unpackBlur(texture(uEnvFocus1, uv)),
          focus * (1.0 / 0.34)
        );
      }
      if (focus < 0.68) {
        return mix(
          unpackBlur(texture(uEnvFocus1, uv)),
          unpackBlur(texture(uEnvFocus2, uv)),
          (focus - 0.34) * (1.0 / 0.34)
        );
      }
      return mix(
        unpackBlur(texture(uEnvFocus2, uv)),
        unpackBlur(texture(uEnvFocus3, uv)),
        (focus - 0.68) * (1.0 / 0.32)
      );
    }

    vec3 liftVibrancy(vec3 col, float sat){
      float l = dot(col, LUMA);
      return max(vec3(0.0), mix(vec3(l), col, sat));
    }

    void main(){
      vec2 p = vPos;
      vec4 box = vBox;
      float radius = vMeta.x;
      float light = vMeta.y;
      vec2 halfSize = box.zw * 0.5;
      vec2 local = p - box.xy - halfSize;
      vec2 q = abs(local) - halfSize + radius;
      vec2 corner = max(q, 0.0);
      float d = radius - length(corner) - min(max(q.x, q.y), 0.0);
      if (d < 0.0) discard;

      // Exact C^infinity hyperbolic meniscus slope: sinh(local/lam) / sinh(halfSize/lam).
      // Identically (0,0) at the card centre, (+/-1) at walls, monotonic with ZERO midline kink or 45-deg ridge!
      float minHalf = max(1.0, min(halfSize.x, halfSize.y));
      vec2 lam = clamp(halfSize * 0.42, vec2(6.0), vec2(56.0));
      vec2 ePos = exp((local - halfSize) / lam);
      vec2 eNeg = exp((-local - halfSize) / lam);
      vec2 denom = max(vec2(1e-4), vec2(1.0) - exp(-2.0 * halfSize / lam));
      vec2 cushionGrad = (ePos - eNeg) / denom;
      float cushionMag = clamp(length(cushionGrad) * 0.82, 0.0, 1.0);

      // Outer rounded-corner surface-tension normal blended seamlessly into cushionGrad:
      vec2 rimVec = sign(local) * corner + cushionGrad * max(1.5, min(radius, minHalf) * 0.30);
      float rimLen = length(rimVec);
      vec2 normal = rimLen > 1e-4 ? (rimVec / rimLen) : vec2(0.0);
      // Smoothly zero outer rim terms right at the geometric centre of tiny circular buttons:
      float rimCenter = rimLen / sqrt(rimLen * rimLen + 0.35);

      // Scale 1: Outer convex surface-tension bevel; Scale 2: Wide analytic hyperbolic cushion
      float shoulderW = clamp(min(radius * 0.96, minHalf * 0.54), 5.0, 22.0);
      float fieldW = clamp(minHalf * 0.78, 12.0, 92.0);
      float u1 = d / shoulderW;
      float mRim = (exp(-u1 * 1.52) / (1.0 + 0.30 * u1 * u1)) * rimCenter;
      float mField = exp(-d / fieldW) * cushionMag;

      // Snell's law on the outer meniscus shoulder + smooth hyperbolic cushion flow across the body:
      float sinI = 0.985 * pow(clamp(mRim, 0.0, 1.0), 1.12);
      float cosI = sqrt(max(0.001, 1.0 - sinI * sinI));
      float sinT = sinI / 1.52;
      float cosT = sqrt(max(0.001, 1.0 - sinT * sinT));
      float slope = (sinI * cosT - cosI * sinT) / max(0.001, cosI * cosT + sinI * sinT);

      float cushionSpan = clamp(minHalf * 0.16, 2.0, 15.0);
      vec2 offset = (normal * (shoulderW * 1.90 * slope) + cushionGrad * (cushionSpan * (0.35 + 0.65 * exp(-d / fieldW)))) * optics.y;
      vec2 zoom = theme < 0.0 ? vec2(0.032, 0.078) : min(vec2(0.052), vec2(6.5) / max(halfSize, vec2(1.0)));
      vec2 uv = p - local * zoom * optics.y - offset;

      // Toolbar needs alpha coverage; main theme source is opaque.
      float coverage = theme < 0.0 ? texture(uEnvFocus1, toUv(p)).a : 1.0;

      // Continuous rack-focus: crystal-sharp lip -> gentle lens defocus -> deep satin frost.
      float faceBlur = theme < 0.0 ? (0.58 + 0.42 * (1.0 - coverage)) : 0.96;
      float lipClear = exp(-d / max(4.2, shoulderW * 0.46)) * rimCenter;
      float opticalClarity = clamp(0.68 * lipClear + 0.32 * mField, 0.0, 1.0);
      float focus = optics.x <= 0.001 ? 0.0 : clamp((1.0 - opticalClarity) * faceBlur * min(1.12, 0.35 + 0.65 * optics.x), 0.0, 1.0);

      vec3 ray = sampleOptical(uv, focus);
      vec3 ambient = sampleFocus3(p);

      // Subpixel-gated continuous 5-band spectral chromatic dispersion:
      vec2 disp = offset * (0.064 + 0.105 * mRim) * optics.z;
      if (optics.z > 0.005 && (theme < 0.0 || envMix > 0.0) && dot(disp * scale, disp * scale) > 0.025) {
        float dispFocus = focus * 0.86;
        vec3 c0 = sampleOptical(uv + disp,        dispFocus);
        vec3 c1 = sampleOptical(uv + disp * 0.5,  dispFocus);
        vec3 c2 = ray;
        vec3 c3 = sampleOptical(uv - disp * 0.5,  dispFocus);
        vec3 c4 = sampleOptical(uv - disp,        dispFocus);
        ray = vec3(
          c0.r * 0.45 + c1.r * 0.35 + c2.r * 0.20,
          c1.g * 0.30 + c2.g * 0.40 + c3.g * 0.30,
          c2.b * 0.20 + c3.b * 0.35 + c4.b * 0.45
        );
      }

      float fresnel = (0.043 + 0.957 * pow(1.0 - cosI, 4.2)) * rimCenter;
      float rimEnergy = max(mRim, mField * 0.32);
      vec3 bounce = ambient;
      float gloss = 0.0;
      float caustic = 0.0;

      if (rimEnergy > 0.015) {
        vec2 tangent = vec2(-normal.y, normal.x);
        vec2 returnPoint = p - normal * (shoulderW * (1.02 + 0.72 * sinI) - min(d, shoulderW));
        vec3 primary = sampleSharp(returnPoint);
        vec3 left = sampleFocus1(returnPoint + tangent * 10.0);
        vec3 right = sampleFocus1(returnPoint - tangent * 10.0);
        vec3 second = sampleFocus2(p - normal * (shoulderW * 0.55) - tangent * 5.0);

        vec3 envCone = sqrt(max(vec3(0.0),
          0.46 * primary * primary +
          0.19 * (left * left + right * right) +
          0.16 * second * second
        ));
        float coneBlend = smoothstep(0.015, 0.14, rimEnergy);
        bounce = mix(ambient, envCone, coneBlend);

        float contrast = length(primary - ambient) + 0.34 * length(left - right);
        float keyLobe = pow(max(0.0, dot(normal, vec2(-0.58, -0.814))), 5.2);
        float fillLobe = 0.65 * pow(max(0.0, dot(normal, vec2(0.76, 0.65))), 7.5);
        float envSpark = 0.50 * smoothstep(0.08, 0.82, contrast);
        gloss = optics.w * ((keyLobe + fillLobe) * (0.28 + 0.58 * length(bounce)) + envSpark) * coneBlend;
        caustic = exp(-pow((d - shoulderW * 0.34) / max(3.2, shoulderW * 0.30), 2.0)) * smoothstep(0.06, 0.60, contrast) * coneBlend;
      }

      float edge = exp(-d * 1.80);
      float inner = exp(-pow((d - 2.8) / 3.0, 2.0));
      float wideSheen = clamp(0.55 * mRim + 0.45 * mField, 0.0, 1.0);

      float satLift = mix(1.08, 1.22, wideSheen);
      ray = liftVibrancy(ray, satLift);
      ambient = liftVibrancy(ambient, 1.08);
      bounce = liftVibrancy(bounce, 1.16);

      float brightness = dot(ray, LUMA);
      vec3 color = mix(ray, ambient, 0.08 * (1.0 - wideSheen));

      if (theme >= 0.0) {
        // Smooth continuous veil: lifts cleanly at the outer 4-6px crystal lip and gently
        // tapers across the hyperbolic cushion without leaving a bright 20px border ring.
        float minDim = min(box.z, box.w);
        float smallCtrl = 1.0 - smoothstep(22.0, 58.0, minDim);
        float veilClear = clamp(0.74 * lipClear + 0.22 * mField, 0.0, 1.0);
        float interior = 1.0 - veilClear;
        float bright = smoothstep(0.22, 0.86, brightness);
        float tintStrength = mix(0.42 + 0.30 * bright, 0.55 + 0.24 * bright, smallCtrl);
        float tintMask = max(interior * (1.0 - envMix * 0.36), smallCtrl * bright * 0.84);
        color = mix(color, mix(color, BASE_SLATE, tintStrength), tintMask);

        float paperGuard = (1.0 - light) * (0.15 + 0.50 * bright);
        float bevelRelax = mix(0.64, 0.18, smallCtrl * bright);
        color *= 1.0 - paperGuard * (1.0 - bevelRelax * lipClear);

        color = mix(BASE_SLATE * (1.0 + 0.10 * wideSheen), color, mix(envMix, 1.0, min(1.0, envMix * 1.55) * wideSheen));
      } else {
        color *= 1.0 - (1.0 - light) * (0.06 + 0.38 * smoothstep(0.28, 0.94, brightness)) * (1.0 - 0.64 * wideSheen);
        color = mix(color, mix(color, vec3(0.975, 0.985, 1.0), 0.28), light * (1.0 - wideSheen));
      }

      float rimScale = theme >= 0.0 ? mix(0.58, 1.0, smoothstep(26.0, 72.0, min(box.z, box.w))) : 1.0;
      float brightDamp = 1.0 - smoothstep(0.32, 0.92, brightness) * 0.65;

      color = mix(color, bounce, clamp((0.30 * fresnel + 0.07 * mField) * rimScale, 0.0, 0.52));
      color += (ambient * (0.024 + 0.040 * wideSheen) + vec3(0.011, 0.015, 0.022)) * (1.0 - light * 0.90);
      color *= 1.0 - (0.16 * inner) * (0.60 + 0.40 * rimScale);
      color += (bounce * 0.11 + vec3(0.042, 0.052, 0.072)) * caustic * optics.w * rimScale * brightDamp;
      color += bounce * (0.032 + 0.10 * gloss) * wideSheen * rimScale * brightDamp;
      color += (theme < 0.0 ? vec3(0.09, 0.11, 0.15) : vec3(0.075, 0.085, 0.105)) * gloss * wideSheen * brightDamp * rimScale;

      vec3 lipTint = theme < 0.0 ? vec3(0.93, 0.975, 1.0) : vec3(0.95, 0.975, 1.0);
      color += lipTint * (edge * (0.19 + 0.52 * gloss) * mix(1.0, 0.58, smoothstep(0.45, 0.95, brightness)) + gloss * 0.04 * wideSheen * brightDamp) * rimScale;

      float alpha = smoothstep(0.0, 0.95 / max(scale.x, 0.5), d);
      alpha *= 1.0 - (1.0 - coverage) * 0.46 * (1.0 - edge);

      if (theme >= 0.0) {
        float rimPresence = clamp(0.62 * mRim + 0.38 * mField + edge, 0.0, 1.0);
        alpha *= mix(theme, 1.0, rimPresence * 0.88);
      }
      alpha *= clamp(vMeta.z, 0.0, 1.0);

      pixel = vec4(clamp(color, 0.0, 1.0) * alpha, alpha);
    }`;

  // 11 floats per instance: box(4), clip(4), meta(radius, light, opacity)
  const FLOATS_PER_INSTANCE = 11;
  const STRIDE = FLOATS_PER_INSTANCE * 4;

  window.createStudioGlass = (source, refresh) => {
    const canvas = document.createElement('canvas');
    const gl = canvas.getContext('webgl2', { antialias: false, depth: false, stencil: false });
    if (!gl) return null;

    function compile(type, src) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
        gl.deleteShader(s);
        return null;
      }
      return s;
    }

    function linkProgram(vsSrc, fsSrc) {
      const vs = compile(gl.VERTEX_SHADER, vsSrc);
      const fs = compile(gl.FRAGMENT_SHADER, fsSrc);
      if (!vs || !fs) {
        if (vs) gl.deleteShader(vs);
        if (fs) gl.deleteShader(fs);
        return null;
      }
      const p = gl.createProgram();
      gl.attachShader(p, vs);
      gl.attachShader(p, fs);
      gl.linkProgram(p);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
        gl.deleteProgram(p);
        return null;
      }
      return p;
    }

    let program, downProg, upProg;
    let uniform, downUniform, upUniform;
    let envTex, emptyVao, vao, instanceBuf, bufCapacity = 0;
    let texWidth = 0, texHeight = 0;
    let pyramid = null;
    let instanceData = new Float32Array(64 * FLOATS_PER_INSTANCE);

    function createTarget(w, h) {
      const tex = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      const fbo = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
      return { tex, fbo, w, h };
    }

    function destroyPyramid() {
      if (!pyramid) return;
      for (const lvl of pyramid.all) {
        gl.deleteFramebuffer(lvl.fbo);
        gl.deleteTexture(lvl.tex);
      }
      pyramid = null;
    }

    function ensurePyramid(w, h) {
      const w1 = Math.max(1, Math.ceil(w / 2)), h1 = Math.max(1, Math.ceil(h / 2));
      const w2 = Math.max(1, Math.ceil(w1 / 2)), h2 = Math.max(1, Math.ceil(h1 / 2));
      const w3 = Math.max(1, Math.ceil(w2 / 2)), h3 = Math.max(1, Math.ceil(h2 / 2));
      if (pyramid && pyramid.srcW === w && pyramid.srcH === h) return pyramid;
      destroyPyramid();
      const d1 = createTarget(w1, h1);
      const d2 = createTarget(w2, h2);
      const d3 = createTarget(w3, h3);
      const s1 = createTarget(w1, h1);
      const u2 = createTarget(w2, h2);
      const u1 = createTarget(w1, h1);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      pyramid = { srcW: w, srcH: h, d1, d2, d3, s1, u2, u1, all: [d1, d2, d3, s1, u2, u1] };
      return pyramid;
    }

    function runBlurPyramid(srcW, srcH, bgra, kSpread) {
      if (srcW < 4 || srcH < 4) return false;
      const pyr = ensurePyramid(srcW, srcH);
      gl.bindVertexArray(emptyVao);
      gl.activeTexture(gl.TEXTURE0);

      // Downsample 3 levels: src -> d1 (~2px) -> d2 -> d3
      gl.useProgram(downProg);
      gl.uniform1i(downUniform.src, 0);

      gl.bindFramebuffer(gl.FRAMEBUFFER, pyr.d1.fbo);
      gl.viewport(0, 0, pyr.d1.w, pyr.d1.h);
      gl.bindTexture(gl.TEXTURE_2D, envTex);
      gl.uniform2f(downUniform.halfTexel, (0.65 * kSpread) / srcW, (0.65 * kSpread) / srcH);
      gl.uniform1f(downUniform.bgra, bgra ? 1.0 : 0.0);
      gl.drawArrays(gl.TRIANGLES, 0, 3);

      gl.bindFramebuffer(gl.FRAMEBUFFER, pyr.d2.fbo);
      gl.viewport(0, 0, pyr.d2.w, pyr.d2.h);
      gl.bindTexture(gl.TEXTURE_2D, pyr.d1.tex);
      gl.uniform2f(downUniform.halfTexel, (0.75 * kSpread) / pyr.d1.w, (0.75 * kSpread) / pyr.d1.h);
      gl.uniform1f(downUniform.bgra, 0.0);
      gl.drawArrays(gl.TRIANGLES, 0, 3);

      gl.bindFramebuffer(gl.FRAMEBUFFER, pyr.d3.fbo);
      gl.viewport(0, 0, pyr.d3.w, pyr.d3.h);
      gl.bindTexture(gl.TEXTURE_2D, pyr.d2.tex);
      gl.uniform2f(downUniform.halfTexel, (0.85 * kSpread) / pyr.d2.w, (0.85 * kSpread) / pyr.d2.h);
      gl.drawArrays(gl.TRIANGLES, 0, 3);

      // Upsample progressive stops:
      // s1 = d2 -> 1/2 (~6.8px medium satin), u1 = d3 -> u2 -> 1/2 (~16px+ deep velvet frost)
      gl.useProgram(upProg);
      gl.uniform1i(upUniform.src, 0);

      gl.bindFramebuffer(gl.FRAMEBUFFER, pyr.s1.fbo);
      gl.viewport(0, 0, pyr.s1.w, pyr.s1.h);
      gl.bindTexture(gl.TEXTURE_2D, pyr.d2.tex);
      gl.uniform2f(upUniform.halfTexel, (0.65 * kSpread) / pyr.d2.w, (0.65 * kSpread) / pyr.d2.h);
      gl.drawArrays(gl.TRIANGLES, 0, 3);

      gl.bindFramebuffer(gl.FRAMEBUFFER, pyr.u2.fbo);
      gl.viewport(0, 0, pyr.u2.w, pyr.u2.h);
      gl.bindTexture(gl.TEXTURE_2D, pyr.d3.tex);
      gl.uniform2f(upUniform.halfTexel, (0.75 * kSpread) / pyr.d3.w, (0.75 * kSpread) / pyr.d3.h);
      gl.drawArrays(gl.TRIANGLES, 0, 3);

      gl.bindFramebuffer(gl.FRAMEBUFFER, pyr.u1.fbo);
      gl.viewport(0, 0, pyr.u1.w, pyr.u1.h);
      gl.bindTexture(gl.TEXTURE_2D, pyr.u2.tex);
      gl.uniform2f(upUniform.halfTexel, (0.75 * kSpread) / pyr.u2.w, (0.75 * kSpread) / pyr.u2.h);
      gl.drawArrays(gl.TRIANGLES, 0, 3);

      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      return true;
    }

    function init() {
      texWidth = texHeight = 0;
      bufCapacity = 0;
      pyramid = null;

      program = linkProgram(vertex, fragment);
      downProg = linkProgram(fullscreenVS, kawaseDownFS);
      upProg = linkProgram(fullscreenVS, kawaseUpFS);
      if (!program || !downProg || !upProg) return false;

      uniform = Object.fromEntries(
        ['uEnvSharp', 'uEnvFocus1', 'uEnvFocus2', 'uEnvFocus3', 'invSize', 'scale', 'envShift', 'optics', 'theme', 'bgra', 'preSwizzled', 'envMix']
          .map(k => [k, gl.getUniformLocation(program, k)])
      );
      downUniform = Object.fromEntries(['src', 'halfTexel', 'bgra'].map(k => [k, gl.getUniformLocation(downProg, k)]));
      upUniform = Object.fromEntries(['src', 'halfTexel'].map(k => [k, gl.getUniformLocation(upProg, k)]));

      envTex = gl.createTexture();
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, envTex);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);

      emptyVao = gl.createVertexArray();

      vao = gl.createVertexArray();
      gl.bindVertexArray(vao);
      instanceBuf = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, instanceBuf);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 4, gl.FLOAT, false, STRIDE, 0);
      gl.vertexAttribDivisor(0, 1);
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 4, gl.FLOAT, false, STRIDE, 16);
      gl.vertexAttribDivisor(1, 1);
      gl.enableVertexAttribArray(2);
      gl.vertexAttribPointer(2, 3, gl.FLOAT, false, STRIDE, 32);
      gl.vertexAttribDivisor(2, 1);
      gl.bindVertexArray(null);

      gl.useProgram(program);
      gl.uniform1i(uniform.uEnvSharp, 0);
      gl.uniform1i(uniform.uEnvFocus1, 1);
      gl.uniform1i(uniform.uEnvFocus2, 2);
      gl.uniform1i(uniform.uEnvFocus3, 3);
      return true;
    }

    let ready = init();
    if (!ready) return null;
    canvas.className = 'optic-output';
    canvas.setAttribute('aria-hidden', 'true');
    source.after(canvas);
    const host = source.parentElement;
    canvas.addEventListener('webglcontextlost', e => {
      e.preventDefault();
      ready = false;
      pyramid = null;
      host.classList.remove('glass-ready');
      refresh();
    });
    canvas.addEventListener('webglcontextrestored', () => { ready = init(); refresh(); });

    const solid1x1 = new Uint8Array([20, 21, 23, 255]);
    let hasPyramid = false;
    let lastBgra = false;
    let lastSpread = -1;

    function draw(bounds, islands, { theme = -1, upload = true, pixels = null, texW = 0, texH = 0, bgra = false, envMix = 1, shiftX = 0, shiftY = 0 } = {}) {
      if (!ready || gl.isContextLost()) return false;

      // Full native HiDPI rendering (up to 2x) so 1px glass rims and corners are razor sharp.
      const density = Math.min(2, devicePixelRatio || 1);
      const w = Math.max(1, Math.round(bounds.width * density));
      const h = Math.max(1, Math.round(bounds.height * density));
      if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
      const sx = w / bounds.width, sy = h / bounds.height;

      let uploaded = false;
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, envTex);

      if (theme >= 0 && envMix <= 0) {
        if (texWidth !== 1 || texHeight !== 1) {
          texWidth = 1; texHeight = 1;
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, solid1x1);
          hasPyramid = false;
        }
      } else if (pixels) {
        const allocate = texWidth !== texW || texHeight !== texH;
        if (allocate) {
          texWidth = texW; texHeight = texH;
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, texW, texH, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
        } else if (upload) {
          gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, texW, texH, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
        }
        uploaded = allocate || upload || (lastBgra !== !!bgra);
      } else if (source.width > 0 && source.height > 0) {
        const allocate = texWidth !== source.width || texHeight !== source.height;
        if (allocate) {
          texWidth = source.width; texHeight = source.height;
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
        } else if (upload) {
          gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, source);
        }
        uploaded = allocate || upload || (lastBgra !== !!bgra);
      }

      const { blur, bend, dispersion, shine } = window.studioOptics?.settings ?? { blur: 100, bend: 100, dispersion: 100, shine: 100 };
      const blurNorm = Math.max(0, blur / 100);
      const kSpread = Math.min(2.35, Math.max(0.35, 0.45 + 0.55 * blurNorm));

      // Run the 4-stop Dual-Kawase blur pyramid ONLY when source pixels or blur slider change.
      // Scroll & envShift frames reuse the cached pyramid at 0.00ms GPU cost.
      if (uploaded || (hasPyramid && Math.abs(kSpread - lastSpread) > 0.01)) {
        lastBgra = !!bgra;
        lastSpread = kSpread;
        hasPyramid = runBlurPyramid(texWidth, texHeight, lastBgra, kSpread);
      }

      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, w, h);
      gl.clear(gl.COLOR_BUFFER_BIT);

      const needFloats = islands.length * FLOATS_PER_INSTANCE;
      if (needFloats > instanceData.length) {
        let cap = instanceData.length;
        while (cap < needFloats) cap *= 2;
        instanceData = new Float32Array(cap);
      }
      const bl = bounds.left, bt = bounds.top, bw = bounds.width, bh = bounds.height;
      let count = 0;
      for (let i = 0; i < islands.length; i++) {
        const { b, radius, light, clip, opacity } = islands[i];
        const op = opacity === undefined ? 1 : opacity;
        if (op <= 0.004) continue;
        const x = b.left - bl, y = b.top - bt;
        if (b.width <= 0 || b.height <= 0) continue;
        const cl = clip ? Math.max(0, clip.left - bl) : 0;
        const ct = clip ? Math.max(0, clip.top - bt) : 0;
        const cr = clip ? Math.min(bw, clip.right - bl) : bw;
        const cb = clip ? Math.min(bh, clip.bottom - bt) : bh;
        if (Math.min(x + b.width, cr) <= Math.max(x, cl) || Math.min(y + b.height, cb) <= Math.max(y, ct)) continue;
        const o = count * FLOATS_PER_INSTANCE;
        instanceData[o] = x;
        instanceData[o + 1] = y;
        instanceData[o + 2] = b.width;
        instanceData[o + 3] = b.height;
        instanceData[o + 4] = cl;
        instanceData[o + 5] = ct;
        instanceData[o + 6] = cr;
        instanceData[o + 7] = cb;
        instanceData[o + 8] = Math.min(radius, b.width * 0.5, b.height * 0.5);
        instanceData[o + 9] = light ? 1 : 0;
        instanceData[o + 10] = op;
        count++;
      }
      if (!count) return true;

      gl.useProgram(program);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, envTex);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, hasPyramid ? pyramid.d1.tex : envTex);
      gl.activeTexture(gl.TEXTURE2);
      gl.bindTexture(gl.TEXTURE_2D, hasPyramid ? pyramid.s1.tex : envTex);
      gl.activeTexture(gl.TEXTURE3);
      gl.bindTexture(gl.TEXTURE_2D, hasPyramid ? pyramid.u1.tex : envTex);
      gl.activeTexture(gl.TEXTURE0);

      gl.uniform1f(uniform.theme, theme);
      gl.uniform1f(uniform.bgra, bgra ? 1 : 0);
      gl.uniform1f(uniform.preSwizzled, hasPyramid ? 1 : 0);
      gl.uniform1f(uniform.envMix, envMix);
      gl.uniform4f(uniform.optics, blurNorm, bend / 100, dispersion / 100, shine / 100);
      gl.uniform2f(uniform.invSize, 1 / bw, 1 / bh);
      gl.uniform2f(uniform.scale, sx, sy);
      gl.uniform2f(uniform.envShift, shiftX, shiftY);

      const used = count * FLOATS_PER_INSTANCE;
      gl.bindVertexArray(vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, instanceBuf);
      if (used > bufCapacity) {
        bufCapacity = instanceData.length;
        gl.bufferData(gl.ARRAY_BUFFER, instanceData, gl.DYNAMIC_DRAW);
      } else {
        gl.bufferSubData(gl.ARRAY_BUFFER, 0, instanceData.subarray(0, used));
      }
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
      return true;
    }

    draw.clear = () => {
      if (!ready || gl.isContextLost()) return;
      texWidth = texHeight = 0;
      hasPyramid = false;
      lastSpread = -1;
      destroyPyramid();
      canvas.width = canvas.height = 1;
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, envTex);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    };
    return draw;
  };
})();
