// Classic script, shared by detected players and one-off injections.
globalThis.__subloaderOverlay = function mount(video,callbacks) {
  const doc = video.ownerDocument, win = doc.defaultView;
  const host = doc.createElement("div");
  const root = host.attachShadow({mode:"closed"});
  const listeners = [];
  let view, target, rect, fallback, drag, timer, feedback, destroyed = false;
  let hover = false, tapped = false, open = false;
  const clamp = (n,min,max) => Math.max(min,Math.min(max,n));
  function on(node,type,handler,capture = false) {
    node.addEventListener(type,handler,capture);
    listeners.push(() => node.removeEventListener(type,handler,capture));
  }
  function add(parent,tag,cls,text) {
    const node = doc.createElement(tag);
    if (cls) node.className = cls;
    if (text) node.textContent = text;
    parent.append(node);
    return node;
  }
  function btn(parent,label,run,title = label) {
    const node = add(parent,"button","",label);
    node.type = "button";
    node.title = title;
    node.setAttribute("aria-label",title);
    on(node,"click",e => {
      if (e.isTrusted && !destroyed && !fallback && !node.disabled) run(e);
    });
    return node;
  }
  function text(node,value) {
    // Don't disturb a user's selection while the playback clock advances.
    if (node.textContent !== value) node.textContent = value;
  }
  function send(name,value) {
    const result = callbacks.action(name,value);
    text(notice,result?.error || "");
    notice.hidden = !result?.error;
  }
  const action = name => () => send(name);
  const settings = patch => send("settings",patch);
  const pressed = (node,value) => node.setAttribute("aria-pressed",String(!!value));
  add(root,"style").textContent = `
    :host { all:initial!important; position:fixed!important; z-index:2147483647!important;
      top:var(--sl-top)!important; left:var(--sl-left)!important;
      width:var(--sl-width)!important; height:var(--sl-height)!important;
      pointer-events:none!important; direction:ltr!important; color-scheme:dark!important;
      font:13px/1.35 system-ui,sans-serif!important; color:#f9fbff!important }
    :host([hidden]) { display:none!important }
    * { box-sizing:border-box }
    [hidden] { display:none!important }
    button { font:600 12px/1.3 system-ui,sans-serif; padding:6px 9px; color:#edf1fa;
      border:1px solid #ffffff20; background:#ffffff0b; border-radius:8px;
      cursor:pointer; user-select:none; min-height:30px }
    button:hover { background:#ffffff20 }
    button:focus-visible { outline:2px solid #adf9e3; outline-offset:1px }
    button:disabled { opacity:.45; cursor:default }
    button[aria-pressed=true],.play { background:#a6f1dc; color:#092820 }
    .captions { position:absolute; width:max-content; max-width:94%; transform:translate(-50%,-50%);
      text-align:center; pointer-events:auto; cursor:text; font-weight:600; line-height:1.28 }
    .content { max-height:calc(var(--sl-height) * .85); overflow:auto;
      overscroll-behavior:contain; scrollbar-width:thin }
    .line { width:fit-content; max-width:100%; margin:auto; padding:.09em .4em;
      white-space:pre-wrap; overflow-wrap:anywhere; unicode-bidi:plaintext; user-select:text;
      border-radius:.22em; text-shadow:0 1px 3px #000,0 1px 8px #000a }
    .line + .line { margin-top:3px }
    .reveal { background:#10141beb; color:#ffdf9a }
    .grip { position:absolute; left:50%; bottom:100%; transform:translateX(-50%);
      color:white; background:#0b111bf5; cursor:grab; touch-action:none; font-size:15px;
      opacity:0; pointer-events:none }
    .grip:active { cursor:grabbing }
    .low { bottom:auto; top:100% }
    .tools { position:absolute; top:10px; right:10px; display:flex; flex-direction:column;
      align-items:end; gap:6px; max-width:calc(100% - 20px); max-height:calc(100% - 20px);
      opacity:0; transition:opacity .15s; user-select:none }
    .tools.awake,.tools:focus-within,.tools.expanded,.captions:hover .grip,
    .captions:focus-within .grip,.grip.dragging { opacity:1; pointer-events:auto }
    .launcher,.panel { background:linear-gradient(145deg,#202934f7,#0b0f17fa);
      box-shadow:0 5px 25px #0007; border:1px solid #ffffff2b }
    .launcher { letter-spacing:.03em; color:#abf4dd; border-radius:12px; min-height:34px }
    .panel { width:292px; max-width:100%; overflow:auto; overscroll-behavior:contain;
      border-radius:15px; padding:12px; scrollbar-width:thin }
    .row { display:flex; align-items:center; gap:5px; margin-top:5px }
    .row button { flex:1 }
    .row:first-child { margin:0 }
    .label { font-size:10px; color:#aab8ca; letter-spacing:.15em; font-weight:700;
      padding-top:10px; margin:10px 0 6px; border-top:1px solid #ffffff1a }
    .delay { flex:1.5; font-variant-numeric:tabular-nums; white-space:nowrap; text-align:center }
    .track { width:42px; color:#d5dce7 }
    .hint { margin-top:10px; color:#b9c3d2; font-size:11px }
    .notice { margin-top:6px; color:#ffdf9a; font-size:12px }
  `;
  const captions = add(root,"div","captions");
  const content = add(captions,"div","content");
  const lines = [0,1].map(() => add(content,"div","line"));
  for (const line of lines) line.dir = "auto";
  const reveal = btn(content,"Reveal translation",() => { tapped = true; render(); });
  reveal.className = "reveal";
  const grip = btn(captions,"✥",() => {},"Drag subtitles or use arrow keys");
  grip.className = "grip";
  const tools = add(root,"div","tools");
  function expand(value) {
    open = value;
    panel.hidden = !value;
    tools.classList.toggle("expanded",value);
    launcher.setAttribute("aria-expanded",String(value));
    text(launcher,value ? "SubLoader  ×" : "CC  ·  SubLoader");
  }
  const launcher = btn(tools,"CC  ·  SubLoader",e => {
    expand(!open);
    if (!open && e.detail) launcher.blur();
  },"SubLoader controls");
  const panel = add(tools,"div","panel");
  expand(false);
  const row = () => add(panel,"div","row");
  const label = title => add(panel,"div","label",title);
  const nav = row();
  btn(nav,"Prev",action("prev"),"Previous line");
  btn(nav,"Replay",action("replay"),"Replay line").className = "play";
  btn(nav,"Next",action("next"),"Next line");
  const loop = btn(nav,"Loop",action("loop"),"Loop line");
  const notice = add(panel,"div","notice");
  notice.hidden = true;
  notice.setAttribute("role","status");
  const actions = row();
  const toggle = btn(actions,"Hide",action("toggle"),"Show or hide subtitles");
  const swap = btn(actions,"Swap",action("swap"),"Swap languages");
  const copy = btn(actions,"Copy",async () => {
    const value = lines.filter(line => !line.hidden).map(line => line.textContent).join("\n");
    if (!value) return;
    try {
      await win.navigator.clipboard.writeText(value);
      text(copy,"Copied");
    } catch { text(copy,"Select text"); }
    if (destroyed) return;
    win.clearTimeout(feedback);
    feedback = win.setTimeout(() => text(copy,"Copy"),1600);
  },"Copy visible subtitles");
  label("SYNC · MILLISECONDS");
  const delays = ["First","Second","Both"].map((name,index) => {
    const group = row();
    add(group,"span","track",name);
    const adjust = delta => () => send("adjust",{index,delta});
    btn(group,"−250",adjust(-250),name + " earlier");
    const display = add(group,"span","delay");
    btn(group,"+250",adjust(250),name + " later");
    return {group,display};
  });
  label("PLAYBACK");
  const options = {};
  function option(group,key,title) {
    options[key] = btn(group,title,() => settings({[key]:!view.settings[key]}));
  }
  const learning = row(), skip = row();
  option(learning,"learn","Learn");
  option(learning,"pause","Pause on hover");
  option(skip,"skipSilence","Skip silence");
  option(skip,"skipMusic","Skip music");
  add(panel,"div","hint","Drag ✥ to move subtitles. Select text to copy a phrase.");

  function position(x,y) {
    const dx = Math.min(50,50 * captions.offsetWidth / rect.width + 1);
    const dy = Math.min(50,50 * captions.offsetHeight / rect.height + 1);
    captions.style.left = clamp(x,dx,100-dx) + "%";
    captions.style.top = clamp(y,dy,100-dy) + "%";
    grip.classList.toggle("low",(y-dy) * rect.height < 3300);
  }
  function render() {
    if (!view || destroyed || fallback) return;
    const s = view.settings;
    const masked = s.learn && !hover && !tapped;
    const scale = rect.height / 720;
    for (const [i,line] of lines.entries()) {
      const value = view.hidden || i >= view.count || (i && masked) ? "" : view.lines[i] || "";
      text(line,value);
      line.hidden = !value;
      line.style.fontFamily = s["font"+i];
      line.style.fontSize = Math.max(12,Math.round(scale * s["size"+i])) + "px";
      line.style.color = s["color"+i];
      line.style.backgroundColor = "rgb(0 0 0 / " + s["bg"+i] + "%)";
    }
    reveal.hidden = view.hidden || !masked || view.count < 2 || !view.lines[1];
    copy.disabled = lines.every(line => line.hidden);
    captions.hidden = copy.disabled && reveal.hidden;
    if (!captions.hidden) position(drag?.x ?? s.x,drag?.y ?? s.y);
    pressed(loop,view.loop);
    text(toggle,view.hidden ? "Show" : "Hide");
    swap.disabled = options.learn.disabled = view.count < 2;
    for (const [key,node] of Object.entries(options)) pressed(node,s[key]);
    for (const [i,{group,display}] of delays.entries()) {
      group.hidden = i > 0 && view.count < 2;
      const ms = view.delays[i];
      text(display,i === 2 ? "Together" : (ms > 0 ? "+" : "") + ms);
    }
  }
  function setHover(value) {
    if (value === hover) return;
    hover = value;
    render();
    callbacks.hover(value);
  }
  function place() {
    if (destroyed || !view) return;
    let parent = doc.documentElement;
    const box = video.getBoundingClientRect();
    let unavailable = !video.isConnected || !box.width || !box.height || video.webkitDisplayingFullscreen;
    for (let node = video; node; ) {
      const tree = node.getRootNode();
      if (tree.pictureInPictureElement === node) unavailable = true;
      const full = tree.fullscreenElement;
      if (full) {
        if (full === video || !full.contains(node)) unavailable = true;
        else parent = full.shadowRoot || full;
        break;
      }
      node = tree.host;
    }
    if (!parent?.isConnected || (target === parent && !host.isConnected)) unavailable = true;
    const next = !!unavailable;
    const changed = fallback !== next;
    fallback = next;
    if (fallback) {
      host.hidden = true;
      drag = null;
      grip.classList.remove("dragging");
      expand(false);
      setHover(false);
    } else {
      if (target !== parent) {
        parent.append(host);
        target = parent;
      }
      host.hidden = false;
      for (const key of ["left","top","width","height"]) {
        if (!rect || rect[key] !== box[key]) host.style.setProperty("--sl-"+key,box[key]+"px","important");
      }
      const resized = !rect || rect.width !== box.width || rect.height !== box.height;
      rect = box;
      if (changed || resized) render();
    }
    if (changed) callbacks.fallback(fallback);
  }
  function wake(e) {
    if (!e.isTrusted || !rect || fallback) return;
    if (e.clientX < rect.left || e.clientY < rect.top ||
        e.clientX > rect.left+rect.width || e.clientY > rect.top+rect.height) return;
    tools.classList.add("awake");
    win.clearTimeout(timer);
    timer = win.setTimeout(() => tools.classList.remove("awake"),2200);
  }
  on(doc,"pointermove",wake,true);
  on(doc,"pointerdown",e => {
    if (!e.isTrusted) return;
    if (!e.composedPath().includes(host)) expand(false);
    wake(e);
  },true);
  on(captions,"pointerenter",e => { if (e.isTrusted && e.pointerType !== "touch") setHover(true); });
  on(captions,"pointerleave",e => { if (e.isTrusted && !drag) setHover(false); });
  on(grip,"pointerdown",e => {
    if (!e.isTrusted || e.button !== 0 || !rect || drag) return;
    e.preventDefault();
    grip.setPointerCapture(e.pointerId);
    grip.classList.add("dragging");
    drag = {id:e.pointerId,x:parseFloat(captions.style.left),y:parseFloat(captions.style.top),
      left:e.clientX,top:e.clientY};
  });
  on(grip,"pointermove",e => {
    if (!e.isTrusted || drag?.id !== e.pointerId) return;
    drag.x = clamp(drag.x + 100*(e.clientX-drag.left)/rect.width,0,100);
    drag.y = clamp(drag.y + 100*(e.clientY-drag.top)/rect.height,0,100);
    drag.left = e.clientX;
    drag.top = e.clientY;
    position(drag.x,drag.y);
  });
  function stop(e) {
    if (!e.isTrusted || drag?.id !== e.pointerId) return;
    const {x,y} = drag;
    drag = null;
    grip.classList.remove("dragging");
    if (e.type === "pointerup") settings({x:Math.round(x),y:Math.round(y)});
    else render();
    if (!captions.matches(":hover")) setHover(false);
  }
  for (const type of ["pointerup","pointercancel","lostpointercapture"]) on(grip,type,stop);
  on(grip,"keydown",e => {
    if (!e.isTrusted || !["ArrowUp","ArrowDown","ArrowLeft","ArrowRight"].includes(e.key)) return;
    e.preventDefault();
    const axis = ["ArrowLeft","ArrowRight"].includes(e.key) ? "x" : "y";
    const delta = ["ArrowLeft","ArrowUp"].includes(e.key) ? -2 : 2;
    settings({[axis]:clamp(view.settings[axis]+delta,0,100)});
  });
  on(root,"keydown",e => {
    if (e.isTrusted && e.key === "Escape") { expand(false); launcher.focus(); }
    if (!e.altKey) e.stopPropagation();
  });
  for (const type of ["click","dblclick","pointerdown","mousedown"]) on(root,type,e => e.stopPropagation());
  on(doc,"fullscreenchange",place);
  on(video,"enterpictureinpicture",place);
  on(video,"leavepictureinpicture",place);
  on(win,"resize",place);
  on(win,"scroll",place,true);
  const observer = new win.ResizeObserver(place);
  observer.observe(video);
  const interval = win.setInterval(place,500);
  return {
    update(next) {
      if (destroyed) return;
      if (next.lines[1] !== view?.lines[1] || !next.settings.learn || next.hidden) tapped = false;
      view = next;
      if (fallback === undefined) place();
      render();
      if (captions.hidden) setHover(false);
    },
    destroy() {
      if (destroyed) return;
      destroyed = true;
      win.clearInterval(interval);
      win.clearTimeout(timer);
      win.clearTimeout(feedback);
      observer.disconnect();
      for (const remove of listeners) remove();
      host.remove();
      setHover(false);
    }
  };
};
void 0; // No function or controller object is returned to executeScript.
