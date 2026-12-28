// Local, plain-text imports. Never render subtitle input as HTML or forward a
// filename, a font, a style definition or an attachment to the player.
import {parse,maxBytes} from "./captions.mjs";
export const encodings = {
  auto:"Auto","utf-8":"UTF-8","utf-16le":"UTF-16 LE","utf-16be":"UTF-16 BE",
  "windows-1252":"Western 1252","windows-1256":"Arabic 1256","windows-1250":"Central 1250",
  "iso-8859-2":"Central ISO-8859-2","windows-1251":"Cyrillic 1251","windows-1253":"Greek 1253",
  "windows-1254":"Turkish 1254","windows-1255":"Hebrew 1255","windows-1257":"Baltic 1257",
  "windows-1258":"Vietnamese 1258","shift_jis":"Japanese Shift_JIS","gb18030":"Chinese GB18030",
  big5:"Traditional Chinese Big5","euc-kr":"Korean EUC-KR"
};


// Keep browser imports consistent with the desktop policy: strict Unicode,
// BOM-less UTF-16 evidence, then conservative legacy text/language clues.
const validText = s => !/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]/u.test(s);
function langHint(name) {
  const match=String(name).replace(/\.[^.]+$/,"").match(/(?:^|[._\s-]|\[)(deu|ger|de|eng|en|ara|ar|fra|fre|fr|spa|es|ita|it|por|pt|pol|pl)(?:[\]. _-]*(?:sdh|cc|forced|hi))?\]?$/i);
  if (!match) return "";
  return ({deu:"de",ger:"de",eng:"en",ara:"ar",fra:"fr",fre:"fr",spa:"es",ita:"it",por:"pt",pol:"pl"})[match[1].toLowerCase()]||match[1].toLowerCase();
}
function scoreLegacy(s,e,hint) {
  const sample=s.slice(0,100000);
  const scripts=[/[a-z\u00c0-\u024f]/iu,/[\u0600-\u06ff\u0750-\u077f\u08a0-\u08ff]/u,/[\u0400-\u052f]/u,/[\u0370-\u03ff]/u,/[\u0590-\u05ff]/u];
  const wanted={"windows-1256":1,"windows-1251":2,"windows-1253":3,"windows-1255":4}[e]||0;
  let latin=0,native=0,mixed=0,polish=0,western=0,uncommon=0;
  for (const word of sample.match(/\p{L}+/gu)||[]) {
    const counts=[0,0,0,0,0,0];
    for(const c of word){const n=scripts.findIndex(r=>r.test(c));counts[n<0?5:n]++;}
    const nonLatin=counts.slice(1).reduce((a,b)=>a+b,0);
    if(counts[0]&&nonLatin)mixed++;
    if(counts[0]>=2&&!nonLatin)latin++;
    if(wanted&&counts[wanted]>=2&&counts[wanted]===Array.from(word).length)native+=Math.min(counts[wanted],12);
  }
  for(const c of sample){
    if(c.charCodeAt(0)<128||!scripts[0].test(c))continue;
    if("ąćęłńśźżĄĆĘŁŃŚŹŻ".includes(c))polish++;
    else if("äöüßÄÖÜéèêëàâáãçÇñÑíìîïóòôõúùûýÿÉÈÊËÀÂÁÃÍÌÎÏÓÒÔÕÚÙÛøØæÆœŒ".includes(c))western++;
    else uncommon++;
  }
  if(wanted){
    const prior=wanted===1&&hint==="ar"?8:0;
    return {score:native*7+prior-mixed*9,plausible:native>=2&&(native>=4||prior>0)&&native>=mixed*2};
  }
  const pl=hint==="pl",west=["de","en","fr","es","it","pt"].includes(hint);
  const bonus=e==="windows-1252"?(west?8:3):pl?10:0;
  return {score:Math.min(latin,100)+bonus+(pl?polish*7:polish>=2?polish*3:-polish*2)+(pl?western:western*2)-uncommon*4-mixed*9,plausible:latin>0||polish>0};
}
function decode(bytes, choice, name) {
  const [a,b,c,d] = bytes;
  if ((a===255 && b===254 && c===0 && d===0) || (a===0 && b===0 && c===254 && d===255)) {
    throw Error("UTF-32 subtitles are not supported.");
  }
  const bom = a===239 && b===187 && c===191 ? "utf-8"
    : a===255 && b===254 ? "utf-16le" : a===254 && b===255 ? "utf-16be" : "";
  const auto=choice==="auto";
  const decodeAs=encoding=>{
    let decoder;
    try{decoder=new TextDecoder(encoding,{fatal:true});}catch{throw Error("Unsupported subtitle encoding.");}
    let text;
    try{text=decoder.decode(bytes);}catch{throw Error("Invalid "+decoder.encoding+" subtitles. Check the encoding.");}
    if(!validText(text))throw Error("Unexpected control characters.");
    return {text,encoding:decoder.encoding};
  };
  if(bom){
    if(!auto&&new TextDecoder(choice).encoding!==bom)throw Error("Selected encoding conflicts with the Unicode BOM.");
    return decodeAs(bom);
  }
  if(!auto)return decodeAs(choice);
  if(bytes.includes(0)){
    let even=0,odd=0,count=0;
    for(let i=0;i+1<bytes.length&&count<65536;i+=2,count++){if(bytes[i]===0)even++;if(bytes[i+1]===0)odd++;}
    if(bytes.length%2===0&&count>=2){
      if(odd*5>=count&&odd>=even*5+2)return decodeAs("utf-16le");
      if(even*5>=count&&even>=odd*5+2)return decodeAs("utf-16be");
    }
    throw Error("Unexpected NUL bytes. Choose UTF-16 manually if this is a text subtitle.");
  }
  // An otherwise valid Unicode sequence with controls is not rescued as legacy text.
  try {
    const text=new TextDecoder("utf-8",{fatal:true}).decode(bytes);
    if(!validText(text))throw Error("Invalid text controls");
    return {text,encoding:"utf-8"};
  } catch(e) { if(e.message==="Invalid text controls")throw e; }
  const candidates=[],hint=langHint(name);
  for(const e of ["windows-1252","windows-1250","iso-8859-2","windows-1256","windows-1251","windows-1253","windows-1255"]){
    try{
      const decoded=decodeAs(e),quality=scoreLegacy(decoded.text,e,hint);
      if(quality.plausible)candidates.push({...decoded,...quality});
    }catch{}
  }
  candidates.sort((a,b)=>b.score-a.score);
  const best=candidates[0];
  if(!best||candidates.slice(1).some(x=>x.text!==best.text&&best.score-x.score<4))throw Error("Ambiguous legacy encoding. Choose the original encoding manually.");
  return {text:best.text,encoding:best.encoding};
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
  const decoded = decode(bytes,encoding,name);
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
