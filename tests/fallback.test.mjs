import {test} from 'node:test';
import assert from 'node:assert/strict';
import {cascade,MODEL} from '../browser/fallback.mjs';
import {quickSync} from '../browser/quick-sync.mjs';
import {preview} from '../browser/smart-sync.mjs';
const track=(lines,delay=0)=>lines.map((s,i)=>[1000+i*3000+delay,1800+i*3000+delay,s]);
const ref=track(['أين نحن','أين نحن','هناك'],2000);
const src=track(['Wo denn','Wo denn','Da drüben']);
const opts={mode:'auto',ai:true};
const metadata={capabilities:['embedding'],details:{format:'gguf'},model_info:{'general.architecture':'qwen3','qwen3.embedding_length':1024}};
const mock=(t,handle)=>{
  const calls=[];
  t.mock.method(globalThis,'fetch',async(url,settings)=>{
    assert.equal(settings.redirect,'error');
    assert.equal(settings.credentials,'omit');
    assert.ok(/^http:\/\/127\.0\.0\.1:11434\/api\/(show|embed)$/.test(url));
    const data=JSON.parse(settings.body);
    assert.equal(data.model,MODEL);
    calls.push(data);
    return Response.json(handle(data,calls.length));
  });
  return calls;
};
test('timing, manual and pinned modes do not touch the model',t=>{
  const calls=mock(t,()=>{throw Error('unexpected network')});
  const cues=track(Array.from({length:50},()=>'?'));
  let x=33;
  for(const cue of cues){x=x*48271%2147483647;cue[0]+=x%1900;cue[1]=cue[0]+800;}
  assert.match(cascade(cues,cues,opts).note,/identical/);
  assert.match(cascade(cues.map(([s,e,x])=>[s+500,e+500,x]),cues,opts).note,/Timing/);
  assert.equal(cascade(ref,src,{...opts,pins:'1=1'}).cues[0][0],3000);
  assert.throws(()=>cascade(ref,src,{...opts,pins:'123=1'}));
  assert.equal(cascade(ref,src,{...opts,mode:'combined',factor:'0,97',offset:'+300'}).cues[0][0],1270);
  assert.throws(()=>cascade(ref,src,{...opts,ai:false}));
  assert.throws(()=>cascade(ref,[...src].reverse(),opts));
  assert.equal(calls.length,0);
});
test('dictionary wins before Qwen in both preview and popup',t=>{
  const calls=mock(t,()=>{throw Error('unexpected network')});
  const a=track(['برلين ٥٠٠','باريس ٣٢٧','المطار ٩٣٣','لندن ٧٤٠'],2000);
  const b=track(['Berlin 500','Paris 327','Flughafen 933','London 740']);
  const result=preview({reference:a,source:b,options:opts});
  assert.match(result.note,/Dictionary/);
  const quick=quickSync([{cues:b},{cues:a}],1,opts);
  assert.deepEqual(result.cues,quick.tracks[0].cues);
  assert.deepEqual(quick.tracks[1].cues,a);
  assert.equal(result.cues[1][0],a[1][0]);
  assert.equal(result.cues[1][2],b[1][2]);
  assert.equal(calls.length,0);
});
test('a few localised matches cannot retime an entire unrelated episode',()=>{
  const a=track(['1000','1001','1002',...Array(20).fill('!')],2000);
  const b=track(['1000','1001','1002',...Array(20).fill('?')]);
  assert.throws(()=>cascade(a,b,{mode:'auto'}),/inconclusive/);
});
test('opt-in fallback only sends bounded batches to a verified local model',async t=>{
  const a=track(Array.from({length:120},(_,i)=>'أ'.repeat(1+i)),2000);
  const b=track(Array.from({length:120},(_,i)=>'w'.repeat(1+i)));
  const calls=mock(t,data=>!data.input?metadata:{model:MODEL,embeddings:data.input.map(line=>{
    const v=Array(1024).fill(0);v[line.length]=2;return v;
  })});
  const result=await preview({reference:a,source:b,options:opts});
  assert.match(result.note,/Local Qwen3/);
  assert.equal(result.cues[100][0],a[100][0]);
  assert.equal(result.cues[100][2],b[100][2]);
  assert.deepEqual(calls[0],{model:MODEL});
  assert.equal(calls.length,25);
  assert.ok(calls.slice(1).every(q=>q.input.length<=8&&q.options.num_thread===2));
  assert.equal(calls.at(-1).keep_alive,0);
});
test('remote model metadata stops before any text is sent',async t=>{
  const calls=mock(t,()=>({...metadata,remote_host:'cloud'}));
  await assert.rejects(async()=>cascade(ref,src,opts),/Local Qwen3 unavailable/);
  assert.deepEqual(calls,[{model:MODEL}]);
});
test('malformed model vectors cannot change the timing',async t=>{
  const calls=mock(t,d=>d.input?{model:MODEL,embeddings:d.input.map(()=>[1])}:metadata);
  await assert.rejects(async()=>cascade(ref,src,opts),/Invalid Qwen3/);
  assert.equal(calls.length,2);
});
