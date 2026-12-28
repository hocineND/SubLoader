import {test} from "node:test";
import assert from "node:assert/strict";
import {readSubtitle} from "../browser/formats.mjs";
import {maxBytes} from "../browser/captions.mjs";

function file(name,data) {
  const blob = new Blob([data]);
  return {name,size:blob.size,arrayBuffer:()=>blob.arrayBuffer()};
}
const timing = "1\r\n00:00:01,100 --> 00:00:03,450\r\n";
const mixed = timing + "Grüße, مرحبا";
const raw = bytes => Buffer.concat([Buffer.from(timing),Buffer.from(bytes)]);

test("SRT UTF-8/16 LE and BE BOMs preserve German and Arabic text", async () => {
  for (const [encoding,bytes] of [
    ["utf-8",Buffer.from(mixed)],["utf-8",Buffer.from("\uFEFF"+mixed)],
    ["utf-16le",Buffer.from("\uFEFF"+mixed,"utf16le")],
    ["utf-16be",Buffer.from("\uFEFF"+mixed,"utf16le").swap16()]
  ]) {
    assert.deepEqual(await readSubtitle(file("track.SRT",bytes)),{
      encoding,format:"SRT",cues:[[1100,3450,"Grüße, مرحبا"]]
    });
  }
  const bytes = Buffer.from(mixed,"utf16le").swap16();
  assert.equal((await readSubtitle(file("track.srt",bytes))).encoding,"utf-16be");
  assert.equal((await readSubtitle(file("track.srt",bytes),"utf-16be")).cues[0][2],"Grüße, مرحبا");
});

test("legacy Arabic and Western encodings use word evidence and allow a manual override", async () => {
  const arabic = file("ar.srt",raw([0xe3,0xd1,0xcd,0xc8,0xc7]));
  assert.deepEqual(await readSubtitle(arabic),{
    format:"SRT",encoding:"windows-1256",cues:[[1100,3450,"مرحبا"]]
  });
  const german = file("de.srt",raw([0x47,0x72,0xfc,0xdf,0x65]));
  assert.deepEqual(await readSubtitle(german),{
    format:"SRT",encoding:"windows-1252",cues:[[1100,3450,"Grüße"]]
  });
  assert.equal((await readSubtitle(arabic,"windows-1252")).encoding,"windows-1252");
  assert.equal((await readSubtitle(file("pl.srt",raw([0xa3,0xf3,0x64,0x9f])),"windows-1250")).cues[0][2],"Łódź");
  assert.equal((await readSubtitle(file("Film__pol.srt",raw([0xa3,0xf3,0x64,0x9f])))).cues[0][2],"Łódź");
  await assert.rejects(readSubtitle(arabic,"utf-8"),/Invalid utf-8/);
  await assert.rejects(readSubtitle(arabic,"not-a-codepage"),/Unsupported/);
});

test("Unicode conflicts and broken BOM input cannot silently fall back to a legacy decoder", async () => {
  await assert.rejects(readSubtitle(file("a.srt",Buffer.from("\uFEFF"+mixed)),"windows-1252"),/BOM/);
  for (const data of [[255,254,0,0],[0,0,254,255],[255,254,65],[239,187,191,255]]) {
    await assert.rejects(readSubtitle(file("x.srt",Buffer.from(data))),/UTF-32|Invalid utf/);
  }
});

test("WebVTT delegates identifiers, settings and metadata to existing parser and leaves plain text", async () => {
  const data = "WEBVTT\n\nNOTE test\n\nc1\n00:01.100 --> 00:03.450 line:90%\n<i>Hi</i> &amp; <a href='x'>bye</a><img src=x>";
  assert.deepEqual(await readSubtitle(file("captions.vtt",data)),{
    format:"WebVTT",encoding:"utf-8",cues:[[1100,3450,"Hi & bye"]]
  });
});

test("ASS Events respect declared column order, embedded commas, tags and line escapes", async () => {
  const data = "[Script Info]\nTitle: Sample\n[Events]\nFormat: Style, End, Start, Text\n"+
    "Comment: ignored\nDialogue: Default,0:00:03.45,0:00:01.10,{\\pos(8,9)}Hi, there!\\N{\\i1}Two\\nThree\\hwords\n"+
    "[Fonts]\nDialogue: not a subtitle";
  assert.deepEqual(await readSubtitle(file("a.ASS",data)),{
    format:"ASS",encoding:"utf-8",cues:[[1100,3450,"Hi, there!\nTwo\nThree words"]]
  });
});

test("SSA Marked columns and ten-field defaults parse in Events only", async () => {
  const row = "Dialogue: Marked=0,0:00:00.01,0:00:00.27,Default,,0,0,0,,{\\b1}Hallo";
  for (const layout of ["","Format: Marked,Start,End,Style,Name,MarginL,MarginR,MarginV,Effect,Text\n"]) {
    const data = "[V4 Styles]\n"+row+"\n[Events]\n"+layout+row;
    const {cues,format} = await readSubtitle(file("track.ssa",data));
    assert.equal(format,"SSA");
    assert.deepEqual(cues,[[10,270,"Hallo"]]);
  }
});

test("ASS rejects missing columns, invalid times, vector drawings and broken tags", async () => {
  for (const event of ["Format: Text,Start,End", "Format: Start,Text", "Dialogue: 0,1",
    ...["{\\p1}m 0 0 l 1 1","{\\i1unclosed","{\\b1}"].map(text=>"Dialogue: 0:00:00.00,0:00:10.00,"+text),
    "Dialogue: 0:60:00.00,1:10:00.00,x","Dialogue: 0:00:10.00,0:00:10.00,x"]) {
    await assert.rejects(readSubtitle(file("bad.ass","[Events]\nFormat: Start, End, Text\n"+event)));
  }
});

test("MicroDVD uses embedded frame rate, then user frame rate, then 25 fps", async () => {
  const data = "{24}{72}{Y:i}Hello|{c:$ff0000}Hallo";
  for (const [prefix,rate,from,to] of [["{1}{1}23.976\n",30,1001,3003],["{0}{0}24,0\n",25,1000,3000],
    ["",30,800,2400],["",undefined,960,2880]]) {
    const result = await readSubtitle(file("movie.SUB",prefix+data),"auto",rate);
    assert.equal(result.format,"MicroDVD");
    assert.deepEqual(result.cues,[[from,to,"Hello\nHallo"]]);
  }
  for (const fps of [0,-5,Infinity,"bad",241]) {
    await assert.rejects(readSubtitle(file("a.sub",data),"auto",fps),/frame rate/);
  }
});

test("SubViewer accepts metadata, centiseconds, multiple lines and adjacent cues", async () => {
  const data = "[INFORMATION]\n[TITLE]Example\n[END INFORMATION]\n[SUBTITLE]\n[COLF]&HFFFFFF,[STYLE]bd\n"+
    "00:00:01.20,00:00:03.34\nA[br]B\nC\n00:00:04.369,00:00:06.112\nD";
  assert.deepEqual(await readSubtitle(file("film.sub",data)),{
    format:"SubViewer",encoding:"utf-8",cues:[[1200,3340,"A\nB\nC"],[4369,6112,"D"]]
  });
});

test("bitmap files, out-of-range timings, excessive cue counts and oversized files fail closed", async () => {
  await assert.rejects(readSubtitle(file("movie.sub",Buffer.from([0,0,1,0xba,0xff]))),/Bitmap/);
  await assert.rejects(readSubtitle(file("movie.idx","VobSub index")),/Bitmap/);
  for (const input of ["{1}{1}0\n{1}{2}Hi","{42}{41}x","{1}{999999999}x","{1}{2}\x00",
    "00:70:00.00,00:71:00.00\nA","{1}{2}"+"A".repeat(16385),"{1}{2}a\n".repeat(12001)]) {
    await assert.rejects(readSubtitle(file("a.sub",input)));
  }
  let read = false;
  await assert.rejects(readSubtitle({size:maxBytes+1,arrayBuffer:async()=>{read=true;}}),/4 MiB/);
  assert.equal(read,false);
  await assert.rejects(readSubtitle({size:1,arrayBuffer:async()=>new ArrayBuffer(maxBytes+1)}),/4 MiB/);
});
