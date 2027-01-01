// Windows supplies a client-sized patch with this toolbar excluded.
// Only changed pixels reach the renderer. The PDF header uses CSS alone.
(() => {
  'use strict';
  const host=document.querySelector('.fl-root');
  if(!host) return;
  const scene=document.createElement('canvas');
  scene.className='optic-scene';
  scene.setAttribute('aria-hidden','true');
  host.prepend(scene);
  const ctx=scene.getContext('2d');
  let renderGlass;
  const win=window.__TAURI__?.window?.getCurrentWindow?.();
  const invoke=window.__TAURI__?.core?.invoke;
  const patch=document.createElement('canvas');
  patch.width=0;
  const buffer=patch.getContext('2d');
  let image, strip=false, stylesDirty=true;
  const barRadii=new WeakMap();
  const btnColors=new WeakMap();
  let frame=0,last=-100;

  const enabled=()=>window.studioOptics.settings.enabled;
  window.addEventListener('glasschange',()=>{
    if(!enabled()){
      revision++;
      clearTimeout(timer);
      cancelAnimationFrame(frame);
      frame=0;
      host.classList.remove('glass-ready');
      host.querySelectorAll('[data-bright]').forEach(el=>el.removeAttribute('data-bright'));
      forget();
    } else {
      wake();
      schedule();
    }
  });
  function schedule(){
    if(enabled() && !frame && !document.hidden) frame=requestAnimationFrame(render);
  }
  function invalidateStyles(){
    stylesDirty=true;
    schedule();
  }
  function render(now){
    frame=0;
    if(renderGlass===undefined) renderGlass=window.createStudioGlass?.(scene,schedule) || null;
    if(!renderGlass && now-last<30){ schedule(); return; }
    last=now;
    const box=new DOMRect(0,0,host.clientWidth,host.clientHeight);
    if(!box.width || !box.height) return;
    const w=Math.ceil(box.width), h=Math.ceil(box.height);
    if(scene.width!==w || scene.height!==h){ scene.width=w; scene.height=h; }
    ctx.clearRect(0,0,w,h);
    ctx.save();


    const islands=[];
    const outlines=new Path2D();
    for(const el of host.querySelectorAll('.optic-bar')){
      const b=new DOMRect(el.offsetLeft,el.offsetTop,el.offsetWidth,el.offsetHeight);
      if(!b.width || !b.height) continue;
      const inset=renderGlass ? 0 : 1.5;
      let radius=barRadii.get(el);
      if(stylesDirty || radius===undefined){
        radius=parseFloat(getComputedStyle(el).borderTopLeftRadius);
        barRadii.set(el,radius);
      }
      islands.push({el,b,radius});
      outlines.roundRect(b.x-box.left+inset,b.y-box.top+inset,b.width-2*inset,b.height-2*inset,Math.max(0,radius-inset));
    }
    if(!renderGlass) ctx.clip(outlines);
    const sceneWidth=strip ? Math.min(w,56) : w;
    const startX=(w-sceneWidth)/2;
    if(patch.width) ctx.drawImage(patch,startX,0,sceneWidth,h);
    // Nearby illuminated controls contribute their actual theme colors.
    for(const button of host.querySelectorAll('button:is(.is-active,[aria-pressed=true],.is-selected)')){
      const b=button.getBoundingClientRect();
      if(!b.width) continue;
      const x=b.x+b.width/2, y=b.y+b.height/2;
      const light=ctx.createRadialGradient(x,y,0,x,y,55);
      let color=btnColors.get(button);
      if(stylesDirty || color===undefined){
        const style=getComputedStyle(button);
        color=style.getPropertyValue('--sw').trim() || style.backgroundColor;
        btnColors.set(button,color);
      }
      light.addColorStop(0,color);
      light.addColorStop(1,'transparent');
      ctx.globalAlpha=.74;
      ctx.fillStyle=light;
      ctx.fillRect(x-55,y-55,110,110);
    }
    stylesDirty=false;
    ctx.restore();
    if(!renderGlass) return;
    // Meter the original RGBA strip, avoiding a GPU readback. Hysteresis
    // keeps foreground colors stable while the background is moving.
    for(const island of islands){
      const {el,b}=island;
      let sum=0;
      if(image){
        const {data,width,height}=image;
        for(let y=0;y<6;y++) for(let x=0;x<6;x++){
          const u=Math.min(width-1,Math.max(0,Math.floor((b.x-startX+b.width*(x+.5)/6)*width/sceneWidth)));
          const v=Math.min(height-1,Math.max(0,Math.floor((b.y+b.height*(y+.5)/6)*height/h)));
          const j=(v*width+u)*4;
          sum+=.2126*data[j]+.7152*data[j+1]+.0722*data[j+2];
        }
      }
      island.light=sum/36>(el.hasAttribute('data-bright')?155:190);
      el.toggleAttribute('data-bright',island.light);
    }
    const ready=renderGlass(box,islands);
    host.classList.toggle('glass-ready',ready);
    if(!ready){
      ctx.save();
      ctx.globalCompositeOperation='destination-in';
      ctx.fill(outlines);
      ctx.restore();
    }
  }

  // Backpressure is explicit: there can be only one native read in flight.
  // A still image gradually drops to 12 probes/s, with no WebGL redraws.
  let timer=0, pending=false, force=true, still=0, revision=0, moved=false;
  function wake(){
    revision++;
    force=true;
    still=0;
    clearTimeout(timer);
    if(enabled() && !pending && invoke && !document.hidden) timer=setTimeout(poll,0);
  }
  function forget(){
    image=null;
    if(patch.width){ patch.width=0; schedule(); }
    force=true;
  }
  async function poll(){
    if(document.hidden || pending) return;
    const tag=revision, start=performance.now();
    pending=true;
    moved=false;
    let delay=16;
    try {
      const compact=host.matches('.is-collapsed:not(.has-popover)');
      const raw=await invoke('launcher_surface',{refresh:force,compact});
      if(tag!==revision || document.hidden) return;
      const bytes=raw instanceof ArrayBuffer ? new Uint8Array(raw) : Uint8Array.from(raw);
      if(!bytes.length){
        if(moved){
          still=0;
          delay=0;
        } else {
          still++;
          delay=still>32?80:still>8?33:16;
        }
      } else if(bytes.length===1){
        forget();
        delay=bytes[0]===0?400:1200;
      } else {
        const view=new DataView(bytes.buffer,bytes.byteOffset);
        const width=view.getUint16(0,true),height=view.getUint16(2,true);
        if(bytes.length!==4+4*width*height) throw Error('Invalid glass frame');
        if(patch.width!==width || patch.height!==height){
          patch.width=width;
          patch.height=height;
        }
        strip=compact;
        image=new ImageData(new Uint8ClampedArray(bytes.buffer,bytes.byteOffset+4,width*height*4),width,height);
        buffer.putImageData(image,0,0);
        still=0;
        force=false;
        schedule();
      }
    } catch {
      forget();
      delay=1500;
    } finally {
      pending=false;
      if(enabled() && !document.hidden) timer=setTimeout(poll,(tag!==revision || moved)?0:Math.max(0,delay-(performance.now()-start)));
    }
  }
  document.addEventListener('visibilitychange',()=>{
    if(document.hidden){ clearTimeout(timer); forget(); }
    else wake();
  });
  if(win && invoke){
    win.onMoved(()=>{
      moved=true;
      still=0;
      if(!pending){
        clearTimeout(timer);
        poll();
      }
    });
    window.addEventListener('resize',wake);
    new MutationObserver(()=>{
      if(strip!==host.matches('.is-collapsed:not(.has-popover)')) wake();
    }).observe(host,{attributes:true,attributeFilter:['class']});
    wake();
  }
  new ResizeObserver(invalidateStyles).observe(host);
  new MutationObserver(invalidateStyles).observe(document.documentElement,{attributes:true,attributeFilter:['data-theme']});
  host.addEventListener('animationend',schedule);
  host.addEventListener('transitionend',e=>{
    if(e.propertyName==='background-color') invalidateStyles();
  });
  new MutationObserver(invalidateStyles).observe(host,{subtree:true,childList:true,attributes:true,
    attributeFilter:['class','hidden','aria-pressed']});
  schedule();
})();
