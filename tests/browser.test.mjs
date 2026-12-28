import {test} from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";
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

function popupElements(t) {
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
    scripting:{executeScript: async ({target,func,args}) => {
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
    if (args[0]==="apply" || args[0]==="timing") {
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
    scripting:{executeScript:async ({target,func,args})=>{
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
