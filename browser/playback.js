// Installed only in the chosen document. One controller owns one video.
// All internal times are milliseconds, including the independent cue offsets.
globalThis.__subloaderPlayback = function playback(video, read, dispatch) {
  const doc = video.ownerDocument;
  let overlay, usingNative = true, hovering = false, disposed = false;
  let sentences = [], timeline = [], loop = null, lastSegment, lastSeek, animation;
  const events = [];
  function listen(object,name,fn) {
    object.addEventListener(name,fn);
    events.push(()=>object.removeEventListener(name,fn));
  }
  function before(items,time) {
    let lo = 0, hi = items.length;
    while (lo < hi) {
      const mid = (lo+hi) >>> 1;
      if (items[mid].start <= time) lo = mid + 1;
      else hi = mid;
    }
    return lo - 1;
  }
  const now = ()=>Math.round(video.currentTime * 1000);
  function seek(target) {
    const seconds = Math.max(0,target/1000);
    const ranges = video.seekable;
    if (!ranges || !Number.isFinite(seconds)) return false;
    for (let i=0;i<ranges.length;i++) {
      if (seconds >= ranges.start(i) && seconds < ranges.end(i)) {
        try {
          video.currentTime = seconds;
          lastSeek = seconds * 1000;
          return true;
        } catch { return false; }
      }
    }
    return false;
  }
  function navigate(name) {
    if (!sentences.length) return {error:"No primary lines to replay."};
    if (name === "loop" && loop) {
      loop = null;
      draw(true);
      return {message:"Loop off."};
    }
    const index = before(sentences,now());
    const inside = sentences[index]?.end > now();
    const pos = name === "next" ? index + 1 : Math.max(0,index - Number(name === "prev" && inside));
    const line = sentences[pos];
    if (!line) return {error:"No more lines."};
    const repeat = name === "loop";
    if (!seek(Math.max(0,line.start-(name === "replay" ? 250 : 0))) && !seek(line.start)) {
      return {error:"This line is outside the seekable part of the video."};
    }
    loop = repeat ? line : null;
    if (video.paused && (repeat || name === "replay")) {
      hovering = false;
      video.play()?.catch(()=>{});
    }
    draw(true);
    return {message:repeat ? "Looping the top line." : "Moved to subtitle line."};
  }
  function applyMode(native) {
    usingNative = native;
    const s = read();
    s.native = usingNative;
    s.track.mode = s.hidden ? "disabled" : usingNative ? "showing" : "hidden";
  }
  function hover(on) {
    if (on && read().settings.pause && !video.paused && !video.ended) {
      hovering = true;
      video.pause();
    } else if (!on && hovering) {
      hovering = false;
      if (video.paused && video.isConnected && !video.ended) video.play()?.catch(()=>{});
    }
  }
  function fallback(on) {
    if (disposed) return;
    if (on) hover(false);
    applyMode(on);
  }
  function mount() {
    if (typeof globalThis.__subloaderOverlay !== "function") return;
    try {
      overlay = globalThis.__subloaderOverlay(video,{fallback,hover,action:dispatch});
    } catch { fallback(true); }
  }
  function unmount() {
    hover(false);
    overlay?.destroy();
    overlay = undefined;
    applyMode(true);
  }
  function draw(force) {
    if (disposed) return;
    const s = read(), time = now(), index = before(timeline,time);
    const seg = timeline[index]?.end > time ? timeline[index] : null;
    if (!force && lastSegment === seg) return;
    lastSegment = seg;
    if (overlay) {
      try {
        overlay.update({lines:seg?.lines || ["",""],hidden:s.hidden,loop:!!loop,
          delays:s.delays,count:s.sources.length,settings:s.settings});
      } catch { unmount(); }
    }
  }
  function tick() {
    if (disposed) return;
    if (!video.isConnected) { destroy(); return; }
    const s = read(), time = now();
    if (loop && time + 350 < loop.start) { loop = null; draw(true); }
    if (!video.paused && !video.seeking && video.playbackRate > 0) {
      if (loop && time >= loop.end) {
        if (time > loop.end + 600 || !seek(loop.start)) { loop = null; draw(true); }
      } else if (!loop && !s.hidden && time !== lastSeek) {
        const index = before(timeline,time);
        const seg = timeline[index], next = timeline[index+1];
        // Never skip past the last cue. Gaps are inferred from subtitles,
        // with a lead-in so the first syllable is still audible.
        if (s.settings.skipSilence && (!seg || time >= seg.end) && next?.start-time >= 3000) {
          seek(next.start-300);
        } else if (s.settings.skipMusic && seg?.music && time < seg.end) {
          seek(seg.musicEnd);
        }
      }
    }
    draw(false);
  }
  function animate() {
    animation = undefined;
    if (disposed || video.paused || video.ended) return;
    tick();
    if (!disposed) animation = doc.defaultView.requestAnimationFrame?.(animate);
  }
  function start() {
    if (animation === undefined) animate();
  }
  function keydown(event) {
    if (!event.isTrusted || !read().settings.shortcuts || event.defaultPrevented ||
        !event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || event.repeat) return;
    const target = event.composedPath?.()[0] || event.target;
    if (target?.isContentEditable || target?.closest?.("input,textarea,select,[role=textbox]")) return;
    const key = event.key.toLowerCase();
    const commands = {j:"prev",k:"replay",l:"next",u:"loop",s:"toggle",g:"adjust",h:"adjust",y:"settings"};
    const name = commands[key];
    if (!name) return;
    const value = name === "adjust" ? {index:2,delta:key==="g"?-250:250} :
      name === "settings" ? {learn:!read().settings.learn} : undefined;
    const result = dispatch(name,value);
    if (!result?.error) { event.preventDefault(); event.stopPropagation(); }
  }
  function refresh(rebuild = false) {
    const s = read();
    if (rebuild) {
      loop = null;
      timeline = s.segments;
      const delay = s.delays[0];
      sentences = s.sources[0].map(([a,b])=>({start:Math.max(0,a+delay),end:b+delay}))
        .filter(line=>line.end>line.start).sort((a,b)=>a.start-b.start);
    }
    if (s.hidden || !s.settings.pause) hover(false);
    if (s.settings.native && overlay) unmount();
    else if (!s.settings.native && !overlay) mount();
    applyMode(usingNative);
    draw(true);
    start();
  }
  function destroy() {
    if (disposed) return;
    disposed = true;
    if (animation !== undefined) doc.defaultView.cancelAnimationFrame?.(animation);
    for (const off of events) off();
    hover(false);
    overlay?.destroy();
    overlay = undefined;
  }
  for (const event of ["timeupdate","seeked","pause","loadedmetadata","ended"]) listen(video,event,tick);
  listen(video,"play",start);
  listen(doc,"keydown",keydown);
  return {navigate,refresh,destroy,looping:()=>!!loop};
};
void 0; // No function or controller object is returned to executeScript.
