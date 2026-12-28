import {maxBytes,parse} from "./captions.mjs";
import {call,changeAccess,inspectPage,inspectSite,readSelection} from "./frames.mjs";

const el = id => document.getElementById(id);
let page, choices = [], selected;
let selection = globalThis.location?.search || "";
function status(text, error = false) {
  el("status").classList.toggle("error",error);
  el("status").textContent = text;
}
async function fileCues(file) {
  if (file.size > maxBytes) throw Error("Choose a file up to 4 MiB.");
  const data = await file.arrayBuffer();
  let text;
  try { text = new TextDecoder("utf-8",{fatal:true}).decode(data); }
  catch { throw Error("Use SubLoader → Tools → Encoding to convert this file to UTF-8."); }
  return parse(text);
}
function ready() {
  el("apply").disabled = !el("first").files.length || !selected || selected.index < 0;
}
function clearFiles() {
  el("first").value = el("second").value = "";
}
function selectVideo() {
  selected = choices[el("video").selectedIndex];
  const info = selected?.doc.info;
  const count = info?.count || 0;
  el("controls").hidden = !selected;
  el("tip").hidden = !!selected;
  el("session").hidden = !count;
  el("active").textContent = count === 2 ? "Two tracks" : "One track";
  el("swap").hidden = count !== 2;
  el("toggle").textContent = info?.hidden ? "Show" : "Hide";
  const delay = info?.delay || 0;
  el("reset").dataset.delay = delay;
  el("reset").textContent = (delay > 0 ? "+" : "") + delay + " ms";
  el("apply").textContent = count ? "Replace subtitles" : "Add subtitles";
  ready();
}
function renderVideos(docs, preferredId) {
  choices = [];
  for (const [n,doc] of docs.entries()) {
    const prefix = docs.length > 1 ? "Frame " + (n+1) + " · " : "";
    doc.info.videos.forEach((label,index) => choices.push({doc,index,label:prefix+label}));
    if (!doc.info.videos.length && doc.info.count) {
      choices.push({doc,index:-1,label:prefix+"Previous player"});
    }
  }
  el("video").replaceChildren(...choices.map(c => new Option(c.label)));
  const active = choices.findIndex(c => (!preferredId || c.doc.documentId === preferredId)
    && c.doc.info.count && c.index === c.doc.info.active);
  if (active >= 0) el("video").selectedIndex = active;
  selectVideo();
}

async function clearPick() {
  selection = "";
  const [tab] = await chrome.tabs.query({active:true,currentWindow:true});
  if (tab?.id) await chrome.action.setPopup({tabId:tab.id,popup:"popup.html"});
}

function preferredSite(page) {
  const {main,sites,docs,pick} = page;
  if (pick) return pick.origin;
  const live = docs.find(d => d.info.count) || docs.find(d => d.info.playing);
  if (main.info.count) return "";
  if (live) return live.origin;
  if (main.info.videos.length) return "";
  return docs.find(d => d.info.videos.length)?.origin ||
    sites.find(s => s.allowed)?.origin || sites[0]?.origin || "";
}

async function scan(preferred) {
  clearFiles();
  renderVideos([]);
  el("access").hidden = true;
  el("sites").hidden = true;
  page = undefined;
  const [tab] = await chrome.tabs.query({active:true,currentWindow:true});
  if (!tab?.id) throw Error("No active tab.");
  el("picked").hidden = !selection;
  page = await inspectPage(tab.id,readSelection(selection));
  const {sites,pick} = page;
  const options = sites.map(s => new Option(new URL(s.origin).hostname, s.origin));
  el("site").replaceChildren(...(pick ? [] : [new Option("This page","")]), ...options);
  el("site").disabled = !!pick;
  el("sites").hidden = !sites.length;
  // Never substitute a different player for an explicit choice.
  const origin = preferred ?? preferredSite(page);
  const site = sites.find(s => s.origin === origin);
  el("site").value = origin;
  el("access").hidden = !site || !!site.sameSite;
  el("request").hidden = !!site?.allowed;
  el("granted").hidden = !site?.allowed;
  if (site && !site.allowed) {
    el("hostname").textContent = new URL(origin).hostname;
    el("tip").hidden = !!pick;
    status(pick ? "Confirm the player site you selected." : "Check the embedded site before allowing access.");
    return;
  }
  if (origin && !site) {
    status("The player site changed. Choose a site again.",true);
    return;
  }
  const docs = await inspectSite(page,origin);
  renderVideos(docs);
  status(selected ? "Local subtitles for the selected player" :
    docs.some(d => d.info.embeds.length) ? "This frame contains another site. Choose the player inside it." :
    "No visible video in this frame. Start playback or select it directly.");
}

async function run(command) {
  el("controls").disabled = el("sites").disabled = el("refresh").disabled = el("unpick").disabled = true;
  try {
    if (command === "unpick") {
      await clearPick();
      await scan();
      return;
    }
    if (command === "grant" || command === "revoke") {
      const site = page?.sites.find(s => s.origin === el("site").value);
      const grant = command === "grant";
      if (!site || site.sameSite || site.allowed === grant) throw Error("Refresh and choose a player site.");
      const changed = await changeAccess(site.origin,grant);
      if (!changed) {
        status(grant ? "Access declined. No subtitles were shared." : "Check site access in your browser’s extension settings.",true);
        return;
      }
      await scan(site.origin);
      if (!grant) status("Access revoked. Reload the page to clear any existing captions.");
      return;
    }
    if (command === "refresh" || command === "site") {
      const preferred = page?.sites.length ? el("site").value : undefined;
      await scan(preferred);
      return;
    }
    const {doc,index} = selected;
    let message;
    if (command === "apply") {
      const sources = await Promise.all([el("first").files[0],el("second").files[0]].filter(Boolean).map(fileCues));
      message = (await call(doc,"apply",{index,sources,delay:0})).message;
      clearFiles();
    } else if (["earlier","later","reset"].includes(command)) {
      const previous = doc.info.delay;
      const delay = command === "reset" ? 0 : previous + (command === "earlier" ? -250 : 250);
      message = (await call(doc,"timing",{delay})).message;
    } else {
      message = (await call(doc,command)).message;
    }
    doc.info = await call(doc,"inspect");
    renderVideos([...new Set(choices.map(c => c.doc))],doc.documentId);
    status(message);
  } catch (e) {
    if (/cannot access|permission|no frame|no document|chrome:|edge:/i.test(e.message)) {
      clearFiles();
      renderVideos([]);
      status("Player access changed. Choose the video again.",true);
    } else {
      status(e.message,true);
    }
  } finally {
    el("controls").disabled = el("sites").disabled = el("refresh").disabled = el("unpick").disabled = false;
    ready();
  }
}
for (const button of document.querySelectorAll("button")) button.onclick = () => run(button.id);
el("first").onchange = ready;
el("site").onchange = () => run("site");
el("video").onchange = () => { clearFiles(); selectVideo(); };
run("refresh");
