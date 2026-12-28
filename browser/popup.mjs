import {grantLocal,recurringEnds} from './fallback.mjs';
import {quickSync} from "./quick-sync.mjs";
import {initControls} from "./controls.mjs";
import {call,changeAccess,inspectPage,inspectSite,readSelection} from "./frames.mjs";

import {changeAllSites,hasAllSites} from "./automatic-access.mjs";
import {collectPlayers,playerChoices,playerCommand} from "./automatic.mjs";

const el = id => document.getElementById(id);
let page, choices = [], selected;
let automatic = false, autoTab, timer, generation = 0;
let compactAccess = false;
try { compactAccess = globalThis.localStorage?.getItem("per-site") === "yes"; } catch {}
let selection = globalThis.location?.search || "";
function status(text, error = false) {
  el("status").classList.toggle("error",error);
  el("status").textContent = text;
}
let staged, explicitReference=false;
const getReference=()=>el("keepTop").checked?0:1;
function resetSync(){
  if(staged && el("status").textContent==="Check the preview, then apply the synced tracks."){
    status("Preview cleared. Review timing again before applying a correction.");
  }
  staged=undefined;
  el("quickNote").textContent="";
  el("quickClear").hidden=true;
  el("endingOption").hidden=el("quickFallback").hidden=el("quickMode").value==="combined";
  el("quickNumbers").hidden=el("quickMode").value!=="combined";
  el("apply").textContent=selected && selected.index===selected.doc.info.active && selected.doc.info.count ? "Replace subtitles" : "Add subtitles";
}
function ready() {
  el("timingOptions").hidden=el("quick").hidden=!(tools.has(0)&&tools.has(1));
  if(!tools.has(0) && !tools.has(1)) explicitReference=false;
  if(el("quick").hidden){el("quickAI").checked=false;resetSync();}
  else if(!explicitReference){
    el("keepBottom").checked=tools.bottomReference();
    el("keepTop").checked=!el("keepBottom").checked;
  }
  if(staged)el("apply").textContent="Apply synced tracks";
  el("apply").disabled = !tools.has(0) || !selected || selected.index < 0;
}
function clearFiles() { resetSync(); tools.clearFiles(); }
function selectVideo() {
  selected = choices[el("video").selectedIndex];
  const info = selected?.doc.info;
  const ownSession = selected && selected.index === info.active;
  const count = ownSession ? info?.count || 0 : 0;
  el("recipient").hidden = !selected?.doc.auto;
  el("recipient").textContent = selected?.doc.auto ? "Captions go to " + selected.doc.origin : "";
  el("controls").hidden = !selected;
  el("tip").hidden = !!selected || automatic;
  el("session").hidden = !count;
  el("active").textContent = count === 2 ? "Two tracks" : "One track";
  el("swap").hidden = count !== 2;
  el("toggle").textContent = info?.hidden ? "Show" : "Hide";
  tools.update(info,count);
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

function showAccess() {
  el("automatic").hidden = false;
  el("allActive").hidden = !automatic;
  el("allOff").hidden = automatic || !compactAccess;
  el("allOffer").hidden = automatic || compactAccess;
}
function rememberMode(compact) {
  compactAccess = compact;
  try { globalThis.localStorage?.setItem("per-site",compact ? "yes" : "no"); } catch {}
  showAccess();
}
function stopPolling() {
  clearTimeout(timer);
  generation++;
}
function renderAutomatic(docs, previous) {
  const next = playerChoices(docs);
  const index = previous ? next.findIndex(c =>
    c.doc.documentId === previous.doc.documentId && c.videoId === previous.videoId) : 0;
  if (previous && index < 0 && next.length) {
    renderVideos([]);
    throw Error("The video changed. Refresh before choosing another player.");
  }
  choices = next;
  el("video").replaceChildren(...choices.map(c => new Option(c.label)));
  if (choices.length) el("video").selectedIndex = index;
  selectVideo();
}

async function detect(token,attach) {
  let docs;
  try {
    docs = await collectPlayers(autoTab,attach);
  } catch (e) {
    if (token !== generation) return;
    if (!await hasAllSites()) { await run("refresh"); return; }
    status(e.message,true);
    return;
  }
  if (token !== generation || tools.has(0) || tools.has(1)) return;
  renderAutomatic(docs);
  status(selected ? (choices.length === 1 ? "Video detected" : choices.length+" videos found · Check the selected player")
    : "Waiting for a video… Start playback in this tab.");
  // Keep looking for late or replaced players only while the popup is open.
  // An explicit choice, file picker or session operation freezes the target.
  if (!selected?.doc.info.count) {
    timer = setTimeout(()=>detect(token,false),selected ? 1800 : 850);
  }
}

async function scan(preferred) {
  stopPolling();
  automatic = await hasAllSites();
  showAccess();
  clearFiles();
  renderVideos([]);
  el("access").hidden = true;
  el("sites").hidden = true;
  page = undefined;
  el("picked").hidden = !selection;
  if (!automatic && !compactAccess && !selection) {
    // The setup screen is shown once. Do not mix it with site-specific prompts.
    el("tip").hidden = true;
    status("");
    return;
  }
  const [tab] = await chrome.tabs.query({active:true,currentWindow:true});
  if (!tab?.id) throw Error("No active tab.");
  tools.discover(tab);
  if (automatic && !selection) {
    autoTab = tab.id;
    status("Finding videos…");
    await detect(generation,true);
    return;
  }
  const picked = readSelection(selection);
  // A context-menu choice overrides automation for this opening only.
  if (automatic && selection) await clearPick();
  page = await inspectPage(tab.id,picked);
  const {sites,pick} = page;
  const options = sites.map(s => new Option(new URL(s.origin).hostname, s.origin));
  el("site").replaceChildren(...(pick ? [] : [new Option("This page","")]), ...options);
  el("site").disabled = !!pick;
  el("sites").hidden = !sites.length;
  // Never substitute a different player for an explicit choice.
  const origin = preferred ?? preferredSite(page);
  const site = sites.find(s => s.origin === origin);
  el("site").value = origin;
  el("access").hidden = automatic || !site || !!site.sameSite;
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

async function run(command,value) {
  stopPolling();
  el("automatic").disabled = el("controls").disabled = el("sites").disabled = el("refresh").disabled = el("unpick").disabled = true;
  try {
    if (command === "enableAll" || command === "enableCompact" || command === "disableAll") {
      const allow = command !== "disableAll";
      // Remember the per-site fallback even if the browser prompt closes the popup.
      if (allow) rememberMode(true);
      const changed = await changeAllSites(allow);
      if (!changed) {
        await scan();
        status(allow ? "Automatic access declined. You can still choose individual sites." :
          "Check site access in your browser’s extension settings.",true);
        return;
      }
      if (selection) await clearPick();
      rememberMode(!allow);
      await scan();
      return;
    }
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
    if (!selected) return;
    const choice = selected;
    const {doc,index} = choice;
    const send = (name,options) => doc.auto ? playerCommand(choice,name,options) : call(doc,name,options);
    let message;
    if (command === "quickPreview") {
      resetSync();
      const imports=await tools.tracks();
      const ai=el("quickAI").checked && !el("quickFallback").hidden;
      el("quickNote").textContent=ai?"Checking tracks. Local Qwen3 may take a few minutes if needed.":"Checking tracks…";
      staged=await quickSync(imports,getReference(),{
        ai,matchEndings:el("quickEndings").checked,mode:el("quickMode").value,offset:el("quickOffset").value,factor:el("quickFactor").value
      });
      el("quickNote").textContent=staged.summary;
      el("quickClear").hidden=false;
      status("Check the preview, then apply the synced tracks.");
      return;
    }
    if (command === "apply") {
      const imports = staged?.tracks ?? await tools.tracks();
      const sources = imports.map(item=>item.cues);
      let matched=0;
      // Plain playback keeps every start. Never invoke a model or apply a
      // second pass to a preview the user has already approved.
      if(!staged && sources.length===2 && el("quickEndings").checked && el("quickMode").value!=="combined"){
        const ref=getReference();
        const {cues,endIndices}=recurringEnds(sources[ref],sources[1-ref]);
        sources[1-ref]=cues;
        matched=endIndices.length;
      }
      // Load UI code only into the selected document. A restricted frame
      // can still accept native captions through its existing listener.
      try {
        await chrome.scripting.executeScript({
          target:{tabId:doc.tabId,documentIds:[doc.documentId]},
          files:["preferences.js","overlay.js","playback.js"],injectImmediately:true
        });
      } catch { /* The player falls back to native TextTrack rendering. */ }
      const result = await send("apply",{index,sources,delay:0,settings:tools.settings()});
      message = result.message+" "+imports.map(f=>f.format+" · "+f.encoding).join(" / ");
      if(matched) message+=" · "+matched+" recurring endings matched";
      clearFiles();
      tools.pane("play");
    } else if (command === "settings") {
      const settings = {...tools.settings(),...value};
      if (tools.active()) await send("settings",{value});
      await tools.save(settings);
      message = "Settings saved on this device.";
      if (!tools.active()) { selectVideo(); status(message); return; }
    } else if (["earlier","later","reset"].includes(command)) {
      const [op,args] = tools.adjustments(command);
      message = (await send(op,args)).message;
    } else {
      message = (await send(command)).message;
      if (command==="remove") tools.pane("tracks");
    }
    doc.info = await send(doc.auto ? "auto-inspect" : "inspect");
    const docs = [...new Set(choices.map(c => c.doc))];
    if (doc.auto) renderAutomatic(docs,choice);
    else renderVideos(docs,doc.documentId);
    status(message);
  } catch (e) {
    if (/cannot access|permission|no frame|no document|document changed|video changed|chrome:|edge:/i.test(e.message)) {
      clearFiles();
      renderVideos([]);
      status("Player access changed. Choose the video again.",true);
    } else {
      if(command==="quickPreview") el("quickNote").textContent=e.message;
      status(e.message,true);
    }
  } finally {
    el("automatic").disabled = el("controls").disabled = el("sites").disabled = el("refresh").disabled = el("unpick").disabled = false;
    ready();
  }
}
for (const button of document.querySelectorAll("button")) button.onclick = () => run(button.id);
el("perSite").onclick = () => { rememberMode(true); return run("refresh"); };
el("video").onpointerdown = stopPolling;
el("site").onchange = () => run("site");
el("video").onchange = () => { stopPolling(); clearFiles(); selectVideo(); };
globalThis.addEventListener?.("pagehide",stopPolling);
const tools = initControls({stopPolling,run,ready,getReference});
for(const id of ["keepTop","keepBottom"]){
  el(id).onclick=()=>{explicitReference=true;};
  el(id).onchange=()=>{explicitReference=true;resetSync();};
}
for(const id of ["quickEndings","quickMode","encoding0","encoding1","fps","quickFactor","quickOffset"]){
  el(id).oninput=resetSync;
  el(id).onchange=resetSync;
}
el("quickAI").checked=false;
el("quickAI").onchange=()=>{resetSync();return grantLocal(el("quickAI"),el("quickNote"));};
el("quickClear").onclick=()=>{resetSync();status("Preview discarded. Add uses the selected playback options.");};
el("tracksPane").onchange=event=>{
  if(["first","second","suggest0","suggest1"].includes(event.target.id)){el("quickAI").checked=false;resetSync();}
};
await tools.configured;
run("refresh");
