// Local, plain-text imports. Never render subtitle input as HTML or forward a
// filename, a font, a style definition or an attachment to the player.
import {parse,maxBytes} from "./captions.mjs";

function decode(bytes, choice) {
  const [a,b,c,d] = bytes;
  if ((a===255 && b===254 && c===0 && d===0) || (a===0 && b===0 && c===254 && d===255)) {
    throw Error("UTF-32 subtitles are not supported.");
  }
  const bom = a===239 && b===187 && c===191 ? "utf-8"
    : a===255 && b===254 ? "utf-16le" : a===254 && b===255 ? "utf-16be" : "";
  const auto = choice === "auto";
  let decoder;
  try {
    decoder = new TextDecoder(auto ? bom || "utf-8" : choice,{fatal:true});
  } catch {
    throw Error("Unsupported subtitle encoding.");
  }
  if (bom && decoder.encoding !== bom) throw Error("Selected encoding conflicts with the Unicode BOM.");
  try {
    return {text:decoder.decode(bytes),encoding:decoder.encoding};
  } catch {
    if (!auto || bom) throw Error("Invalid " + decoder.encoding + " subtitles. Check the encoding.");
  }

  // A legacy Western byte can also be an Arabic letter. Prefer Arabic only
  // with a complete word, so accents inside Grüße or déjà don't flip the file.
  const arabic = new TextDecoder("windows-1256").decode(bytes);
  if (/(?:^|[^\p{L}\p{M}])(?:[\u0621-\u063a\u0641-\u064a\u0671-\u06d3][\u064b-\u0652]*){2,}(?![\p{L}\p{M}])/u.test(arabic)) {
    return {text:arabic,encoding:"windows-1256"};
  }
  return {text:new TextDecoder("windows-1252").decode(bytes),encoding:"windows-1252"};
}

function add(cues,start,end,raw) {
  if (cues.length >= 12000) throw Error("Use up to 12,000 cues per file.");
  if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end) ||
      start < 0 || end <= start || end >= 3600000000) throw Error("Invalid subtitle duration.");
  if (raw.length > 16384) throw Error("Subtitle dialogue exceeds 16,384 characters.");
  // The player escapes remaining literal <, > and & before creating VTTCues.
  const text = raw.replace(/<\/?[a-z][\w:-]*(?:[ \t][^<>\n]*)?\/?>/gi,"")
    .replace(/\{\\[^{}\n]*\}/g,"").trim();
  if (!text || text.includes("-->")) throw Error("Empty or invalid subtitle dialogue.");
  cues.push([start,end,text]);
}

function timestamp(value) {
  const m = /^(\d{1,3}):([0-5]\d):([0-5]\d)\.(\d{1,3})$/.exec(value.trim());
  if (!m) throw Error("Invalid subtitle timestamp.");
  return ((Number(m[1])*60 + Number(m[2]))*60 + Number(m[3]))*1000 + Number(m[4].padEnd(3,"0"));
}

function ass(lines,cues) {
  let events = false;
  // ASS Layer and SSA Marked both precede Start and End in the default layout.
  let start = 1, end = 2, last = 9;
  for (const raw of lines) {
    const line = raw.trim();
    if (line.startsWith("[")) {
      events = /^\[events\]$/i.test(line);
      continue;
    }
    if (!events) continue;
    if (/^format:/i.test(line)) {
      const fields = line.slice(7).toLowerCase().split(",",65).map(s => s.trim());
      start = fields.indexOf("start");
      end = fields.indexOf("end");
      last = fields.length - 1;
      if (fields.length > 64 || fields[last] !== "text" || start < 0 || end < 0 ||
          new Set(fields).size !== fields.length) throw Error("Invalid ASS/SSA Events format.");
      continue;
    }
    if (!/^dialogue:/i.test(line)) continue;
    // The final Text column may itself contain commas, including in override tags.
    let at = 9, from, to;
    for (let i=0; i<last; ++i) {
      const comma = line.indexOf(",",at);
      if (comma < 0) throw Error("Incomplete ASS/SSA dialogue.");
      if (i===start) from = timestamp(line.slice(at,comma));
      if (i===end) to = timestamp(line.slice(at,comma));
      at = comma + 1;
    }
    const text = line.slice(at);
    if (/\{[^{}]*\\p\s*0*[1-9]/i.test(text)) throw Error("ASS vector drawings are not supported.");
    if (/\{\\[^{}]*(?:\{|$)/.test(text)) throw Error("Malformed ASS/SSA override.");
    add(cues,from,to,text.replace(/\{[^{}]*\}/g,"").replace(/\\[Nn]/g,"\n").replace(/\\h/g," "));
  }
}

function microDVD(lines,cues,rate) {
  let fps = Number(rate), first = true;
  for (const raw of lines) {
    const line = raw.trim();
    if (!line) continue;
    const m = /^\{(\d{1,10})\}\{(\d{1,10})\}(.*)$/.exec(line);
    if (!m) throw Error("Invalid MicroDVD frame numbers.");
    const start = Number(m[1]), end = Number(m[2]);
    const header = first && start===end && start<=1;
    first = false;
    if (header) {
      const value = m[3].trim().replace(",",".");
      fps = /^\d+(?:\.\d+)?$/.test(value) ? Number(value) : NaN;
    }
    if (!Number.isFinite(fps) || fps < 1 || fps > 240) throw Error("Choose a MicroDVD frame rate from 1 to 240 fps.");
    if (!header) {
      const text = m[3].replace(/\{[a-z]:[^{}]*\}/gi,"").replace(/\|/g,"\n");
      add(cues,Math.round(start*1000/fps),Math.round(end*1000/fps),text);
    }
  }
}

function subViewer(lines,cues) {
  let timing, dialogue = [];
  function flush() {
    if (!timing) return;
    add(cues,timestamp(timing[1]),timestamp(timing[2]),dialogue.join("\n").replace(/\[br\]/gi,"\n"));
    timing = undefined;
    dialogue = [];
  }
  for (const raw of lines) {
    const line = raw.trim();
    if (!line) { flush(); continue; }
    const next = /^(\d{1,3}:\d\d:\d\d\.\d{1,3})\s*,\s*(\d{1,3}:\d\d:\d\d\.\d{1,3})$/.exec(line);
    if (next) { flush(); timing = next; }
    else if (/^\d+:\d+:\d+/.test(line)) throw Error("Invalid SubViewer timestamp.");
    else if (timing) dialogue.push(line);
    else if (!line.startsWith("[")) throw Error("Invalid SubViewer subtitle.");
  }
  flush();
}

export async function readSubtitle(file, encoding="auto", fps=25, preserveSrt=false) {
  if (!file || !Number.isSafeInteger(file.size) || file.size < 0 || file.size > maxBytes) {
    throw Error("Choose a subtitle file up to 4 MiB.");
  }
  const buffer = await file.arrayBuffer();
  if (buffer.byteLength > maxBytes) throw Error("Choose a subtitle file up to 4 MiB.");
  const bytes = new Uint8Array(buffer);
  const name = file.name || "";
  if (/\.(idx|sup)$/i.test(name) || (bytes[0]===0 && bytes[1]===0 && bytes[2]===1 &&
       (bytes[3]===0xba || bytes[3]===0xbd))) {
    throw Error("Bitmap subtitles (VobSub/PGS) are not supported. Choose a text subtitle.");
  }
  const decoded = decode(bytes,encoding);
  const text = decoded.text.replace(/\r\n?/g,"\n").trim();
  if (/[\x00-\x08\x0b\x0c\x0e-\x1f]/.test(text)) {
    throw Error("Binary or bitmap subtitles are unsupported. For UTF-16 without a BOM choose its encoding.");
  }
  // Limit line splitting as well as file size on input full of short lines.
  let lines = 0;
  for (let i=0; i<text.length; i++) {
    if (text[i]==="\n" && ++lines > 120000) throw Error("Too many subtitle lines.");
  }

  const cues = [];
  let format;
  const vtt = /^WEBVTT(?:\s|$)/.test(text);
  const timed = vtt || /^\d{1,3}:(?:\d\d:)?\d\d[.,]\d{3}\s+-->/m.test(text);
  if (!timed && (/\.(ass|ssa)$/i.test(name) || /^\[events\]/im.test(text))) {
    format = /\.ssa$/i.test(name) || /^\[v4 styles\]/im.test(text) ? "SSA" : "ASS";
    ass(text.split("\n"),cues);
  } else if (!timed && /^\{\d+\}/.test(text)) {
    format = "MicroDVD";
    microDVD(text.split("\n"),cues,fps);
  } else if (!timed && (/\.sub$/i.test(name) || /^\[(information|subtitle)\]/i.test(text) || /^\d+:\d\d:\d\d\./.test(text))) {
    format = "SubViewer";
    subViewer(text.split("\n"),cues);
  } else {
    format = vtt ? "WebVTT" : "SRT";
    if (preserveSrt && !vtt) return {cues:parse(text,true),format,encoding:decoded.encoding};
    for (const [start,end,dialogue] of parse(text)) add(cues,start,end,dialogue);
  }
  if (!cues.length) throw Error("No timed dialogue found.");
  return {cues,format,encoding:decoded.encoding};
}
