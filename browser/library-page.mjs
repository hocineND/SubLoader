import {linkFolder,listFolders,forgetFolder,scanFolders} from "./library.mjs";

const el = id => document.getElementById(id);
const supported = typeof globalThis.showDirectoryPicker === "function" && !!globalThis.indexedDB;
function action(label,fn) {
  const button = document.createElement("button");
  button.textContent = label;
  button.onclick = () => refresh(fn);
  return button;
}

function folder({id,handle,count,access,unavailable}) {
  const li = document.createElement("li"), name = document.createElement("div");
  const detail = document.createElement("small");
  name.textContent = handle.name;
  detail.textContent = unavailable ? "Unavailable. Check the folder or link it again." :
    !access ? "Read access needed" : count+" subtitle"+(count===1?"":"s");
  name.append(detail);
  li.append(name);
  if (!access) li.append(action("Reconnect",async()=>{
    const result = await handle.requestPermission({mode:"read"});
    return result==="granted" ? "Reconnected." : "Access was declined. You can reconnect later.";
  }));
  li.append(action("Forget",async()=>{
    await forgetFolder(id);
    return "Link removed. Your files are unchanged.";
  }));
  return li;
}

async function refresh(change) {
  const status = el("status");
  const busy = value => document.querySelectorAll("button").forEach(button=>button.disabled=value);
  busy(true);
  try {
    let notice = "";
    if (change) {
      try { notice = await change(); }
      catch (error) {
        if (error.name!=="AbortError") notice = "Could not update the link. Check read access or choose another folder.";
      }
    }
    status.textContent = "Checking linked folders…";
    const {summary,partial} = await scanFolders(await listFolders(),null);
    el("folders").replaceChildren(...summary.map(folder));
    status.textContent = [notice,summary.length ? "" : "No folders linked yet.",
      partial ? "Partial scan. Some folders could not be read or the scan limit was reached." : ""].filter(Boolean).join(" ");
  } catch {
    status.textContent = "Cannot open folder links. Check browser storage or choose a file in the popup.";
  } finally { busy(false); }
}

if (supported) {
  el("add").onclick = ()=>refresh(linkFolder);
  el("refresh").onclick = ()=>refresh();
  refresh();
} else {
  el("add").disabled = el("refresh").disabled = true;
  el("status").textContent = "This browser cannot link folders. Choose a subtitle file directly in the SubLoader popup.";
}
