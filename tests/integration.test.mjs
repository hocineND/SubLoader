import {test} from 'node:test';
import assert from 'node:assert/strict';
import {quickSync} from '../browser/quick-sync.mjs';
import {preview,exportText,modeFor,merge} from '../browser/smart-sync.mjs';
import {parse} from '../browser/captions.mjs';
const a=[[10050,11020,'مرحبا'],[29450,31390,'شكراً']];
const b=[[10000,11000,'Guten Tag.'],[30000,32000,'Danke!']];
test('offset / speed controls, adaptive and pair modes',()=>{
  assert.equal(modeFor('auto',true,true,false),'auto');
  assert.equal(modeFor('auto',true,false,false),'auto_offset');
  assert.equal(modeFor('auto',false,true,false),'auto_speed');
  assert.equal(modeFor('auto',false,false,true),'adaptive');
  assert.throws(()=>modeFor('auto',false,false,false));
  assert.equal(modeFor('pair',false,false,true),'pair');
});
test('popup does not mutate the reference or re-parse the preview on apply',()=>{
  const files=[{cues:a},{cues:b}];
  const before=structuredClone(files);
  for (const i of [0,1]){
    const {tracks}=quickSync(files,i,{mode:'auto',pins:'1=1,2=2'});
    assert.equal(tracks[i],files[i]);
    assert.deepEqual(tracks[1-i].cues.map(c=>c.slice(0,2)),files[i].cues.map(c=>c.slice(0,2)));
    assert.deepEqual(tracks[1-i].cues.map(c=>c[2]),files[1-i].cues.map(c=>c[2]));
    assert.deepEqual(files,before);
  }
  assert.throws(()=>quickSync([files[0]],0,{}));
});
test('corrected and bilingual UTF-8 exports round trip with Arabic timing',()=>{
  const result=preview({reference:a,source:b,options:{mode:'combined',factor:'0,97',offset:'+350'}});
  assert.deepEqual(parse(exportText(result,a,false)),[[10050,11020,'Guten Tag.'],[29450,31390,'Danke!']]);
  assert.deepEqual(parse(exportText(result,a,true)),[[10050,11020,'مرحبا\nGuten Tag.'],[29450,31390,'شكراً\nDanke!']]);
  assert.equal(result.rows[1].before,30000);
});
test('bilingual intervals include unmatched dialogue, overlaps and gaps',()=>{
  assert.deepEqual(merge([[500,1000,'أ'],[2000,3000,'ب']],[[200,700,'A'],[3000,3500,'B']]),
   [[200,500,'A'],[500,700,'أ\nA'],[700,1000,'أ'],[2000,3000,'ب'],[3000,3500,'B']]);
});
test('a single global estimate can be adjusted as manual input',()=>{
  const automatic=preview({reference:a,source:b,options:{mode:'auto',pins:'1=1,2=2'}});
  assert.equal(automatic.estimate.factor,0.97);
  const manual=preview({reference:a,source:b,options:{mode:'combined',...automatic.estimate}});
  assert.deepEqual(manual.cues,automatic.cues);
  assert.equal(manual.estimate,null);
});
