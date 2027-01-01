const assert = require('node:assert/strict');
const {chromium} = require('playwright-core');
const {pathToFileURL} = require('node:url');

(async () => {
  const browser = await chromium.launch({channel:'msedge'});
  try {
    const p = await browser.newPage({viewport:{width:1150,height:850}});
    const errors = [];
    p.on('pageerror', e => errors.push(e.message));
    p.setDefaultTimeout(4000);
    await p.addInitScript(() => {
      localStorage.setItem('tyt-studio-branches-v1',JSON.stringify([10,20,8].map((net,i)=>({
        id:'b'+i, date:'2025-01-0'+(i+1), name:'Deneme '+i, net, questions:40, correct:net,
        wrong:0, examType:i===2?'ayt':'tyt', subject:i===2?'aytMat':'turkce'
      }))));
      localStorage.setItem('tyt-studio-exams-v2', JSON.stringify([{id:'a',name:'Bir',date:'2025-01-01',
        mistakes:[{subject:'turkce',topic:'Paragraf',count:3,type:'Süre'},
          {subject:'turkce',topic:'Paragraf',type:'Dikkat'},
          {subject:'matematik',topic:'İşlem',type:'Bilgi'}]}]));
      localStorage.setItem('tyt-studio-chat-v2',JSON.stringify([
        {role:'user',content:'Bir örnek ver'}, {role:'assistant',content:'Çemberde açı sorusu'}
      ]));
    });
    await p.goto(pathToFileURL('frontend/index.html').href);
    const content = s => p.locator(s).textContent();
    const press = key => p.keyboard.press(key);
    await press('Alt+2');
    await p.click('[data-branch-jump="tyt|turkce"]');
    assert.match(await content('#branchCount'),/2 \/ 3/);
    await p.selectOption('#branchOrder','low');
    assert.equal(await content('#branchList .st-list-row:first-child .st-row-title'),'Deneme 0');
    await p.click('[data-branch-filter=ayt]');
    assert.equal(await content('#branchSummary .st-metric-value >> nth=0'),'1');
    await p.click('#branchReset');
    assert.equal(await p.locator('#branchList .st-list-row').count(),3);
    await press('Alt+3');
    await p.selectOption('#mistakeSubject','Türkçe');
    await p.fill('#mistakeSearchInput','dikkat');
    await p.waitForTimeout(180);
    assert.match(await content('#mistakeListContainer'),/Dikkat × 1/);
    await p.click('[data-m-toggle]');
    await p.click('[data-mistake-filter=open]');
    assert.match(await content('#mistakeCount'),/0 \/ 2/);
    await p.click('#mistakeReset');
    assert.equal(await p.locator('[data-m-toggle]').count(),2);
    await press('Alt+4');
    await p.click('#historyToggleBtn');
    await p.fill('#historySearchInput','çember');
    assert.match(await content('.chat-match'),/Çemberde/);
    await p.check('#chatImagesOnly');
    assert.match(await content('#historyDrawerCount'),/0 \/ 1/);
    assert.deepEqual(errors,[]);
    console.log('Branş geçmişi, hata filtreleri ve sohbet araması geçti.');
  } finally { await browser.close(); }
})();
