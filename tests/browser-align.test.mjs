import {test} from "node:test";
import assert from "node:assert/strict";
import {align} from "../browser/align.mjs";

const source = times => times.map(([start,end],i)=>[start,end,"السطر "+i]);
const translation = (track,offset=30000,rate=1)=>track.map(([s,e],i)=>
  [Math.round(s*rate)+offset,Math.round(e*rate)+offset,"Wortlaut "+i]);
const cadence = n=>Array.from({length:n},(_,i)=>{
  const t=i*5000+((i*i)%199)*10;
  return [t,t+1500+((i*93)%101)*10,"السطر "+i];
});
function partition(rows,reference,target) {
  let a=0,b=0;
  for (const r of rows) {
    assert.equal(r.a,a);
    assert.equal(r.b,b);
    assert.ok(r.n>=0 && r.m>=0 && r.n+r.m>0 && r.n<=3 && r.m<=3);
    assert.ok(typeof r.review==="boolean");
    if (r.n!==1 || r.m!==1) assert.ok(r.review);
    if (r.review) assert.ok(r.reason);
    a+=r.n;
    b+=r.m;
  }
  assert.equal(a,reference.length);
  assert.equal(b,target.length);
}
test("cue matching handles broad offset, frame-rate drift and small timing noise without rewriting files",()=>{
  const a=cadence(140), b=translation(a,184000,25/24);
  b.forEach((v,i)=>{v[0]+=i%4*40;v[1]-=i%3*35;});
  const originals=structuredClone([a,b]);
  const rows=align(a,b);
  partition(rows,a,b);
  assert.ok(rows.every(r=>r.a===r.b && r.n===1 && r.m===1 && !r.review));
  assert.deepEqual([a,b],originals);
});

test("split and joined German dialogue stays in order, even with three pieces",()=>{
  const a=source([[1000,2600],[3800,6400],[8600,12000],[16000,17000],[17200,19000],[25000,27000]]);
  const b=translation([[1000,2600],[3800,5000],[5100,6400],[8600,9700],[9700,10500],
    [10800,12000],[16000,19000],[25000,27000]]);
  const rows=align(a,b);
  partition(rows,a,b);
  assert.deepEqual(rows.map(r=>[r.n,r.m]),[[1,1],[1,2],[1,3],[2,1],[1,1]]);
  assert.equal(rows.filter(r=>r.review).length,3);
});

test("equal file lengths can still conceal a missing line and an extra one",()=>{
  const a=source([[1000,2600],[3800,6400],[8600,12000],[16000,17000],[18200,19000],
    [25000,27000],[34000,38000]]);
  const b=translation(a);
  b.splice(2,1);
  b.splice(4,0,[51000,53000,"Zusätzlicher Text"]);
  const rows=align(a,b);
  partition(rows,a,b);
  assert.deepEqual(rows.filter(r=>!r.m).map(r=>r.a),[2]);
  assert.deepEqual(rows.filter(r=>!r.n).map(r=>r.b),[4]);
  assert.ok(rows.filter(r=>r.m && r.n).every(r=>b[r.b][2]==="Wortlaut "+r.a));
});

test("abrupt scene edits are visible and do not silently shift the rest by one",()=>{
  const a=cadence(50), b=translation(a);
  for (const c of b.slice(25)) { c[0]+=12500; c[1]+=12500; }
  const rows=align(a,b);
  partition(rows,a,b);
  assert.ok(rows.every(r=>r.a===r.b && r.n===1 && r.m===1));
  assert.ok(rows[24].review && rows[25].review);
  assert.ok(!rows[30].review);
});

test("distinctive pauses can recover a different cut beyond the alignment band",()=>{
  const a=cadence(400), b=translation(a);
  b.splice(210,100);
  for (const c of b.slice(210)) { c[0]-=500000; c[1]-=500000; }
  const rows=align(a,b);
  partition(rows,a,b);
  assert.equal(rows.filter(r=>!r.m).length,100);
  assert.ok(rows.every(r=>r.m ? b[r.b][2]==="Wortlaut "+r.a : r.a>=210 && r.a<310));
});

test("pins are hard boundaries, may be added out of order, and must not cross",()=>{
  const a=cadence(15), b=translation(a);
  const pins=[[10,12],[0,0],[4,6],[14,14]];
  const rows=align(a,b,pins);
  partition(rows,a,b);
  for (const [i,j] of pins) {
    const row=rows.find(r=>r.a===i && r.b===j);
    assert.ok(row && !row.review && row.n===1 && row.m===1);
  }
  assert.deepEqual(pins[0],[10,12]);
  for (const bad of [[[1,2],[2,1]],[[2,2],[3,2]],[[1,3],[1,3]],[[0,-1]],[[1,15]],[[.5,2]]]) {
    assert.throws(()=>align(a,b,bad),/pinned/i);
  }
});

test("short, overlapping and sparse inputs are preserved without false certainty",()=>{
  const a=source([[0,1000],[0,1500]]);
  for (const b of [[],translation(a.slice(0,1)),translation(a)]) {
    const rows=align(a,b);
    partition(rows,a,b);
    assert.ok(rows.every(r=>r.review));
  }
  partition(align([],a),[],a);
  assert.throws(()=>align(source([[1,4],[0,6]]),a),/Sort/);
  assert.throws(()=>align(a,source([[1,1]])),/Invalid/);
  assert.throws(()=>align(a,source([[1,NaN]])),/Invalid/);
  assert.throws(()=>align(a,Array(12001).fill(a[0])),/12,000/);
});

test("whole-film ceiling preserves every line with a sparse gap",()=>{
  const a=cadence(12000), b=translation(a,930000,1.042);
  b.splice(120,1);
  const rows=align(a,b);
  partition(rows,a,b);
  assert.deepEqual(rows.filter(r=>!r.m).map(r=>r.a),[120]);
  assert.equal(rows.at(-1).b,11998);
});

test("equally spaced cues with ambiguous omissions need a user check",()=>{
  const a=source(Array.from({length:6},(_,i)=>[i*2000,i*2000+1000]));
  const b=translation(a.slice(1));
  assert.ok(align(a,b).every(r=>r.review));
  assert.ok(align(a,b,[[1,0]]).some(r=>!r.review && r.a>1));
});
