/* Run with node tests/rendering.cjs. No browser, files or network needed at runtime beyond source reads. */
const assert = require('node:assert/strict');
const fs = require('node:fs');

function section(file, start, end) {
  const code = fs.readFileSync('frontend/' + file, 'utf8');
  const a = code.indexOf(start);
  const b = code.indexOf(end, a + start.length);
  assert(a >= 0 && b > a, start);
  return code.slice(a, b);
}
const smooth = new Function(section('draw-overlay.js', 'const strokePasses', 'function drawSmoothStroke') +
  'return relaxStrokePoints;')();
const sharpen = new Function(section('photo-studio.js', 'function sharpenPixels', 'function renderPipeline') +
  'return sharpenPixels;')();

// Full recomputation as the reference, including changes in smoothing during a stroke.
function full(points, passes) {
  for (let p = 0; p < passes; p++) {
    points = points.map((v, i, arr) => i === 0 || i === arr.length - 1 ? v : {
      x: arr[i-1].x * 0.24 + v.x * 0.52 + arr[i+1].x * 0.24,
      y: arr[i-1].y * 0.24 + v.y * 0.52 + arr[i+1].y * 0.24
    });
  }
  return points;
}
const point = i => ({x: i * 0.123, y: Math.sin(i) * 500});
for (const pattern of [[0], [1], [2], [3], [4], [4, 1, 3, 0, 2]]) {
  const points = [];
  for (let i = 0; i < 100; i++) {
    const n = pattern[i % pattern.length];
    points.push(point(i));
    if (i % 7 === 6) points.push(point(i + 0.5));
    assert.deepEqual(smooth(points, n), full(points, n));
  }
}

// Compare all RGBA channels, including borders, against a full source copy.
for (const [w,h] of [[1,1],[2,5],[5,2],[3,3],[4,7],[131,99],[1920,12]]) {
  for (const strength of [0, 0.25, 27, 65.5, 100]) {
    const src = Uint8ClampedArray.from({length:w*h*4}, (_,i) => (i*7919 ^ (i>>3)) & 255);
    const actual = src.slice(), expected = src.slice();
    sharpen(actual,w,h,strength);
    const amount = (strength/100)*1.15;
    for (let y=1; y<h-1; y++) for (let x=1; x<w-1; x++) for (let c=0; c<3; c++) {
      const i=(y*w+x)*4+c;
      const mean=(src[i-4]+src[i+4]+src[i-4*w]+src[i+4*w])*0.25;
      expected[i]=src[i]+(src[i]-mean)*amount*2.2;
    }
    assert.deepEqual(actual,expected);
  }
}
console.log('600 stroke and 35 RGBA comparisons passed');

if (process.argv.includes('--bench')) {
  for (const fn of [full,smooth]) {
    const points=Array.from({length:5000},(_,i)=>point(i));
    fn(points,4);
    const start=performance.now();
    for (let i=0; i<300; i++) {
      points.push(point(points.length));
      fn(points,4);
    }
    console.log(fn.name, performance.now()-start, 'ms for 300 updates');
  }
}
