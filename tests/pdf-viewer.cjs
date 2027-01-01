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
async function sample(name) {
  const doc = await PDFDocument.create();
  for (let i=1;i<=12;i++) doc.addPage([460,900]).drawText(name+' sample '+i,{x:40,y:240});
  return {name:name+'.pdf',mimeType:'application/pdf',buffer:Buffer.from(await doc.save())};
}
async function run() {
  const browser = await chromium.launch({channel:'msedge',headless:true});
  try {
    const context=await browser.newContext({viewport:{width:1100,height:740}});
    const page=await context.newPage();
    page.setDefaultTimeout(15000);
    const errors = [];
    page.on('pageerror',e => {console.error(e);errors.push(e.message)});
    const pdf = page.locator('#pdfStudio');
    const click = s => pdf.locator(s).first().click();
    const ink = pdf.locator('.pane.active .ink');
    const ready = () => pdf.locator('.pane.active:not([aria-busy]) .ink').waitFor({state:'visible'});
    const press = k => page.keyboard.press(k);
    const pages = () => pdf.locator('.controls input').evaluateAll(inputs => inputs.map(i=>i.value));
    await page.route('**/pdf-viewer.js',async route=>{
      const script=fs.readFileSync(path.join(base,'pdf-viewer.js'),'utf8');
      await route.fulfill({contentType:'text/javascript',body:script.replace('const bridge=window.__TAURI__', 'const bridge=window.mockBridge')});
    });
    await page.addInitScript(()=>{
      window.requests=[];
      window.mockBridge={event:{
        listen:async(name,cb)=>{if(name==='pdf:stroke')window.onStroke=cb; if(name==='pdf:action')window.onAction=cb;},
        emit:async(name,payload)=>{if(name==='pdf:areas') window.areas=payload;}
      },core:{invoke:async(cmd,args)=>{
        if(cmd!=='pdf_gemini')throw Error(cmd);
        window.requests.push(args);
        return 'Belge örneği [3]';
      }}};
      window.speechSynthesis.speak=u=>{window.reading=u.text;};
    });
    await page.goto('http://127.0.0.1:'+server.address().port+'/index.html');
    await page.click('#openPdf');
    const second = await sample('B');
    second.name='YKS_Studio_10_Sayfalik_Deneme_TYT_Matematik_Cozumleri_2026.pdf';
    await pdf.locator('input[type=file]').setInputFiles([await sample('A'),second]);
    await pdf.locator('.tab').nth(1).waitFor();
    await ready();
    await pdf.locator('.thumb canvas').first().waitFor();
    await page.emulateMedia({reducedMotion:'reduce'});
    await pdf.locator('.switcher select').selectOption({index:0});
    await ready();
    assert.match(await pdf.locator('.tab.active').innerText(),/A.pdf/);
    await pdf.locator('.switcher select').selectOption({index:1});
    await ready();
    for(const width of [1440,1221,1024,980,768,540,390,1100]) {
      await page.setViewportSize({width,height:740});
      await page.waitForTimeout(160);
      const layout=await pdf.evaluate(root=>{
        const box=s=>root.querySelector(s).getBoundingClientRect();
        const brand=box('.brand'),nav=box('.controls:not([hidden])'),actions=box('.header-actions');
        const buttons=Array.from(root.querySelectorAll('.brand .active [data-icon], .brand [data-act=open]'));
        return {
          overlap:brand.right>actions.left || (nav.top<brand.bottom && (brand.right>nav.left || nav.right>actions.left)),
          clipped:buttons.some(b=>b.getBoundingClientRect().right>brand.right) || actions.right>innerWidth,
          sizes:buttons.map(b=>[b.offsetWidth,b.offsetHeight,Math.round(b.getBoundingClientRect().top-brand.top)]),
          duplicate:!!root.querySelector('.switcher .st-cselect-wrap'),
          pageOverflow:root.scrollWidth>innerWidth
        };
      });
      assert.deepEqual(layout,{overlap:false,clipped:false,sizes:Array(3).fill([32,32,7]),duplicate:false,pageOverflow:false},'PDF header at '+width);
      if(process.env.PDF_SCREEN && [1440,980,390].includes(width)) await page.screenshot({path:process.env.PDF_SCREEN+'.'+width+'.png'});
    }
    await click('[data-act=sidebar]');
    await pdf.locator('.rail').waitFor({state:'hidden'});
    await click('[data-act=sidebar]');
    await pdf.locator('.rail').waitFor();
    assert.equal(await pdf.evaluate(el=>el.getAnimations({subtree:true}).length),0);
    await page.emulateMedia({reducedMotion:'no-preference'});
    await ready();
    await click('[data-act=tools]');
    await click('[data-act=sidebar]');
    await pdf.locator('.rail').waitFor({state:'hidden'});
    await click('[data-act=sidebar]');
    await pdf.locator('.rail').waitFor();
    await page.waitForTimeout(500);
    await pdf.locator('.layout-count').selectOption('12');
    const gridReady=()=>page.waitForFunction(()=>document.querySelectorAll('#pdfStudio .pane:not([aria-busy]) .ink').length===12);
    await gridReady();
    assert.deepEqual(await pages(),Array.from({length:12},(_,i)=>String(i+1)));
    await pdf.locator('.pane').nth(7).locator('.ink').click();
    await press('PageDown');
    await ready();
    assert.equal((await pages())[7],'9');
    await page.reload();await gridReady();
    assert.equal((await pages())[7],'9');
    assert.equal(await pdf.locator('.pane.active .page-badge').innerText(),'9 / 12');
    await pdf.locator('.pane').first().locator('.ink').click();
    await pdf.locator('.layout-count').selectOption('1');
    await ready();
    assert.deepEqual(await pages(),['1']);
    await click('[data-act=split]');
    await ready();
    await press('PageDown');
    await ready();
    assert.deepEqual(await pages(),['1','2']);
    await click('[data-panel=marks]');
    await pdf.locator('aside input').fill('Yarın buradan');
    await press('Enter');
    await click('[data-panel=pages]');
    assert.equal(await pdf.locator('[data-mode=pen]').count(),0);
    await click('[data-panel=edit]');
    await click('[data-mode-tool=highlight]');
    const box = await ink.boundingBox();
    async function drag() {
      await page.mouse.move(box.x+60,box.y+55);
      await page.mouse.down();
      await page.mouse.move(box.x+155,box.y+110,{steps:8});
      await page.mouse.up();
    }
    await drag();
    await click('[data-panel=pages]');
    assert.match(await pdf.locator('.thumb.active').innerText(),/◆.*✎/);
    await click('[data-mode=focus]');
    await drag();
    await pdf.locator('.shade:visible').waitFor();
    await page.evaluate(()=>{
      const draw=CanvasRenderingContext2D.prototype.drawImage;
      window.tileCount=0;
      CanvasRenderingContext2D.prototype.drawImage=function(src,...args){
        if(this.canvas.closest('.lens') && src.width===896 && src.height===896) window.tileCount++;
        return draw.call(this,src,...args);
      };
    });
    await page.keyboard.down('m');
    await pdf.locator('.lens:visible').waitFor();
    assert.equal(await pdf.locator('.lens').evaluate(el=>el.classList.contains('visible')),true);
    await page.waitForFunction(()=>window.tileCount>0);
    assert.ok(await page.locator('.st-dock').evaluate(el=>getComputedStyle(el).backdropFilter.includes('studioOptic')));
    await page.keyboard.up('m');
    await page.keyboard.down('m');
    await page.keyboard.down('m');
    await page.waitForFunction(()=>{
      const lens=document.querySelector('#pdfStudio .lens');
      return lens.classList.contains('visible') && getComputedStyle(lens).scale==='1' &&
        getComputedStyle(lens).opacity==='1';
    });
    const location=await pdf.locator('.lens').boundingBox();
    assert.ok(location.x>=0 && location.y>=0 && location.x+location.width<=1101 && location.y+location.height<=741);
    await page.keyboard.up('m');
    await pdf.locator('.lens').waitFor({state:'hidden'});
    await press('Escape');
    await press('Control+Tab');
    await ready();
    assert.deepEqual(await pages(),['1','1']);
    await press('Control+f');
    await pdf.locator('aside input[type=search]').fill('sample 7');
    await click('.search div button');
    await ready();
    assert.deepEqual(await pages(),['1','7']);
    await pdf.locator('.hit:visible').waitFor();
    await page.setViewportSize({width:980,height:700});
    await page.waitForTimeout(350);
    if (process.env.PDF_SCREEN) await page.screenshot({path:process.env.PDF_SCREEN});
    await page.setViewportSize({width:1100,height:740});
    await page.waitForTimeout(350);
    await pdf.locator('.hit:visible').waitFor();
    await click('.controls:visible [title="Yakınlaştır"]');
    await ready();
    await pdf.locator('.pane.active .scroll').evaluate(el => el.scrollTop=105);
    await page.waitForTimeout(150);
    await click('.tab.active [title="Sabitle"]');
    await page.reload();
    await ready();
    await pdf.locator('.ink:visible').nth(1).waitFor();
    assert.deepEqual(await pages(),['1','7']);
    assert.equal(await pdf.locator('.pane.active .scroll').evaluate(el=>el.scrollTop),105);
    assert.equal(await pdf.locator('.tab:first-child [title="Sabitlemeyi kaldır"]').count(),1);
    await click('[data-act=swap]');
    await ready();
    assert.deepEqual(await pages(),['7','1']);
    await click('[data-act=split]');
    await ready();
    await press('Control+Tab');
    await ready();
    await click('[data-panel=pages]');
    assert.match(await pdf.locator('.thumb').nth(1).innerText(),/◆.*✎/);
    await click('.tab.active [title="Sekmeyi kapat"]');
    await ready();
    assert.deepEqual(await pages(),['7']);
    assert.equal(await pdf.locator('.controls [title="Genişliğe sığdır"]').textContent(),'%120');
    await pdf.locator('input[type=file]').setInputFiles([second]);
    await pdf.locator('.tab').nth(1).waitFor();
    await ready();
    assert.match(await pdf.locator('.thumb').nth(1).innerText(),/◆.*✎/);
    await click('[data-panel=marks]');
    assert.match(await pdf.locator('.mark').innerText(),/Yarın buradan/);
    const marksSearch = pdf.getByLabel('Yer imlerinde ara');
    await marksSearch.fill('eşleşmez');
    assert.equal(await pdf.locator('.mark').isVisible(),false);
    await marksSearch.fill('yarın');
    await click('.mark [title="Yer imini yeniden adlandır"]');
    await pdf.getByLabel('Yeni yer imi adı').fill('Geometri');
    await press('Enter');
    await marksSearch.fill('geometri');
    assert.match(await pdf.locator('.mark').innerText(),/Geometri/);
    await click('.mark button');
    await ready();
    await press('Home');
    await ready();
    assert.deepEqual(await pages(),['1']);
    await press('Control+g');
    assert.equal(await page.evaluate(()=>document.activeElement.tagName),'INPUT');
    await press('2');
    await press('Enter');
    await ready();
    assert.deepEqual(await pages(),['2']);
    await press('Control+z');
    await click('[data-panel=pages]');
    assert.doesNotMatch(await pdf.locator('.thumb.active').innerText(),/✎/);
    await press('Escape');
    await pdf.waitFor({state:'hidden'});
    await press('Alt+5');
    await ready();
    assert.deepEqual(await pages(),['2']);
    await page.evaluate(()=>{
      window.showSaveFilePicker=async()=>({createWritable:async()=>({
        write:async blob=>{window.result=blob;},close:async()=>{}
      })});
    });
    await press('Control+=');
    await page.waitForFunction(()=>document.querySelector('#pdfStudio .controls [title="Genişliğe sığdır"]').textContent==='%120');
    assert.equal(await ink.isVisible(),true);
    await press('Control+-');
    assert.equal(await pdf.locator('[data-act=full]').count(),0);
    await press('F11');
    await page.waitForFunction(()=>document.fullscreenElement!==null);
    assert.equal(await pdf.locator('[data-act=full]').count(),0);
    await press('F11');
    await click('[data-panel=edit]');
    await page.waitForTimeout(350);await ready();
    for(const [kind,text,y] of [['note','İşaretli çözüm',45],['text','Türkçe 123',150]]){
      await click('[data-mode-tool='+kind+']');
      await ink.click({position:{x:50,y}});
      await pdf.locator('.pdfPrompt input').fill(text);
      await press('Enter');
      await pdf.locator('.pdfPrompt').waitFor({state:'detached'});
    }
    await click('[data-mode-tool=underline]');
    const r=await ink.boundingBox();
    await page.mouse.move(r.x+60,r.y+240);
    await page.mouse.down();await page.mouse.move(r.x+160,r.y+265);await page.mouse.up();
    await click('[data-mode-tool=edit]');
    await click('.edit-help button:has-text("Altını çiz")');
    await pdf.locator('.pdfPrompt input[type=color]').fill('#123456');
    await click('.pdfPrompt .primary');
    await pdf.locator('.pdfPrompt').waitFor({state:'detached'});
    await click('.edit-help button:has-text("Altını çiz")');
    assert.equal(await pdf.locator('.pdfPrompt input').inputValue(),'#123456');
    await click('.pdfPrompt button:has-text("Sil")');
    await pdf.locator('.pdfPrompt').waitFor({state:'detached'});
    assert.equal(await pdf.locator('.edit-help button').count(),2);
    await click('[data-act=undo]');
    assert.equal(await pdf.locator('.edit-help button').count(),3);
    await press('Escape');
    const overlay=await context.newPage();
    const areas=await page.evaluate(()=>window.areas);
    assert.equal(areas[0].page,2);
    await overlay.addInitScript(areas=>{
      window.listeners={};
      window.erased=[];
      window.__TAURI__={event:{
        listen:async(name,listener)=>{window.listeners[name]=listener; if(name==='pdf:areas') listener({payload:areas});},
        emit:async(name,payload)=>{if(name==='pdf:stroke') {
          if(payload.erase) window.erased.push(payload);
          else window.stroke=payload;
        }
        if(name==='pdf:action') window.action=payload;
        if(name==='overlay:history') window.availability=payload;}
      }};
    },areas);
    await overlay.goto(new URL('draw-overlay.html',page.url()).href);
    const pos=await overlay.evaluate(()=>[screenX,screenY]);
    const x=areas[0].left-pos[0]+100, y=areas[0].top-pos[1]+340;
    await overlay.mouse.move(x,y);await overlay.mouse.down();
    await overlay.mouse.move(x+125,y+50,{steps:12});await overlay.mouse.up();
    const stroke=await overlay.evaluate(()=>window.stroke);
    assert.ok(stroke.line.points.length>=2);
    await page.evaluate(payload=>window.onStroke({payload}),stroke);
    const pixelAt=point=>ink.evaluate((c,[x,y])=>c.getContext('2d').getImageData(x*c.width,y*c.height,1,1).data[3],point);
    const middle=stroke.line.points[Math.floor(stroke.line.points.length/2)];
    assert.ok(await pixelAt(middle));
    const syncHistory=async()=>{
      const areas=await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>resolve(window.areas))));
      return overlay.evaluate(payload=>{
        window.listeners['pdf:areas']({payload});
        return window.availability;
      },areas);
    };
    assert.equal((await syncHistory()).canUndo,true);
    const island=async action=>{
      const payload=await overlay.evaluate(action=>{
        window.action=null;
        window.listeners['overlay:action']({payload:{action}});
        return window.action;
      },action);
      assert.equal(payload.action,action);
      await page.evaluate(payload=>window.onAction({payload}),payload);
      return syncHistory();
    };
    await overlay.evaluate(()=>window.listeners['overlay:tool']({payload:{tool:'eraser',eraserSize:24}}));
    const ex=x+(middle[0]-stroke.line.points[0][0])*areas[0].w, ey=y+(middle[1]-stroke.line.points[0][1])*areas[0].h;
    await overlay.mouse.move(ex,ey-35);
    await overlay.mouse.down();
    await overlay.mouse.move(ex,ey+35,{steps:9});
    await overlay.mouse.up();
    const erases=await overlay.evaluate(()=>window.erased);
    assert.ok(erases.length);
    await page.evaluate(batch=>batch.forEach(payload=>window.onStroke({payload})),erases);
    assert.equal(await pixelAt(middle),0);
    assert.ok(await pixelAt(stroke.line.points[1]));
    assert.equal((await island('undo')).canRedo,true);
    assert.ok(await pixelAt(middle));
    await island('redo');
    assert.equal(await pixelAt(middle),0);
    await island('clear');
    assert.equal(await pixelAt(stroke.line.points[1]),0);
    await island('undo');
    assert.ok(await pixelAt(stroke.line.points[1]));
    await island('undo');
    assert.ok(await pixelAt(middle));
    await overlay.close();
    await page.bringToFront();
    await click('[data-icon=rotate]');
    await ready();
    const rotated=await ink.boundingBox();
    assert.ok(rotated.width>rotated.height);
    const rotatedArea=await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>resolve(window.areas[0]))));
    assert.equal(rotatedArea.turn,1);
    assert.ok(Math.abs(rotatedArea.x-rotated.x-await page.evaluate(()=>screenX))<30);
    await page.evaluate(payload=>window.onStroke({payload}),{...rotatedArea,erase:true,gesture:'rotated',line:{width:.04,points:[[1-middle[1],middle[0]]]}});
    assert.equal(await pixelAt(middle),0);
    await click('[data-act=undo]');
    assert.ok(await pixelAt(middle));
    for(let i=0;i<3;i++){await click('[data-icon=rotate]');await ready();}
    await press('Control+s');
    await page.waitForFunction(()=>window.result?.type==='application/pdf');
    const saved=Buffer.from(await page.evaluate(async()=>Array.from(new Uint8Array(await window.result.arrayBuffer()))));
    const doc=await PDFDocument.load(saved);
    assert.equal(doc.getPage(1).node.Annots().size(),4);
    const {PDFName}=require('pdf-lib');
    assert.equal(doc.getPage(1).node.Annots().lookup(3).get(PDFName.of('Subtype')).toString(),'/Ink');
    await pdf.locator('input[type=file]').setInputFiles({name:'Saved.pdf',mimeType:'application/pdf',buffer:saved});
    await pdf.locator('.tab.active').filter({hasText:'Saved.pdf'}).waitFor();
    await ready();
    await press('PageDown');await ready();
    await ink.click({position:{x:52,y:47}});
    assert.equal(await pdf.locator('.pdfPrompt input').inputValue(),'İşaretli çözüm');
    await press('Enter');
    await click('[data-panel=file]');
    await click('aside button:has-text("Düz metin")');
    await page.waitForFunction(()=>window.result.type==='text/plain');
    const txt=await page.evaluate(()=>window.result.text());
    assert.match(txt,/Türkçe 123/);
    assert.match(txt,/İşaretli çözüm/);
    await press('Control+f');
    await click('summary');
    await pdf.locator('label').filter({hasText:'Yalnızca yorumlar'}).click();
    await pdf.locator('input[type=search]').fill('çözüm');
    await pdf.locator('aside mark').first().waitFor();
    await click('[data-panel=ocr]');
    await click('aside button:has-text("Sayfayı tara")');
    await page.waitForFunction(()=>document.querySelector('#pdfStudio .ocr textarea')?.value.length>0,null,{timeout:30000});
    assert.match(await pdf.locator('.ocr textarea').inputValue(),/sample/i);
    const recognized=await pdf.locator('.ocr textarea').inputValue();
    await page.reload();
    await ready();
    assert.equal(await pdf.locator('.ocr textarea').inputValue(),recognized);
    assert.ok(await pdf.locator('.ocr textarea').evaluate(el=>el.clientHeight>el.parentElement.clientHeight*.55));
    console.log('PDF export, comments, full screen, search, OCR and persistence OK');
    await click('[data-panel=ai]');
    await click('aside button:has-text("Özetle")');
    await click('.conversation button');
    await ready();
    assert.deepEqual(await pages(),['3']);
    await pdf.locator('.ai-actions select').selectOption('gemini-flash-latest');
    await pdf.locator('.ai-box input[type=file]').setInputFiles(await sample('Attachment'));
    await pdf.locator('.ai-file').waitFor();
    await pdf.locator('aside textarea').fill('sample 5');
    await click('aside button:has-text("Gönder")');
    await pdf.locator('.conversation strong').nth(1).waitFor();
    await pdf.locator('.ai-answer').nth(1).waitFor();
    await click('aside [aria-label="Yeni sohbet"]');
    await pdf.locator('.ai-welcome').waitFor();
    await click('aside [aria-label="Sohbet geçmişi"]');
    await click('.ai-history button:has-text("Belgeyi özetle")');
    await pdf.locator('.ai-answer').nth(1).waitFor();
    const requests=await page.evaluate(()=>window.requests);
    assert.equal(requests[1].model,'gemini-flash-latest');
    assert.equal(requests[1].mime,'application/pdf');
    assert.equal(Buffer.from(requests[1].image,'base64').subarray(0,5).toString(),'%PDF-');
    assert.match(requests[0].prompt,/\[12\]/);
    assert.ok(requests[1].prompt.length<requests[0].prompt.length+100);
    await click('[data-panel=read]');
    await click('aside button:has-text("Sayfayı oku")');
    await page.waitForFunction(()=>window.reading?.includes('sample 3'));
    await press('Control+f');
    await click('summary');
    await pdf.locator('label').filter({hasText:'Tüm açık'}).click();
    await pdf.locator('input[type=search]').fill('A sample 9');
    await click('.search div button');
    await ready();
    assert.deepEqual(await pages(),['9']);
    await click('[data-panel=outline]');
    await pdf.locator('aside.outline p').waitFor();
    await click('[data-panel=notes]');
    await pdf.locator('aside.notes input').fill('Sayfa notu');
    await press('Enter');
    await pdf.locator('aside.notes .mark').waitFor();
    await click('[data-icon=bookmark]');
    assert.equal(await pdf.locator('[data-icon=bookmark]').getAttribute('aria-pressed'),'true');
    const area=await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>resolve(window.areas[0]))));
    assert.equal(area.page,9);
    await page.evaluate(a=>window.onStroke({payload:{...a,line:{points:[[.3,.3],[.8,.3]],width:.03,color:'#facc15',alpha:.34}}}),area);
    assert.ok(await pixelAt([.5,.3]));
    await page.evaluate(a=>window.onAction({payload:{...a,action:'clear'}}),area);
    assert.equal(await pixelAt([.5,.3]),0);
    await page.reload();
    await ready();
    assert.equal(await pixelAt([.5,.3]),0);
    assert.match(await pdf.locator('aside.notes .mark').innerText(),/Sayfa notu/);
    assert.equal(await pdf.locator('[data-icon=bookmark]').getAttribute('aria-pressed'),'true');
    console.log('PDF eraser, clear, undo/redo, rotation and preserved notes OK');
    await pdf.locator('input[type=file]').setInputFiles(path.join(__dirname,'password.pdf'));
    await pdf.locator('input[type=password]').fill('wrong');
    await press('Enter');
    await pdf.locator('strong').filter({hasText:'Parola yanlış'}).waitFor();
    await pdf.locator('input[type=password]').fill('abc123');
    await press('Enter');
    await pdf.locator('.tab.active').filter({hasText:'password.pdf'}).waitFor();
    await ready();
    const launcher=await page.context().newPage();
    await launcher.goto(new URL('floating-launcher.html',page.url()).href);
    await launcher.setViewportSize({width:56,height:228});
    assert.ok(await launcher.locator('#compactRail').evaluate(el=>getComputedStyle(el,'::before').maskComposite.includes('exclude')));
    await launcher.locator('.is-expand').click();
    await launcher.setViewportSize({width:836,height:102});
    await launcher.locator('#dockPanel').waitFor();
    await launcher.waitForTimeout(500);
    assert.ok(await launcher.evaluate(()=>[...document.querySelectorAll('.fl-row')].every(e=>e.scrollWidth<=e.clientWidth)));
    await launcher.click('#collapseBtn');
    await launcher.locator('#compactRail').waitFor();
    await launcher.evaluate(()=>{
      document.querySelector('[data-color="#fafafa"]').click();
      document.querySelector('[data-board=whiteboard]').click();
    });
    await launcher.reload();
    assert.equal(await launcher.locator('.fl-swatch.is-active').getAttribute('data-color'),'#fafafa');
    await launcher.close();
    console.log('Password, multi-file search, pen color, simulated Gemini and speech OK');
    await press('Escape');
    await pdf.waitFor({state:'hidden'});
    assert.equal(await page.evaluate(()=>!!window.PhotoStudio),false);
    const image=await page.evaluate(()=>{
      const canvas=document.createElement('canvas');canvas.width=512;canvas.height=384;
      canvas.getContext('2d').fillRect(0,0,256,192);
      return canvas.toDataURL().split(',')[1];
    });
    for(let i=0;i<2;i++){
      await page.locator('#galleryOpenStudioInput').setInputFiles({name:'test.png',mimeType:'image/png',buffer:Buffer.from(image,'base64')});
      await page.waitForFunction(()=>window.PhotoStudio?.isOpen() && document.querySelector('#lbMainCanvas').width===512);
      await page.locator('#lbCompareBtn').click();
      const slider=page.locator('#lbCompareDivider');
      await slider.press('Shift+ArrowRight');
      assert.equal(await slider.getAttribute('aria-valuenow'),'60');
      await page.locator('#lbCompareBtn').click();
      await page.locator('[data-lb-tab=draw]').click();
      const drawCanvas=page.locator('#lbDrawCanvas');
      const marked=()=>drawCanvas.evaluate(c=>c.getContext('2d').getImageData(c.width/2,c.height/2,1,1).data[3]>0);
      assert.equal(await marked(),false);
      await drawCanvas.click();
      assert.equal(await marked(),true);
      await page.locator('#lbDrawUndo').click();
      assert.equal(await marked(),false);
      await press('Control+y');
      assert.equal(await marked(),true);
      await page.locator('#lbDrawClear').click();
      assert.equal(await marked(),false);
      await page.locator('#lbUndoBtn').click();
      assert.equal(await marked(),true);
      await page.locator('#lbRedoBtn').click();
      assert.equal(await marked(),false);
      await press('Control+z');
      assert.equal(await marked(),true);
      await page.evaluate(()=>window.PhotoStudio.close());
      assert.equal(await page.locator('#lbMainCanvas').evaluate(c=>c.width),0);
    }
    const drawing=await context.newPage();
    await drawing.addInitScript(()=>{
      window.events={};
      window.__TAURI__={event:{listen:async(k,fn)=>window.events[k]=fn,emit:async()=>{}}};
    });
    await drawing.goto(new URL('draw-overlay.html',page.url()).href);
    drawing.on('pageerror',e=>{console.error(e);errors.push(e.message);});
    async function drawLine(x){
      await drawing.mouse.move(x,100);await drawing.mouse.down();
      await drawing.mouse.move(x+100,100,{steps:6});await drawing.mouse.up();
    }
    const action=action=>drawing.evaluate(action=>events['overlay:action']({payload:{action}}),action);
    const pixel=x=>drawing.evaluate(x=>document.querySelector('#inkCanvas').getContext('2d').getImageData(x,100,1,1).data[3],x);
    const tool=tool=>drawing.evaluate(tool=>events['overlay:tool']({payload:{tool}}),tool);
    await tool('eraser');
    await drawLine(200);
    await tool('pen');
    await drawLine(200);await drawLine(650);
    assert.ok(await pixel(265));assert.ok(await pixel(700));
    await action('undo');assert.equal(await pixel(700),0);assert.ok(await pixel(265));
    await action('redo');assert.ok(await pixel(700));
    await action('clear');assert.equal(await pixel(265),0);
    await action('undo');assert.ok(await pixel(265));assert.ok(await pixel(700));
    await tool('eraser');
    await drawing.mouse.move(265,100); await drawing.mouse.down();
    await tool('pen');await drawing.mouse.up();
    assert.equal(await pixel(265),0);
    await action('undo'); assert.ok(await pixel(265));
    await drawing.close();
    console.log('Photo studio reload and tiled undo/redo OK');
    assert.deepEqual(errors,[]);
    console.log('PDF viewer integration OK');
  } finally { await browser.close(); }
}
server.listen(0,'127.0.0.1',()=>run().catch(err=>{console.error(err);process.exitCode=1}).finally(()=>server.close()));
