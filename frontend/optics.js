// The filter samples only the backdrop. Labels, icons and controls stay sharp.
(() => {
  const header='.st-header :is(.st-brand,.st-countdown,.st-header-actions)';
  const bars='.st-dock,.st-glass-composer,.lb-brand-pill,.lb-history-bar,.lb-zoom-bar,.lb-compare-bar,.lb-footer,#pdfStudio header .glass-bar';
  const rail='.fl-rail,.fl-dock,.fl-size-popover';
  const motion=matchMedia('(prefers-reduced-motion: reduce)');
  let serial=0;
  const cleanup=new WeakMap();
  // Reuse maps when panels reopen or share the same dimensions.
  const maps=new Map();
  const ns='http://www.w3.org/2000/svg';
  const svg=document.createElementNS(ns,'svg');
  svg.setAttribute('aria-hidden','true');
  svg.style.cssText='position:fixed;pointer-events:none;width:0;height:0';
  document.body.append(svg);

  // Distance to a rounded rectangle. The normal points towards the centre
  // of the curved rim, leaving the flat reading area undistorted.
  function displacement(w,h,r) {
    const c=document.createElement('canvas');
    c.width=w; c.height=h;
    const ctx=c.getContext('2d'), map=ctx.createImageData(w,h);
    const band=Math.min(12,r);
    for(let y=0;y<h;y++) for(let x=0;x<w;x++){
      const u=x+.5-w/2,v=y+.5-h/2;
      const dx=Math.max(0,Math.abs(u)-w/2+r),dy=Math.max(0,Math.abs(v)-h/2+r);
      const d=Math.sqrt(dx*dx+dy*dy);
      const t=Math.max(0,Math.min(1,1-(r-d)/band));
      const k=d ? 121*t*t*(2-t)/d : 0;
      const i=4*(y*w+x);
      map.data[i]=128-Math.sign(u)*dx*k;
      map.data[i+1]=128-Math.sign(v)*dy*k;
      map.data[i+3]=255;
    }
    ctx.putImageData(map,0,0);
    return c.toDataURL();
  }

  function attach(el){
    if(el.classList.contains('optic-bar')) return;
    el.classList.add('optic-bar');
    let frame, fade, x, y;
    el.addEventListener('pointermove',e=>{
      if(motion.matches || e.pointerType==='touch') return;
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
    });
    el.addEventListener('pointerleave',()=>{
      cancelAnimationFrame(frame);
      frame=0;
      if(!motion.matches && el.style.getPropertyValue('--shine')){
        fade=el.animate([{'--shine':el.style.getPropertyValue('--shine'),'--shine-y':el.style.getPropertyValue('--shine-y')},
          {'--shine':'21%','--shine-y':'16%'}],{duration:420,easing:'cubic-bezier(.22,.78,.25,1)'});
      }
      el.style.removeProperty('--shine');
      el.style.removeProperty('--shine-y');
    });
    // The launcher is a separate transparent native window. Its desktop
    // backdrop is unavailable to SVG, so use the same surface lighting only.
    if(el.matches(rail) || !CSS.supports('backdrop-filter','url(#glass)')) return;
    const filter=document.createElementNS(ns,'filter');
    filter.id='studioOptic'+(++serial);
    for(const [key,value] of Object.entries({x:0,y:0,width:'100%',height:'100%','color-interpolation-filters':'sRGB'}))
      filter.setAttribute(key,value);
    filter.innerHTML=`<feImage width="100%" height="100%" preserveAspectRatio="none" result="map"/>
      <feDisplacementMap in="SourceGraphic" in2="map" scale="22" xChannelSelector="R" yChannelSelector="G" result="warm"/>
      <feDisplacementMap in="SourceGraphic" in2="map" scale="19" xChannelSelector="R" yChannelSelector="G" result="cool"/>
      <feColorMatrix in="warm" values="1 0 0 0 0  0 .5 0 0 0  0 0 0 0 0  0 0 0 1 0" result="red"/>
      <feColorMatrix in="cool" values="0 0 0 0 0  0 .5 0 0 0  0 0 1 0 0  0 0 0 1 0" result="blue"/>
      <feComposite in="red" in2="blue" operator="arithmetic" k2="1" k3="1"/>`;
    svg.append(filter);
    let timer, previous;
    const resize=()=>{
      const w=el.offsetWidth,h=el.offsetHeight;
      if(!w || !h) return;
      const r=Math.min(w/2,h/2,parseFloat(getComputedStyle(el).borderTopLeftRadius)||12);
      const key=[w,h,r].join('/');
      if(previous===key) return;
      previous=key;
      if(!maps.has(key)){
        if(maps.size>=24) maps.delete(maps.keys().next().value);
        maps.set(key,displacement(w,h,r));
      }
      filter.firstElementChild.setAttribute('href',maps.get(key));
      el.style.setProperty('--refraction','url(#'+filter.id+')');
    };
    const observer=new ResizeObserver(()=>{
      clearTimeout(timer);
      if(!previous) resize();
      else timer=setTimeout(resize,100);
    });
    observer.observe(el);
    cleanup.set(el,()=>{
      cancelAnimationFrame(frame);
      observer.disconnect();
      clearTimeout(timer);
      filter.remove();
    });
  }
  document.querySelectorAll([header,bars,rail].join(',')).forEach(attach);
  const nav=document.querySelector('#pdfStudio .navigation');
  if(nav) new MutationObserver(records=>{
    for(const record of records) for(const el of record.removedNodes){
      if(!el.isConnected) cleanup.get(el)?.();
    }
    nav.querySelectorAll('.controls').forEach(attach);
  }).observe(nav,{childList:true});
})();
