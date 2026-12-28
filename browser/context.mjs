import {hostPattern} from "./frames.mjs";
import {syncDetector} from "./automatic-access.mjs";

const menuId = "use-player";
const unavailable = "popup.html?unavailable=1";

// A browser permission prompt can outlive the popup that opened it.
function refreshDetector() {
  if (!chrome.permissions?.contains) return;
  return syncDetector().catch(() => console.warn("Could not update automatic player detection."));
}

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({
    id:menuId, title:"Use this player", contexts:["video","frame"]
  });
  return refreshDetector();
});
chrome.runtime.onStartup?.addListener(refreshDetector);
chrome.permissions?.onAdded?.addListener(refreshDetector);
chrome.permissions?.onRemoved?.addListener(refreshDetector);

function playerUrl(value) {
  const url = new URL(value);
  // A blob: URL can have an HTTPS origin without being an HTTPS document.
  if (url.protocol !== "https:" || url.username || url.password || !hostPattern(url.origin)) {
    throw Error("Unsupported player site");
  }
  return url;
}

async function selection(tabId, {pageUrl,frameId,frameUrl}) {
  if (!Number.isSafeInteger(frameId) || frameId < 0) return unavailable;
  const page = playerUrl(pageUrl);
  const frame = frameId === 0 && frameUrl === undefined ? page : playerUrl(frameUrl);
  if (frameId === 0 && frame.href !== page.href) return unavailable;

  // activeTab covers the top page. Check for navigation without reading or
  // requesting access to the embedded document until the popup is opened.
  const [top] = await chrome.scripting.executeScript({
    target:{tabId}, func:expected => location.href === expected, args:[page.href]
  });
  if (top?.frameId !== 0 || !top.documentId || top.result !== true) return unavailable;
  return "popup.html?" + new URLSearchParams({
    top:top.documentId, frame:String(frameId), origin:frameId === 0 ? "" : frame.origin
  });
}

chrome.contextMenus.onClicked.addListener(async (info,tab) => {
  if (info.menuItemId !== menuId || !Number.isInteger(tab?.id) || tab.id < 0) return;
  const tabId = tab.id;
  const popup = await selection(tabId,info).catch(() => unavailable);
  try {
    await chrome.action.setPopup({tabId,popup});
  } catch {
    return; // The tab closed. Never substitute a global popup.
  }
  if (!Number.isInteger(tab.windowId) || tab.windowId < 0) return;
  try {
    await chrome.action.openPopup?.({windowId:tab.windowId});
  } catch {
    // Older browsers may deny openPopup. The toolbar still has this tab's hint.
  }
});
