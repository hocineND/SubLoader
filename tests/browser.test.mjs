import "./browser-align.test.mjs";
import "./browser-transfer.test.mjs";
// Keep the full extension suite under the existing Windows CI entry point.
import "./browser-formats.test.mjs";
import "./browser-library.test.mjs";
import "./browser-overlay.test.mjs";
import "./browser-playback.test.mjs";
import "./browser-edge.test.mjs";
import "./alignment.test.mjs";
import "./time-fit.test.mjs";
import "./lexical.test.mjs";
import "./fallback.test.mjs";
import "./integration.test.mjs";
import {test} from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";
import {hasAllSites,changeAllSites,syncDetector} from "../browser/automatic-access.mjs";
import {parse,player} from "../browser/captions.mjs";
import {hostPattern,inspectPage,inspectSite,readSelection} from "../browser/frames.mjs";

const sample = lang => parse(readFileSync(new URL("../docs/samples/morning." + lang + ".srt",import.meta.url),"utf8"));
test("parse WebVTT identifiers, metadata, multiline text and timing settings",()=>{
  assert.deepEqual(parse("\uFEFFWEBVTT\r\n\r\nNOTE example\r\n\r\nintro\r\n01:02.345 --> 01:04.500 align:center\r\n<i>Hallo</i>\r\nأهلا &amp; مرحبا"),[[62345,64500,"Hallo\nأهلا & مرحبا"]]);
});
test("reject malformed or excessive input",()=>{
  for (const data of ["", "WEBVTT", "00:60.000 --> 02:00.000\nx", "00:00.000 --> 00:00.000\nx", "bad", "00:00.000 --> 00:01.000\n"+"x".repeat(16385)]) assert.throws(()=>parse(data));
});
test("handbook bilingual timeline, safe replacement, timing, swap and removal",()=>{
  class VTTCue {constructor(startTime,endTime,text){Object.assign(this,{startTime,endTime,text})}}
  const tracks=[];
  const video={isConnected:true,ownerDocument:{defaultView:{VTTCue}},getBoundingClientRect:()=>({width:800,height:450}),
    addTextTrack(){const t={cues:[],addCue(c){this.cues.push(c)},removeCue(c){this.cues.splice(this.cues.indexOf(c),1)}};tracks.push(t);return t}};
  globalThis.document={querySelectorAll:s=>s==="video"?[video]:[]};
  const call=(op,args)=>player(op,args);
  assert.equal(call("inspect").videos.length,1);
  call("apply",{index:0,sources:[sample("de"),sample("ar")],delay:0});
  const track=tracks[0];
  assert.deepEqual(track.cues.map(c=>[c.startTime,c.endTime,c.text]),[
    [1.016,1.1,"\u200fصباح الخير!\u200f"],[1.1,3.1,"\u200eGuten Morgen!\u200e\n\u200fصباح الخير!\u200f"],[3.1,3.182,"\u200fصباح الخير!\u200f"],[5,6,"\u200fإلى اللقاء.\u200f"]]);
  assert.ok(call("timing",{delay:-60000}).error);
  assert.equal(track.cues.length,4);
  call("swap");assert.equal(track.cues[1].text,"\u200fصباح الخير!\u200f\n\u200eGuten Morgen!\u200e");
  call("toggle");call("timing",{delay:250});
  assert.equal(track.mode,"disabled");assert.equal(track.cues[1].startTime,1.35);
  call("apply",{index:0,sources:[[[10,100,"<script>x</script>"]]],delay:0});
  assert.equal(track.cues[0].text,"\u200e&lt;script&gt;x&lt;/script&gt;\u200e");
  assert.equal(tracks.length,1);
  call("remove");assert.equal(track.cues.length,0);assert.equal(track.mode,"disabled");
  assert.equal(call("inspect").count,0);
});

// Like scripting.executeScript, isolate the serialized player from module helpers
// and give each document a fresh global object for its caption session.
const playerOrigin = "https://player.example";
function isolatedPlayer(document) {
  const location = new URL(playerOrigin + "/watch");
  return runInNewContext("(" + player.toString() + ")", {document, location, URL});
}
function page(videos, frames = []) {
  return {querySelectorAll: selector => selector === "video" ? videos : selector === "iframe" ? frames : []};
}
function frame(src, contentDocument = null, width = 800, height = 450) {
  return {
    src, contentDocument, width, height, allowFullscreen: true,
    getAttribute: name => name === "src" ? src : name === "allowfullscreen" ? "" : null,
    getBoundingClientRect: () => ({width, height})
  };
}
function video() {
  const track = {
    cues: [],
    addCue(cue) { this.cues.push(cue); },
    removeCue(cue) { this.cues.splice(this.cues.indexOf(cue), 1); }
  };
  class VTTCue {
    constructor(startTime, endTime, text) { Object.assign(this, {startTime, endTime, text}); }
  }
  return {
    track, isConnected: true, paused: false, ownerDocument: {defaultView: {VTTCue}},
    getBoundingClientRect: () => ({width: 800, height: 450}),
    addTextTrack: () => track
  };
}

test("inspect keeps same-origin video discovery and reports only unique visible HTTPS embed origins", () => {
  const embed = "https://stream.example/e/demo-video?autoplay=0";
  const nested = page([video()], [frame(embed)]);
  const inspect = isolatedPlayer(page([video()], [
    frame(playerOrigin + "/inside", page([], [frame(playerOrigin + "/nested", nested)])),
    frame("https://stream.example/another?id=private"),
    frame("https://second.example/movie"),
    frame("https://hidden.example/", null, 0, 0),
    frame("https://flat.example/", null, 800, 0),
    frame("http://insecure.example/movie"),
    frame("data:text/html,test"),
    frame("https://port.example:444/player"),
    frame("https://user:pass@credentials.example/player")
  ]));
  const result = inspect("inspect");
  assert.equal(result.videos.length, 2);
  assert.deepEqual([...result.embeds].sort(), ["https://second.example", "https://stream.example"]);
});

test("an embed alone is discoverable before granting player access", () => {
  const {videos, embeds} = isolatedPlayer(page([], [
    frame("https://stream.example/e/demo-video?autoplay=0")
  ]))("inspect");
  assert.equal(videos.length, 0);
  assert.deepEqual([...embeds], ["https://stream.example"]);
});

test("a stale origin cannot modify or remove an existing caption session", () => {
  const v = video();
  const call = isolatedPlayer(page([v]));
  call("inspect");
  const options = {origin: playerOrigin, index: 0, sources: [sample("de"), sample("ar")], delay: 0};
  assert.ok(call("apply", options).message);
  const cues = v.track.cues.slice();
  assert.ok(cues.length);
  for (const command of ["apply", "timing", "swap", "toggle", "remove"]) {
    const result = call(command, {...options, origin: "https://other.example", delay: 250});
    assert.ok(result.error, command);
    assert.equal(v.track.mode, "showing");
    assert.equal(v.track.cues.length, cues.length);
    cues.forEach((cue, i) => assert.equal(v.track.cues[i], cue));
    assert.equal(call("inspect").delay, 0);
  }
});

test("host permissions accept a bare HTTPS origin and never broaden to wildcard or URL inputs", () => {
  assert.equal(hostPattern("https://stream.example"), "https://stream.example/*");
  assert.equal(hostPattern("https://player.example"), "https://player.example/*");
  for (const origin of ["", "not a URL", "<all_urls>", "http://player.example", "https://*",
    "https://*.example", "https://player.example:444", "https://user:pass@player.example",
    "https://player.example/embed", "https://player.example?token=private", "https://player.example#watch"]) {
    assert.equal(hostPattern(origin), null, origin);
  }
});

function popupElements(t, manual = true) {
  const descriptor = Object.getOwnPropertyDescriptor(globalThis,"localStorage");
  const values = new Map(manual ? [["per-site","yes"]] : []);
  Object.defineProperty(globalThis,"localStorage",{configurable:true,value:{
    getItem:key=>values.get(key), setItem:(key,value)=>values.set(key,value)
  }});
  t.after(()=>{
    if (descriptor) Object.defineProperty(globalThis,"localStorage",descriptor);
    else delete globalThis.localStorage;
  });
  const prior = globalThis.document;
  t.after(() => {
    globalThis.document = prior;
    delete globalThis.chrome;
    delete globalThis.Option;
  });
  const html = readFileSync(new URL("../browser/popup.html",import.meta.url),"utf8");
  const controls = {};
  for (const [,tag,id] of html.matchAll(/<([a-z]+) [^>]*?id="([^"]+)"/g)) {
    controls[id] = {
      id,tag,files:[],classList:{toggle(){}},dataset:{},
      replaceChildren(...options) {
        this.options = options;
        this.selectedIndex = options.length ? 0 : -1;
      }
    };
  }
  globalThis.Option = class { constructor(text,value) { Object.assign(this,{text,value}); } };
  globalThis.document = {
    getElementById: id => controls[id],
    querySelectorAll: tag => Object.values(controls).filter(c => c.tag === tag)
  };
  return controls;
}

test("popup asks only on click, sends captions to one selected document and supports revocation", async t => {
  const controls = popupElements(t);
  const host = "https://stream.example";
  const v1 = video(), v2 = video(), unrelated = video();
  const top = {location:{origin:"https://watch.example"}};
  top.top = top;
  const docs = [
    {documentId:"page",frameId:0,window:top,document:page([], [frame(host+"/e/demo-video?autoplay=0")])},
    {documentId:"one",frameId:4,origin:host,document:page([v1])},
    {documentId:"two",frameId:7,origin:host,document:page([v2])},
    {documentId:"ad",frameId:9,origin:"https://other.example",document:page([unrelated])}
  ];
  for (const d of docs) {
    const win = d.window || {top,parent:top,location:{origin:d.origin}};
    win.location.protocol = "https:";
    d.context = {window:win,self:win,origin:d.origin,location:win.location,document:d.document,URL};
    win.origin = win.location.origin;
  }
  let allow = false, granted = false;
  const requests = [], injections = [];
  globalThis.chrome = {
    tabs:{query: async () => [{id:8}]},
    permissions:{
      contains: async spec => granted && spec.origins[0]===host+"/*",
      getAll: async () => ({origins:granted?[host+"/*"]:[]}),
      request: async spec => { requests.push(spec); return granted = allow; },
      remove: async spec => { requests.push(spec); granted=false; return true; }
    },
    scripting:{executeScript: async ({target,func,args,files}) => {
      if (files) {
        assert.deepEqual(target,{tabId:8,documentIds:["two"]});
        assert.deepEqual(files,["preferences.js","overlay.js","playback.js"]);
        return [];
      }
      injections.push({target,args});
      const targets = target.allFrames ? docs :
        target.documentIds ? docs.filter(d=>target.documentIds.includes(d.documentId)) : [docs[0]];
      if (!targets.length) throw Error("No document with this ID");
      return targets.map(({frameId,documentId,context}) => ({
        frameId,documentId,result:runInNewContext("("+func.toString()+")",context)(...args)
      }));
    }}
  };
  await import("../browser/popup.mjs");
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(controls.hostname.textContent, "stream.example");
  assert.equal(controls.controls.hidden,true);
  assert.equal(requests.length,0);
  await controls.grant.onclick();
  assert.match(controls.status.textContent,/declined/);
  assert.equal(injections.length,1);
  allow = true;
  await controls.grant.onclick();
  assert.equal(controls.video.options.length,2,controls.status.textContent);
  assert.equal(controls.granted.hidden,false);
  controls.video.selectedIndex=1;
  controls.video.onchange();
  const bytes = readFileSync(new URL("../docs/samples/morning.de.srt",import.meta.url));
  controls.first.files=[{size:bytes.length,arrayBuffer:async()=>bytes}];
  controls.first.onchange();
  assert.equal(controls.apply.disabled,false);
  await controls.apply.onclick();
  assert.equal(v1.track.cues.length,0);
  assert.equal(unrelated.track.cues.length,0);
  assert.equal(v2.track.cues.length,1,controls.status.textContent);
  await controls.later.onclick();
  assert.equal(controls.reset.textContent,"+250 ms");
  assert.ok(injections.some(r=>r.target.allFrames));
  for (const {target,args} of injections) {
    if (target.allFrames) assert.deepEqual(args,["discover"]);
    if (args[0]==="apply" || args[0]==="timing" || args[0]==="adjust") {
      assert.deepEqual(target,{tabId:8,documentIds:["two"]});
    }
  }
  // Reusing the frame after navigation must not retarget a file transfer.
  docs[2].documentId = "replacement";
  await controls.apply.onclick();
  assert.equal(controls.controls.hidden,true);
  assert.equal(injections.at(-1).target.documentIds[0],"two");
  await controls.revoke.onclick();
  assert.equal(granted,false);
  assert.equal(controls.request.hidden,false);
  assert.deepEqual(requests,Array(3).fill({origins:[host+"/*"]}));
});

test("right-click reaches the actual nested site after a redirect without scanning unrelated frames", async t => {
  const controls = popupElements(t);
  const alias = "https://embed.example", actual = "https://actual.example";
  const top = {location:new URL("https://watch.example/title")};
  top.top = top;
  const targetVideo=video(), siblingVideo=video();
  const topDoc=page([], [frame(alias+"/redirect")]);
  const frames = [
    {id:0, docId:"parent", win:top, doc:topDoc},
    {id:11, docId:"sibling", win:{location:new URL(actual)}, doc:page([siblingVideo])},
    {id:21, docId:"chosen", win:{location:new URL(actual)}, doc:page([targetVideo])}
  ];
  for (const f of frames) {
    const {win,doc}=f;
    win.top = top;
    win.parent = f.id ? {get location(){throw new Error("Different origin");}} : top;
    f.ctx = {window:win,location:win.location,origin:win.location.origin,document:doc,URL};
  }
  const grants = new Set([alias+"/*"]);
  const calls = [], requested = [], popups = [];
  globalThis.chrome = {
    tabs:{query: async () => [{id:12}]},
    action:{setPopup: async spec => popups.push(spec)},
    permissions:{
      getAll:async()=>({origins:[...grants]}),
      contains:async spec=>grants.has(spec.origins[0]),
      request:async spec=>{requested.push(spec);grants.add(spec.origins[0]);return true;}
    },
    scripting:{executeScript:async ({target,func,args,files})=>{
      if (files) { calls.push({target,args:["ui"]}); return []; }
      calls.push({target,args});
      const eligible = frames.filter(f=>!f.id || grants.has(f.ctx.location.origin+"/*"));
      const list = target.allFrames ? eligible : target.frameIds ?
        eligible.filter(f=>target.frameIds.includes(f.id)) : target.documentIds ?
        eligible.filter(f=>target.documentIds.includes(f.docId)) : [frames[0]];
      return list.map(f=>({frameId:f.id,documentId:f.docId,
        result:runInNewContext("("+func.toString()+")",f.ctx)(...args)}));
    }}
  };
  // The host visible on the outer page was approved, but no live frame uses it.
  const before=await inspectPage(12);
  await assert.rejects(inspectSite(before,alias),/redirected/);
  assert.deepEqual(requested,[]);
  calls.length=0;
  globalThis.location={search:"?top=parent&frame=21&origin="+encodeURIComponent(actual)};
  t.after(()=>{delete globalThis.location;});
  await import("../browser/popup.mjs?clicked");
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(controls.hostname.textContent,"actual.example");
  assert.equal(controls.controls.hidden,true);
  assert.equal(requested.length,0);
  assert.equal(calls.length,1);
  await controls.grant.onclick();
  assert.deepEqual(requested,[{origins:[actual+"/*"]}]);
  assert.equal(controls.video.options.length,1,controls.status.textContent);
  assert.deepEqual(calls.at(-1).target,{tabId:12,frameIds:[21]});
  const bytes = readFileSync(new URL("../docs/samples/morning.ar.srt",import.meta.url));
  controls.first.files=[{size:bytes.length,arrayBuffer:async()=>bytes}];
  controls.first.onchange();
  await controls.apply.onclick();
  assert.equal(targetVideo.track.cues.length,2,controls.status.textContent);
  assert.equal(siblingVideo.track.cues.length,0);
  assert.ok(calls.every(c=>!c.target.allFrames));
  assert.deepEqual(calls.find(c=>c.args[0]==="apply").target,{tabId:12,documentIds:["chosen"]});
  await controls.unpick.onclick();
  assert.deepEqual(popups,[{tabId:12,popup:"popup.html"}]);
  assert.equal(controls.site.value,actual);
  assert.equal(controls.video.options.length,2);
  assert.equal(controls.video.selectedIndex,1);

  // The hint must stop working if a tab is replaced, even if a frame ID is reused.
  const picked=readSelection(globalThis.location.search);
  frames[0].docId="new-parent";
  await assert.rejects(inspectPage(12,picked),/changed/);
  frames[0].docId="parent";
  frames[2].ctx.origin="null";
  await assert.rejects(inspectSite(await inspectPage(12,picked),actual),/isolated/);
  assert.throws(()=>readSelection("?unavailable=1"),/unavailable/);
  assert.throws(()=>readSelection("?top=parent&frame=21&origin=https://*.example"),/unavailable/);
});

test("approved wrappers surface nested HTTPS sites without asking for access", async t => {
  const prev = globalThis.chrome;
  t.after(()=>{if (prev) globalThis.chrome=prev; else delete globalThis.chrome;});
  const outer = "https://embed.example";
  const inner = "https://inner.example";
  const top = {location:new URL("https://watch.example")};
  top.top=top;
  const wrapper = {top,parent:top,location:new URL(outer)};
  const contexts = [
    {window:top,location:top.location,document:page([], [frame(outer)]),URL},
    {window:wrapper,location:wrapper.location,origin:outer,document:page([], [frame(inner+"/opaque?token=redacted")]),URL}
  ];
  globalThis.chrome = {
    permissions:{contains:async spec=>spec.origins[0]===outer+"/*"},
    scripting:{executeScript:async ({target,func,args})=>
      contexts.slice(0,target.allFrames?2:1).map((ctx,i)=>({
        frameId:i,documentId:"doc"+i,result:runInNewContext("("+func.toString()+")",ctx)(...args)
      }))}
  };
  const pageInfo=await inspectPage(12);
  assert.deepEqual(pageInfo.sites,[{origin:outer,allowed:true},{origin:inner,allowed:false}]);
  await assert.rejects(inspectSite(pageInfo,inner),/Allow/);
  assert.equal((await inspectSite(pageInfo,outer))[0].info.videos.length,0);
});
const pageUrl = "https://watch.example/title/1?ticket=private#play";
const tab = {id:18,windowId:3};
const unavailable = "popup.html?unavailable=1";

test("Use this player passes a tab-specific selection to the popup", async t => {
  const previous = globalThis.chrome;
  t.after(() => {
    if (previous === undefined) delete globalThis.chrome;
    else globalThis.chrome = previous;
  });
  let install, click, menu;
  const calls = [];
  globalThis.chrome = {
    runtime:{onInstalled:{addListener:fn => { install = fn; }}},
    contextMenus:{
      create:spec => { menu = spec; },
      onClicked:{addListener:fn => { click = fn; }}
    },
    scripting:{executeScript:async ({target,func,args}) => {
      calls.push({target});
      const result = runInNewContext("("+func.toString()+")",{location:new URL(pageUrl)})(...args);
      return [{frameId:0,documentId:"top-document",result}];
    }},
    action:{
      setPopup:async spec => { calls.push(spec); },
      openPopup:async spec => { calls.push(spec); }
    }
  };
  await import("../browser/context.mjs");
  assert.equal(menu,undefined);
  install();
  assert.equal(menu.title,"Use this player");
  assert.deepEqual(menu.contexts,["video","frame"]);
  const info = {
    menuItemId:menu.id, pageUrl, frameId:37,
    frameUrl:"https://Player.example:443/embed/123?token=private#chapter",
    srcUrl:"https://cdn.example/movie.mp4?signature=private"
  };
  const choose = async overrides => {
    calls.length = 0;
    await click({...info,...overrides},tab);
  };
  const embedded = "popup.html?top=top-document&frame=37&origin=https%3A%2F%2Fplayer.example";

  await t.test("only probes the top page and omits paths, tokens and media URLs",async () => {
    await choose({});
    assert.deepEqual(calls,[
      {target:{tabId:18}}, {tabId:18,popup:embedded}, {windowId:3}
    ]);
    await choose({frameId:0,frameUrl:undefined});
    assert.deepEqual(calls[1],{tabId:18,popup:"popup.html?top=top-document&frame=0&origin="});
  });

  await t.test("invalid or missing frame data never falls back to the media URL",async () => {
    for (const frameUrl of [undefined,"about:blank","data:text/plain,test","blob:https://player.example/uuid",
      "http://player.example","https://player.example:444","https://user:pass@player.example","https://*.example"]) {
      await choose({frameUrl});
      assert.deepEqual(calls,[{tabId:18,popup:unavailable},{windowId:3}],String(frameUrl));
    }
    for (const frameId of [undefined,-1,1.5,"37"]) {
      await choose({frameId});
      assert.deepEqual(calls,[{tabId:18,popup:unavailable},{windowId:3}]);
    }
    await choose({menuItemId:"other"});
    await click(info,undefined);
    assert.deepEqual(calls,[]);
  });

  await t.test("replaces a stale hint after navigation or a failed top lookup",async () => {
    await choose({pageUrl:"https://watch.example/old"});
    assert.deepEqual(calls[1],{tabId:18,popup:unavailable});
    const probe = chrome.scripting.executeScript;
    for (const reply of [[],[{frameId:0,result:true}],[{frameId:1,documentId:"other",result:true}],null]) {
      chrome.scripting.executeScript = async () => {
        if (!reply) throw Error("Page inaccessible");
        return reply;
      };
      await choose({});
      assert.deepEqual(calls,[{tabId:18,popup:unavailable},{windowId:3}]);
    }
    chrome.scripting.executeScript = probe;
  });

  await t.test("toolbar fallback works if opening the popup is unsupported or denied",async () => {
    calls.length = 0;
    await click(info,{id:18});
    assert.deepEqual(calls,[{target:{tabId:18}},{tabId:18,popup:embedded}]);
    for (const openPopup of [undefined,async () => { throw Error("Not permitted"); }]) {
      chrome.action.openPopup = openPopup;
      await choose({});
      assert.deepEqual(calls,[{target:{tabId:18}},{tabId:18,popup:embedded}]);
    }
  });
});


const both = ["http://*/*","https://*/*"];

function browser(t) {
  const previous = globalThis.chrome;
  t.after(() => {
    if (previous === undefined) delete globalThis.chrome;
    else globalThis.chrome = previous;
  });
  const requested = [], removed = [], grants = new Set(["https://player.example/*"]);
  const scripts = new Map(), events = {};
  const event = name => ({addListener(fn) {
    assert.equal(events[name],undefined, "Only one listener for " + name);
    events[name] = fn;
  }});
  globalThis.chrome = {
    runtime:{onInstalled:event("install"),onStartup:event("startup")},
    contextMenus:{create(){},onClicked:event("clicked")},
    permissions:{
      onAdded:event("added"), onRemoved:event("removed"),
      contains:async spec => spec.origins.every(o => grants.has(o)),
      request:async spec => {
        requested.push(spec);
        for (const o of spec.origins) grants.add(o);
        return true;
      },
      remove:async spec => {
        removed.push(spec);
        for (const o of spec.origins) grants.delete(o);
        return true;
      }
    },
    scripting:{
      getRegisteredContentScripts:async ({ids}) => ids.flatMap(id => scripts.get(id) || []),
      registerContentScripts:async ([script]) => {
        if (scripts.has(script.id)) throw Error("Duplicate script ID");
        scripts.set(script.id,script);
      },
      unregisterContentScripts:async ({ids}) => {
        for (const id of ids) if (!scripts.delete(id)) throw Error("No such script");
      }
    }
  };
  return {grants,scripts,requested,removed,events};
}

test("all-site access requests only HTTP(S) during the click and revokes only the wildcard patterns", async t => {
  const {grants,scripts,requested,removed} = browser(t);
  assert.equal(await hasAllSites(),false);
  const granted = changeAllSites(true);
  assert.deepEqual(requested,[{origins:both}]);
  assert.equal(await granted,true);
  assert.equal(await hasAllSites(),true);
  const [script] = scripts.values();
  assert.deepEqual(script.matches,both);
  assert.deepEqual(script.js,["player.js","detector.js"]);
  assert.equal(script.runAt,"document_idle");
  assert.equal(script.world,"ISOLATED");
  assert.ok(script.allFrames && script.matchOriginAsFallback && script.persistAcrossSessions);
  scripts.set("unrelated",{id:"unrelated"});
  const revoked = changeAllSites(false);
  assert.deepEqual(removed,[{origins:both}]);
  assert.equal(await revoked,true);
  assert.deepEqual([...scripts.keys()],["unrelated"]);
  assert.deepEqual([...grants],["https://player.example/*"]);
});

test("declining a grant or granting only one scheme leaves discovery off", async t => {
  const {grants,scripts} = browser(t);
  chrome.permissions.request = async () => false;
  assert.equal(await changeAllSites(true),false);
  grants.add(both[1]);
  await syncDetector();
  assert.equal(scripts.size,0);
});

test("older chromium retries only an unsupported matchOriginAsFallback option", async t => {
  const {scripts} = browser(t);
  const register = chrome.scripting.registerContentScripts;
  chrome.scripting.registerContentScripts = async ([spec]) => {
    if ("matchOriginAsFallback" in spec) throw TypeError("Unexpected property: matchOriginAsFallback");
    await register([spec]);
  };
  assert.equal(await changeAllSites(true),true);
  const [script] = scripts.values();
  assert.equal(script.matchOriginAsFallback,undefined);
  assert.deepEqual(script.matches,both);
  scripts.clear();
  chrome.scripting.registerContentScripts = async () => { throw Error("Missing file"); };
  await assert.rejects(syncDetector(),/Missing file/);
});

test("worker repairs missing registrations and handles grant changes without a live popup", async t => {
  const {grants,scripts,events} = browser(t);
  await import("../browser/context.mjs?automatic-worker");
  await events.install();
  assert.equal(scripts.size,0);
  for (const o of both) grants.add(o);
  await Promise.all([events.added(),syncDetector()]);
  assert.equal(scripts.size,1);
  scripts.clear();
  await events.startup();
  assert.equal(scripts.size,1);
  grants.delete(both[0]);
  await events.removed();
  assert.equal(scripts.size,0);
});

test("revocation during registration leaves no automatic listener registered", async t => {
  const {grants,scripts} = browser(t);
  const register = chrome.scripting.registerContentScripts;
  chrome.scripting.registerContentScripts = async scripts => {
    grants.delete(both[0]);
    await register(scripts);
  };
  await changeAllSites(true);
  assert.equal(scripts.size,0);
});

test("automatic scans cross frame origins but captions stay pinned to the chosen document and video", async t => {
  const {collectPlayers,playerChoices,playerCommand} = await import("../browser/automatic.mjs");
  const source = file => readFileSync(new URL("../browser/"+file,import.meta.url),"utf8");
  const id = "subloader", getURL = path => "chrome-extension://"+id+"/"+path;
  const popup = {id,url:getURL("popup.html")}, listeners = new Set(), deliveries = [];
  let granted = true, active = 37;
  const docs = [
    {documentId:"top",origin:"https://watch.example",width:1800,paused:true},
    {documentId:"mini",origin:"https://preview.example",width:320},
    {documentId:"host",origin:"https://player.example",width:500},
    {documentId:"movie",origin:"https://player.example",width:1200,url:"about:blank"}
  ];
  for (const [frameId,d] of docs.entries()) {
    const track = {cues:[],addCue(cue){this.cues.push(cue)}};
    class VTTCue {constructor(start,end,text){Object.assign(this,{start,end,text})}}
    d.video = {isConnected:true,paused:!!d.paused,ownerDocument:{defaultView:{VTTCue}},
      getBoundingClientRect:()=>({width:d.width,height:d.width/2}),addTextTrack:()=>track,track};
    const runtime = {id,getURL,onMessage:{addListener:fn=>{d.receive=fn}},sendMessage:async msg=>{
      const sender = {id,tab:{id:37},frameId,documentId:d.documentId,origin:d.origin};
      for (const fn of listeners) fn(structuredClone(msg),sender);
    }};
    d.context = {chrome:{runtime},location:new URL(d.url||d.origin),origin:d.origin,
      document:{querySelectorAll:s=>s==="video"?[d.video]:[]}};
  }
  const prior = globalThis.chrome;
  t.after(()=>{if(prior===undefined) delete globalThis.chrome; else globalThis.chrome=prior});
  globalThis.chrome = {
    permissions:{contains:async()=>granted},
    runtime:{id,onMessage:{addListener:fn=>listeners.add(fn),removeListener:fn=>listeners.delete(fn)}},
    scripting:{executeScript:async ({files,target})=>{
      assert.deepEqual(target,{tabId:37,allFrames:true});
      for (const d of docs) for (const file of files) runInNewContext(source(file),d.context);
    }},
    tabs:{query:async()=>[{id:active}],sendMessage:async (tabId,msg,target)=>{
      assert.equal(tabId,37);
      const recipients = docs.filter(d=>!target || target.documentId===d.documentId);
      if (!recipients.length) throw Error("No matching document");
      let reply;
      for (const d of recipients) {
        if (msg.options?.sources) deliveries.push(d.documentId);
        d.receive(structuredClone(msg),popup,result=>{reply??=structuredClone(result)});
      }
      return reply;
    }}
  };

  const choices = playerChoices(await collectPlayers(37,true));
  assert.equal(listeners.size,0);
  assert.deepEqual(choices.map(c=>c.doc.documentId),["movie","host","mini","top"]);
  const apply = () => playerCommand(choices[0],"apply",{sources:[[[10,1000,"Hello"]]]});
  await apply();
  assert.deepEqual(deliveries,["movie"]);
  assert.deepEqual(docs.map(d=>d.video.track.cues.length),[0,0,0,1]);
  assert.match(docs[3].video.track.cues[0].text,/Hello/);

  granted=false;
  await assert.rejects(collectPlayers(37),/permission/i);
  await assert.rejects(apply(),/permission/i);
  granted=true;
  active=48;
  await assert.rejects(apply(),/tab changed/i);
  active=37;
  assert.deepEqual(deliveries,["movie"]);

  // Same index after a DOM replacement, then same frame ID after a navigation.
  const movie=docs[3];
  movie.video={...movie.video,addTextTrack:()=>assert.fail("captioned replacement video")};
  await assert.rejects(apply(),/video changed/i);
  deliveries.length=0;
  movie.documentId="replacement";
  await assert.rejects(apply(),/document changed/i);
  assert.deepEqual(deliveries,[]);
});

test("popup asks once, discovers delayed playback, reopens on the active session and turns off", async t => {
  const controls = popupElements(t,false);
  const {scripts,requested,removed} = browser(t);
  const listeners = new Set(), calls = [];
  const host = "https://movie.example", tabId = 9;
  const sender = {id:"test",tab:{id:tabId},origin:host,frameId:12,documentId:"film"};
  let playing = false, session = false;
  function info() {
    return {origin:host,metrics:[{playing,area:800000}],ids:[51],
      videos:["Video 1 · Playing"],active:session?0:-1,count:session?1:0,delay:0,hidden:false};
  }
  chrome.runtime.id = "test";
  chrome.runtime.onMessage = {addListener:f=>listeners.add(f),removeListener:f=>listeners.delete(f)};
  chrome.permissions.getAll = async()=>({origins:[]});
  chrome.scripting.executeScript = async ({files}) => {
    if (files) return [];
    return [{frameId:0,documentId:"top",result:{embeds:[],videos:[],count:0,origin:"https://watch.example"}}];
  };
  chrome.tabs = {
    query:async()=>[{id:tabId}],
    sendMessage:async(id,msg,scope)=>{
      calls.push({id,msg,scope});
      if (msg.kind==="subloader:scan") {
        if (playing) for (const receive of listeners) {
          const report={kind:"subloader:videos",id:msg.id,info:info()};
          receive(report,{...sender,tab:{id:30},documentId:"different-tab"});
          receive({...report,id:"expired"},{...sender,documentId:"old-scan"});
          receive(report,{...sender,id:"other-extension",documentId:"spoof"});
          receive(report,sender);
        }
        return true;
      }
      if (msg.command==="apply") {
        session=true;
        return {message:"Loaded"};
      }
      return info();
    }
  };
  const waitUntil = async condition => {
    const start=Date.now();
    while (!condition()) {
      if (Date.now()-start>5000) throw Error("Popup timed out: "+controls.status.textContent);
      await new Promise(resolve=>setTimeout(resolve,20));
    }
  };
  await import("../browser/popup.mjs?first-open");
  await waitUntil(()=>controls.automatic.disabled===false);
  assert.equal(controls.allOffer.hidden,false);
  assert.equal(controls.sites.hidden,true);
  assert.equal(requested.length,0);
  await controls.enableAll.onclick();
  assert.equal(requested.length,1);
  assert.equal(controls.allActive.hidden,false);
  assert.equal(scripts.size,1);
  assert.equal(controls.controls.hidden,true);
  playing=true;
  await waitUntil(()=>controls.controls.hidden===false);
  assert.equal(controls.video.options.length,1);
  assert.match(controls.recipient.textContent,/movie\.example/);
  const bytes=readFileSync(new URL("../docs/samples/morning.de.srt",import.meta.url));
  controls.first.files=[{size:bytes.length,arrayBuffer:async()=>bytes}];
  controls.first.onchange();
  await controls.apply.onclick();
  const added=calls.find(c=>c.msg.command==="apply");
  assert.deepEqual(added.scope,{documentId:"film"});
  assert.equal(added.msg.options.videoId,51);
  assert.equal(controls.session.hidden,false);
  const file=(name,ms)=>{
    const data=new TextEncoder().encode([1,2].map(n=>n+"\n00:00:0"+(3*n)+",000 --> 00:00:0"+(3*n+1)+","+ms+"\ntext").join("\n\n"));
    return {name,size:data.length,arrayBuffer:async()=>data.buffer};
  };
  const loadPair=()=>{
    controls.first.files=[file("show.de.srt","400")];
    controls.second.files=[file("show.ar.srt","100")];
    controls.first.onchange();
    controls.second.onchange();
  };
  function loadedEnds(){
    const latest=calls.filter(c=>c.msg.command==="apply").at(-1);
    return latest.msg.options.sources.map(track=>track.map(c=>c[1]));
  }
  loadPair();
  assert.equal(controls.keepBottom.checked,true);
  controls.quickMode.value="auto";
  controls.quickEndings.checked=true;
  await controls.apply.onclick();
  assert.deepEqual(loadedEnds(),[[4100,7100],[4100,7100]]);
  assert.match(controls.status.textContent,/2 recurring endings matched/);
  loadPair();
  controls.keepBottom.checked=false;
  controls.keepTop.checked=true;
  controls.keepTop.onchange();
  await controls.apply.onclick();
  assert.deepEqual(loadedEnds(),[[4400,7400],[4400,7400]]);
  for(const manual of [true,false]){
    loadPair();
    controls.quickMode.value=manual?"combined":"auto";
    controls.quickEndings.checked=manual;
    await controls.apply.onclick();
    assert.deepEqual(loadedEnds(),[[4400,7400],[4100,7100]]);
  }
  controls.second.files=[];
  controls.first.files=[];
  await import("../browser/popup.mjs?second-open");
  await waitUntil(()=>controls.automatic.disabled===false);
  assert.equal(requested.length,1);
  assert.equal(controls.session.hidden,false);
  assert.equal(controls.allOffer.hidden,true);
  await controls.disableAll.onclick();
  assert.deepEqual(removed,[{origins:both}]);
  assert.equal(scripts.size,0);
  assert.equal(controls.allOff.hidden,false);
  assert.equal(controls.controls.hidden,true);
  assert.equal(listeners.size,0);
});

test("the detector finds a visible shadow player and skips hidden, offscreen and opaque videos", () => {
  const hidden = video(), offscreen = video(), movie = video();
  hidden.checkVisibility = () => false;
  offscreen.getBoundingClientRect = () => ({left:-900,width:800,height:450});
  const host = {shadowRoot:page([movie])};
  const document = {querySelectorAll:s => s === "video" ? [hidden,offscreen] : [host],fullscreenElement:host};
  const context = {document,location:new URL("about:srcdoc"),origin:playerOrigin};
  const inspect = runInNewContext("(" + player.toString() + ")",context);
  const info = inspect("auto-inspect");
  assert.equal(info.videos.length,1);
  assert.equal(info.metrics[0].fullscreen,true);
  assert.equal(info.metrics[0].area,800*450);
  assert.equal(inspect("auto-inspect").ids[0],info.ids[0]);
  context.origin = "null";
  assert.equal(inspect("auto-inspect"),null);
});

test("an existing tab with no listener can still detect and target one document", async t => {
  const {collectPlayers,playerChoices,playerCommand} = await import("../browser/automatic.mjs");
  const prior = globalThis.chrome;
  t.after(()=>{if(prior===undefined) delete globalThis.chrome; else globalThis.chrome=prior});
  const movie = video(), inspect = isolatedPlayer(page([movie]));
  const targets = [];
  globalThis.chrome = {
    permissions:{contains:async()=>true},
    runtime:{onMessage:{addListener(){},removeListener(){}}},
    tabs:{query:async()=>[{id:28}],sendMessage:async()=>{throw Error("No receiving end")}},
    scripting:{executeScript:async ({files,func,target,args})=>{
      if (files) throw Error("Listener unavailable");
      assert.equal(func,player);
      targets.push([args[0],target]);
      return [{frameId:2,documentId:"film",result:inspect(...args)}];
    }}
  };
  const [choice] = playerChoices(await collectPlayers(28,true));
  assert.equal(choice.doc.origin,playerOrigin);
  await playerCommand(choice,"apply",{sources:[sample("ar")]});
  assert.deepEqual(targets,[
    ["auto-inspect",{tabId:28,allFrames:true}],
    ["apply",{tabId:28,documentIds:["film"]}]
  ]);
  assert.equal(movie.track.cues.length,2);
});

test("linked tracks remain local until Add, and popup saves style without retaining files or page data", async t=>{
  const controls = popupElements(t,false);
  const {initControls} = await import("../browser/controls.mjs");
  const metadata = [], saved = {};
  const root = {
    name:"SubLoader",queryPermission:async()=>"granted",
    async *values() {
      for (const [file,lang] of [["Overnight.S01E01.de.srt","de"],["Overnight.S01E01.ar.srt","ar"],["Overnight.S01E02.ar.srt","ar"]]) {
        yield {kind:"file",name:file,async getFile() {
          metadata.push(file);
          const data = readFileSync(new URL("../docs/samples/morning."+lang+".srt",import.meta.url));
          return {name:file,size:data.length,arrayBuffer:async()=>data};
        }};
      }
    }
  };
  const entry = {id:"folder",handle:root};
  const db = {close(){},transaction(){
    const tx={objectStore:()=>({getAll:()=>({result:[entry]}),get:()=>({result:entry})})};
    queueMicrotask(()=>tx.oncomplete());
    return tx;
  }};
  const original=globalThis.indexedDB;
  globalThis.indexedDB={open(){const req={result:db};queueMicrotask(()=>req.onsuccess());return req}};
  t.after(()=>{if(original===undefined)delete globalThis.indexedDB;else globalThis.indexedDB=original});
  globalThis.chrome={storage:{local:{get:async()=>saved,set:async values=>Object.assign(saved,values)}}};
  const tools=initControls({stopPolling(){},ready(){},run:(cmd,value)=>tools.save(value)});
  await tools.configured;
  tools.update(null,0);
  tools.discover({title:"Overnight - Streaming",url:"https://site.test/watch/tv/224377/1/1?ticket=private"});
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(controls.suggest0.options.length,3,controls.matchStatus.textContent);
  for (const [select,lang] of [[controls.suggest0,"DE"],[controls.suggest1,"AR"]]) {
    select.selectedIndex = select.options.findIndex(o=>o.text.startsWith(lang));
    assert.ok(select.selectedIndex>0);
    select.onchange();
  }
  assert.deepEqual(metadata,[]);
  const tracks=await tools.tracks();
  assert.deepEqual(tracks.map(track=>track.cues),[sample("de"),sample("ar")]);
  assert.equal(metadata.length,2);
  controls.size1.value=35;
  controls.color1.value="#abcdef";
  await controls.saveStyle.onclick();
  assert.equal(saved.playbackPrefs.size1,35);
  assert.equal(saved.playbackPrefs.color1,"#abcdef");
  assert.doesNotMatch(JSON.stringify(saved),/Overnight|private|site.test|Morgen/);
  tools.clearFiles();
  assert.ok(!tools.has(0) && !tools.has(1));
});

test("the popup passes only the selected lines to the matching tab and keeps SRT markup intact", async t=>{
  const controls=popupElements(t,false);
  const old=globalThis.BroadcastChannel;
  t.after(()=>{globalThis.BroadcastChannel=old});
  let posted, url, activated, channel;
  globalThis.BroadcastChannel=class {
    constructor(key){this.name=key;channel=this;}
    postMessage(data){posted=data;queueMicrotask(()=>this.onmessage({data:"received"}));}
    close(){this.closed=true;}
  };
  globalThis.chrome={
    runtime:{getURL:name=>"chrome-extension://abc/"+name},
    tabs:{create:async request=>{
      url=request.url;
      if (request.active===false) queueMicrotask(()=>channel.onmessage({data:"ready"}));
      return {id:27};
    },update:async(id,options)=>{activated=[id,options]}}
  };
  const {initControls}=await import("../browser/controls.mjs");
  let reference;
  const tools=initControls({stopPolling(){},ready(){},run(){},getReference:()=>reference});
  await tools.configured;
  await controls.sync.onclick();
  assert.equal(url,"chrome-extension://abc/sync.html");
  const sampleFile=text=>{
    const data=new TextEncoder().encode("1\n00:00:01,100 --> 00:00:02,300\n"+text);
    return {name:"private-label.srt",size:data.byteLength,arrayBuffer:async()=>data.buffer};
  };
  controls.first.files=[sampleFile("<i>Schön!</i>")];
  controls.second.files=[sampleFile("جميل!")];
  await controls.sync.onclick();
  assert.deepEqual(posted,[[[1100,2300,"<i>Schön!</i>"]],[[1100,2300,"جميل!"]]]);
  assert.ok(channel.closed);
  assert.match(url,/^chrome-extension:\/\/abc\/sync\.html#[\da-f-]{36}$/);
  assert.deepEqual(activated,[27,{active:true}]);
  assert.equal((await tools.tracks())[0].cues[0][2],"Schön!");
  const pair=posted;
  for(reference of [0,1]){
    await controls.sync.onclick();
    assert.deepEqual(posted,{pair,reference});
  }
});
