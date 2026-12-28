import {test} from 'node:test';
import assert from 'node:assert/strict';
import {fit} from '../browser/time-fit.mjs';

function fixture(n = 70) {
  let t = 3000, seed = 155;
  return Array.from({length:n}, (_,i) => {
    seed = (seed * 16807) % 2147483647;
    t += 1500 + (seed % 3300);
    return [t, t + 1250, 'Grüße ' + i];
  });
}
function ref(track, k = 1, b = 0) {
  return track.map(([l,r]) => [Math.round(k*l+b), Math.round(k*r+b), 'صباح الخير']);
}

test('computes signed offset, decimal comma factor and combined on both boundaries', () => {
  const b = [[1000,2000,'Ein\nSatz']], a = ref(b);
  assert.deepEqual(fit(a,b,{mode:'offset',offset:'-350'}).cues, [[650,1650,'Ein\nSatz']]);
  assert.deepEqual(fit(a,b,{mode:'speed',factor:'0,97'}).cues, [[970,1940,'Ein\nSatz']]);
  assert.deepEqual(fit(a,b,{mode:'combined',factor:'0.97',offset:'+350'}).cues, [[1320,2290,'Ein\nSatz']]);
  assert.deepEqual(a, [[1000,2000,'صباح الخير']]);
  assert.deepEqual(b, [[1000,2000,'Ein\nSatz']]);
});

test('rejects invalid numbers and transformed times, warns about partial clipping', () => {
  const b = [[1000,2000,'Text']];
  for (const factor of ['0','11','NaN','Infinity','1e0','1,0,0','']) {
    assert.throws(() => fit(b,b,{mode:'speed',factor}));
  }
  for (const offset of ['-2000','1.2','1e2','3600000000','']) {
    assert.throws(() => fit(b,b,{mode:'offset',offset}));
  }
  const clipped = fit(b,b,{mode:'offset',offset:-1500});
  assert.deepEqual(clipped.cues, [[0,500,'Text']]);
  assert.match(clipped.note,/clipped/);
});

test('single pin sets offset and two pins fit speed and offset', () => {
  const b = [[1000,2000,'A'],[11000,12000,'B']], a = ref(b,0.97,350);
  assert.equal(fit(a,b,{pins:'1=1'}).offset,320);
  const x = fit(a,b,{pins:' 1 = 1, 2 = 2 '});
  assert.equal(x.factor,0.97);
  assert.equal(x.offset,350);
  assert.deepEqual(x.cues.map(c=>c[0]),a.map(c=>c[0]));
  for (const pins of ['2=1,1=2','3=2','0=1','x=1','1=1,','1=1,1=2']) {
    assert.throws(() => fit(a,b,{pins}));
  }
  assert.throws(() => fit(a,b,{mode:'adaptive',pins:'1=1'}));
  assert.throws(() => fit(a,b,{mode:'auto'}));
});

test('robust anchored fit reports isolated inconsistent matches', () => {
  const b = fixture(9), a = ref(b,1,3650);
  a[4][0] += 1000;
  const x = fit(a,b,{pins:'1=1,3=3,5=5,7=7,9=9'});
  assert.equal(x.offset,3650);
  assert.equal(x.factor,1);
  assert.match(x.note,/ignored/);
});

test('auto detects offset, speed and combined across languages, including missing lines', () => {
  const b = fixture();
  for (const [mode,k,d] of [['auto_offset',1,-350],['auto_speed',0.97,0],['auto',1.042708333,5300]]) {
    const a = ref(b,k,d).filter((_,i) => i%11 !== 0);
    const x = fit(a,b,{mode});
    assert.ok(Math.abs(x.offset - d) < 1);
    assert.ok(Math.abs(x.factor - k) < 0.00001);
    assert.deepEqual(x.cues.map(c=>c[2]),b.map(c=>c[2]));
    assert.equal(x.matches,a.length);
  }
});

test('adaptive auto detects a persistent edit and refuses an incompatible global line', () => {
  const b = fixture(), a = ref(b,1,450);
  for (const c of a.slice(35)) { c[0] += 5200; c[1] += 5200; }
  assert.throws(() => fit(a,b));
  const result = fit(a,b,{mode:'adaptive'});
  assert.equal(result.sections,2);
  assert.deepEqual(result.cutIndices,[35]);
  assert.equal(result.cues[1][0],a[1][0]);
  assert.equal(result.cues.at(-1)[0],a.at(-1)[0]);
  assert.equal(result.matches,b.length);
  assert.deepEqual(result.cues.map(c=>c[0]),a.map(c=>c[0]));
});

test('manual adaptive interpolation follows pins exactly', () => {
  const b = [[1000,1500,'a'],[2000,2500,'b'],[3000,4000,'c'],[6000,7000,'d']];
  const a = [[1100,1600,'a'],[2200,2700,'b'],[4200,5200,'c'],[7200,8200,'d']];
  const {cues} = fit(a,b,{mode:'adaptive',pins:'1=1,2=2,3=3,4=4'});
  assert.deepEqual(cues.map(c=>c[0]),a.map(c=>c[0]));
  assert.equal(cues[1][1],3200);
});

test('repeating rhythms and unrelated files fail safely', () => {
  const b = fixture(), a = b.map((_,i)=>[i*2500,i*2500+1200,'مرحباً']);
  assert.throws(() => fit(a,a));
  assert.throws(() => fit(a,b));
  assert.throws(() => fit(ref(b,0.97,300),b,{mode:'auto_offset'}));
  assert.throws(() => fit(ref(b,1,3000),b,{mode:'auto_speed'}));
});

// Seeded episode with 10% missing cues and optional splits. Randomly
// distributed dialogue and pauses yield occasional long breaks.

function episode({seed,n,k,b,jitter,split}) {
  const rand = () => (seed = seed * 16807 % 2147483647) / 2147483647;
  const source = [], reference = [];
  let t = 5000;
  for (let i=0; i<n; i++) {
    const duration = Math.round(850 + 3100*rand());
    const pause = Math.round(rand() < 0.1 ? 3000 + 8000*rand() : 140 + 500*rand());
    t += pause;
    source.push([t, t + duration, 'Zeile ' + (i+1)]);
    const err = Math.round((2*rand()-1) * jitter);
    const start = Math.round(k*t+b) + err;
    const end = Math.round(k*(t+duration)+b) + err;
    const event=rand();
    if (event >= 0.1) {
      if (event < 0.1 + split) {
        const middle=Math.round((start+end)/2);
        reference.push([start,middle-10,'صباح'],[middle,end,'الخير']);
      } else reference.push([start,end,'صباح الخير']);
    }
    t += duration;
  }
  return {source,reference};
}

test('auto recovers offset and rate over 160 jittered, incomplete synthetic episodes', () => {
  for (const n of [600,1200]) for (const jitter of [80,150]) for (const split of [0,0.10]) {
    for (let seed = 101; seed <= 120; seed++) {
      const k = seed % 2 ? 25/23.976 : 0.97, b = seed % 2 ? -850 : 350;
      const params = {seed,n,k,b,jitter,split};
      const {source,reference} = episode(params);
      const result = fit(reference,source,{mode:'auto'});
      assert.equal(result.cues.length,source.length);
      const errorStart = result.offset - b;
      const errorEnd = errorStart + (result.factor - k) * source.at(-1)[0];
      // The reference contains jitter, so compare the recovered time map
      // against the pre-jitter baseline at both ends of the episode.
      assert.ok(Math.max(Math.abs(errorStart), Math.abs(errorEnd)) < 150, JSON.stringify(params));
    }
  }
});

test('rejects unrelated episodes even when their pause distributions are similar', () => {
  const params = {n:1200,k:0.97,b:350,jitter:150,split:0.1};
  const {source} = episode({...params,seed:101});
  const {reference} = episode({...params,seed:997});
  assert.throws(() => fit(reference,source));
});
