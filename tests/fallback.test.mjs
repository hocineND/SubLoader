import {test} from 'node:test';
import assert from 'node:assert/strict';
import {cascade,MODEL,recurringEnds} from '../browser/fallback.mjs';
import {quickSync} from '../browser/quick-sync.mjs';
import {preview,exportText} from '../browser/smart-sync.mjs';
import {parse} from '../browser/captions.mjs';
import {readFileSync} from 'node:fs';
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

const starts = [18060,20229,22856,24816];
const ar = starts.map((s,i)=>[s,[20062,21813,24650,26652][i],'عربي '+i]);
const de = starts.map((s,i)=>[s,[20062,22147,24650,26985][i],'Deutsch '+i]);
const times = track=>track.map(c=>c.slice(0,2));

test('short tracks with matching starts fix only recurring ends, in either direction', t=>{
  const calls=mock(t,()=>{throw Error('unexpected network')});
  for (const [reference,source] of [[ar,de],[de,ar]]){
    const original=structuredClone([reference,source]);
    const result=preview({reference,source,options:opts});
    assert.match(result.note,/2 recurring endings matched/);
    assert.deepEqual(times(result.cues),times(reference));
    assert.deepEqual(result.cues.map(c=>c[2]),source.map(c=>c[2]));
    assert.deepEqual(result.rows.filter(r=>r.review).map(r=>r.beforeEnd),[source[1][1],source[3][1]]);
    const quick=quickSync([{cues:source},{cues:reference}],1,opts);
    assert.match(quick.summary,/2 recurring endings matched/);
    assert.match(quick.summary,/#2 +End/);
    assert.deepEqual(quick.tracks[0].cues,result.cues);
    assert.equal(quick.tracks[1].cues,reference);
    assert.deepEqual([reference,source],original);
  }
  assert.equal(calls.length,0);
});

test('manual adjustments and explicit pins do not implicitly change endings',()=>{
  for(const options of [{mode:'combined'},{mode:'auto',pins:'1=1,4=4'},{mode:'adaptive',pins:'1=1,4=4'}]){
    assert.deepEqual(cascade(ar,de,options).cues,de);
  }
});

test('isolated recurring endings require matching direction, size, proximity and duration',()=>{
  const base=Array.from({length:36},(_,i)=>[1000+i*3000,3000+i*3000,'A']);
  const edited=structuredClone(base);
  for(const [i,d] of [[0,500],[30,460],[31,501],[1,-10],[2,10],[3,260],[34,260],[4,199]]) edited[i][1]+=d;
  assert.deepEqual(recurringEnds(base,edited).endIndices,[0,30]);
  const short=[[100,690,'a'],[900,1490,'b']];
  const crowded=[[100,800,'a'],[900,1600,'b']];
  assert.deepEqual(recurringEnds(short,crowded).endIndices,[]); // 590 ms
  const gap=crowded.map(([s,e,x])=>[s,e+305,x]);
  gap[1][0]+=1000;gap[1][1]+=1000;
  const less=crowded.map(([s,e,x],i)=>[s+i*1000,e+i*1000,x]);
  assert.deepEqual(recurringEnds(less,gap).endIndices,[]); // <70% shared
});

test('overlapping cues, ambiguous starts, merged edits and unrelated extras are preserved',()=>{
  const ref = [1000,4000,7000,10000,13000,16000,19000].map(s=>[s,s+1600,'A']);
  const src = ref.map(([s,e])=>[s,e-300,'B']);
  ref.unshift([0,2500,'earlier long caption'],[100,200,'short']);
  ref.splice(4,0,[5400,5700,'conflicting tail']);
  src.splice(3,0,[7010,7011,'duplicate start']);
  src.splice(5,0,[11400,11610,'actual extra line']);
  src.splice(7,0,[14600,15000,'touching boundary']);
  const before=structuredClone(src);
  const x=recurringEnds(ref,src);
  assert.deepEqual(x.endIndices,[6,8,9]);
  assert.deepEqual(src,before);
  assert.deepEqual(x.cues.map(c=>c[2]),before.map(c=>c[2]));
  for(const i of [0,1,2,3,4,5,7]) assert.deepEqual(x.cues[i],before[i]);
});

test('one-to-one start distance and strict overlap boundaries are inclusive at their limits',()=>{
  const ref=[[1000,2000,'A'],[3000,4000,'A'],[5000,6000,'A']];
  const src=ref.map(([s,e],i)=>[s+(i===2?121:120),e-100,'B']);
  const result=recurringEnds(ref,src);
  assert.deepEqual(result.endIndices,[0,1]);
  assert.deepEqual(result.cues.map(c=>c[0]),src.map(c=>c[0]));
});

test('ending correction follows an automatic time transform and can be disabled',()=>{
  let seed=155,t=10000;
  const ref=Array.from({length:70},()=>{
    seed=seed*16807%2147483647;
    t+=2000+seed%3300;
    return [t,t+1600,'A'];
  });
  const src=ref.map(([l,r])=>[l-5000,r-5300,'B']);
  const kept=cascade(ref,src,{mode:'auto',matchEndings:false});
  assert.equal(kept.cues[1][1],ref[1][1]-300);
  const corrected=cascade(ref,src,{mode:'auto'});
  assert.match(corrected.note,/70 recurring endings matched/);
  assert.deepEqual(times(corrected.cues),times(ref));
});

test('dictionary and local model fits also close consistent tails',async t=>{
  const source=de.map(([s,e],i)=>[s-2000,e-2000,'wort '+(780+i)]);
  const reference=ar.map(([s,e],i)=>[s,e,'حرف '+(780+i)]);
  const dict=cascade(reference,source,opts);
  assert.match(dict.note,/Dictionary.*2 recurring endings matched/);
  assert.deepEqual(times(dict.cues),times(reference));
  const unknown=source.map(([s,e],i)=>[s,e,'z'.repeat(i+1)]);
  const ref=ar.map(([s,e],i)=>[s,e,'ز'.repeat(i+1)]);
  mock(t,data=>!data.input?metadata:{model:MODEL,embeddings:data.input.map(line=>{
    const v=Array(1024).fill(0);v[line.length]=2;return v;
  })});
  const result=await cascade(ref,unknown,opts);
  assert.match(result.note,/Local Qwen3.*2 recurring endings matched/);
  assert.deepEqual(times(result.cues),times(ref));
});

test('identical starts on short tracks avoid text matching even with opt-out or no recurrence',t=>{
  const calls=mock(t,()=>{throw Error('unexpected network')});
  const result=cascade(ar,de,{...opts,matchEndings:false});
  assert.deepEqual(result.cues,de);
  assert.match(result.note,/starts unchanged/);
  const once=de.slice(0,2);
  assert.deepEqual(cascade(ar.slice(0,2),once,opts).cues,once);
  assert.equal(calls.length,0);
});

test('endings samples preserve the extra German cue in both directions with or without ending correction',t=>{
  const calls=mock(t,()=>{throw Error('unexpected network')});
  const sample=lang=>parse(readFileSync(new URL('../docs/samples/endings.'+lang+'.srt',import.meta.url),'utf8'));
  const ar=sample('ar'),de=sample('de');
  for(const [reference,source] of [[ar,de],[de,ar]]) for(const matchEndings of [true,false]){
    const options={...opts,matchEndings};
    const result=preview({reference,source,options});
    assert.match(result.note,/starts unchanged/);
    const expected=source.map(([l,r,text],i)=>[l,matchEndings&&reference[i]?reference[i][1]:r,text]);
    assert.deepEqual(result.cues,expected);
    assert.deepEqual(quickSync([{cues:source},{cues:reference}],1,options).tracks[0].cues,expected);
    assert.deepEqual(parse(exportText(result,reference,false)),expected);
    assert.deepEqual(parse(exportText(result,reference,true)).at(-1),de.at(-1));
  }
  assert.equal(calls.length,0);
});

test('unequal identity needs at least three exact ordered starts covering 75% of the longer track',()=>{
  const long=track(['?','?','?','?']);
  const short=[long[0],long[2],long[3]];
  assert.deepEqual(cascade(short,long,{mode:'auto'}).cues,long);
  assert.throws(()=>cascade(short,long.concat([[17000,18000,'?']]),{mode:'auto'}));
  assert.throws(()=>cascade(short.slice(0,2),long.slice(0,3),{mode:'auto'}));
  const shifted=structuredClone(short);
  shifted[1][0]++;
  assert.throws(()=>cascade(long,shifted,{mode:'auto'}));
  assert.throws(()=>cascade(long,[long[0],long[0],long[3]],{mode:'auto'}));
});
