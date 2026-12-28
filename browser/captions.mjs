import "./player.js";

export const player = globalThis.__subloaderPlayer;

// Plain text SubRip and WebVTT. Never send paths, filenames or raw markup to a page.
export const maxBytes = 4 * 1024 * 1024;

function time(text) {
  const match = /^(?:(\d{1,3}):)?([0-5]\d):([0-5]\d)[.,](\d{3})$/.exec(text);
  if (!match) throw Error("Invalid subtitle timestamp.");
  const [, h = "0", m, s, ms] = match;
  return ((Number(h) * 60 + Number(m)) * 60 + Number(s)) * 1000 + Number(ms);
}

export function parse(text, preserveSrt = false) {
  if (text.length > maxBytes || text.includes("\0")) throw Error("Use UTF-8 subtitles up to 4 MiB.");
  const blocks = text.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n").trim().split(/\n(?:[ \t]*\n)+/);
  const vtt = /^WEBVTT(?:[ \t\n]|$)/.test(blocks[0]);
  if (vtt) blocks.shift();
  const cues = [];
  for (const block of blocks) {
    if (vtt && /^(?:NOTE|STYLE|REGION)(?:\s|$)/.test(block)) continue;
    const lines = block.split("\n");
    let index = lines[0].includes("-->") ? 0 : 1;
    const parts = lines[index]?.trim().split(/\s+/);
    if (!parts || parts[1] !== "-->" || !parts[2]) throw Error("Malformed subtitle block " + (cues.length + 1));
    const start = time(parts[0]), end = time(parts[2]);
    const dialogue = lines.slice(index + 1).join("\n").trim();
    if (end <= start || !dialogue || dialogue.length > 16384 || dialogue.includes("-->")) {
      throw Error("Invalid duration or text in cue " + (cues.length + 1));
    }
    const clean = dialogue.replace(/<\/?(?:i|b|u|c|v|lang|ruby|rt|font)(?:[. ][^<>\n]{0,256})?>/gi, "")
      .replace(/&(amp|lt|gt|nbsp|lrm|rlm);/g, (_, key) => ({
        amp: "&", lt: "<", gt: ">", nbsp: " ", lrm: "\u200e", rlm: "\u200f"
      })[key]).trim();
    if (!clean) throw Error("Empty subtitle dialogue.");
    cues.push([start, end, preserveSrt && !vtt ? dialogue : clean]);
    if (cues.length > 12000) throw Error("Use up to 12,000 cues per file.");
  }
  if (!cues.length) throw Error("No timed dialogue found.");
  return cues;
}
