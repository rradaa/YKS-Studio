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
  const doc=await PDFDocument.create();
  for(let n=1;n<=300;n++){
    const p=doc.addPage([500,750]);
    for(let j=0;j<24;j++)p.drawText('Reading practice '+n+' line '+j+' sample words',{x:32,y:700-j*25,size:12});
  }
  const file={name:'bench.pdf',mimeType:'application/pdf',buffer:Buffer.from(await doc.save())};
  const browser=await chromium.launch({channel:'msedge',headless:true});
  try{
    const page=await browser.newPage({viewport:{width:1280,height:820}});
    page.on('pageerror',e=>console.log(e.message));
    await page.goto('http://127.0.0.1:'+server.address().port+'/index.html');
    await page.click('#openPdf');
    await page.locator('#pdfStudio input[type=file]').setInputFiles(file);
    await page.locator('.pane.active:not([aria-busy]) .ink').waitFor();
    await page.keyboard.press('Control+f');
    await page.waitForTimeout(400);
    console.log(await page.evaluate(async()=>{
      const $=s=>document.querySelector('#pdfStudio '+s);
      const field=$('input[type=search]'),status=$('aside p');
      const searches=[];
      for(const [term,result] of [['practice 251 line 13','1 sonuç'],['practice 9 line 14','1 sonuç'],['practice 23 line 2 sample','1 sonuç'],['practice 34 line 15','1 sonuç']]){
        const start=performance.now();
        await new Promise((ok,fail)=>{
          const timer=setTimeout(()=>fail(Error(status.textContent)),30000);
          const obs=new MutationObserver(()=>{
            if(status.textContent!==result)return;
            obs.disconnect();clearTimeout(timer);ok();
          });
          obs.observe(status,{childList:true});
          field.value=term;field.dispatchEvent(new Event('input'));
        });
        searches.push(+(performance.now()-start).toFixed(2));
      }
      let writes=0;
      const orig=Storage.prototype.setItem;
      Storage.prototype.setItem=function(...args){if(args[0]==='yks-pdf-session-v1')writes++;return orig.apply(this,args);};
      for(let j=0;j<300;j++)$('.scroll').dispatchEvent(new Event('scroll'));
      await new Promise(r=>setTimeout(r,300));
      Storage.prototype.setItem=orig;
      return {searchMs:searches,sessionWrites:writes};
    }));
  }finally{await browser.close();}
}
server.listen(0,'127.0.0.1',()=>run().catch(e=>{console.error(e);process.exitCode=1;}).finally(()=>server.close()));
