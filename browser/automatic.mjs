import {hasAllSites} from "./automatic-access.mjs";
import {player} from "./captions.mjs";
import {call} from "./frames.mjs";

async function requireAccess() {
  if (!await hasAllSites()) throw Error("Site permission changed. Refresh SubLoader.");
}

// Auto mode uses one listener per document. The popup asks only the active
// tab for metadata. No browsing history, playback URLs or file paths are used.
export async function collectPlayers(tabId, attach = false) {
  await requireAccess();
  if (attach) {
    // Registration covers future documents, including related frames. Inject
    // into the existing tab too, so granting access doesn't require a reload.
    try {
      await chrome.scripting.executeScript({
        target:{tabId,allFrames:true},files:["player.js","detector.js"],injectImmediately:true
      });
    } catch { /* Registered listeners may still be available in other frames. */ }
  }
  const id = crypto.randomUUID();
  const found = new Map();
  function receive(msg,sender) {
    if (msg?.kind !== "subloader:videos" || msg.id !== id || sender.id !== chrome.runtime.id ||
        sender.tab?.id !== tabId || !sender.documentId ||
        (sender.documentLifecycle && sender.documentLifecycle !== "active")) return;
    const {info} = msg;
    if (!info || info.origin !== sender.origin || !/^https?:\/\//.test(sender.origin) ||
        !Array.isArray(info.videos) || info.videos.length !== info.ids?.length ||
        info.videos.length !== info.metrics?.length) return;
    found.set(sender.documentId, {
      tabId,documentId:sender.documentId,frameId:sender.frameId,origin:sender.origin,info,auto:true
    });
  }
  chrome.runtime.onMessage.addListener(receive);
  try {
    const ping = chrome.tabs.sendMessage(tabId,{kind:"subloader:scan",id}).catch(()=>false);
    // Keep the response window finite even if a player is busy or unloading.
    const [ack] = await Promise.all([Promise.race([ping,wait(350)]),wait(150)]);
    if (!ack && !found.size) {
      // An already-open tab may have missed listener registration. Read only
      // player metadata directly and bind later commands to the exact document.
      await requireAccess();
      const results = await chrome.scripting.executeScript({
        target:{tabId,allFrames:true},func:player,args:["auto-inspect"],injectImmediately:true
      }).catch(()=>[]);
      for (const {documentId,frameId,result:info} of results) {
        if (documentId && info?.videos && !found.has(documentId)) {
          found.set(documentId,{tabId,documentId,frameId,origin:info.origin,info,auto:true,direct:true});
        }
      }
      if (!found.size && attach) throw Error("Automatic detection could not reach this tab. Try a regular web page or reload the player.");
    }
  } finally {
    chrome.runtime.onMessage.removeListener(receive);
  }
  return [...found.values()];
}

const wait = ms => new Promise(resolve=>setTimeout(resolve,ms));

// A session stays reachable when the popup reopens. Otherwise prefer the
// fullscreen player, then playback, then visible area and sound.
function rank(choice) {
  const {doc,index} = choice;
  const m = doc.info.metrics[index];
  return [
    Number(!!doc.info.count && doc.info.active === index && index >= 0),
    Number(!!m?.fullscreen), Number(!!m?.playing), m?.area || 0, Number(!!m?.audible),
    -doc.frameId,-index
  ];
}

export function playerChoices(docs) {
  const items = [];
  for (const doc of docs) {
    const host = new URL(doc.origin).host;
    const {videos,ids,count} = doc.info;
    for (const [index,text] of videos.entries()) {
      items.push({doc,index,videoId:ids[index],label:host+" · "+text});
    }
    if (!videos.length && count) items.push({doc,index:-1,label:host+" · Previous player"});
  }
  return items.sort((a,b)=>{
    const x = rank(a), y = rank(b);
    for (let i=0;i<x.length;i++) if (x[i]!==y[i]) return y[i]-x[i];
    return 0;
  });
}

// Never use frame indices, origin alone or an untargeted retry for a file.
// documentId pins the page; videoId also pins the element inside that page.
export async function playerCommand(choice,command,options={}) {
  await requireAccess();
  const {doc,videoId} = choice;
  if (!doc?.documentId || (command === "apply" && !Number.isSafeInteger(videoId))) {
    throw Error("Choose a video first.");
  }
  const {tabId,origin,documentId} = doc;
  const [active] = await chrome.tabs.query({active:true,currentWindow:true});
  if (active?.id !== tabId) throw Error("The video tab changed. Reopen SubLoader.");
  if (doc.direct) return call(doc,command,{...options,videoId,auto:true});
  let result;
  try {
    result = await chrome.tabs.sendMessage(tabId,{
      kind:"subloader:command",command,options:{...options,origin,videoId}
    },{documentId});
  } catch { throw Error("The player document changed. Refresh and choose a video again."); }
  if (!result) throw Error("The player is no longer available. Refresh SubLoader.");
  if (result.error) throw Error(result.error);
  return result;
}
