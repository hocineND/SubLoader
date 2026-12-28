import {readSubtitle} from "./formats.mjs";
import {align} from "./align.mjs";
import {retime,toSrt,moveBoundary,joinNext,separate} from "./transfer.mjs";

const el=id=>document.getElementById(id);
const sides=[0,1], perPage=30;
let files=[null,null], rows=[], pins=[], output, stack=[], mode="all", page=0, selected=-1, example=false;
const versions=[0,0];
const cues=i=>files[i]?.cues || [];
const label=n=>n===1?"line":"lines";
const matchKey=(i,j)=>i+"-"+j;
function stamp(ms) {
  const d=n=>String(n).padStart(2,"0");
  const s=Math.floor(ms/1000);
  return [d(Math.floor(s/3600)),d(Math.floor(s/60)%60),d(s%60)].join(":")+","+String(ms%1000).padStart(3,"0");
}
function notice(text="") {
  el("notice").textContent=text;
  el("notice").hidden=!text;
}
function make(tag,text,cls="") {
  const elem=document.createElement(tag);
  elem.textContent=text;
  elem.className=cls;
  return elem;
}
function button(name,fn,disabled=false) {
  const node=make("button",name);
  node.disabled=disabled;
  node.onclick=()=>{try {fn();} catch (error) { notice(error.message); }};
  return node;
}
function updateSlots() {
  for (const i of sides) {
    const f=files[i];
    el("name"+i).textContent=f?.name || (i?"Choose German subtitles":"Choose Arabic subtitles");
    el("name"+i).title=f?.name || "";
    el("info"+i).textContent=f ? f.cues.length+" "+label(f.cues.length)+" · "+f.encoding :
      (i?"Use the translation you want to keep.":"Use the file that fits the video.");
    el("enc"+i).hidden=!!f && !f.raw;
    el("enc"+i).value=f?.choice || "auto";
  }
  el("demo").hidden=files.some(Boolean);
  el("reset").hidden=!el("demo").hidden;
  el("swap").disabled=!files.some(Boolean);
}
function clearReview() {
  rows=[]; stack=[]; pins=[]; output=null; selected=-1; page=0; mode="all";
  el("search").value="";
  el("anchorPanel").hidden=true;
  el("download").disabled=true;
  el("workspace").hidden=true;
  el("start").hidden=false;
  notice();
}
function reset() {
  versions[0]++; versions[1]++;
  files=[null,null]; example=false;
  clearReview();
  updateSlots();
}
function install(next,anchors=[],remember=false,focus=-1) {
  const result=retime(cues(0),cues(1),next);
  if (remember) {
    stack.push({rows,pins,mode,page,selected});
    if (stack.length>25) stack.shift();
  }
  rows=next; pins=anchors; output=result;
  el("anchorPanel").hidden=true;
  el("workspace").hidden=false;
  el("start").hidden=true;
  selected=focus;
  render();
}
function start(anchors=[]) {
  clearReview();
  updateSlots();
  if (!files.every(Boolean)) return;
  try {
    install(align(cues(0),cues(1),anchors),anchors);
    if (example) notice("Example files · select any match to adjust it or try matching two lines.");
    else if (anchors.length) notice("The desktop model suggested "+anchors.length+" matching pairs. Check them below or remove them to match by timing alone.");
    else if (isArabic(cues(1)) && !isArabic(cues(0))) notice("Arabic is currently the wording track. Use ⇄ if you want to keep Arabic timing.");
  } catch (e) { notice(e.message); }
}
function isArabic(track) {
  return track.slice(0,40).filter(c=>/\p{Script=Arabic}/u.test(c[2])).length > Math.min(40,track.length)/3;
}
function allowReset() {
  return !stack.length || window.confirm("Replace your current review? Your original files will stay unchanged.");
}
async function loadFile(i,raw,choice) {
  if (!raw || !allowReset()) {
    if (files[i]) el("enc"+i).value=files[i].choice || "auto";
    return;
  }
  if (example) reset();
  const version=++versions[i];
  clearReview();
  files[i]=null;
  updateSlots();
  el("info"+i).textContent="Reading file…";
  try {
    const result=await readSubtitle(raw,choice,25,true);
    if (versions[i]!==version) return;
    files[i]={...result,raw,name:raw.name,choice};
    start();
  } catch (e) {
    if (versions[i]!==version) return;
    updateSlots();
    el("enc"+i).value=choice;
    notice(raw.name+" · "+e.message);
  }
}
for (const i of sides) {
  const slot=el("slot"+i), picker=el("file"+i), encoding=el("enc"+i);
  for (const [v,name] of [["auto","Auto"],["utf-8","UTF-8"],["windows-1256","Arabic 1256"],["windows-1252","Western 1252"],["utf-16le","UTF-16 LE"],["utf-16be","UTF-16 BE"]]) encoding.add(new Option(name,v));
  el("choose"+i).onclick=()=>picker.click();
  picker.onchange=()=>{
    const raw=picker.files[0]; picker.value="";
    void loadFile(i,raw,encoding.value);
  };
  encoding.onchange=()=>{ if (files[i]?.raw) void loadFile(i,files[i].raw,encoding.value); };
  slot.ondragover=e=>{e.preventDefault();slot.classList.add("drag");};
  slot.ondragleave=()=>slot.classList.remove("drag");
  slot.ondrop=e=>{
    e.preventDefault();slot.classList.remove("drag");
    if (e.dataTransfer.files.length!==1) return notice("Drop one file on each side.");
    void loadFile(i,e.dataTransfer.files[0],encoding.value);
  };
}
el("reset").onclick=()=>{if (allowReset()) reset();};
el("swap").onclick=()=>{
  if (!allowReset()) return;
  versions[0]++; versions[1]++;
  files.reverse(); start(pins.map(([x,y])=>[y,x]));
};
el("undo").onclick=()=>{
  const prior=stack.pop();
  if (!prior) return;
  notice();
  mode=prior.mode; page=prior.page;
  install(prior.rows,prior.pins,false,prior.selected);
};
function edit(index,next) {
  const fixed=new Set(next.filter(r=>r.n===1 && r.m===1).map(r=>matchKey(r.a,r.b)));
  const anchors=pins.filter(([i,j])=>fixed.has(matchKey(i,j)));
  notice();
  install(next,anchors,true,Math.min(index,next.length-1));
}
function actions(r,i) {
  const box=make("div","","adjust");
  const last=i===rows.length-1;
  let why=r.reason || "Timing pattern matched";
  if (r.m) why+=" · Original time "+stamp(cues(1)[r.b][0])+" – "+stamp(cues(1)[r.b+r.m-1][1]);
  box.append(make("p",why));
  if (r.review && r.m && r.n) {
    const accept=button("Accept",()=>edit(-1,rows.map((row,k)=>i===k ? {...row,review:false,reason:"Accepted"} : row)));
    accept.className="primary";
    box.append(accept);
  }
  box.append(button("Match two lines",()=>openAnchor(r)));
  if (i>0 && r.m) box.append(button("Move first wording ↑",()=>edit(i-1,moveBoundary(rows,i-1,"b",1))));
  if (!last && r.m) box.append(button("Move last wording ↓",()=>edit(i,moveBoundary(rows,i,"b",-1))));
  if (!last && rows[i+1].m) box.append(button("Take next wording",()=>edit(i,moveBoundary(rows,i,"b",1))));
  if (i>0) box.append(button("Join previous",()=>edit(i-1,joinNext(rows,i-1))));
  if (!last) box.append(button("Join next",()=>edit(i,joinNext(rows,i))));
  if (Math.max(r.n,r.m)>1) box.append(button("Separate",()=>edit(i,separate(rows,i))));
  return box;
}
function content(i,first,length) {
  return cues(i).slice(first,first+length).map(c=>c[2]).join("\n");
}
function cell(i,first,length) {
  const box=make("div","");
  if (!length) {
    box.append(make("small",i?"No wording":"No timing"));
    return box;
  }
  box.append(make("span","#"+(first+1)+(length>1 ? "–"+(first+length):""),"number"));
  const text=make("div",content(i,first,length),"reading");
  text.dir="auto";
  box.append(text);
  return box;
}
function rowButton(r,i) {
  const node=button("",()=>{selected=selected===i ? -1 : i;renderTable();el("row"+i)?.focus({preventScroll:true});});
  node.id="row"+i;
  node.className="line";
  node.setAttribute("aria-expanded",selected===i);
  const ts=make("div","");
  if (r.n) ts.append(make("time",stamp(cues(0)[r.a][0])),make("time",stamp(cues(0)[r.a+r.n-1][1])));
  else ts.append(make("small","Unplaced"));
  const marker=!r.n?"No timing":!r.m?"No wording":r.review?(r.n>1 || r.m>1 ? r.n+" → "+r.m+" · Check" : "Check"):
    r.reason==="Pinned"?"Linked":r.reason==="Accepted"?"Accepted":"Matched";
  node.append(ts,cell(0,r.a,r.n),cell(1,r.b,r.m),make("em",marker,r.review?"check":""));
  node.title=r.reason || "Adjust this match";
  return node;
}
function renderTable() {
  const term=el("search").value.trim().toLowerCase();
  const indexes=[];
  for (const [i,r] of rows.entries()) {
    if (mode==="review" && !r.review || mode==="extra" && r.n) continue;
    if (term && !content(0,r.a,r.n).toLowerCase().includes(term) && !content(1,r.b,r.m).toLowerCase().includes(term)) continue;
    indexes.push(i);
  }
  page=Math.max(0,Math.min(page,Math.ceil(indexes.length/perPage)-1));
  const from=page*perPage, end=Math.min(from+perPage,indexes.length);
  const body=el("rows"); body.replaceChildren();
  for (const i of indexes.slice(from,end)) {
    body.append(rowButton(rows[i],i));
    if (i===selected) body.append(actions(rows[i],i));
  }
  if (!indexes.length) body.append(make("p",term ? "No matching text." : "Nothing left in this view.","empty"));
  el("range").textContent=(indexes.length?from+1:0)+"–"+end+" of "+indexes.length;
  el("back").disabled=page===0;
  el("next").disabled=end===indexes.length;
  for (const key of ["all","review","extra"]) el(key).setAttribute("aria-pressed",mode===key);
}
function render() {
  const count=rows.filter(r=>r.review).length;
  el("all").textContent="All "+rows.length;
  el("review").textContent="Review "+count;
  el("extra").textContent="Unplaced "+output.unplaced.length;
  el("summary").textContent=output.cues.length+" timed "+label(output.cues.length)+" · "+count+" to check";
  el("method").textContent="Timing patterns can’t verify meaning. Check the first, middle and last scene.";
  el("download").disabled=!output.cues.length && !output.unplaced.length;
  el("undo").disabled=!stack.length;
  const list=el("pins");
  list.replaceChildren();list.hidden=!pins.length;
  if (pins.length) list.append(button("Clear links",()=>realign([])));
  for (const [i,j] of pins) {
    const btn=button("#"+(i+1)+" ↔ #"+(j+1)+"  ×",()=>realign(pins.filter(([x])=>x!==i)));
    btn.title="Remove this link and rematch the files";
    list.append(btn);
  }
  renderTable();
}
for (const key of ["all","review","extra"]) {
  el(key).onclick=()=>{mode=key; page=0;selected=-1;renderTable();};
}
el("search").oninput=()=>{page=0;selected=-1;renderTable();};
for (const [id,delta] of [["back",-1],["next",1]]) el(id).onclick=()=>{
  page+=delta;selected=-1;renderTable();el("all").scrollIntoView({block:"start"});
};
function realign(anchors) {
  const next=align(cues(0),cues(1),anchors);
  install(next,anchors,true);
  notice("Surrounding lines matched again. Use Undo to restore the previous grouping.");
}
function lineIndex(i) { return Number(el("num"+i).value)-1; }
function pinText(i) {
  const cue=cues(i)[lineIndex(i)];
  el("text"+i).textContent=cue ? cue[2] : "Choose a line from 1 to "+cues(i).length+".";
}
function openAnchor(r) {
  for (const i of sides) {
    el("num"+i).max=cues(i).length;
    el("num"+i).value=Math.min(cues(i).length,(i?r.b:r.a)+1);
    el("search"+i).value="";
    pinText(i);
  }
  el("pinStatus").textContent="";
  el("anchorPanel").hidden=false;
  el("anchorPanel").scrollIntoView({block:"nearest"});
}
el("anchor").onclick=()=>openAnchor(rows[selected] || rows[0]);
el("closePin").onclick=()=>{el("anchorPanel").hidden=true;};
for (const i of sides) {
  el("num"+i).oninput=()=>pinText(i);
  el("find"+i).onclick=()=>{
    const term=el("search"+i).value.trim().toLowerCase();
    if (!term) return;
    const items=cues(i), from=items[lineIndex(i)] ? lineIndex(i) : -1;
    for (let k=1;k<=items.length;k++) {
      const index=(from+k)%items.length;
      if (items[index][2].toLowerCase().includes(term)) {
        el("num"+i).value=index+1;pinText(i);el("pinStatus").textContent="";return;
      }
    }
    el("pinStatus").textContent="No matching line.";
  };
  el("search"+i).onkeydown=e=>{if(e.key==="Enter") el("find"+i).click();};
}
el("matchPin").onclick=()=>{
  try {
    const [i,j]=sides.map(lineIndex);
    const changed=pins.filter(([x,y])=>x!==i && y!==j);
    realign([...changed,[i,j]].sort((a,b)=>a[0]-b[0]));
  } catch(e) { el("pinStatus").textContent=e.message; }
};
function download(captions,suffix) {
  const base=files[1].name.replace(/\.[^.]+$/,"").replace(/[\\/:*?"<>|\u0000-\u001f]/g,"_").slice(0,120) || "subtitles";
  const blob=new Blob([toSrt(captions)],{type:"application/x-subrip;charset=utf-8"});
  const link=document.createElement("a");
  link.href=URL.createObjectURL(blob);
  link.download=base+"."+suffix+".srt";
  document.body.append(link);link.click();link.remove();
  setTimeout(()=>URL.revokeObjectURL(link.href),30000);
}
el("download").onclick=()=>{
  const n=rows.filter(r=>r.review).length;
  if (!n && !output.unplaced.length && !output.gaps.length) {
    download(output.cues,"matched");return;
  }
  el("warning").textContent=n+" matches need review. The SRT includes "+output.cues.length+
    " timed lines. "+output.gaps.length+" reference lines have no wording. "+
    output.unplaced.length+" wording lines have no timing and are excluded from this export.";
  el("spare").hidden=!output.unplaced.length;
  el("proceed").disabled=!output.cues.length;
  el("warn").showModal();
};
el("cancel").onclick=()=>el("warn").close();
el("spare").onclick=()=>download(output.unplaced,"unplaced");
el("proceed").onclick=()=>{el("warn").close();download(output.cues,"matched");};
el("demo").onclick=()=>{
  example=true;
  files=[
    {name:"Example.ar.srt",encoding:"UTF-8",cues:[[12000,13600,"أين نحن؟"],[16000,17720,"قرب المحطة."],[22300,25000,"ابقَ هنا. سأحضر المفتاح."],[26500,27700,"حسناً."],[35000,36800,"هل وجدته؟"],[39800,42000,"نعم، لنذهب."]]},
    {name:"Example.de.srt",encoding:"UTF-8",cues:[[16600,18200,"Wo sind wir?"],[20600,22320,"Am Bahnhof."],[26900,28100,"Bleib hier."],[28200,29600,"Ich hole den Schlüssel."],[31100,32300,"Okay."],[39600,41400,"Hast du ihn gefunden?"],[44400,46600,"Ja, gehen wir."]]}
  ];
  start();
};
function preload(pair,anchors=[],fromPopup=false,reference) {
  // A legacy popup sends only the pair. A selected timing track always
  // takes precedence over script-based guesses.
  if (fromPopup && (reference===1 || (reference===undefined && !isArabic(pair[0]) && isArabic(pair[1]))))
    pair=[pair[1],pair[0]];
  files=pair.map((items,i)=>({name:i?"Original wording.srt":"Timing reference.srt",encoding:fromPopup?"SubLoader":"Desktop",cues:items}));
  start(anchors);
}
reset();
if (el("embedded")) {
  const [pair,anchors]=JSON.parse(el("embedded").textContent);
  if (pair[0].length && pair[1].length) preload(pair,anchors);
} else if (location.protocol==="chrome-extension:" && /^#[\da-f-]{36}$/.test(location.hash)) {
  const channel=new BroadcastChannel("subloader-sync-"+location.hash.slice(1));
  const timer=setTimeout(()=>{channel.close();notice("The selected files could not be transferred. Choose the files here.");},10000);
  channel.onmessage=({data})=>{
    clearTimeout(timer);
    channel.postMessage("received");channel.close();
    if (Array.isArray(data)) preload(data,[],true);
    else preload(data.pair,[],true,data.reference);
  };
  channel.postMessage("ready");
}
