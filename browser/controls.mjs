import "./preferences.js";
import {readSubtitle} from "./formats.mjs";
import {findLibrary,preferSecond} from "./library.mjs";

const prefs = globalThis.__subloaderPreferences;
const el = id => document.getElementById(id);
const switches = ["learn","pause","skipSilence","skipMusic","shortcuts","native"];
const lanes = [0,1];
const fileInput = i=>el(i ? "second" : "first");
const encodings = {"auto":"Auto","utf-8":"UTF-8","windows-1256":"Arabic 1256",
  "windows-1252":"Western 1252","windows-1250":"Central 1250","windows-1251":"Cyrillic 1251",
  "utf-16le":"UTF-16 LE","utf-16be":"UTF-16 BE"};
const styleKeys = ["font","size","color","bg"];
const ms = v => (v>0?"+":"")+v+" ms";

export function initControls({stopPolling,run,ready,getReference}) {
  let tab, searchId = 0, items = [], picked = [], panel, started = false, delays, count;
  let saved = prefs.clean();
  const configured = prefs.load().then(value=>{saved=value;}).catch(()=>{});
  function pane(next) {
    panel = next;
    for (const id of ["tracks","style","play"]) {
      el(id+"Pane").hidden = id!==panel;
      el(id+"Tab").setAttribute?.("aria-pressed",id===panel);
    }
  }
  for (const id of ["tracks","style","play"]) {
    el(id+"Tab").onclick = ()=>{stopPolling();pane(id);};
  }
  el("library").onclick = el("link").onclick = ()=>chrome.tabs.create({url:chrome.runtime.getURL("library.html")});
  function paint(i) {
    const file = fileInput(i).files[0];
    const select = el("suggest"+i);
    select.hidden = !!file || !items.length;
    select.replaceChildren(new Option("Choose from library",""),...items.map((v,j)=>new Option(v.label,String(j))));
    select.selectedIndex = picked[i] ? items.indexOf(picked[i])+1 : 0;
    el("file"+i).textContent = file?.name || (select.hidden ? "Choose file" : "Browse…");
    el("clear"+i).hidden = !(file || picked[i]);
  }
  function clear(i) {
    fileInput(i).value = "";
    picked[i] = undefined;
    paint(i);
  }
  function clearFiles() { lanes.forEach(clear); }
  async function search(query) {
    const token = ++searchId;
    items = [];
    picked = [];
    lanes.forEach(paint);
    ready();
    el("matchStatus").textContent = "Looking for local subtitles…";
    const result = await findLibrary({title:tab?.title,url:tab?.url,query});
    if (token!==searchId) return;
    items = result.items;
    el("matchStatus").textContent = result.status;
    el("searchBox").hidden = !result.linked;
    el("link").hidden = result.linked;
    lanes.forEach(paint);
  }
  function discover(active) {
    tab = active;
    el("query").value = "";
    void search("");
  }
  el("find").onclick = ()=>{stopPolling();return search(el("query").value);};
  el("query").onkeydown = event=>{
    if (event.key==="Enter") { event.preventDefault(); el("find").onclick(); }
  };
  function has(i) { return !!(fileInput(i).files.length || picked[i]); }
  function bottomReference(){
    const names=lanes.map(i=>fileInput(i).files[0]?.name || picked[i]?.name || "");
    return preferSecond(...names);
  }
  async function tracks(preserveSrt=false) {
    if (!has(0)) throw Error("Choose a top track first.");
    return Promise.all(lanes.filter(has).map(async i=>{
      const file = fileInput(i).files[0] || await picked[i].file();
      try { return await readSubtitle(file,el("encoding"+i).value || "auto",el("fps").value || 25,preserveSrt); }
      catch (error) { throw Error((i ? "Bottom" : "Top")+" track · "+error.message); }
    }));
  }
  for (const i of lanes) {
    const encoding = el("encoding"+i);
    encoding.replaceChildren(...Object.entries(encodings).map(([v,name])=>new Option(name,v)));
    el("font"+i).replaceChildren(...prefs.fonts.map(name=>new Option(name,name)));
    fileInput(i).onclick = el("suggest"+i).onpointerdown = stopPolling;
    fileInput(i).onchange = ()=>{stopPolling();picked[i]=undefined;paint(i);ready();};
    el("clear"+i).onclick = ()=>{stopPolling();clear(i);ready();};
    el("suggest"+i).onchange = ()=>{
      stopPolling();
      fileInput(i).value="";
      picked[i]=items[el("suggest"+i).selectedIndex-1];
      paint(i);
      ready();
    };
  }
  // Hand a selected pair to an extension-owned tab without writing a subtitle
  // to storage, appending it to a URL, or messaging any web page.
  el("sync").onclick = async ()=>{
    const open = chrome.runtime.getURL("sync.html");
    if (!has(0) || !has(1)) return chrome.tabs.create({url:open});
    stopPolling();
    el("sync").disabled = true;
    let channel, timer;
    try {
      const reference = getReference?.();
      const pair = (await tracks(true)).map(file=>file.cues);
      const payload = reference===0 || reference===1 ? {pair,reference} : pair;
      const token = crypto.randomUUID();
      channel = new BroadcastChannel("subloader-sync-"+token);
      const received = new Promise((resolve,reject)=>{
        timer = setTimeout(()=>reject(Error("Could not transfer files. Open Match timing again.")),8000);
        channel.onmessage = ({data})=>{
          if (data==="ready") channel.postMessage(payload);
          if (data==="received") resolve();
        };
      });
      const [opened] = await Promise.all([chrome.tabs.create({active:false,url:open+"#"+token}),received]);
      await chrome.tabs.update(opened.id,{active:true});
    } catch (e) {
      el("status").classList.toggle("error",true);
      el("status").textContent=e.message;
    } finally {
      clearTimeout(timer);
      channel?.close();
      el("sync").disabled=false;
    }
  };
  function displayStyle(settings) {
    for (const i of lanes) {
      for (const name of styleKeys) el(name+i).value = settings[name+i];
    }
    preview();
  }
  function style() {
    const values = {...saved};
    for (const i of lanes) for (const name of styleKeys) {
      const v = el(name+i).value;
      values[name+i] = name==="size" || name==="bg" ? Number(v) : v;
    }
    return prefs.clean(values);
  }
  function preview() {
    const proposed = style();
    for (const i of lanes) {
      const sample = el("preview"+i);
      if (sample.style) Object.assign(sample.style,{
        fontFamily:proposed["font"+i],fontSize:Math.max(11,proposed["size"+i]*.62)+"px",
        color:proposed["color"+i],backgroundColor:"rgb(0 0 0 / "+proposed["bg"+i]+"%)"
      });
    }
  }
  for (const i of lanes) for (const name of styleKeys) el(name+i).oninput = preview;
  el("defaults").onclick = ()=>displayStyle(prefs.clean());
  el("center").onclick = ()=>run("settings",{x:50,y:83});
  el("saveStyle").onclick = ()=>run("settings",style());
  for (const key of switches) el(key).onchange = ()=>run("settings",{[key]:el(key).checked});
  function timing() {
    const scope = count===1 ? 0 : Number(el("scope").value ?? 2);
    el("reset").textContent = scope===2 && delays[0]!==delays[1] ? "Reset" : ms(delays[scope===1 ? 1:0]);
    el("offsets").textContent = "Top "+ms(delays[0])+(count===2 ? "   ·   Bottom "+ms(delays[1]) : "");
  }
  el("scope").onchange = timing;
  function adjustments(command) {
    const scope = Number(el("scope").value ?? 2);
    const index = count===1 ? 2 : scope;
    if (command==="reset") return ["timing",{delays:delays.map((d,i)=>index===2 || i===index ? 0 : d)}];
    return ["adjust",{value:{index,delta:command==="earlier" ? -250 : 250}}];
  }
  function update(info,n) {
    count = n;
    delays = n && info?.delays || [info?.delay || 0,info?.delay || 0];
    if (n && info?.settings) saved = prefs.clean(info.settings);
    el("scope").hidden = n<2;
    el("loop").setAttribute?.("aria-pressed",!!info?.loop);
    timing();
    for (const key of switches) el(key).checked = saved[key];
    displayStyle(saved);
    const native = saved.native || (n && info?.native);
    el("modeNote").textContent = native ? "Native captions active. Hover and drag need the overlay. Learning mode shows only the top line here." :
      "Learning mode uses two separate tracks. Gap skipping can also skip dialogue missing from the file.";
    if (!started && n) { pane("play"); started=true; }
    else if (!panel) pane("tracks");
  }
  async function save(settings) {
    saved = prefs.clean(settings);
    await prefs.save(saved);
  }
  return {configured,has,tracks,pane,bottomReference,clearFiles,discover,update,adjustments,save,
    settings:()=>({...saved}),active:()=>count>0};
}
