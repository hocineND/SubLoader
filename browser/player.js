// Both a reinjectable classic script and a function serialized by executeScript.
// Keep all helpers inside the function and session state in the isolated world.
globalThis.__subloaderPlayer = function player(command, options = {}) {
  const auto = command === "auto-inspect" || options.auto === true;
  const locationOrigin = globalThis.location?.origin;
  // about:blank and srcdoc can inherit a parent's origin. An opaque sandbox
  // reports "null" even when its location looks like a regular HTTPS URL.
  const origin = auto && globalThis.origin !== undefined ? globalThis.origin : locationOrigin;
  if (auto) {
    if (!/^https?:\/\/[^/?#@*\s]+$/.test(origin) || typeof globalThis.document?.querySelectorAll !== "function") {
      return command === "auto-inspect" ? null : {error:"This player is isolated or unavailable."};
    }
    if ((command !== "auto-inspect" || options.origin) && origin !== options.origin) {
      return {error:"Player site changed. Reopen SubLoader and select it again."};
    }
  }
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
  if (!auto && options.origin && (origin !== options.origin ||
      (globalThis.origin && globalThis.origin !== options.origin))) {
    return {error: "The player moved or is isolated. Right-click the video and choose Use this player again."};
  }
  const key = "__subloaderPlayer12";
  const state = globalThis[key] ??= { videos: [], session: null, tracks: new WeakMap() };
  const current = state.session;
  const accessible = [];
  const embeds = new Map();
  function visibleArea(video) {
    const rect = video.getBoundingClientRect();
    if (!rect.width || !rect.height) return 0;
    if (video.checkVisibility) {
      if (!video.checkVisibility({checkOpacity:true,checkVisibilityCSS:true})) return 0;
    } else {
      const style = globalThis.getComputedStyle?.(video);
      if (style?.visibility === "hidden" || style?.opacity === "0") return 0;
    }
    const {left = 0, top = 0} = rect;
    const right = Math.min(left + rect.width,globalThis.innerWidth ?? Infinity);
    const bottom = Math.min(top + rect.height,globalThis.innerHeight ?? Infinity);
    return Math.max(0,right - Math.max(0,left)) * Math.max(0,bottom - Math.max(0,top));
  }
  // Each injected frame handles only its own DOM, including open shadow trees.
  function findAutomatic() {
    const roots = [{root:document,inFullscreen:false}];
    for (const {root,inFullscreen} of roots) {
      const full = root.fullscreenElement;
      const within = node => full ? full === node || !!full.contains?.(node) : inFullscreen;
      for (const video of root.querySelectorAll("video")) {
        const area = visibleArea(video);
        const fullscreen = within(video) || root.pictureInPictureElement === video;
        if (!area && !fullscreen) continue;
        const playing = video.paused === false && !video.ended;
        const audible = playing && !video.muted && (video.volume ?? 1) > 0;
        accessible.push({video,metrics:{playing,area,audible,fullscreen}});
        if (accessible.length === 30) return;
      }
      for (const host of root.querySelectorAll("*")) {
        if (host.shadowRoot) roots.push({root:host.shadowRoot,inFullscreen:within(host)});
      }
    }
  }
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
  if (command === "inspect" || command === "auto-inspect") {
    if (auto) {
      findAutomatic();
      state.ids ??= new WeakMap();
      state.nextId ??= 1;
      for (const {video} of accessible) {
        if (!state.ids.has(video)) state.ids.set(video,state.nextId++);
      }
    } else {
      find(document, 0);
      accessible.sort((a,b) => Number(a.video.paused) - Number(b.video.paused) || b.area - a.area);
    }
    const videos = accessible.map(x => x.video);
    // Periodic scans must never change the indices held by the manual popup.
    if (!auto) state.videos = videos;
    return {
      origin, playing:accessible.some(item => auto ? item.metrics.playing : !item.video.paused),
      ...(auto && {ids:videos.map(v => state.ids.get(v)),metrics:accessible.map(x => x.metrics)}),
      embeds: [...embeds].sort((a,b) => b[1] - a[1]).slice(0,12).map(([origin]) => origin),
      videos: videos.map((v,i) => {
        const size = v.videoWidth ? " · " + v.videoWidth + " × " + v.videoHeight : "";
        const playing = auto ? accessible[i].metrics.playing : !v.paused;
        return "Video " + (i + 1) + (playing ? " · Playing" : " · Paused") + size;
      }),
      active: current ? videos.indexOf(current.video) : -1,
      delay: current?.delay ?? 0, count: current?.sources.length ?? 0,
      delays:current?.delays, settings:current?.settings, native:current?.native,
      loop:current?.controller?.looping() || false, hidden:current?.hidden ?? true
    };
  }
  let video = current?.video;
  if (command === "apply") {
    if (auto) {
      // Recheck the element itself. Its index can now point at an ad or a
      // replacement player, even within the same document.
      findAutomatic();
      video = accessible.find(item => state.ids?.get(item.video) === options.videoId)?.video;
    } else {
      video = state.videos[options.index];
    }
  }
  if (auto && (command === "apply" || options.videoId !== undefined) &&
      (!Number.isSafeInteger(options.videoId) || state.ids?.get(video) !== options.videoId)) {
    return {error:"Video changed. Reopen SubLoader and select it again."};
  }
  if (command === "remove") {
    current?.controller?.destroy();
    if (current) clear(current.track);
    state.session = null;
    return {message: "SubLoader captions removed."};
  }
  if (!video?.isConnected || !video.ownerDocument?.defaultView) {
    return {error: "Video changed. Reopen SubLoader and select it again."};
  }
  const prefs = globalThis.__subloaderPreferences;
  const apply = command === "apply";
  if (!apply && !current) return {error:"Add subtitles first."};
  if (["prev","next","replay","loop"].includes(command)) {
    return current.controller?.navigate(command) || {error:"Playback controls unavailable."};
  }
  function refresh(rebuild) {
    const s = state.session;
    if (s.controller) s.controller.refresh(rebuild);
    else s.track.mode = s.hidden ? "disabled" : "showing";
  }
  if (command === "toggle") {
    current.hidden = !current.hidden;
    refresh(false);
    return {message:current.hidden ? "Captions hidden." : "Captions visible."};
  }
  if (!["apply","swap","timing","adjust","settings"].includes(command)) {
    return {error:"Unknown player command."};
  }
  const settings = prefs?.clean(apply ? options.settings : {...current.settings,
    ...(command === "settings" ? options.value : {})}) || {native:true};
  if (command === "settings" && settings.learn === current.settings.learn) {
    current.settings = settings;
    refresh(false);
    return {message:"Playback settings updated."};
  }
  const sources = apply ? options.sources : current.sources.slice();
  if (!Array.isArray(sources) || !sources.length || sources.length > 2) {
    return {error:"Choose one or two tracks."};
  }
  let delays = apply ? [0,0] : [...current.delays];
  if (command === "swap") {
    if (sources.length !== 2) return {error:"Choose two tracks to swap."};
    sources.reverse();
    delays.reverse();
  }
  if (command === "adjust") {
    const {index,delta} = options.value || {};
    if (![0,1,2].includes(index) || !Number.isInteger(delta)) return {error:"Invalid adjustment."};
    delays = delays.map((value,i)=>index === 2 || index === i ? value + delta : value);
  } else if (command === "timing" || apply) {
    const delay = options.delay ?? 0;
    delays = options.delays || [delay,delay];
  }
  if (!Array.isArray(delays) || delays.length !== 2 ||
      !delays.every(v=>Number.isInteger(v) && Math.abs(v)<=60000)) {
    return {error:"Delay must be within ±60 seconds."};
  }
  const events = [];
  for (const [layer,cues] of sources.entries()) {
    const delay = delays[layer];
    for (const [a,b,text] of cues) {
      if (b + delay <= 0) continue;
      // Keep neutral punctuation with its line when the other language sets cue direction.
      const display = text.split("\n").map(line => {
        const first = line.match(/\p{Letter}/u)?.[0];
        if (!first) return line;
        const mark = /[\p{Script=Arabic}\p{Script=Hebrew}]/u.test(first) ? "\u200f" : "\u200e";
        return mark + line + mark;
      }).join("\n");
      const cue = {layer,text:display,raw:text};
      events.push([Math.max(0, a + delay), true, cue], [b + delay, false, cue]);
    }
  }
  events.sort((a,b) => a[0] - b[0] || Number(a[1]) - Number(b[1]));
  const live = [new Set(),new Set()];
  const merged = [], segments = [];
  const music = /^(?:[♪♫♬♩\s]+|[♪♫♬♩].*[♪♫♬♩]|[[(](?:music|musik|instrumental|musique|موسيقى)[\])])$/iu;
  let previous = 0, budget = 0;
  for (const [at,enter,cue] of events) {
    if (at > previous && (live[0].size || live[1].size)) {
      if (live[0].size + live[1].size > 12) return {error:"Too many overlapping lines."};
      const pair = live.map(layer=>[...layer].map(c=>c.raw).join("\n"));
      const onlyMusic = pair.every(line=>!line || line.split("\n").every(row=>music.test(row.trim())));
      const visible = sources.length === 2 && settings.learn ? [...live[0]] : [...live[0],...live[1]];
      const text = visible.map(c=>c.text).join("\n")
        .replaceAll("&","&amp;").replaceAll("<","&lt;").replaceAll(">","&gt;");
      budget += text.length + pair[0].length + pair[1].length;
      if (budget > 32 * 1024 * 1024) return {error:"Combined subtitles are too large."};
      segments.push({start:previous,end:at,lines:pair,music:onlyMusic});
      if (text) {
        const last = merged.at(-1);
        if (last && last.endTime === previous / 1000 && last.text === text) last.endTime = at / 1000;
        else merged.push(new video.ownerDocument.defaultView.VTTCue(previous / 1000, at / 1000, text));
      }
    }
    if (enter) live[cue.layer].add(cue);
    else live[cue.layer].delete(cue);
    previous = at;
  }
  if (!segments.length) return {error:"Delay moved every cue before the video."};
  for (let i=segments.length-1;i>=0;i--) {
    const seg = segments[i], next = segments[i+1];
    if (seg.music) seg.musicEnd = next?.music && seg.end===next.start ? next.musicEnd : seg.end;
  }
  let track = state.tracks.get(video);
  if (!track) {
    track = video.addTextTrack("subtitles", "SubLoader");
    state.tracks.set(video,track);
  }
  // Finish all validation before changing the last good session.
  if (apply) current?.controller?.destroy();
  if (current) clear(current.track);
  track.mode = "hidden";
  for (const cue of merged) track.addCue(cue);
  const session = apply ? {hidden:false,native:true} : current;
  Object.assign(session,{video,track,sources,delay:delays[0],delays,settings,segments});
  state.session = session;
  if (apply && globalThis.__subloaderPlayback && video.addEventListener) {
    const dispatch = (name,value)=>{
      if (state.session !== session || !video.isConnected) return {error:"Player changed."};
      const result = player(name,{value});
      if (!result.error && name === "settings") prefs?.save(session.settings).catch(()=>{});
      return result;
    };
    session.controller = globalThis.__subloaderPlayback(video,()=>session,dispatch);
  }
  refresh(true);
  return {message:apply ? segments.length+" timed captions loaded." :
    command==="swap" ? "Tracks swapped." : command==="settings" ? "Playback settings updated." : "Timing updated."};
};
