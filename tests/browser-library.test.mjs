import {test} from "node:test";
import assert from "node:assert/strict";
import {scanFolders,findLibrary,linkFolder,listFolders,forgetFolder} from "../browser/library.mjs";

function dir(name,...children) {
  return {name,children,kind:"directory",access:"granted",
    async queryPermission(options){assert.deepEqual(options,{mode:"read"});return this.access;},
    async isSameEntry(other){return this===other;},
    async *values(){assert.equal(this.access,"granted");yield* this.children;}
  };
}
function file(name) {
  return {name,kind:"file",reads:0,async getFile(){this.reads++;return {name}}};
}

const watch = {title:"Harry Potter S1:E1 - Cinejoy",url:"https://site.example/watch/tv/224377/1/1?title=private"};
test("scan matches title, route and exact season/episode, rejecting packs and conflicting files",async()=>{
  const hit = file("sub-track.DE.srt");
  const root = dir("Downloads",dir("Harry Potter (2026)",dir("Season 01",
    dir("S01E01",hit,file("Show.S01E02.ar.srt"),file("S01E01E02.vtt")),
    dir("S01E02",file("other.ar.srt")))),file("Harry.Potter.S01E01.1080p.AR.ass"),
    file("Harry.Potter.S01E01-02.en.srt"),file("Other.S01E01.srt"),file("Harry Potter.en.srt"));
  const scan=request=>scanFolders([{handle:root}],request);
  for (const request of [watch,{title:"Harry Potter S01E01"},{title:"Harry Potter — Season 1 Episode 1"},{...watch,title:"Harry Potter"}]) {
    const {items}=await scan(request);
    assert.deepEqual(items.map(i=>i.language),["DE","AR"]);
    assert.match(items[0].label,/S01E01/);
    assert.equal(hit.reads,0);
    assert.equal((await items[1].file()).name,"Harry.Potter.S01E01.1080p.AR.ass");
  }
  assert.deepEqual((await scan({...watch,query:"potter S01E02 ar"})).items.map(i=>i.name),["other.ar.srt"]);
});

test("year disambiguation, Unicode search, supported types, new downloads and limits",async()=>{
  const root=dir("Films",file("Léon.1994.fr.srt"),file("Léon.2024.en.SSA"),file("Léon.1994.zip"),
    file("1917.2019.pl.sub"),file("1917.2019.pl.mp4"),dir("ليلة (2020)",file("ليلة.vtt")));
  const scan=request=>scanFolders([{handle:root}],request);
  assert.deepEqual((await scan({title:"Leon (1994) | Watch"})).items.map(i=>i.format),["SRT"]);
  assert.deepEqual((await scan({title:"1917 (2019)"})).items.map(i=>i.format),["SUB"]);
  assert.deepEqual((await scan({query:"ليلة"})).items.map(i=>i.format),["VTT"]);
  root.children.push(file("Léon.2024.de.srt"));
  assert.equal((await scan({query:"leon 2024"})).items.length,2);
  root.children.push(...Array.from({length:95},(_,i)=>file("film"+i+".srt")));
  assert.equal((await scan({})).items.length,30);
  const deep=dir("root",dir("1",dir("2",dir("3",dir("4",dir("5",dir("6",file("Too deep.srt"))))))));
  const result=await scanFolders([{handle:deep}]);
  assert.equal(result.partial,true);
  assert.equal(result.items.length,0);
});

test("denied folders never prompt, recheck access on selection and handle moved files",async()=>{
  const item=file("Hello.en.srt"), root=dir("local",item);
  const scan=()=>scanFolders([{handle:root}],{title:"Hello"});
  const [picked]=(await scan()).items;
  root.access="prompt";
  assert.equal((await scan()).items.length,0);
  assert.match((await scan()).status,/Reconnect/);
  await assert.rejects(picked.file(),/Reconnect/);
  assert.equal(item.reads,0);
  root.access="granted";
  item.getFile=async()=>{throw Error("private-path")};
  await assert.rejects(picked.file(),/Refresh Library/);
});

test("link once, discover, and forget without opening the selected file",async t=>{
  const records = new Map(), item=file("Arrival.2016.de.srt"), root=dir("Movies",item);
  const methods={getAll:()=>({result:[...records.values()]}),get:id=>({result:records.get(id)}),
    add:row=>({result:records.set(row.id,row)}),delete:id=>({result:records.delete(id)})};
  const db={close(){},transaction(){
    const tx={objectStore:()=>methods}; queueMicrotask(()=>tx.oncomplete()); return tx;
  }};
  const mock=(name,value)=>{
    const prior=Object.getOwnPropertyDescriptor(globalThis,name);
    Object.defineProperty(globalThis,name,{value,configurable:true});
    t.after(()=>prior?Object.defineProperty(globalThis,name,prior):delete globalThis[name]);
  };
  mock("showDirectoryPicker",async options=>{assert.equal(options.mode,"read");return root});
  mock("indexedDB",{open(){const req={result:db};queueMicrotask(()=>req.onsuccess());return req}});
  await linkFolder();
  await linkFolder();
  assert.equal(records.size,1);
  const {items,linked}=await findLibrary({title:"Arrival (2016)"});
  assert.equal(linked,true);
  assert.equal(items.length,1);
  await forgetFolder((await listFolders())[0].id);
  await assert.rejects(items[0].file(),/Reconnect/);
  assert.equal((await findLibrary()).linked,false);
  assert.equal(item.reads,0);
});

test("the scan bounds non-subtitle entries too and tolerates a disconnected sibling folder",async()=>{
  const large=dir("large"), missing=dir("missing");
  let reads=0;
  large.values=async function*(){
    while (++reads<=10050) yield {kind:"file",name:"video.mkv"};
    yield file("Beyond limit.srt");
  };
  missing.values=async function*(){throw Error("unavailable")};
  const scan=await scanFolders([{handle:missing},{handle:large}]);
  assert.equal(scan.partial,true);
  assert.equal(scan.items.length,0);
  assert.equal(scan.summary[0].unavailable,true);
  assert.equal(reads,10001);
});
