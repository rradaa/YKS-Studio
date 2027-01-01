// Run with playwright-core and pdf-lib on NODE_PATH, using installed Edge.
const {chromium} = require('playwright-core');
const {PDFDocument} = require('pdf-lib');
const assert = require('node:assert/strict');
const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');
const base = path.resolve(__dirname,'../frontend');
const server = http.createServer((req,res) => {
  const file = path.resolve(base,'.'+new URL(req.url,'http://localhost').pathname);
  if (!file.startsWith(base+path.sep) || !fs.existsSync(file) || !fs.statSync(file).isFile()) {
    res.writeHead(404).end(); return;
  }
  const mime = {'.js':'text/javascript','.html':'text/html','.css':'text/css','.wasm':'application/wasm'};
  res.setHeader('Content-Type',mime[path.extname(file)] || 'application/octet-stream');
  fs.createReadStream(file).pipe(res);
});

async function run(){
  const browser=await chromium.launch({channel:'msedge',headless:true});
  try {
    const context=await browser.newContext({viewport:{width:1366,height:845}});
    context.setDefaultTimeout(6000);
    const errors=[];
    context.on('page',p=>p.on('pageerror',e=>errors.push(e.message)));
    const url='http://127.0.0.1:'+server.address().port+'/';
    const page=await context.newPage();
    await page.goto(url+'index.html');
    const openGlass=async()=>{
      await page.click('#settingsBtn');
      await page.click('[data-set-nav="sec-glass"]');
      await page.locator('.glass-preview').waitFor();
    };
    await openGlass();
    if(process.env.OPTIC_PREVIEW) await page.locator('.st-settings-grid').screenshot({path:'tmp/glass-settings.png'});
    const preview=page.locator('.glass-preview');
    const original=await preview.screenshot();
    await page.locator('#glassControls [name=bend]').press('Home');
    assert(!original.equals(await preview.screenshot()));
    await page.click('#glassReset');
    for(const key of ['blur','bend','dispersion','shine']){
      await page.locator('#glassControls [name='+key+']').press('ArrowRight');
    }
    await page.reload();
    await openGlass();
    assert.deepEqual(await page.evaluate(()=>studioOptics.settings),{enabled:true,blur:101,bend:101,dispersion:101,shine:101});
    await page.click('#glassToggle');
    assert(await page.locator('#glassControls input').first().isDisabled());
    assert.equal(await page.locator('.glass-preview').evaluate(el=>getComputedStyle(el).backdropFilter),'none');
    await page.click('#glassReset');
    assert.equal(await page.locator('#glassControls input').first().inputValue(),'100');
    await page.click('#settingsModalClose');
    // The desktop itself is composed by Windows. Check the alpha reaching it,
    // persisted controls, theme isolation and bounded SVG work in Edge.
    await page.click('#settingsBtn');
    await page.click('[data-theme-opt="liquid-glass"]');
    await page.click('#openLiquidSettings');
    const windowSlider=page.locator('#liquidControls [name=window]');
    const panelSlider=page.locator('#liquidControls [name=panel]');
    const background=()=>page.evaluate(()=>getComputedStyle(document.documentElement).backgroundColor);
    await windowSlider.press('Home');
    assert.equal(await background(),'rgb(12, 12, 13)');
    await windowSlider.press('End');
    await panelSlider.press('ArrowLeft');
    await page.reload();
    assert.equal(await background(),'rgba(12, 12, 13, 0.62)');
    assert.equal(await panelSlider.inputValue(),'63');
    for(const tab of ['Branches','Mistakes','AI','General']){
      await page.click('#dock'+tab);
      assert(await page.locator('#dock'+tab).evaluate(el=>el.classList.contains('is-active')));
    }
    const cdp=await context.newCDPSession(page);
    await cdp.send('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-transparency',value:'reduce'}]});
    assert.equal(await background(),'rgb(12, 12, 13)');
    await cdp.send('Emulation.setEmulatedMedia',{features:[]});
    await page.setViewportSize({width:980,height:700});
    await openGlass();
    await page.waitForSelector('[data-liquid-live] #settingsModal .liquid-world .optic-output');
    const themeCanvas=page.locator('.liquid-world .optic-output');
    const checkGPU=()=>themeCanvas.evaluate(c=>c.getContext('webgl2').getError());
    assert.equal(await checkGPU(),0);
    await page.waitForTimeout(450);
    const updates=await page.evaluate(async()=>{
      let maps=0,draws=0;
      const gl=document.querySelector('.liquid-world .optic-output').getContext('webgl2');
      const draw=gl.drawArrays.bind(gl);
      const drawInst=gl.drawArraysInstanced.bind(gl);
      gl.drawArrays=(...args)=>{draws++; draw(...args);};
      gl.drawArraysInstanced=(...args)=>{draws++; drawInst(...args);};
      const observer=new MutationObserver(records=>maps+=records.length);
      observer.observe(document.body,{subtree:true,attributeFilter:['href']});
      await new Promise(resolve=>setTimeout(resolve,1000));
      observer.disconnect();
      gl.drawArrays=draw;
      gl.drawArraysInstanced=drawInst;
      return {maps,draws};
    });
    console.log('Idle theme updates/1s:',updates);
    assert.deepEqual(updates,{maps:0,draws:0});
    const lose=await themeCanvas.evaluateHandle(c=>c.getContext('webgl2').getExtension('WEBGL_lose_context'));
    await lose.evaluate(ext=>ext.loseContext());
    await page.waitForFunction(()=>document.querySelector('.is-settings').style.getPropertyValue('--panel-optic'));
    await lose.evaluate(ext=>ext.restoreContext());
    await page.waitForSelector('[data-liquid-live] .liquid-world .optic-output');
    await page.click('#glassToggle');
    assert.equal(await background(),'rgb(12, 12, 13)');
    assert(await windowSlider.isDisabled());
    await page.click('#glassReset');
    assert.equal(await windowSlider.inputValue(),'32');
    assert.equal(await panelSlider.inputValue(),'64');
    await page.click('[data-set-nav="sec-tema"]');
    await page.click('[data-theme-opt="obsidian"]');
    assert.equal(await background(),'rgb(9, 9, 11)');
    assert.equal(await page.locator('[style*="--panel-optic"]').count(),0);
    await page.click('[data-theme-opt="liquid-glass"]');
    await page.click('#settingsModalClose');
    await page.setViewportSize({width:1366,height:845});
    const prefs=await context.newPage();
    await prefs.goto(url+'index.html');
    await prefs.click('#settingsBtn');
    await prefs.click('[data-set-nav="sec-glass"]');
    await page.click('#openPdf');
    const doc=await PDFDocument.create();
    const sheet=doc.addPage([900,2000]);
    const {rgb}=require('pdf-lib');
    for(let i=0;i<40;i++) sheet.drawRectangle({x:i*22,y:1770,width:13,height:230,color:rgb(.1,.35,.95)});
    sheet.drawRectangle({x:0,y:0,width:900,height:1770,color:rgb(1,.22,.05)});
    await page.locator('#pdfStudio input[type=file]').setInputFiles({name:'Glass.pdf',mimeType:'application/pdf',buffer:Buffer.from(await doc.save())});
    await page.locator('.pane.active:not([aria-busy]) .ink').waitFor();
    const header=page.locator('#pdfStudio header');
    await page.mouse.move(0,0);
    await page.waitForTimeout(600);
    assert.equal(await header.locator('canvas').count(),0);
    const before=await header.screenshot();
    if(process.env.OPTIC_PREVIEW) fs.writeFileSync('tmp/optic-black.png',before);
    await page.locator('.pane .scroll').evaluate(el=>el.scrollTop=500);
    await page.waitForTimeout(250);
    assert(before.equals(await header.screenshot()),'PDF color leaked into header');
    assert(await page.evaluate(()=>document.querySelector('#pdfStudio header').getBoundingClientRect().bottom
      <document.querySelector('.pane .scroll').getBoundingClientRect().top));

    // Feed the same binary protocol as the native Windows client-area sampler.
    const rail=await context.newPage();
    await rail.setViewportSize({width:56,height:228});
    await rail.route('**/optic-scene.js',async route=>{
      const source=fs.readFileSync(path.join(base,'optic-scene.js'),'utf8');
      await route.fulfill({contentType:'text/javascript',body:`
        window.mode=1; window.reads=0; window.busy=0; window.peak=0;
        let previous;
        window.__TAURI__={
          window:{getCurrentWindow:()=>({onMoved:fn=>window.moveTest=fn})},
          core:{invoke:async(name,{refresh})=>{
            if(name!=='launcher_surface') throw Error(name);
            window.reads++;
            window.peak=Math.max(window.peak,++window.busy);
            await new Promise(r=>setTimeout(r,6));
            window.busy--;
            if(!refresh && previous===mode) return new ArrayBuffer(0);
            previous=mode;
            if(!mode)return new Uint8Array([0]).buffer;
            const bytes=new Uint8Array(4+4*innerWidth*innerHeight);
            new Uint16Array(bytes.buffer,0,2).set([innerWidth,innerHeight]);
            for(let y=0;y<innerHeight;y++) for(let x=0;x<innerWidth;x++){
              const color=mode===1?[15,(y%31)*6,215,255]:mode===2?[254,249,246,255]:[190,15,30,255];
              bytes.set(color,4+4*(x+innerWidth*y));
            }
            return bytes.buffer;
          }}
        };
        ${source}
      `});
    });
    await rail.goto(url+'floating-launcher.html');
    await rail.locator('.glass-ready').waitFor();
    await rail.waitForTimeout(550);
    const blue=await rail.screenshot({omitBackground:true});
    if(process.env.OPTIC_PREVIEW) fs.writeFileSync('tmp/optic-blue.png',blue);
    const draws=await rail.evaluate(async()=>{
      const gl=document.querySelector('.optic-output').getContext('webgl2');
      const draw=gl.clear.bind(gl);
      let n=0;
      gl.clear=mask=>{ n++; draw(mask); };
      await new Promise(r=>setTimeout(r,350));
      return n;
    });
    assert.equal(draws,0);
    await prefs.click('#glassToggle');
    await rail.waitForFunction(()=>!studioOptics.settings.enabled);
    const paused=await rail.evaluate(()=>reads);
    await rail.waitForTimeout(220);
    assert.equal(await rail.evaluate(()=>reads),paused);
    await prefs.click('#glassReset');
    await rail.locator('.glass-ready').waitFor();
    await prefs.close();
    await rail.evaluate(()=>window.mode=2);
    await rail.locator('#compactRail[data-bright]').waitFor();
    assert(!blue.equals(await rail.screenshot({omitBackground:true})));
    await rail.evaluate(()=>{
      window.mode=3;
      const interval=setInterval(moveTest,2);
      setTimeout(()=>clearInterval(interval),300);
    });
    await rail.locator('#compactRail:not([data-bright])').waitFor();
    await rail.waitForFunction(()=>document.querySelector('.optic-scene').getContext('2d').getImageData(12,90,1,1).data[0]===190);
    await rail.locator('.is-expand').click();
    await rail.setViewportSize({width:836,height:102});
    await rail.locator('#dockPanel').waitFor();
    await rail.waitForFunction(()=>document.querySelector('.optic-output').width===836);
    await rail.locator('#collapseBtn').click();
    await rail.setViewportSize({width:56,height:228});
    await rail.locator('#compactRail').waitFor();
    assert.equal(await rail.evaluate(()=>peak),1);
    await rail.evaluate(()=>window.mode=0);
    await rail.waitForFunction(()=>document.querySelector('.optic-scene').getContext('2d').getImageData(12,90,1,1).data[3]===0);
    await rail.evaluate(()=>{
      window.ext=document.querySelector('.optic-output').getContext('webgl2').getExtension('WEBGL_lose_context');
      window.ext.loseContext();
    });
    await rail.locator('.fl-root:not(.glass-ready)').waitFor();
    await rail.waitForTimeout(200);
    await rail.evaluate(()=>window.ext.restoreContext());
    await rail.locator('.glass-ready').waitFor();
    const overlay=await context.newPage();
    await overlay.addInitScript(()=>{
      const handlers={};
      window.__TAURI__={event:{
        listen:async(name,fn)=>{handlers[name]=fn;},
        emit:async()=>{}
      }};
      window.fire=(name,payload)=>handlers[name]({payload});
      window.alpha=(canvas,x,y)=>canvas.getContext('2d').getImageData(x,y,1,1).data[3];
    });
    await overlay.goto(url+'draw-overlay.html');
    await overlay.evaluate(()=>{
      fire('overlay:state',{open:true});
      fire('overlay:tool',{tool:'laser'});
    });
    await overlay.mouse.move(60,80);
    await overlay.mouse.down();
    await overlay.mouse.move(220,80,{steps:5});
    await overlay.mouse.up();
    await overlay.waitForFunction(()=>alpha(liveCanvas,200,80)>0);
    await overlay.waitForFunction(()=>alpha(liveCanvas,200,80)===0);
    assert.equal(await overlay.evaluate(()=>alpha(inkCanvas,200,80)),0);
    await overlay.evaluate(()=>fire('overlay:tool',{tool:'pen'}));
    await overlay.mouse.down();
    await overlay.mouse.move(360,80,{steps:6});
    await overlay.waitForFunction(()=>alpha(liveCanvas,240,80)>0);
    await overlay.mouse.up();
    assert.equal(await overlay.evaluate(()=>alpha(liveCanvas,240,80)),0);
    assert.equal(await overlay.evaluate(()=>alpha(inkCanvas,240,80)),255);
    const fallback=await context.newPage();
    await fallback.addInitScript(()=>{
      const get=HTMLCanvasElement.prototype.getContext;
      HTMLCanvasElement.prototype.getContext=function(kind,...args){
        return kind==='webgl2'?null:get.call(this,kind,...args);
      };
    });
    await fallback.goto(url+'floating-launcher.html');
    await fallback.waitForFunction(()=>getComputedStyle(document.querySelector('.fl-rail')).backdropFilter.includes('url'));
    assert.deepEqual(errors,[]);
    console.log('PDF isolation, live glass, idle, movement, dock, context recovery and fallback OK');
  } finally {await browser.close();}
}
server.listen(0,'127.0.0.1',()=>run().catch(e=>{console.error(e);process.exitCode=1}).finally(()=>server.close()));
