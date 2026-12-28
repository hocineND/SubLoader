// Optional grants cover ordinary web pages only. Keep earlier site-specific
// grants independent by requesting and removing just these two patterns.
const origins = ["http://*/*","https://*/*"];
const detector = {
  id:"subloader-auto-player", matches:origins, js:["player.js","detector.js"],
  allFrames:true, runAt:"document_idle", world:"ISOLATED", persistAcrossSessions:true
};
const filter = {ids:[detector.id]};

export function hasAllSites() {
  return chrome.permissions.contains({origins});
}

export async function changeAllSites(allow) {
  // Keep the request in the button's user gesture, before any async lookup.
  const changed = await (allow ? chrome.permissions.request({origins})
                               : chrome.permissions.remove({origins}));
  if (!changed) return false;
  await syncDetector();
  return true;
}

async function registered() {
  const scripts = await chrome.scripting.getRegisteredContentScripts(filter);
  return scripts.some(script => script.id === detector.id);
}

async function register() {
  try {
    await chrome.scripting.registerContentScripts([{...detector,matchOriginAsFallback:true}]);
  } catch (error) {
    // Chromium 106–118 rejects the new property. Keep HTTP(S) frames working
    // there without hiding missing files, denied access or other failures.
    if (!/matchOriginAsFallback/i.test(String(error))) throw error;
    await chrome.scripting.registerContentScripts([detector]);
  }
}

export async function syncDetector() {
  const enabled = await hasAllSites();
  if (await registered() === enabled) return;
  try {
    if (enabled) await register();
    else await chrome.scripting.unregisterContentScripts(filter);
  } catch (error) {
    // The popup and the worker can handle the same grant at the same time.
    if (await registered() !== enabled) throw error;
  }
  // A second permission change can land while registration is in flight.
  if (await hasAllSites() !== enabled) await syncDetector();
}
