/* Run from the project root with node tests/lists.cjs [baseline git revision] */
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { execFileSync } = require('node:child_process');

function load(html) {
  for (const [, code] of html.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/gi)) new Function(code);
  function part(start, end) {
    const a = html.indexOf(start), b = html.indexOf(end, a + 1);
    assert(a >= 0 && b > a, start);
    return html.slice(a, b);
  }
  // Exercise the actual renderers with an in-memory DOM and no disk bridge.
  let now = new Date(2026, 11, 30, 23, 59);
  class TestDate extends Date {
    constructor(...args) { super(...(args.length ? args : [now])); }
  }
  return new Function('document','window','localStorage','Date','advanceDay', [
    part('const STORE =', 'let toastTimer'),
    part('function persistExams()', 'function persistMistakesMeta()'),
    part('// --- AI Veri Özeti', '// --- EKRAN 1:'),
    part('function collectMistakes()', 'function renderMistakes()'),
    part(html.includes('const mistakeSearchIndex') ? 'const mistakeSearchIndex' : 'function renderMistakeList()', '// --- EKRAN 4:'),
    part('// --- EKRAN 1:', 'function renderGeneral()'),
    part('function renderExamList()', 'function chartOpts()'),
    part('function renderBranchList(', 'function collectMistakes()'),
    part('function formatGalleryDate(', 'async function loadPersistentGallery()'),
    part('function formatSessionTime(', 'function deriveSessionTitle('),
    `
    let data, branches, examRange, branchFilter;
    const localEdits = {}, dirty = {}, mistakesMeta = {resolved:{},custom:[]};
    let lastMistakesItems, mistakeFilter;
    function renderActiveView() {}
    return {
      advanceDay, aiSnapshot,
      collect() { lastMistakesItems = collectMistakes().items; },
      mistakes(q, filter) {
        mistakeFilter = filter;
        $('#mistakeSearchInput').value = q;
        renderMistakeList();
        return $('#mistakeListContainer').innerHTML;
      },
      reset(rows) { data = rows.slice(); branches = rows.slice(); },
      edit(i, row) { data[i] = row; branches[i] = row; persistExams(); persistBranches(); },
      exam(q, range = 'all') {
        examRange = range; $('#search').value = q; renderExamList(); return $('#examList').innerHTML;
      },
      branch(q, type = 'all') {
        branchFilter = type; $('#branchSearchInput').value = q; renderBranchList(); return $('#branchList').innerHTML;
      },
      dates(iso) { return [formatGalleryDate(iso), formatSessionTime(iso)]; }
    };`
  ].join('\n'))({ nodes: {}, querySelector(s) { return this.nodes[s] ??= {}; } }, {}, {setItem() {}}, TestDate, () => now.setDate(now.getDate() + 1));
}

const app = load(fs.readFileSync('frontend/index.html', 'utf8'));
const rows = Array.from({length: 40}, (_, id) => ({
  id, name: id % 2 ? 'İzmir & IĞDIR' : 'Ölçüm ' + id,
  examType: id % 3 ? 'tyt' : 'ayt', subject: 'turkce',
  date: id === 0 ? 'invalid' : id % 2 ? '2020-01-01' : '2099-01-01'
}));
app.reset(rows);
const matches = [...app.exam('ığdır').matchAll(/data-exam-edit="(\d+)"/g)].map(m => +m[1]);
assert.deepEqual(matches, Array.from({length:20}, (_, i) => 39 - 2*i));
assert(!app.exam('izmir', '7').includes('data-exam-edit'));
assert(app.branch('türkçe', 'tyt').includes('data-br-edit'));
app.edit(1, {...rows[1], name: 'Yeni', date: '2099-01-02'});
assert(app.exam('yeni', '7').includes('data-exam-edit="1"'));
assert(app.branch('yeni').includes('data-br-edit="1"'));
app.reset([]);
assert(!app.exam('').includes('data-exam-edit'));
app.edit(0, {...rows[0], date: '2026-12-23'});
assert(app.exam('ölçüm', '7').includes('data-exam-edit="0"'));
app.advanceDay();
assert(!app.exam('ölçüm', '7').includes('data-exam-edit'));
app.edit(1, {...rows[1], date: '2026-12-31'});
assert(app.exam('izmir', '7').includes('data-exam-edit="1"'));
assert(app.branch('izmir').includes('data-br-edit="1"'));
app.reset([rows[0]]);
assert(!app.branch('izmir').includes('data-br-edit'));
console.log('List regression tests passed');

if (process.argv[2]) {
  const old = load(execFileSync('git', ['show', process.argv[2] + ':frontend/index.html'], {encoding:'utf8'}));
  old.advanceDay();
  app.reset(rows); old.reset(rows);
  for (const q of ['', 'İZMİR', 'ığdır', 'tyt', 'sayısal', 'türkçe', 'ölçüm', 'xyz']) {
    for (const range of ['all', '7', '30']) assert.equal(app.exam(q, range), old.exam(q, range));
    for (const type of ['all', 'tyt', 'ayt']) assert.equal(app.branch(q, type), old.branch(q, type));
  }
  for (const iso of [null, 'invalid', new Date(2026, 11, 31, 12).toISOString(), '2023-12-31T23:01:00Z'])
    assert.deepEqual(app.dates(iso), old.dates(iso));
  const history = Array.from({length: 112}, (_,i) => ({
    ...rows[i % 40], date: i % 7 ? rows[i % 40].date : undefined,
    mistakes: [{topic: i % 2 ? 'İşlem' : 'Üçgen', count: 1, subject: 'matematik'}]
  }));
  for (const target of [app, old]) target.reset(history);
  for (let round = 0; round < 2; round++) {
    assert.deepEqual(app.aiSnapshot(),old.aiSnapshot());
    for (const target of [app, old]) target.collect();
    for (const q of ['', 'İşlem', 'üçgen', 'yeni', 'xyz']) {
      for (const filter of ['all','open','resolved'])
        assert.equal(app.mistakes(q, filter),old.mistakes(q, filter));
    }
    for (const target of [app, old])
      target.edit(0,{...rows[0], date:'2100-01-01', mistakes:[{topic:'Yeni'}]});
  }
  console.log('48 list, 4 date, 30 mistake and 2 AI snapshot comparisons passed');
  const sample = Array.from({length: 10000}, (_, id) => ({
    ...rows[id % rows.length], id, name: 'Deneme ' + id,
    date: new Date(1600000000000 + ((id * 7919) % 1234) * 86400000).toISOString().slice(0,10)
  }));
  function measure(target, fn) {
    target.reset(sample);
    const times = [];
    for (let i = 0; i < 26; i++) {
      const t = performance.now();
      const result = target[fn]('deneme ' + (9000 + i));
      times.push(performance.now() - t);
      assert(result.includes('Deneme ' + (9000 + i)));
    }
    return {first:times.shift(), median:times.sort((a,b) => a-b)[12]};
  }
  for (const fn of ['exam','branch']) {
    const before = measure(old, fn), after = measure(app, fn);
    console.log(fn, {before, after, speedup:before.median / after.median});
  }
}
