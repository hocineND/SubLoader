import {test} from "node:test";
import assert from "node:assert/strict";
import {retime,toSrt,moveBoundary,joinNext,separate} from "../browser/transfer.mjs";

const ar = [[10,530,"صباح الخير"],[800,1600,"أين أنت؟"],[1750,2020,"هنا"],
  [2150,2650,"تعال"],[3200,3960,"بسرعة"],[4100,4700,"حسنًا"]];
const de = [[5000,5350,"Guten"],[5350,5600,"Morgen!"],[6020,7060,"Wo bist du?"],
  [7300,7560,"Hier."],[8300,9380,"Komm schnell!"],[9720,11000,"[Musik]"]];
const row = (a,b,n=1,m=1)=>({a,b,n,m,review:false,reason:""});
const rows = [row(0,0,1,2),row(1,2,2,2),row(3,4,2,1),row(5,5,0,1),row(5,6,1,0)];

test("timing transfer keeps German wording and Arabic boundaries through split, grouped and missing lines",()=>{
  const original = structuredClone([ar,de,rows]);
  const result = retime(ar,de,rows);
  assert.deepEqual(result,{
    cues:[[10,530,"Guten\nMorgen!"],[800,1600,"Wo bist du?"],[1750,2020,"Hier."],[2150,3960,"Komm schnell!"]],
    unplaced:[[9720,11000,"[Musik]"]],
    gaps:[[4100,4700,"حسنًا"]]
  });
  assert.equal(toSrt(result.cues).includes("صباح"),false);
  assert.deepEqual([ar,de,rows],original);
  const none = retime(ar,de,[row(0,0,ar.length,0),row(ar.length,0,0,de.length)]);
  assert.deepEqual(none,{cues:[],unplaced:de,gaps:ar});
});

test("SubRip uses exact milliseconds, Windows line breaks and verbatim text without a BOM",()=>{
  const output = toSrt([[0,60001,"<i>Grüße &amp; Spaß</i>\n– Ja!"],
    [3723004,360000001,"Was?\r\nNein!"]]);
  assert.equal(output,"1\r\n00:00:00,000 --> 00:01:00,001\r\n<i>Grüße &amp; Spaß</i>\r\n– Ja!\r\n\r\n"+
    "2\r\n01:02:03,004 --> 100:00:00,001\r\nWas?\r\nNein!\r\n\r\n");
  assert.equal(Buffer.from(output,"utf8")[0],49);
  for (const bad of [[],[[0,0,"text"]],[[-1,5,"x"]],[[0,100,"A\r\n  \r\n4"]],[[0,1,"\0"]]]) {
    assert.throws(()=>toSrt(bad));
  }
});

test("both boundary directions preserve the partition and discard only empty rows",()=>{
  const original = structuredClone(rows);
  const german = moveBoundary(rows,2,"b",1);
  assert.equal(german.length,4);
  assert.equal(german[2].m,2);
  assert.equal(german[2].review,true);
  assert.deepEqual(retime(ar,de,german).unplaced,[]);
  const arabic = moveBoundary(rows,3,"a",1);
  assert.equal(arabic.length,4);
  assert.deepEqual(retime(ar,de,arabic).cues.at(-1),[4100,4700,"[Musik]"]);
  const reverse = moveBoundary(rows,3,"b",-1);
  assert.deepEqual(reverse,arabic);
  for (const side of ["a","b"]) {
    const moved = moveBoundary(rows,0,side,1);
    assert.ok(moved[0].review && moved[1].review);
    assert.deepEqual(retime(ar,de,moveBoundary(moved,0,side,-1)),retime(ar,de,rows));
  }
  assert.deepEqual(rows,original);
});

test("joining and separating unequal groups never splits, reorders or duplicates words",()=>{
  const joined = joinNext(rows,0);
  assert.ok(joined[0].review);
  assert.deepEqual(retime(ar,de,joined).cues[0],[10,2020,"Guten\nMorgen!\nWo bist du?\nHier."]);
  const split = separate(joined,0);
  assert.deepEqual(split.slice(0,4).map(({a,b,n,m})=>[a,b,n,m]),
    [[0,0,1,1],[1,1,1,1],[2,2,1,1],[3,3,0,1]]);
  assert.ok(split.slice(0,4).every(r=>r.review));
  assert.deepEqual(retime(ar,de,split).unplaced,[de[3],de[5]]);
  assert.deepEqual(retime(ar,de,separate(rows,2)).gaps,[ar[4],ar[5]]);
});

test("invalid boundary edits, duplicate coverage and incomplete exports fail explicitly",()=>{
  assert.throws(()=>moveBoundary(rows,3,"a",-1),/No cue/);
  assert.throws(()=>moveBoundary(rows,3,"b",1),/No cue/);
  assert.throws(()=>moveBoundary(rows,1,"c",1),/track/);
  assert.throws(()=>moveBoundary(rows,1,"a",2),/one cue/);
  assert.throws(()=>joinNext(rows,rows.length-1),/following/);
  assert.throws(()=>separate(rows,3),/group/);
  assert.throws(()=>separate(rows,-1),/row/);
  for (const bad of [[],rows.slice(1),rows.slice(0,-1),[rows[0],...rows],
    [row(0,0,0,0),...rows],[row(0,0,6.1,6)],[row(0,0,6,7)]]) {
    assert.throws(()=>retime(ar,de,bad),/align|cover/i);
  }
  assert.throws(()=>retime(ar,de.slice().reverse(),rows),/order/);
});
