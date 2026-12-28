import {test} from 'node:test';
import assert from 'node:assert/strict';
import {lexicalPins,vectorPins} from '../browser/lexical.mjs';

const track = (...words) => words.map((w,i) => [1000 + i*2000,1900 + i*2000,w]);

test('numeric anchors handle both Arabic digit forms, gaps and unrelated cues', () => {
  const ref = track('٣٨٧', '؟', '۲۴۶', '…', '٩٩٩');
  const src = track('…', '387', '246', '999', '…');
  assert.equal(lexicalPins(ref,src),'1=2,3=3,5=4');
  assert.equal(lexicalPins(src,ref),'2=1,3=3,4=5');
});

test('rejects repeated concepts, conflicting numbers and isolated matches', () => {
  const a = track('٨٢٠','٨٢٠','٣٣٣','٣٣٣');
  assert.equal(lexicalPins(a,track('820','333')),'');
  assert.equal(lexicalPins(track('Orion ٤٥','Zandria ٩٨'),track('Orion 88','Zandria 98')),'');
  assert.equal(lexicalPins(track('Orion ٤٥','Zandria ٩٨'),track('Orion 45','Zandria 98')),'1=1,2=2');
});

test('lexical pins are strictly monotone and skip simultaneous start times', () => {
  const a = track('٦٠٠','٦٠١','٦٠٢','٦٠٣');
  const b = track('600','602','601','603');
  assert.equal(lexicalPins(a,b),'1=1,2=3,4=4');
  a[1][0] = a[0][0];
  assert.equal(lexicalPins(a,b),'1=1,4=4');
});

test('subsamples to 100 lexical pins, keeping first and last', () => {
  const a = track(...Array.from({length:190},(_,i)=> String(7000+i)));
  const result = lexicalPins(a,a).split(',');
  assert.equal(result.length,100);
  assert.equal(result[0],'1=1');
  assert.equal(result.at(-1),'190=190');
});

const u = Float32Array.of(1,0,0), v = Float32Array.of(0,1,0), w = Float32Array.of(0,0,1);
test('semantic matches map back to original zero-based sample positions', () => {
  assert.equal(vectorPins([u,v,w],[u,w],[1,11,30],[2,13]),'2=3,31=14');
  assert.equal(vectorPins([u,v,w],[u,w,v],[1,11,30],[2,13,22]),'2=3,12=23');
});

test('semantic matches reject ambiguous, weak or malformed samples', () => {
  assert.equal(vectorPins([u,v],[u,u,v],[0,1],[0,1,2]),'');
  assert.equal(vectorPins([u,u,v],[u,v],[0,1,2],[0,1]),'');
  assert.equal(vectorPins([u,v],[[0.6,0,0.8],v],[0,2],[0,1]),'');
  assert.equal(vectorPins([u,v],[u,v],[0,0],[0,1]),'');
  assert.equal(vectorPins([u,v],[u,[1,0]],[0,1],[0,1]),'');
  assert.equal(vectorPins([u,v],[u,[1,NaN,0]],[0,1],[0,1]),'');
});

test('dictionary recognizes Arabic diacritics, prefixes, questions and German inflections', () => {
  const a = track('أَمْسِ؟','والأَسَابِيعُ','…','فِي الشِّتَاءِ','فِي مَارِسَ');
  const b = track('Gestern?', 'Wochen','Im Winter', 'Im März');
  assert.equal(lexicalPins(a,b),'1=1,2=2,4=3,5=4');
});
