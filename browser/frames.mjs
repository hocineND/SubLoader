// Access to the current page is temporary (activeTab). Embedded sites are
// optional and each permission request must come from the user's button click.
import {player} from "./captions.mjs";

export function hostPattern(origin) {
  try {
    const url = new URL(origin);
    // Browser match patterns cannot restrict a grant to a single port.
    if (url.origin !== origin || url.protocol !== "https:" || url.port ||
        !/^[a-z0-9.-]+$/.test(url.hostname) || url.hostname.endsWith(".")) return null;
    return origin + "/*";
  } catch {
    return null;
  }
}

function permission(origin) {
  const pattern = hostPattern(origin);
  if (!pattern) throw Error("Choose a valid HTTPS player site.");
  return {origins:[pattern]};
}

export function changeAccess(origin, allow) {
  const request = permission(origin);
  // No await before request. Chrome requires the click's user gesture.
  return allow ? chrome.permissions.request(request) : chrome.permissions.remove(request);
}

function checked(reply, expectedId) {
  if (!reply?.documentId || (expectedId && reply.documentId !== expectedId) || !reply.result) {
    throw Error("Player changed. Refresh and choose it again.");
  }
  if (reply.result.error) throw Error(reply.result.error);
  return reply.result;
}

export async function inspectPage(tabId) {
  const [reply] = await chrome.scripting.executeScript({
    target:{tabId}, func:player, args:["inspect"]
  });
  const info = checked(reply);
  const main = {tabId, documentId:reply.documentId, origin:"", info};
  const sites = await Promise.all(info.embeds.filter(hostPattern).map(async origin => ({
    origin, allowed:await chrome.permissions.contains(permission(origin))
  })));
  return {main, sites};
}

// This is the ONLY function run with allFrames. It never receives files,
// captions or commands. Validate the real document, not the iframe's src.
function isPlayerSite(origin) {
  if (window === window.top || location.origin !== origin || self.origin !== origin) return false;
  // Same-origin descendants are already covered by the parent's recursive scan.
  try { return window.parent.location.origin !== origin; }
  catch { return true; }
}

export async function inspectSite(page, origin) {
  if (!origin) return [page.main];
  if (!page.sites.some(s => s.origin === origin && s.allowed) ||
      !await chrome.permissions.contains(permission(origin))) {
    throw Error("Allow this player site first.");
  }
  const {tabId, documentId} = page.main;
  const probes = await chrome.scripting.executeScript({
    target:{tabId, allFrames:true}, func:isPlayerSite, args:[origin]
  });
  if (!probes.some(p => p.frameId === 0 && p.documentId === documentId)) {
    throw Error("Page changed. Refresh and choose the player again.");
  }
  const frames = probes.filter(p => p.frameId > 0 && p.documentId && p.result === true)
    .sort((a,b) => a.frameId - b.frameId).slice(0,12);
  const results = await Promise.allSettled(frames.map(async frame => {
    const doc = {tabId, documentId:frame.documentId, origin};
    return {...doc, info:await call(doc,"inspect")};
  }));
  // A sibling ad or player can navigate while the popup is opening.
  const docs = results.filter(r => r.status === "fulfilled").map(r => r.value);
  if (!docs.length) throw Error("No matching player frame. Start playback and refresh, or open the player in its own tab.");
  return docs;
}

// Keep each session on its selected document, even across a frame navigation.
// Never fall back to another document or broadcast caption data.
export async function call(doc, command, options = {}) {
  if (!doc?.documentId) throw Error("Select a player first.");
  const {tabId, documentId, origin} = doc;
  const [reply] = await chrome.scripting.executeScript({
    target:{tabId, documentIds:[documentId]}, func:player, args:[command,{...options,origin}]
  });
  return checked(reply,documentId);
}
