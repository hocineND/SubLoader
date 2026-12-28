import {maxBytes,parse,player} from "./captions.mjs";

const el = id => document.getElementById(id);
let target;
function status(text, error = false) {
  el("status").classList.toggle("error",error);
  el("status").textContent = text;
}
async function call(command, options = {}) {
  // Pin file transfers to the document inspected when this popup opened.
  const [reply] = await chrome.scripting.executeScript({target,func:player,args:[command,options]});
  if (!reply?.result || !reply.documentId) throw Error("No response from this page.");
  if (!target.documentIds) target = {tabId:target.tabId,documentIds:[reply.documentId]};
  if (reply.result.error) throw Error(reply.result.error);
  return reply.result;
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
  el("apply").disabled = !el("first").files.length || !el("video").options.length;
}
async function run(command) {
  el("controls").disabled = true;
  el("refresh").disabled = true;
  try {
    let message;
    if (command === "refresh") {
      const [tab] = await chrome.tabs.query({active:true,currentWindow:true});
      if (!tab?.id) throw Error("No active tab.");
      target = {tabId:tab.id};
      el("first").value = el("second").value = "";
    } else if (command === "apply") {
      const sources = await Promise.all([el("first").files[0],el("second").files[0]].filter(Boolean).map(fileCues));
      message = (await call("apply",{index:el("video").selectedIndex,sources,delay:0})).message;
      el("first").value = el("second").value = "";
    } else if (["earlier","later","reset"].includes(command)) {
      const previous = Number(el("reset").dataset.delay);
      const delay = command === "reset" ? 0 : previous + (command === "earlier" ? -250 : 250);
      message = (await call("timing",{delay})).message;
    } else {
      message = (await call(command)).message;
    }
    const {videos,active,count,delay,hidden} = await call("inspect");
    el("video").replaceChildren(...videos.map(label=>new Option(label)));
    if (active >= 0) el("video").selectedIndex = active;
    el("session").hidden = !count;
    el("active").textContent = count === 2 ? "Two tracks" : "One track";
    el("swap").hidden = count !== 2;
    el("toggle").textContent = hidden ? "Show" : "Hide";
    el("reset").dataset.delay = delay;
    el("reset").textContent = (delay > 0 ? "+" : "") + delay + " ms";
    el("apply").textContent = count ? "Replace subtitles" : "Add subtitles";
    status(message || (videos.length ? "Local subtitles for this tab" : "Start a video and refresh. Cross-origin embedded players need their own tab."));
    el("controls").disabled = !count && !videos.length;
  } catch (e) {
    status(/access|permission|frame|document|chrome:|edge:/i.test(e.message)
      ? "Open the video in a regular tab and reopen SubLoader." : e.message,true);
    el("controls").disabled = !el("video").options.length && el("session").hidden;
  } finally {
    ready();
    el("refresh").disabled = false;
  }
}
for (const button of document.querySelectorAll("button")) button.onclick = () => run(button.id);
el("first").onchange = ready;
run("refresh");
