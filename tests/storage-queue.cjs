// Run with node tests/storage-queue.cjs. Use deferred native writes to expose races.
const fs=require('node:fs');
const assert=require('node:assert/strict');
const vm=require('node:vm');
const writes=[],events=[];
const window={
  __TAURI__:{core:{invoke:(cmd,args)=>{
    assert.equal(cmd,'storage_save');
    return new Promise((resolve,reject)=>writes.push({resolve,reject,data:args.data}));
  }}},
  addEventListener(){},
  dispatchEvent(event){events.push(event.type);}
};
vm.runInNewContext(fs.readFileSync('frontend/tauri-bridge.js','utf8'),{
  window,document:{readyState:'loading',addEventListener(){}},
  console:{error(){}},Event,setTimeout,clearTimeout
});
const store=window.desktopStorage;
const save=n=>store.save([{id:n}],[],{});
const tick=()=>new Promise(resolve=>setImmediate(resolve));
async function test(){
  save(1);save(2);
  const flush=store.flush();
  assert.equal(writes.length,1);
  assert.equal(writes[0].data.exams[0].id,2);
  save(3);
  const reload=store.flush();
  let reloaded=false;reload.then(()=>reloaded=true);
  writes[0].resolve();await tick();
  assert.equal(reloaded,false);
  assert.equal(writes[1].data.exams[0].id,3);
  writes[1].resolve();assert.equal(await flush,true);assert.equal(await reload,true);
  save(4);
  const failed=store.flush();
  writes[2].reject(Error('disk'));
  assert.equal(await failed,false);
  assert.deepEqual(events,['studio-save-failed']);
  const retry=store.flush();
  assert.equal(writes[3].data.exams[0].id,4);
  writes[3].resolve();assert.equal(await retry,true);
  save(5);const latest=store.flush(); save(6);
  writes[4].reject(Error('disk'));await tick();
  assert.equal(writes[5].data.exams[0].id,6);
  writes[5].resolve();assert.equal(await latest,true);
  assert.equal(writes.length,6);
  console.log('Storage coalescing, reload, retry and superseded writes OK');
}
test().catch(error=>{console.error(error);process.exitCode=1});
