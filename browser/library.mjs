// Extension-local handles only. No filenames, page titles or search history are persisted.
const read = {mode:"read"};
const maxEntries = 10000, maxDepth = 5, maxResults = 30;
const formats = /\.(srt|vtt|ass|ssa|sub)$/i;

async function folders(mode, operation) {
  if (!globalThis.indexedDB) throw Error("Folder linking is unavailable here. Choose a subtitle file instead.");
  const db = await new Promise((resolve,reject) => {
    const request = indexedDB.open("subloader-library",1);
    request.onupgradeneeded = () => request.result.createObjectStore("folders",{keyPath:"id"});
    request.onerror = () => reject(Error("Cannot open saved folder links. Check your browser storage settings."));
    request.onsuccess = () => resolve(request.result);
  });
  try {
    return await new Promise((resolve,reject) => {
      const transaction = db.transaction("folders",mode);
      const request = operation(transaction.objectStore("folders"));
      transaction.oncomplete = () => resolve(request.result);
      transaction.onabort = () => reject(Error("Could not save folder links in this browser."));
    });
  } finally { db.close(); }
}

export const listFolders = () => folders("readonly",store => store.getAll());
export const forgetFolder = id => folders("readwrite",store => store.delete(id));

export async function linkFolder() {
  // Call the picker directly from a click, before opening IndexedDB.
  const handle = await globalThis.showDirectoryPicker({id:"subloader-library",mode:"read"});
  if (await handle.queryPermission(read) !== "granted") throw Error("Read access is required to link this folder.");
  for (const saved of await listFolders()) {
    if (await handle.isSameEntry(saved.handle).catch(()=>false)) return "Folder already linked.";
  }
  await folders("readwrite",store => store.add({id:crypto.randomUUID(),handle}));
  return "Folder linked.";
}

const clean = text => text.normalize("NFKD").toLowerCase().replace(/\p{M}/gu,"");
const words = text => clean(text).match(/[\p{L}\p{N}]+/gu) || [];
const episodePattern = /\b(?:s(?:eason)?[ ._-]*(\d{1,3})[ .:_-]*e(?:pisode)?[ ._-]*(\d{1,4})|(\d{1,2})x(\d{1,2}))(?=\b|e\d)/gi;
const code = (season,episode) => "S"+String(+season).padStart(2,"0")+"E"+String(+episode).padStart(2,"0");
function episodes(text) {
  const values = new Set();
  for (const m of text.replaceAll("_"," ").matchAll(episodePattern)) {
    const season = m[1] || m[3], episode = m[2] || m[4];
    if (m[3] && ((+season === 16 && +episode === 9) || (+season === 4 && +episode === 3))) continue;
    values.add(code(season,episode));
  }
  return values;
}
function year(text) {
  const matches = text.match(/\b(?:18[89]\d|19\d\d|20\d\d|2100)\b/g);
  return matches?.at(-1);
}

function criteria({title="",url="",query=""}) {
  const manual = !!query?.trim();
  let text = (manual ? query : title || "").slice(0,512).replaceAll("_"," ");
  let episode;
  if (!manual) {
    // Never use URL query parameters, account tokens or a numeric catalog ID as a title.
    let path = "";
    try { path = new URL(url).pathname; } catch {}
    const route = path.match(/\/watch\/tv\/\d+\/(\d{1,3})\/(\d{1,4})(?:\/|$)/i);
    episode = route ? code(route[1],route[2]) : [...episodes(path)][0] || [...episodes(text)][0];
    text = text.replace(/^\s*watch\s+/i,"").split(/\s+[|·–—-]\s+/)[0];
  }
  episode ??= [...episodes(text)][0];
  if (!manual && episode) text = text.split(episodePattern)[0];
  else text = text.replace(episodePattern," ");
  let date = year(text);
  // A number can itself be the title, e.g. “1917 (2019)”.
  if (date && text.trim().startsWith(date)) date = undefined;
  const terms = words(date ? text.replace(date," ") : text);
  return {manual,episode,date,terms};
}

const aliases = {de:"DE",ger:"DE",deu:"DE",german:"DE",deutsch:"DE",ar:"AR",ara:"AR",arabic:"AR",
    en:"EN",eng:"EN",english:"EN",fr:"FR",fra:"FR",fre:"FR",french:"FR",es:"ES",spa:"ES",
    it:"IT",ita:"IT",pl:"PL",pol:"PL",pt:"PT",por:"PT"};
function language(name) {
  const tags = name.toLowerCase().replace(formats,"").replace(/(?:\.edited)?(?:-\d+)?$/,"")
    .split(/[.\[ _\]-]+/).filter(Boolean);
  return tags.length>1 && !(tags.length>2 && aliases[tags.at(-2)]) ? aliases[tags.at(-1)] || "" : "";
}

// Prefer Arabic only for an unambiguous single-language filename. The
// radio selection remains visible and always takes priority once touched.
export function preferSecond(first,second) {
  function arabic(name="") {
    return language(name)==="AR" || /^(ar|ara|arabic|arabisch|arabe|العربية)$/i.test(name.replace(formats,""));
  }
  return !arabic(first) && arabic(second);
}

function match(parts, target) {
  const name = parts.at(-1), lang = language(name);
  const local = parts.join(" / ");
  const ids = episodes(local);
  if (target.episode) {
    // A season pack or a conflicting filename inside an episode folder is not a match.
    if (ids.size !== 1 || !ids.has(target.episode) || /s\d+e\d+(?:-e?|e)\d+/i.test(local)) return;
    if (parts.some(p => /^season \d+$/i.test(p) && +p.slice(7) !== +target.episode.slice(1).split("E")[0])) return;
  }
  // Only the release filename and the desktop title folder identify a year.
  // Never confuse “Downloads 2025” or the numeric title “1917” with it.
  const dates = parts.map((p,i) => i===parts.length-1
    ? year(p.replaceAll("_"," ").replace(/^(?:sub-)?\d{4}(?=\W)/i,""))
    : p.match(/\((\d{4})\)$/)?.[1]).filter(Boolean);
  if (target.date && dates.some(date=>date!==target.date)) return;
  const date = dates.at(-1);
  const tokens = words(local+" "+lang);
  const {terms,manual} = target;
  if (manual) {
    if (!terms.every(term=>tokens.some(token=>token.startsWith(term)))) return;
  } else if (terms.length && !(" "+tokens.join(" ")+" ").includes(" "+terms.join(" ")+" ")) return;
  let score = (target.episode ? 100 : 0) + (target.date && target.date === date ? 25 : 0);
  if (terms.length && parts.some(p=>words(p).filter(t=>t!==date).join(" ")===terms.join(" "))) score+=20;
  if (!target.episode && ids.size) score-=5;
  const format = name.match(formats)[1].toUpperCase();
  const label = [lang, ...ids, name, parts.slice(0,-1).join(" / ")].filter(Boolean).join(" · ")
    .replace(/[\u0000-\u001f\u202a-\u202e\u2066-\u2069]/g," ");
  return {label,name,format,language:lang,score};
}

// One bounded breadth-first pass per refresh. Defer opening a file until the
// user selects it. Directory names, including the linked root, can identify a
// show even if the subtitle archive used a generic basename like "sub-1.srt".
export async function scanFolders(roots, request={}, linked) {
  const target = request && criteria(request), items = [], summary = [], queue = [];
  const rank = (a,b)=>b.score-a.score || a.label.localeCompare(b.label);
  let partial = false, visited = 0, matched = 0;
  for (const {handle,id} of roots) {
    const row = {id,handle,count:0,access:false,unavailable:false};
    summary.push(row);
    try {
      row.access = await handle.queryPermission(read) === "granted";
      if (row.access) queue.push({row,dir:handle,parents:[handle.name]});
    } catch { row.unavailable=true; }
  }
  walk: for (const {row,dir,parents} of queue) {
    try {
      for await (const entry of dir.values()) {
        if (++visited>maxEntries) { partial=true; break walk; }
        if (entry.kind==="directory") {
          if (parents.length <= maxDepth) queue.push({row,dir:entry,parents:[...parents,entry.name]});
          else partial=true;
        } else if (entry.kind==="file" && formats.test(entry.name)) {
          row.count++;
          if (!target) continue; // Library settings only needs counts.
          const item = match([...parents,entry.name],target);
          if (!item) continue;
          matched++;
          item.file = async () => {
            if ((linked && !await linked(row.id)) || await row.handle.queryPermission(read)!=="granted")
              throw Error("Folder access changed. Reconnect in Library.");
            try { return await entry.getFile(); }
            catch { throw Error("This subtitle is no longer available. Refresh Library."); }
          };
          items.push(item);
          if (items.length >= 2*maxResults) items.sort(rank).length=maxResults;
        }
      }
    } catch {
      partial = true;
      if (dir===row.handle) row.unavailable = true;
    }
  }
  items.sort(rank);
  const disconnected = summary.some(row=>!row.access || row.unavailable);
  let status = matched>maxResults ? "Showing 30 of "+matched+". Narrow your search." :
    matched ? matched+" local subtitle"+(matched===1?"":"s") :
    "No matches. Search by title or filename.";
  if (partial) status+=" Some folders were skipped or the scan limit was reached.";
  if (disconnected) status+=" Reconnect unavailable folders in Library.";
  if (!roots.length) status = "Link your subtitle folder in Library.";
  return {items:items.slice(0,maxResults),status,linked:!!roots.length,summary,partial};
}

export async function findLibrary(request={}) {
  try {
    const {items,status,linked} = await scanFolders(await listFolders(),request,
      async id=>!!await folders("readonly",store=>store.get(id)));
    return {items,status,linked};
  } catch {
    return {items:[],linked:false,status:"Cannot open Library in this browser. Choose a local file instead."};
  }
}
