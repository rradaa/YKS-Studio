// The desktop is outside the WebView's backdrop-filter tree. Share one
// desktop texture and the instanced renderer across the visible DOM rectangles.
(() => {
  const root=document.documentElement;
  const optics=window.studioOptics;
  const invoke=window.__TAURI__?.core?.invoke;
  const reduced=matchMedia('(prefers-reduced-transparency:reduce), (forced-colors:active), (prefers-contrast:more)');
  const host=document.createElement('div');
  host.className='liquid-world';
  host.setAttribute('aria-hidden','true');
  const source=document.createElement('canvas');
  source.hidden=true;
  host.append(source);
  const surfaces=[
    '.st-metric-card','.st-card','.st-list-card','.st-branch-card','.st-subject-card',
    '.st-ne-card','.st-ne-stat-tile','.st-ne-quick-strip','.st-ne-field-pill',
    '.st-modal-card','.st-toast','.st-update-banner','.st-brand','.st-countdown','.st-header-actions',
    '.st-pills','.st-ne-seg','.st-seg-grid','.st-composer','.st-history-drawer',
    '.st-history-item','.st-bubble-user','.st-gallery-card','.st-gallery-empty','.st-img-card',
    '.st-forecast-side','.st-forecast-mini','.st-needed-box','.st-code-block',
    '.ai-report','.ai-day-card','.ai-report-section','.ai-coverage-item',
    '.st-settings-version-card','.st-settings-box','.st-steps-box','.st-quick-box',
    '.st-badge','.st-kbd','.st-cselect-portal','.st-mini-chip','.st-key-pill',
    '.st-mistake-editor-row','.st-settings-head-icon','.st-check-box',
    'button','input:not([type=range],[type=checkbox],[type=color])','textarea','select'
  ].join(',');
  const skip='.st-bottom-bar,.glass-sample,#pdfStudio,#imgLightbox,.st-glass-input,.st-composer-input';
  const scrollRe=/(auto|scroll|overlay)/;
  const clipRe=/(auto|scroll|overlay|hidden|clip)/;
  const layoutProps=/^(width|max-width|height|max-height|transform|opacity|flex|flex-basis)$/;
  const layoutAnims=/^st-(page-in|section-in|subpanel-in|sheet-in|modal-in|fade)$/;
  let draw,frame=0,domDirty=true,scrollDirty=false,upload=true,live=false,active=false,lost=false;
  let islands=[],candidates=[],scrollers=[],scrollerMap=new Map(),containerRef=null,bounds={left:0,top:0,width:0,height:0};
  let timer,pending=false,polling=false,revision=0,still=0,moved=false;
  let pixels=null,texW=0,texH=0;
  let hasOrigin=false,capOriginX=0,capOriginY=0,hasWinPos=false,curWinX=0,curWinY=0;
  let activeTrans=0,activeAnims=0,animUntil=0,headerAnimUntil=0,headerInnerEl=null,headerBaseTy=0;

  function readTranslateY(el){
    if(!el) return 0;
    const tr=getComputedStyle(el).transform;
    if(!tr || tr==='none') return 0;
    const m3=tr.match(/^matrix3d\(([^)]+)\)$/);
    if(m3){ const p=m3[1].split(','); return parseFloat(p[13])||0; }
    const m2=tr.match(/^matrix\(([^)]+)\)$/);
    if(m2){ const p=m2[1].split(','); return parseFloat(p[5])||0; }
    return 0;
  }

  function schedule(){
    if(active && !frame && !document.hidden && !lost) frame=requestAnimationFrame(render);
  }
  function invalidate(){ domDirty=true; scrollDirty=true; schedule(); }
  function onScroll(e){
    if(!active) return;
    const t=e.target;
    if(t===document || t===window || t===document.documentElement || t===document.body || scrollerMap.has(t)){
      scrollDirty=true;
      schedule();
    } else if(containerRef && t instanceof Element && containerRef.contains(t)){
      invalidate();
    }
  }

  function layoutMeasure(){
    domDirty=false;
    scrollDirty=false;
    const modal=document.querySelector('.st-modal-backdrop:not(.is-hidden):not(#imgLightbox)');
    const container=modal || document.body;
    containerRef=container;
    if(host.parentNode!==container) container.prepend(host);

    const w=root.clientWidth,h=innerHeight;
    bounds.width=w;
    bounds.height=h;
    headerInnerEl=!modal ? document.querySelector('.st-header-inner') : null;
    headerBaseTy=readTranslateY(headerInnerEl);

    const styleCache=new Map();
    const getStyle=el=>{
      let s=styleCache.get(el);
      if(!s){ s=getComputedStyle(el); styleCache.set(el,s); }
      return s;
    };

    const isHiddenNode=(node,st)=>node.hidden || node.getAttribute('aria-hidden')==='true' ||
      st.display==='none' || st.visibility==='hidden' || st.visibility==='collapse' ||
      (parseFloat(st.opacity)<0.02 && st.pointerEvents==='none');

    scrollers=[];
    scrollerMap.clear();
    const winScroller={
      el:document.scrollingElement || document.documentElement,
      isWindow:true,
      isScroll:true,
      baseLeft:scrollX,
      baseTop:scrollY,
      curLeft:scrollX,
      curTop:scrollY,
      dx:0,
      dy:0,
      baseRect:null,
      clip:null,
      outers:[]
    };
    const ensureScroller=(el,isScroll)=>{
      if(el===document.body || el===document.documentElement) return winScroller;
      let sc=scrollerMap.get(el);
      if(sc){
        if(isScroll) sc.isScroll=true;
        return sc;
      }
      const r=el.getBoundingClientRect();
      sc={
        el,
        isWindow:false,
        isScroll,
        baseLeft:isScroll ? el.scrollLeft : 0,
        baseTop:isScroll ? el.scrollTop : 0,
        curLeft:isScroll ? el.scrollLeft : 0,
        curTop:isScroll ? el.scrollTop : 0,
        dx:0,
        dy:0,
        baseRect:{left:r.left,top:r.top,right:r.right,bottom:r.bottom},
        clip:{left:r.left,top:r.top,right:r.right,bottom:r.bottom},
        outers:[]
      };
      scrollerMap.set(el,sc);
      scrollers.push(sc);
      return sc;
    };

    // Memoize ancestor visibility, cascaded opacity & clip/scroll chains: O(N).
    const ancestorCache=new Map();
    const ROOT_INFO={hidden:false,chain:modal ? [] : [winScroller],sticky:false,opacity:1,inHeader:false};
    const getAncestorInfo=node=>{
      if(!node || node===container || node===document.body || node===document.documentElement) return ROOT_INFO;
      let cached=ancestorCache.get(node);
      if(cached) return cached;
      const st=getStyle(node);
      if(isHiddenNode(node,st)){
        cached={hidden:true,chain:[],sticky:false,opacity:0,inHeader:false};
        ancestorCache.set(node,cached);
        return cached;
      }
      const rawOp=parseFloat(st.opacity);
      const nodeOp=Number.isFinite(rawOp) ? rawOp : 1;
      const nodeInHeader=!!node.classList?.contains('st-header-inner');
      const clips=clipRe.test(st.overflowY) || clipRe.test(st.overflowX);
      let sc=null;
      if(clips){
        const isScroll=scrollRe.test(st.overflowY) || scrollRe.test(st.overflowX);
        sc=ensureScroller(node,isScroll);
        if(sc!==winScroller && (sc.baseRect.right-sc.baseRect.left<2 || sc.baseRect.bottom-sc.baseRect.top<2)){
          cached={hidden:true,chain:[],sticky:false,opacity:0,inHeader:false};
          ancestorCache.set(node,cached);
          return cached;
        }
      }
      const isSticky=st.position==='sticky';
      if(st.position==='fixed'){
        // Fixed elements and their descendants do not scroll with outer containers,
        // but still clip/scroll inside the fixed element itself if it clips/scrolls.
        cached={hidden:false,chain:sc ? [sc] : [],sticky:isSticky,opacity:nodeOp,inHeader:nodeInHeader};
        ancestorCache.set(node,cached);
        return cached;
      }
      const parentInfo=getAncestorInfo(node.parentElement);
      if(parentInfo.hidden){
        cached={hidden:true,chain:[],sticky:false,opacity:0,inHeader:false};
        ancestorCache.set(node,cached);
        return cached;
      }
      const chain=sc ? [sc,...parentInfo.chain] : parentInfo.chain;
      cached={hidden:false,chain,sticky:isSticky || parentInfo.sticky,opacity:parentInfo.opacity*nodeOp,inHeader:nodeInHeader || parentInfo.inHeader};
      ancestorCache.set(node,cached);
      return cached;
    };

    // Populate outer scrollers for each non-window scroller so nested clips shift accurately.
    candidates=[];
    let winUsed=false;
    for(const el of container.querySelectorAll(surfaces)){
      if(el.closest(skip)) continue;
      const style=getStyle(el);
      if(isHiddenNode(el,style)) continue;
      const rawOp=parseFloat(style.opacity);
      const selfOp=Number.isFinite(rawOp) ? rawOp : 1;
      let chain,sticky,effOp,inHeader;
      if(style.position==='fixed'){
        const anc=getAncestorInfo(el.parentElement);
        if(anc.hidden) continue;
        chain=[];
        sticky=false;
        effOp=anc.opacity*selfOp;
        inHeader=!!el.classList?.contains('st-header-inner') || anc.inHeader;
      } else {
        const anc=getAncestorInfo(el.parentElement);
        if(anc.hidden) continue;
        chain=anc.chain;
        sticky=style.position==='sticky' || anc.sticky;
        effOp=anc.opacity*selfOp;
        inHeader=!!el.classList?.contains('st-header-inner') || anc.inHeader;
      }
      const b=el.getBoundingClientRect();
      if(b.width<9 || b.height<9) continue;
      const radStr=style.borderTopLeftRadius;
      const rawRadius=parseFloat(radStr);
      const rVal=Number.isFinite(rawRadius)?rawRadius:9;
      const radius=radStr.endsWith('%') ? Math.min(b.width,b.height)*rVal/100 : rVal;
      if(chain.includes(winScroller)) winUsed=true;
      candidates.push({
        el,
        baseLeft:b.left,
        baseTop:b.top,
        width:b.width,
        height:b.height,
        radius:radius||9,
        chain,
        sticky,
        opacity:effOp,
        inHeader
      });
    }
    if(winUsed){
      scrollers.push(winScroller);
      scrollerMap.set(winScroller.el,winScroller);
    }
    for(const sc of scrollers){
      if(sc.isWindow) continue;
      let fixed=getStyle(sc.el).position==='fixed';
      let p=fixed ? null : sc.el.parentElement;
      while(p && p!==container && p!==document.documentElement){
        const st=getStyle(p);
        if(st.position==='fixed'){ fixed=true; break; }
        const outer=scrollerMap.get(p);
        if(outer) sc.outers.push(outer);
        p=p.parentElement;
      }
      if(!fixed && !modal && winUsed) sc.outers.push(winScroller);
    }
    updatePositions();
  }

  // Zero DOM layout reads! Pure arithmetic from cached container-relative coords.
  function updatePositions(){
    scrollDirty=false;
    const w=bounds.width,h=bounds.height;
    for(let i=0;i<scrollers.length;i++){
      const sc=scrollers[i];
      if(sc.isWindow){
        sc.curLeft=scrollX;
        sc.curTop=scrollY;
        sc.dx=sc.curLeft-sc.baseLeft;
        sc.dy=sc.curTop-sc.baseTop;
      } else if(sc.isScroll){
        sc.curLeft=sc.el.scrollLeft;
        sc.curTop=sc.el.scrollTop;
        sc.dx=sc.curLeft-sc.baseLeft;
        sc.dy=sc.curTop-sc.baseTop;
      }
    }
    for(let i=0;i<scrollers.length;i++){
      const sc=scrollers[i];
      if(sc.isWindow) continue;
      let ox=0,oy=0;
      for(let j=0;j<sc.outers.length;j++){
        ox+=sc.outers[j].dx;
        oy+=sc.outers[j].dy;
      }
      sc.clip.left=sc.baseRect.left-ox;
      sc.clip.top=sc.baseRect.top-oy;
      sc.clip.right=sc.baseRect.right-ox;
      sc.clip.bottom=sc.baseRect.bottom-oy;
    }

    const headerDy=headerInnerEl ? (readTranslateY(headerInnerEl)-headerBaseTy) : 0;
    let count=0;
    for(let i=0;i<candidates.length;i++){
      const item=candidates[i];
      const el=item.el;
      if(!el.isConnected) continue;
      if(el.style.visibility==='hidden' || el.style.opacity==='0') continue;
      let left,top,bw=item.width,bh=item.height;
      if(item.sticky){
        const r=el.getBoundingClientRect();
        left=r.left; top=r.top; bw=r.width; bh=r.height;
        if(bw<9 || bh<9) continue;
      } else {
        left=item.baseLeft;
        top=item.baseTop;
        const chain=item.chain;
        for(let j=0;j<chain.length;j++){
          left-=chain[j].dx;
          top-=chain[j].dy;
        }
        if(item.inHeader) top+=headerDy;
      }
      if(left+bw<=0 || left>=w || top+bh<=0 || top>=h) continue;
      let clip=null;
      const chain=item.chain;
      for(let j=0;j<chain.length;j++){
        const c=chain[j].clip;
        if(!c) continue;
        if(!clip){
          clip={left:c.left,top:c.top,right:c.right,bottom:c.bottom};
        } else {
          if(c.left>clip.left) clip.left=c.left;
          if(c.top>clip.top) clip.top=c.top;
          if(c.right<clip.right) clip.right=c.right;
          if(c.bottom<clip.bottom) clip.bottom=c.bottom;
        }
      }
      if(clip && (left+bw<=clip.left || left>=clip.right || top+bh<=clip.top || top>=clip.bottom)) continue;
      let entry=islands[count];
      if(!entry){
        entry={b:{left:0,top:0,width:0,height:0},radius:9,clip:null,opacity:1};
        islands.push(entry);
      }
      entry.b.left=left;
      entry.b.top=top;
      entry.b.width=bw;
      entry.b.height=bh;
      entry.radius=item.radius;
      entry.clip=clip;
      entry.opacity=item.opacity;
      count++;
    }
    islands.length=count;
  }

  function render(){
    frame=0;
    if(!active || lost) return;
    if(domDirty) layoutMeasure();
    else if(scrollDirty) updatePositions();
    if(!bounds.width || !bounds.height) return;
    const envMix=live ? Math.min(1,Math.max(0,optics.theme.window/100*(optics.theme.frost ? .84 : 1.72))) : 0;
    let shiftX=0,shiftY=0;
    if(live && hasOrigin && hasWinPos){
      const invDpr=1/(devicePixelRatio||1);
      shiftX=(curWinX-capOriginX)*invDpr;
      shiftY=(curWinY-capOriginY)*invDpr;
    }
    const ready=draw(bounds,islands,{
      theme:live ? .97 : .70,
      upload,
      pixels:live ? pixels : null,
      texW,
      texH,
      bgra:true,
      envMix,
      shiftX,
      shiftY
    });
    upload=false;
    root.toggleAttribute('data-liquid-live',ready);
    const now=performance.now();
    if(animUntil>0){
      if(now<animUntil){
        domDirty=true;
        schedule();
      } else {
        animUntil=0;
        activeTrans=0;
        activeAnims=0;
      }
    } else if(headerAnimUntil>0){
      if(now<headerAnimUntil){
        scrollDirty=true;
        schedule();
      } else {
        headerAnimUntil=0;
      }
    }
  }
  function forget(){
    live=false;
    pixels=null;
    texW=texH=0;
    hasOrigin=false;
    upload=true;
    schedule();
  }
  // Never queue frames. While dragging keep polling responsive (~60+ Hz) and
  // immediately follow up any move that occurred during an in-flight read.
  // After a static interval back off; native deduplication skips IPC payloads.
  async function poll(){
    if(!polling || pending) return;
    pending=true;
    moved=false;
    const id=revision,start=performance.now();
    let delay=16;
    try {
      const raw=await invoke('theme_surface',{refresh:!live,stop:false});
      if(id!==revision) return;
      const bytes=raw instanceof ArrayBuffer ? new Uint8Array(raw) : raw instanceof Uint8Array ? raw : new Uint8Array(raw);
      if(!bytes.length){
        if(moved){
          still=0;
          delay=0;
        } else {
          if(hasOrigin && hasWinPos && (capOriginX!==curWinX || capOriginY!==curWinY)){
            capOriginX=curWinX;
            capOriginY=curWinY;
            schedule();
          }
          delay=++still>16 ? 260 : still>6 ? 60 : 16;
        }
      } else if(bytes.length===1){
        if(live) forget();
        delay=550;
      } else {
        const view=new DataView(bytes.buffer,bytes.byteOffset,bytes.byteLength);
        const w=view.getUint16(0,true),h=view.getUint16(2,true);
        const ox=view.getInt32(4,true),oy=view.getInt32(8,true);
        if(bytes.length!==12+4*w*h) throw Error('Invalid theme surface');
        pixels=bytes.subarray(12);
        texW=w; texH=h;
        capOriginX=ox; capOriginY=oy;
        hasOrigin=true;
        if(!moved){
          curWinX=ox; curWinY=oy;
          hasWinPos=true;
        }
        live=upload=true;
        still=0;
        schedule();
      }
    } catch {
      if(live) forget();
      delay=700;
    } finally {
      pending=false;
      if(polling){
        const nextDelay=(id!==revision || moved) ? 0 : Math.max(0,delay-(performance.now()-start));
        timer=setTimeout(poll,nextDelay);
      }
    }
  }
  function sync(){
    const enabled=root.dataset.theme==='liquid-glass' && optics.settings.enabled && !reduced.matches &&
      !document.hidden && !document.querySelector('#pdfStudio[open],#imgLightbox:not(.is-hidden)');
    if(enabled && draw===undefined){
      draw=window.createStudioGlass?.(source,()=>{}) || null;
      if(draw){
        const output=host.querySelector('.optic-output');
        output.addEventListener('webglcontextlost',()=>{ lost=true; sync(); });
        output.addEventListener('webglcontextrestored',()=>{ lost=false; sync(); });
      }
    }
    const next=!!(enabled && draw && !lost);
    if(active!==next){
      active=next;
      if(active){
        changes.observe(document.body,{subtree:true,childList:true,attributes:true,attributeFilter:['class','hidden','open','aria-hidden'],attributeOldValue:true});
        size.observe(document.body);
        upload=true;
        invalidate();
      } else {
        changes.disconnect();
        size.disconnect();
        cancelAnimationFrame(frame);
        frame=0;
        draw?.clear();
        host.remove();
        root.removeAttribute('data-liquid-live');
        islands=[];
        candidates=[];
        scrollers=[];
        scrollerMap.clear();
        containerRef=null;
        pixels=null;
        texW=texH=0;
        hasOrigin=false;
        activeTrans=0;
        activeAnims=0;
        animUntil=0;
        headerAnimUntil=0;
        headerInnerEl=null;
      }
    }
    const sample=!!(active && invoke && optics.theme.desktop && optics.theme.window && document.hasFocus());
    if(sample!==polling){
      polling=sample;
      revision++;
      clearTimeout(timer);
      if(sample) poll();
      else {
        forget();
        invoke('theme_surface',{refresh:false,stop:true}).catch(()=>{});
      }
    }
  }
  const size=new ResizeObserver(invalidate);
  const changes=new MutationObserver(records=>{
    if(records.some(r=>{
      const t=r.target;
      if(host.contains(t) || t.closest?.('svg')) return false;
      if(r.type==='attributes' && r.attributeName==='class' && t.classList?.contains('st-header')){
        const prev=(r.oldValue||'').replace(/\bis-scrolled\b/g,'').trim().replace(/\s+/g,' ');
        const next=(t.getAttribute('class')||'').replace(/\bis-scrolled\b/g,'').trim().replace(/\s+/g,' ');
        if(prev===next) return false;
      }
      return true;
    })) invalidate();
  });
  new MutationObserver(sync).observe(root,{attributeFilter:['data-theme','data-glass-off']});
  const dialogs=new MutationObserver(sync);
  for(const el of document.querySelectorAll('#pdfStudio,#imgLightbox')) dialogs.observe(el,{attributeFilter:['open','class']});
  for(const type of ['focus','blur','pageshow']) window.addEventListener(type,sync);
  document.addEventListener('visibilitychange',sync);
  reduced.addEventListener('change',sync);
  window.addEventListener('glasschange',()=>{sync();schedule();});
  window.addEventListener('glassthemechange',()=>{upload=true;sync();schedule();});
  window.addEventListener('resize',invalidate);
  document.addEventListener('scroll',onScroll,{passive:true,capture:true});
  const onAnimStart=e=>{
    if(!active || !layoutAnims.test(e.animationName)) return;
    const t=e.target;
    if(!(t instanceof Element) || host.contains(t)) return;
    activeAnims++;
    animUntil=Math.max(animUntil,performance.now()+420);
    invalidate();
  };
  const onAnimDone=e=>{
    if(!active) return;
    const t=e.target;
    if(t instanceof Element && host.contains(t)) return;
    if(layoutAnims.test(e.animationName)){
      activeAnims=Math.max(0,activeAnims-1);
      if(activeAnims===0 && activeTrans===0) animUntil=0;
    }
    invalidate();
  };
  document.addEventListener('animationstart',onAnimStart,{passive:true});
  document.addEventListener('animationend',onAnimDone,{passive:true});
  document.addEventListener('animationcancel',onAnimDone,{passive:true});
  const animSel='.st-history-drawer,.st-composer-wrap,.st-suggestions,.st-chat-stream,.st-toast,.st-ai-shell';
  const onTransStart=e=>{
    if(!active || e.pseudoElement || !layoutProps.test(e.propertyName)) return;
    const t=e.target;
    if(!(t instanceof Element) || host.contains(t)) return;
    if(t.matches(animSel)){
      activeTrans++;
      animUntil=Math.max(animUntil,performance.now()+400);
      invalidate();
    } else if(t.classList?.contains('st-header-inner') && e.propertyName==='transform'){
      headerAnimUntil=Math.max(headerAnimUntil,performance.now()+400);
      scrollDirty=true;
      schedule();
    }
  };
  const onTransDone=e=>{
    if(!active || e.pseudoElement || !layoutProps.test(e.propertyName)) return;
    const t=e.target;
    if(!(t instanceof Element) || host.contains(t)) return;
    if(t.matches(animSel)){
      activeTrans=Math.max(0,activeTrans-1);
      if(activeTrans===0 && activeAnims===0) animUntil=0;
      invalidate();
    } else if(t.classList?.contains('st-header-inner') && e.propertyName==='transform'){
      headerAnimUntil=0;
      scrollDirty=true;
      schedule();
    } else if(e.propertyName==='transform'){
      invalidate();
    }
  };
  document.addEventListener('transitionstart',onTransStart,{passive:true});
  document.addEventListener('transitionend',onTransDone,{passive:true});
  document.addEventListener('transitioncancel',onTransDone,{passive:true});
  window.__TAURI__?.window?.getCurrentWindow?.()?.onMoved?.(e=>{
    moved=true;
    still=0;
    if(e?.payload && Number.isFinite(e.payload.x) && Number.isFinite(e.payload.y)){
      curWinX=e.payload.x;
      curWinY=e.payload.y;
      hasWinPos=true;
      // Zero-lag GPU UV motion compensation on every move event between async captures.
      if(live && hasOrigin) schedule();
    }
    if(!polling || pending) return;
    clearTimeout(timer);
    poll();
  });
  sync();
})();
