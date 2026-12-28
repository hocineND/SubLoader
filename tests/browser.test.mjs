import {test} from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {parse,player} from "../browser/captions.mjs";

const sample = lang => parse(readFileSync(new URL("../docs/samples/morning." + lang + ".srt",import.meta.url),"utf8"));
test("parse WebVTT identifiers, metadata, multiline text and timing settings",()=>{
  assert.deepEqual(parse("\uFEFFWEBVTT\r\n\r\nNOTE example\r\n\r\nintro\r\n01:02.345 --> 01:04.500 align:center\r\n<i>Hallo</i>\r\nأهلا &amp; مرحبا"),[[62345,64500,"Hallo\nأهلا & مرحبا"]]);
});
test("reject malformed or excessive input",()=>{
  for (const data of ["", "WEBVTT", "00:60.000 --> 02:00.000\nx", "00:00.000 --> 00:00.000\nx", "bad", "00:00.000 --> 00:01.000\n"+"x".repeat(16385)]) assert.throws(()=>parse(data));
});
test("handbook bilingual timeline, safe replacement, timing, swap and removal",()=>{
  class VTTCue {constructor(startTime,endTime,text){Object.assign(this,{startTime,endTime,text})}}
  const tracks=[];
  const video={isConnected:true,ownerDocument:{defaultView:{VTTCue}},getBoundingClientRect:()=>({width:800,height:450}),
    addTextTrack(){const t={cues:[],addCue(c){this.cues.push(c)},removeCue(c){this.cues.splice(this.cues.indexOf(c),1)}};tracks.push(t);return t}};
  globalThis.document={querySelectorAll:s=>s==="video"?[video]:[]};
  const call=(op,args)=>player(op,args);
  assert.equal(call("inspect").videos.length,1);
  call("apply",{index:0,sources:[sample("de"),sample("ar")],delay:0});
  const track=tracks[0];
  assert.deepEqual(track.cues.map(c=>[c.startTime,c.endTime,c.text]),[
    [1.016,1.1,"\u200fصباح الخير!\u200f"],[1.1,3.1,"\u200eGuten Morgen!\u200e\n\u200fصباح الخير!\u200f"],[3.1,3.182,"\u200fصباح الخير!\u200f"],[5,6,"\u200fإلى اللقاء.\u200f"]]);
  assert.ok(call("timing",{delay:-60000}).error);
  assert.equal(track.cues.length,4);
  call("swap");assert.equal(track.cues[1].text,"\u200fصباح الخير!\u200f\n\u200eGuten Morgen!\u200e");
  call("toggle");call("timing",{delay:250});
  assert.equal(track.mode,"disabled");assert.equal(track.cues[1].startTime,1.35);
  call("apply",{index:0,sources:[[[10,100,"<script>x</script>"]]],delay:0});
  assert.equal(track.cues[0].text,"\u200e&lt;script&gt;x&lt;/script&gt;\u200e");
  assert.equal(tracks.length,1);
  call("remove");assert.equal(track.cues.length,0);assert.equal(track.mode,"disabled");
  assert.equal(call("inspect").count,0);
});
