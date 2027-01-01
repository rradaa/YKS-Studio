// The filter samples only the backdrop. Labels, icons and controls stay sharp.
(() => {
  const header='.st-header :is(.st-brand,.st-countdown,.st-header-actions)';
  const bars='.glass-preview,.st-dock,.st-glass-composer,.lb-brand-pill,.lb-history-bar,.lb-zoom-bar,.lb-compare-bar,.lb-footer,#pdfStudio header .glass-bar';
  const rail='.fl-rail,.fl-dock,.fl-size-popover';
  const motion=matchMedia('(prefers-reduced-motion: reduce)');
  const fields=[
    ['blur','Bulanıklık',100,300],
    ['bend','Işık kırılması',100,180],
    ['dispersion','Renk ayrışması',100,200],
    ['shine','Parlaklık',100,200]
  ];
  const controls=document.querySelector('#glassControls');
  const toggle=document.querySelector('#glassToggle');
  let current;
  function tune(filter){
    const {bend,dispersion}=current;
    for(const [i,node] of filter.querySelectorAll('feDisplacementMap').entries()){
      node.setAttribute('scale',(48+[-5,0,6][i]*dispersion/100)*bend/100);
    }
  }
  function apply(value){
    const next={enabled:value?.enabled!==false};
    for(const [key,,base,max] of fields){
      const n=value?.[key];
      next[key]=Number.isFinite(n)?Math.min(max,Math.max(0,Math.round(n))):base;
    }
    const previous=current;
    current=next;
    const root=document.documentElement;
    root.toggleAttribute('data-glass-off',!next.enabled);
    root.style.setProperty('--glass-blur',next.blur/100);
    root.style.setProperty('--glass-shine',next.shine/100);
    if(previous?.bend!==next.bend || previous?.dispersion!==next.dispersion)
      svg.querySelectorAll('filter').forEach(tune);
    if(controls){
      toggle.setAttribute('aria-checked',String(next.enabled));
      controls.disabled=!next.enabled;
      themeControls.disabled=!next.enabled;
      for(const input of controls.querySelectorAll('input')){
        input.value=next[input.name];
        input.nextElementSibling.textContent='%'+input.value;
      }
    }
    if(!previous || Object.keys(next).some(key=>previous[key]!==next[key]))
      window.dispatchEvent(new Event('glasschange'));
  }
  const themeControls=document.querySelector('#liquidControls');
  const refraction=document.querySelector('#desktopRefraction');
  const frost=document.querySelector('#desktopFrost');
  const nativeWindow=themeControls && window.__TAURI__?.window?.getCurrentWindow?.();
  const reduced=matchMedia('(prefers-reduced-transparency:reduce), (forced-colors:active), (prefers-contrast:more)');
  let glassTheme, frosted=false;
  function syncFrost(){
    if(!nativeWindow?.setEffects) return;
    const active=!!(glassTheme?.frost && glassTheme.window && current.enabled &&
      document.documentElement.dataset.theme==='liquid-glass' && !reduced.matches);
    if(active===frosted) return;
    frosted=active;
    const update=active ? nativeWindow.setEffects({effects:['blur']}) : nativeWindow.clearEffects();
    update.catch(()=>{
      frosted=false;
      frost.setAttribute('aria-checked','false');
      frost.title='Windows bulanıklığı uygulanamadı.';
    });
  }
  function applyThemeSettings(value){
    if(!themeControls) return;
    const previous=glassTheme;
    glassTheme={frost:value?.frost===true,desktop:value?.desktop!==false};
    refraction.setAttribute('aria-checked',String(glassTheme.desktop));
    frost.setAttribute('aria-checked',String(glassTheme.frost));
    for(const input of themeControls.querySelectorAll('input')){
      const key=input.name;
      const n=value?.[key];
      // Native range inputs clamp persisted values to their safe limits.
      input.value=Number.isFinite(n)?n:(key==='window'?32:64);
      glassTheme[key]=input.valueAsNumber;
      input.nextElementSibling.textContent='%'+input.value;
      document.documentElement.style.setProperty('--transmit-'+key,input.valueAsNumber/100);
    }
    frost.disabled=refraction.disabled=!glassTheme.window || reduced.matches;
    if(!previous || Object.keys(glassTheme).some(k=>glassTheme[k]!==previous[k]))
      window.dispatchEvent(new Event('glassthemechange'));
    syncFrost();
  }
  function bindSettings(save){
    document.querySelector('#desktopRefractionRow').hidden=!nativeWindow;
    refraction.addEventListener('click',()=>save({glassTheme:{...glassTheme,desktop:!glassTheme.desktop}}));
    document.querySelector('#desktopFrostRow').hidden=!nativeWindow?.setEffects;
    frost.addEventListener('click',()=>save({glassTheme:{...glassTheme,frost:!glassTheme.frost}}));
    themeControls.addEventListener('input',({target})=>applyThemeSettings({...glassTheme,[target.name]:target.valueAsNumber}));
    themeControls.addEventListener('change',()=>save({glassTheme}));
    for(const [key,label,,max] of fields){
      const row=document.createElement('label');
      row.className='st-setting-label';
      row.innerHTML=`<span>${label}</span><input type="range" name="${key}" min="0" max="${max}" step="1" aria-label="${label}"><output class="st-badge is-indigo font-mono"></output>`;
      controls.append(row);
    }
    controls.addEventListener('input',({target})=>apply({...current,[target.name]:target.valueAsNumber}));
    controls.addEventListener('change',()=>save({liquidGlass:current}));
    toggle.addEventListener('click',()=>save({liquidGlass:{...current,enabled:!current.enabled}}));
    document.querySelector('#glassReset').addEventListener('click',()=>{ apply(); applyThemeSettings(); save({liquidGlass:current,glassTheme}); });
    apply(current);
  }
  window.studioOptics={apply,applyThemeSettings,bindSettings,get settings(){return current;},get theme(){return glassTheme;}};
  let serial=0;
  const cleanup=new WeakMap();
  // Reuse maps when panels reopen or share the same dimensions.
  const maps=new Map();
  const ns='http://www.w3.org/2000/svg';
  const svg=document.createElementNS(ns,'svg');
  svg.setAttribute('aria-hidden','true');
  svg.style.cssText='position:fixed;pointer-events:none;width:0;height:0';
  document.body.append(svg);

  // Rounded glass cross-section, air -> glass (n=1.51). Pack the
  // refracted ray offset in RG and the grazing reflection mask in B.
  function displacement(w,h,r) {
    const c=document.createElement('canvas');
    c.width=w; c.height=h;
    const ctx=c.getContext('2d'), map=ctx.createImageData(w,h);
    // A shallow convex face flows into a steep, rolled shoulder.
    // Sample the slope once per subpixel distance rather than per pixel.
    const band=Math.min(22,r), lut=[];
    for(let j=0;j<=Math.ceil(band*8);j++){
      const t=Math.max(0,1-j/(band*8));
      const sin=Math.sqrt(1-(1-t*t)**2);
      const cos=1-t*t;
      const slope=Math.tan(Math.asin(sin)-Math.asin(sin/1.51));
      const fresnel=.041+.959*(1-cos)**5;
      lut.push([Math.min(117,105*slope),Math.min(255,255*(fresnel+.23*t**3))]);
    }
    for(let y=0;y<h;y++) for(let x=0;x<w;x++){
      const u=x+.5-w/2,v=y+.5-h/2;
      const dx=Math.max(0,Math.abs(u)-w/2+r),dy=Math.max(0,Math.abs(v)-h/2+r);
      const d=Math.sqrt(dx*dx+dy*dy);
      const [offset,reflection]=lut[Math.min(lut.length-1,Math.max(0,Math.round((r-d)*8)))];
      const k=d ? offset/d : 0;
      const i=4*(y*w+x);
      map.data[i]=128-Math.sign(u)*(dx*k+5*Math.abs(u)/w);
      map.data[i+1]=128-Math.sign(v)*(dy*k+5*Math.abs(v)/h);
      map.data[i+2]=reflection;
      map.data[i+3]=255;
    }
    ctx.putImageData(map,0,0);
    return c.toDataURL();
  }

  function trackHighlight(el,signal){
    let frame, fade, x, y;
    el.addEventListener('pointermove',e=>{
      if(!current.enabled || reduced.matches || motion.matches || e.pointerType==='touch') return;
      x=e.clientX; y=e.clientY;
      if(frame) return;
      if(fade){ fade.cancel(); fade=null; }
      frame=requestAnimationFrame(()=>{
        frame=0;
        const b=el.getBoundingClientRect();
        if(!b.width || !b.height) return;
        el.style.setProperty('--shine',100*(x-b.left)/b.width+'%');
        el.style.setProperty('--shine-y',100*(y-b.top)/b.height+'%');
      });
    },{signal});
    el.addEventListener('pointerleave',()=>{
      cancelAnimationFrame(frame);
      frame=0;
      if(!motion.matches && el.style.getPropertyValue('--shine')){
        fade=el.animate([{'--shine':el.style.getPropertyValue('--shine'),'--shine-y':el.style.getPropertyValue('--shine-y')},
          {'--shine':'21%','--shine-y':'16%'}],{duration:420,easing:'cubic-bezier(.22,.78,.25,1)'});
      }
      el.style.removeProperty('--shine');
      el.style.removeProperty('--shine-y');
    },{signal});
    const stop=()=>{
      cancelAnimationFrame(frame);
      fade?.cancel();
      el.style.removeProperty('--shine');
      el.style.removeProperty('--shine-y');
    };
    signal?.addEventListener('abort',stop,{once:true});
    return stop;
  }
  function attach(el){
    if(el.classList.contains('optic-bar')) return;
    el.classList.add('optic-bar');
    const stop=trackHighlight(el);
    // The header has only the viewer's solid background behind it.
    // No displacement texture or resize observer is needed for a flat surface.
    if(el.closest('#pdfStudio header') || !CSS.supports('backdrop-filter','url(#glass)')) return;
    installFilter(el,false,stop);
  }

  function installFilter(el,panel,onDispose){
    const filter=document.createElementNS(ns,'filter');
    filter.id='studioOptic'+(++serial);
    for(const [key,value] of Object.entries({x:0,y:0,width:'100%',height:'100%','color-interpolation-filters':'sRGB'}))
      filter.setAttribute(key,value);
    // Separate the wavelengths where the normal changes fastest. The
    // three channel masks add to neutral white on a uniform backdrop.
    filter.innerHTML=`<feImage width="100%" height="100%" preserveAspectRatio="none" result="map"/>
      <feDisplacementMap in="SourceGraphic" in2="map" scale="43" xChannelSelector="R" yChannelSelector="G" result="long"/>
      <feDisplacementMap in="SourceGraphic" in2="map" scale="48" xChannelSelector="R" yChannelSelector="G" result="middle"/>
      <feDisplacementMap in="SourceGraphic" in2="map" scale="54" xChannelSelector="R" yChannelSelector="G" result="short"/>
      <feColorMatrix in="long" values="1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0" result="red"/>
      <feColorMatrix in="middle" values="0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0" result="green"/>
      <feColorMatrix in="short" values="0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0" result="blue"/>
      <feBlend in="red" in2="green" mode="screen" result="rg"/>
      <feBlend in="rg" in2="blue" mode="screen" result="face"/>
      <feColorMatrix in="map" values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 1 0 0" result="rim"/>
      <feComposite in="SourceGraphic" in2="rim" operator="in" result="reflection"/>
      <feBlend in="face" in2="reflection" mode="screen"/>`;
    tune(filter);
    svg.append(filter);
    let timer, previous;
    const resize=()=>{
      const w=el.offsetWidth,h=el.offsetHeight;
      if(!w || !h) return;
      const radius=getComputedStyle(el).borderTopLeftRadius;
      const r=Math.min(w/2,h/2,radius.endsWith('%') ? Math.min(w,h)*parseFloat(radius)/100 : parseFloat(radius)||12);
      // Bound map generation cost on large/dense displays. SVG scales it to the panel.
      const scale=panel ? Math.min(1,320/w,200/h) : 1;
      const key=[w,h,r,scale].join('/');
      if(previous===key) return;
      previous=key;
      if(!maps.has(key)){
        if(maps.size>=24) maps.delete(maps.keys().next().value);
        maps.set(key,displacement(Math.ceil(w*scale),Math.ceil(h*scale),r*scale));
      }
      filter.firstElementChild.setAttribute('href',maps.get(key));
      el.style.setProperty(panel?'--panel-optic':'--refraction','url(#'+filter.id+')');
    };
    const observer=new ResizeObserver(()=>{
      clearTimeout(timer);
      if(!previous) resize();
      else timer=setTimeout(resize,100);
    });
    observer.observe(el);
    cleanup.set(el,()=>{
      onDispose?.();
      if(panel) el.style.removeProperty('--panel-optic');
      cleanup.delete(el);
      observer.disconnect();
      clearTimeout(timer);
      filter.remove();
    });
  }
  // SVG fallback for floating panels when the shared WebGL renderer is unavailable.
  if(controls && CSS.supports('backdrop-filter','url(#glass)')){
    const root=document.documentElement;

    const panels=document.querySelectorAll('.st-pills,.st-ne-seg,.st-modal-card,.st-composer,.st-history-drawer,.st-task-back-btn');
    const cards=document.querySelectorAll('.st-card,.st-ne-card,.st-list-card,.st-pills,.st-ne-seg,.st-composer');
    let highlights;
    let running=false, fallback=false;
    const visible=new IntersectionObserver(entries=>{
      for(const {target,isIntersecting} of entries){
        if(!fallback || !isIntersecting) cleanup.get(target)?.();
        else if(!cleanup.has(target)) installFilter(target,true);
      }
    });
    function syncPanels(){
      syncFrost();
      const active=root.dataset.theme==='liquid-glass' && !root.hasAttribute('data-glass-off') && !reduced.matches;
      const useSvg=active && !root.hasAttribute('data-liquid-live');
      if(fallback!==useSvg){
        fallback=useSvg;
        if(fallback) panels.forEach(el=>visible.observe(el));
        else {
          visible.disconnect();
          panels.forEach(el=>cleanup.get(el)?.());
        }
      }
      if(running===active) return;
      running=active;
      if(active){
        highlights=new AbortController();
        cards.forEach(el=>trackHighlight(el,highlights.signal));
      } else highlights.abort();
    }
    new MutationObserver(syncPanels).observe(root,{attributeFilter:['data-theme','data-glass-off','data-liquid-live']});
    reduced.addEventListener('change',()=>{ applyThemeSettings(glassTheme); syncPanels(); });
    syncPanels();
  }
  const storageKey='yks-studio-settings-v1';
  function readSettings(){
    try {
      const saved=JSON.parse(localStorage.getItem(storageKey));
      apply(saved?.liquidGlass);
      applyThemeSettings(saved?.glassTheme);
    }
    catch { apply(); applyThemeSettings(); }
  }
  readSettings();
  if(!controls) window.addEventListener('storage',event=>{
    if(event.key===storageKey || !event.key) readSettings();
  });
  document.querySelectorAll([header,bars,rail].join(',')).forEach(attach);
  const nav=document.querySelector('#pdfStudio .navigation');
  if(nav) new MutationObserver(records=>{
    for(const record of records) for(const el of record.removedNodes){
      if(!el.isConnected) cleanup.get(el)?.();
    }
    nav.querySelectorAll('.controls').forEach(attach);
  }).observe(nav,{childList:true});
})();
