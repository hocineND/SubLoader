// Plain text SubRip and WebVTT. Never send paths, filenames or raw markup to a page.
export const maxBytes = 4 * 1024 * 1024;

function time(text) {
  const match = /^(?:(\d{1,3}):)?([0-5]\d):([0-5]\d)[.,](\d{3})$/.exec(text);
  if (!match) throw Error("Invalid subtitle timestamp.");
  const [, h = "0", m, s, ms] = match;
  return ((Number(h) * 60 + Number(m)) * 60 + Number(s)) * 1000 + Number(ms);
}

export function parse(text) {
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
    cues.push([start, end, clean]);
    if (cues.length > 12000) throw Error("Use up to 12,000 cues per file.");
  }
  if (!cues.length) throw Error("No timed dialogue found.");
  return cues;
}

// This function is serialized into Chrome's isolated execution world. Keep it self-contained.
export function player(command, options = {}) {
  const origin = globalThis.location?.origin;
  // Only an inspection can run across permitted frames. Report the origin
  // actually loaded inside each one, even when the parent src is obsolete.
  if (command === "discover") {
    if (window === window.top || location.protocol !== "https:") return null;
    if (globalThis.origin && globalThis.origin !== origin) return {origin, opaque:true};
    // A readable same-site parent already walks its children.
    try { if (window.parent.location.origin === origin) return null; }
    catch { /* Cross-origin parents cannot inspect this document. */ }
    command = "inspect";
  }
  if (options.origin && (origin !== options.origin ||
      (globalThis.origin && globalThis.origin !== options.origin))) {
    return {error: "The player moved or is isolated. Right-click the video and choose Use this player again."};
  }
  const key = "__subloaderPlayer12";
  const state = globalThis[key] ??= { videos: [], session: null, tracks: new WeakMap() };
  const current = state.session;
  const accessible = [];
  const embeds = new Map();
  function find(doc, depth) {
    if (!doc || depth > 4) return;
    for (const video of doc.querySelectorAll("video")) {
      if (accessible.length >= 30) break;
      const rect = video.getBoundingClientRect();
      if (rect.width && rect.height) accessible.push({video, area: rect.width * rect.height});
    }
    for (const frame of doc.querySelectorAll("iframe")) {
      try {
        const child = frame.contentDocument;
        if (child) {
          find(child, depth + 1);
          continue;
        }
      } catch { /* The frame may belong to a different origin. */ }
      // The src is only a hint for the permission UI. Never use a page-provided
      // URL to authorize access or to decide where to send caption text.
      try {
        const rect = frame.getBoundingClientRect();
        if (rect.width <= 0 || rect.height <= 0) continue;
        const url = new URL(frame.src);
        if (url.protocol !== "https:" || url.port || url.username || url.password ||
            url.hostname.includes("*") || url.origin === globalThis.location?.origin) continue;
        const score = (frame.allowFullscreen ? 1e10 : 0) + rect.width * rect.height;
        embeds.set(url.origin, Math.max(embeds.get(url.origin) || 0, score));
      } catch { /* Ignore incomplete URLs and transient frames. */ }
    }
  }
  function clear(track) {
    track.mode = "hidden";
    for (const cue of Array.from(track.cues || [])) track.removeCue(cue);
    track.mode = "disabled";
  }
  if (command === "inspect") {
    find(document, 0);
    accessible.sort((a,b) => Number(a.video.paused) - Number(b.video.paused) || b.area - a.area);
    state.videos = accessible.map(x => x.video);
    return {
      origin, playing:accessible.some(item => !item.video.paused),
      embeds: [...embeds].sort((a,b) => b[1] - a[1]).slice(0,12).map(([origin]) => origin),
      videos: state.videos.map((v,i) => {
        const size = v.videoWidth ? " · " + v.videoWidth + " × " + v.videoHeight : "";
        return "Video " + (i + 1) + (v.paused ? " · Paused" : " · Playing") + size;
      }),
      active: current ? state.videos.indexOf(current.video) : -1,
      delay: current?.delay ?? 0, count: current?.sources.length ?? 0,
      hidden: current?.track.mode !== "showing"
    };
  }
  if (command === "remove") {
    if (current) clear(current.track);
    state.session = null;
    return {message: "SubLoader captions removed."};
  }
  const video = command === "apply" ? state.videos[options.index] : current?.video;
  if (!video?.isConnected || !video.ownerDocument.defaultView) {
    return {error: "Video changed. Reopen SubLoader and select it again."};
  }
  if (command === "toggle") {
    const hide = current.track.mode === "showing";
    current.track.mode = hide ? "disabled" : "showing";
    return {message: hide ? "Captions hidden." : "Captions visible."};
  }
  const sources = command === "apply" ? options.sources : current.sources.slice();
  if (command === "swap") sources.reverse();
  const delay = options.delay ?? current?.delay ?? 0;
  if (!Number.isInteger(delay) || Math.abs(delay) > 60000) return {error: "Delay must be within ±60 seconds."};
  const events = [];
  for (const [layer,cues] of sources.entries()) {
    for (const [a,b,text] of cues) {
      if (b + delay <= 0) continue;
      // Keep neutral punctuation with its line when the other language sets cue direction.
      const display = text.split("\n").map(line => {
        const first = line.match(/\p{Letter}/u)?.[0];
        if (!first) return line;
        const mark = /[\p{Script=Arabic}\p{Script=Hebrew}]/u.test(first) ? "\u200f" : "\u200e";
        return mark + line + mark;
      }).join("\n");
      const cue = {layer, text: display};
      events.push([Math.max(0, a + delay), true, cue], [b + delay, false, cue]);
    }
  }
  events.sort((a,b) => a[0] - b[0] || Number(a[1]) - Number(b[1]));
  const live = [new Set(),new Set()];
  const merged = [];
  let previous = 0, budget = 0;
  for (const [at,enter,cue] of events) {
    if (at > previous && (live[0].size || live[1].size)) {
      if (live[0].size + live[1].size > 12) return {error:"Too many overlapping lines."};
      const text = [...live[0],...live[1]].map(c => c.text).join("\n")
        .replaceAll("&","&amp;").replaceAll("<","&lt;").replaceAll(">","&gt;");
      budget += text.length;
      if (budget > 16 * 1024 * 1024) return {error:"Combined subtitles are too large."};
      const last = merged.at(-1);
      if (last && last.endTime === previous / 1000 && last.text === text) last.endTime = at / 1000;
      else merged.push(new video.ownerDocument.defaultView.VTTCue(previous / 1000, at / 1000, text));
    }
    if (enter) live[cue.layer].add(cue);
    else live[cue.layer].delete(cue);
    previous = at;
  }
  if (!merged.length) return {error:"Delay moved every cue before the video."};
  let track = state.tracks.get(video);
  if (!track) {
    track = video.addTextTrack("subtitles", "SubLoader");
    state.tracks.set(video,track);
  }
  const hidden = command !== "apply" && current.track.mode !== "showing";
  if (current) clear(current.track);
  track.mode = "hidden";
  for (const cue of merged) track.addCue(cue);
  track.mode = hidden ? "disabled" : "showing";
  state.session = {video,track,sources,delay};
  return {message: merged.length + " timed captions loaded."};
}
