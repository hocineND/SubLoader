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

// The context menu supplies the *clicked* frame, not the iframe src or media URL.
// Reject stale hints before offering to grant access to a player host.
export function readSelection(search) {
  if (!search) return null;
  const query = new URLSearchParams(search);
  const top = query.get("top"), origin = query.get("origin");
  const frameId = Number(query.get("frame"));
  if (!top || !query.has("frame") || !Number.isSafeInteger(frameId) || frameId < 0 ||
      (frameId ? !hostPattern(origin) : origin !== "")) {
    throw Error("That frame is unavailable. Use the menu inside an HTTPS player.");
  }
  return {top,frameId,origin};
}

async function addSites(page, origins) {
  const unique = [...new Set(origins)].filter(origin => hostPattern(origin) &&
    origin !== page.main.info.origin && !page.sites.some(s => s.origin === origin));
  const sites = await Promise.all(unique.slice(0,32).map(async origin => ({
    origin, allowed:await chrome.permissions.contains(permission(origin))
  })));
  page.sites.push(...sites);
}

export async function inspectPage(tabId, pick = null) {
  const [reply] = await chrome.scripting.executeScript({
    target:{tabId}, func:player, args:["inspect"]
  });
  const info = checked(reply, pick?.top);
  const main = {tabId, documentId:reply.documentId, origin:"", info};
  const page = {main, pick, sites:[], docs:[], opaque:new Set()};
  if (pick) {
    // A right-click bypasses allFrames entirely, even for nested frames.
    if (pick.frameId && pick.origin === info.origin) {
      page.sites.push({origin:pick.origin, allowed:true, sameSite:true});
    } else if (pick.frameId) {
      await addSites(page,[pick.origin]);
    }
    return page;
  }
  await addSites(page,info.embeds);
  // An approved host can be absent from every iframe src after a redirect.
  // Never send the list of grants, file data or session commands to all frames.
  if (!page.sites.some(s => s.allowed)) {
    const grants = await chrome.permissions.getAll();
    if (!grants.origins?.some(p => p.startsWith("https://") && p !== info.origin+"/*")) return page;
  }
  let results;
  try {
    results = await chrome.scripting.executeScript({
      target:{tabId,allFrames:true}, func:player, args:["discover"]
    });
  } catch {
    page.discoveryFailed = true;
    return page; // The main document and the right-click route still work.
  }
  if (!results.some(r => r.frameId === 0 && r.documentId === main.documentId)) {
    throw Error("The page changed. Refresh and choose a player again.");
  }
  const embedded = results.filter(r => r.frameId > 0 && r.documentId &&
    hostPattern(r.result?.origin) && r.result.origin !== info.origin)
    .sort((a,b) => a.frameId-b.frameId).slice(0,48);
  await addSites(page,embedded.map(r => r.result.origin));
  const nested = [];
  for (const {result,documentId,frameId} of embedded) {
    const {origin} = result;
    if (!page.sites.some(s => s.origin === origin && s.allowed)) continue;
    if (result.opaque) { page.opaque.add(origin); continue; }
    if (!Array.isArray(result.videos)) continue;
    page.docs.push({tabId, documentId, frameId, origin, info:result});
    nested.push(...result.embeds);
  }
  await addSites(page,nested);
  return page;
}

export async function inspectSite(page, origin) {
  if (!origin) return [page.main];
  const site = page.sites.find(s => s.origin === origin);
  if (!site?.allowed || (!site.sameSite && !await chrome.permissions.contains(permission(origin)))) {
    throw Error("Allow this player site first.");
  }
  if (page.pick) {
    const {frameId} = page.pick;
    if (origin !== page.pick.origin || !frameId) throw Error("Select the player again.");
    const {tabId} = page.main;
    // frameId is only used for read-only inspection. Pin every subsequent
    // operation to the document that actually answered this inspection.
    const [reply] = await chrome.scripting.executeScript({
      target:{tabId,frameIds:[frameId]},func:player,args:["inspect",{origin}]
    });
    const info = checked(reply);
    if (reply.frameId !== frameId || info.origin !== origin) {
      throw Error("The player changed. Right-click the video again.");
    }
    return [{tabId,frameId,documentId:reply.documentId,origin,info}];
  }
  const docs = page.docs.filter(d => d.origin === origin);
  if (docs.length) return docs;
  if (page.opaque.has(origin)) throw Error("This player is in an isolated frame. Try its own tab.");
  if (page.discoveryFailed) throw Error("Edge could not scan these frames. Select the player directly.");
  throw Error("The embedded link may have redirected. Select the player directly.");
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
