const assert = require('node:assert/strict');
const {chromium} = require('playwright-core');
const {pathToFileURL} = require('node:url');

(async () => {
  const browser = await chromium.launch({channel:'msedge'});
  try {
    const p = await browser.newPage({viewport:{width:1200,height:900}});
    const errors = [];
    p.on('pageerror', e => errors.push(e.message));
    p.setDefaultTimeout(3500);
    await p.addInitScript(() => {
      const exams = [30, 28, 34.25, 40, 50, 60].map((total,i) => ({
        id:String(i), name:'Sınav ' + i, date:'2025-01-0'+(i+1), total,
        examType:i<3?'tyt':'ayt', field:i===4?'ea':'say',
        notes:i===1?'İşlem hatası':'', turkce:i<3?{net:total}:undefined,
        aytMat:i>=3?{net:35}:undefined
      }));
      localStorage.setItem('tyt-studio-exams-v2',JSON.stringify(exams));
    });
    await p.goto(pathToFileURL('frontend/index.html').href);
    await p.keyboard.press('Alt+1');
    const content = s => p.locator(s).textContent();
    await p.locator('#tytCompare summary').click();
    await p.locator('#tytCompare tfoot').waitFor();
    assert.match(await content('#tytCompare tfoot'), /\+6[.,]25/);
    await p.selectOption('#tytCompare select','0');
    assert.match(await content('#tytCompare tfoot'), /\+4[.,]25/);
    assert.match(await content('#aytStats'), /2 deneme/);
    await p.selectOption('#chartField','ea');
    assert.match(await content('#aytStats'), /1 deneme/);
    assert.equal(await p.isVisible('#aytCompare'),false);
    await p.selectOption('#historyType','tyt');
    await p.selectOption('#historyOrder','low');
    assert.equal(await content('#examList .st-list-row:first-child .st-row-title'),'Sınav 1');
    await p.fill('#search','işlem');
    await p.getByText('1 / 6 deneme',{exact:true}).waitFor();
    await p.fill('#search','abc');
    await p.locator('#examList .st-empty-title').waitFor();
    assert.match(await content('#examList'),/Eşleşen/);
    await p.click('.range-btn[data-range="7"]');
    assert.match(await content('#tytStats'),/deneme yok/);
    await p.click('#historyReset');
    await p.waitForFunction(()=>document.querySelector('#growthChart').width > 0);
    assert.match(await content('#historyCount'),/6 \/ 6/);
    assert.deepEqual(errors,[]);
    console.log('Deneme karşılaştırması, alan, dönem, sıralama ve arama testleri geçti.');
  } finally { await browser.close(); }
})();
