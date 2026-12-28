import {test} from 'node:test';
import assert from 'node:assert/strict';
import {align,srt} from '../browser/smart-align.mjs';
test('split and merged translation',()=>{
 const a=[[1000,4000,'مرحبا']],b=[[6000,7400,'Guten'],[7500,9000,'Tag']];
 assert.equal(srt(align(a,b),false),'1\n00:00:01,000 --> 00:00:04,000\nGuten\nTag\n');
 assert.equal(srt(align(b,a),true),'1\n00:00:06,000 --> 00:00:09,000\nGuten\nTag\nمرحبا\n');
});
test('pinned gaps stay visible',()=>{
 const a=[[0,1000,'أ'],[3000,4000,'ب']],b=[[5000,6000,'A'],[7000,7700,'extra'],[8000,9000,'B']];
 const rows=align(a,b,'1=1,2=3');
 assert.equal(rows[1].translation,'extra');assert.ok(rows[1].review);
 assert.doesNotMatch(srt(rows,true),/extra/);
 assert.throws(()=>align(a,b,'2=2,1=3'));
});
test('constant offset and frame-rate drift',()=>{
 const a=Array.from({length:500},(_,i)=>[i*3000,i*3000+1200,'مرحباً']);
 const b=a.map(([l,r],i)=>[l*1.04+5000,r*1.04+5000,String(i)]);
 assert.ok(align(a,b).every((r,i)=>r.start===a[i][0]&&r.translation===String(i)));
});
