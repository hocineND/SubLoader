import assert from "node:assert/strict";
import {test} from "node:test";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const source = readFileSync(new URL("../browser/overlay.js",import.meta.url),"utf8");

// Model just the DOM and browser events the isolated overlay consumes.
class Node {
  constructor(tag) {
    this.tag = tag;
    this.children = [];
    this.style = {setProperty(k,v){this[k] = v;}};
    this.attrs = {};
    this.classList = {toggle(){},add(){},remove(){}};
    this.events = new Map();
    this.offsetWidth = 250;
    this.offsetHeight = 75;
    this.isConnected = true;
  }
  append(node) {
    node.remove();
    this.children.push(node);
    node.parentNode = this;
    node.isConnected = true;
  }
  remove() {
    if (this.parentNode) this.parentNode.children = this.parentNode.children.filter(c => c !== this);
    this.parentNode = null;
    this.isConnected = false;
  }
  attachShadow(options) {
    assert.equal(options.mode,"closed");
    return this.tree = new Node("shadow");
  }
  all() { return [this,...this.children.flatMap(n => n.all())]; }
  contains(node) { return this.all().includes(node); }
  setAttribute(k,v) { this.attrs[k] = v; }
  addEventListener(type,fn) { this.events.set(type,fn); }
  removeEventListener(type,fn) {
    assert.equal(this.events.get(type),fn);
    this.events.delete(type);
  }
  emit(type,extra = {}) {
    return this.events.get(type)?.({type,isTrusted:true,pointerType:"mouse",pointerId:8,
      preventDefault(){},stopPropagation(){},...extra});
  }
  matches() { return false; }
  setPointerCapture(id) { this.captured = id; }
}
function setup() {
  const calls = [], writes = [], doc = new Node("doc"), win = new Node("window");
  const documentElement = doc.documentElement = new Node("html");
  const video = new Node("video");
  documentElement.append(video);
  doc.createElement = tag => new Node(tag);
  doc.defaultView = win;
  win.navigator = {clipboard:{writeText:async value => writes.push(value)}};
  win.ResizeObserver = class {observe() {} disconnect() { win.stopped = true; }};
  win.setInterval = fn => { win.tick = fn; return 8; };
  win.clearInterval = id => { assert.equal(id,8); delete win.tick; };
  win.clearTimeout = win.setTimeout = () => {};
  video.ownerDocument = doc;
  video.getRootNode = () => doc;
  video.getBoundingClientRect = () => ({left:70,top:25,width:1200,height:720});
  const ctx = {};
  runInNewContext(source,ctx);
  runInNewContext(source,ctx);
  const api = ctx.__subloaderOverlay(video,{
    fallback:v => calls.push(["fallback",v]),
    hover:v => calls.push(["hover",v]),
    action:(name,value) => calls.push(value === undefined ? [name] : [name,{...value}])
  });
  const view = {lines:["<b>hello</b>","مرحبا"],hidden:false,count:2,loop:false,delays:[0,250],
    settings:{learn:true,x:50,y:80,font0:"system-ui",font1:"Tahoma",bg0:50,bg1:60,
      size0:30,size1:26,color0:"#fff",color1:"#ffdf9a"}};
  api.update(view);
  const host = documentElement.children.find(node => node.tree);
  const all = host.tree.all();
  const button = name => all.find(n => n.title === name);
  return {api,view,doc,win,host,video,calls,writes,button,
    lines:all.filter(n => n.className === "line"),captions:all.find(n => n.className === "captions")};
}

test("video overlay renders selectable plain text, masks translations and copies only visible lines",async () => {
  const {api,view,lines,captions,calls,writes,button} = setup();
  assert.equal(lines[0].textContent,"<b>hello</b>");
  assert.equal(lines[0].children.length,0);
  assert.equal(lines[1].dir,"auto");
  assert.equal(lines[1].hidden,true);
  assert.equal(lines[1].textContent,"");
  assert.equal(lines[1].style.fontFamily,"Tahoma");
  assert.equal(lines[1].style.fontSize,"26px");
  await button("Copy visible subtitles").emit("click");
  assert.deepEqual(writes,["<b>hello</b>"]);
  captions.emit("pointerenter");
  assert.equal(lines[1].textContent,"مرحبا");
  captions.emit("pointerleave");
  assert.deepEqual(calls.slice(1),[["hover",true],["hover",false]]);
  api.update({...view,lines:["","مرحبا"]});
  assert.equal(captions.hidden,false);
  assert.equal(lines[1].hidden,true);
  button("Reveal translation").emit("click");
  assert.equal(lines[1].hidden,false);
  api.update({...view,lines:["","التالي"]});
  assert.equal(lines[1].hidden,true);
  api.update({...view,hidden:true});
  assert.equal(captions.hidden,true);
  api.destroy();
});

test("trusted menu controls and dragging send only the selected actions",() => {
  const {api,button,calls,captions} = setup();
  button("SubLoader controls").emit("click");
  button("Replay line").emit("click",{isTrusted:false});
  button("Next line").emit("click");
  button("Second earlier").emit("click");
  button("Both later").emit("click");
  button("Pause on hover").emit("click");
  const grip = button("Drag subtitles or use arrow keys");
  grip.emit("pointerdown",{button:0,clientX:300,clientY:300});
  grip.emit("pointermove",{clientX:420,clientY:228});
  assert.equal(captions.style.left,"60%");
  assert.equal(captions.style.top,"70%");
  grip.emit("pointerup");
  assert.deepEqual(calls,[["fallback",false],["next"],["adjust",{index:1,delta:-250}],
    ["adjust",{index:2,delta:250}],["settings",{pause:true}],["settings",{x:60,y:70}]]);
  api.destroy();
});

test("fullscreen follows its container, native video and PiP trigger fallback, destroy removes listeners",() => {
  const {doc,win,host,video,api,calls} = setup();
  assert.equal(host.style["--sl-top"],"25px");
  const player = new Node("section");
  player.append(video);
  doc.fullscreenElement = player;
  doc.emit("fullscreenchange");
  assert.equal(host.parentNode,player);
  doc.fullscreenElement = video;
  doc.emit("fullscreenchange");
  assert.equal(host.hidden,true);
  doc.fullscreenElement = null;
  doc.emit("fullscreenchange");
  assert.equal(host.parentNode,doc.documentElement);
  assert.equal(host.hidden,false);
  doc.pictureInPictureElement = video;
  video.emit("enterpictureinpicture");
  win.tick();
  doc.pictureInPictureElement = null;
  video.emit("leavepictureinpicture");
  video.remove();
  win.tick();
  assert.deepEqual(calls,[false,true,false,true,false,true].map(value => ["fallback",value]));
  api.destroy();
  api.destroy();
  assert.equal(host.isConnected,false);
  assert.equal(win.stopped,true);
  assert.equal(win.tick,undefined);
  for (const target of [doc,video,win]) assert.equal(target.events.size,0);
});
