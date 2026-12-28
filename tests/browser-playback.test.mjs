import {test} from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

function events() {
  const handlers = new Map();
  return {
    handlers,addEventListener:(key,handler)=>handlers.set(key,handler),
    removeEventListener:(key,handler)=>{ if (handlers.get(key)===handler) handlers.delete(key); },
    emit:(key,event)=>handlers.get(key)?.(event)
  };
}
const dialogue = [
  [[1000,2000,"Eins"],[5000,6900,"Zwei"],[8000,9600,"Drei"]],
  [[1200,2400,"واحد"],[4900,6300,"اثنان"]]
];
function fixture(settings={},sources=dialogue) {
  const store = {}, display = {};
  const track = {cues:[],addCue(c){this.cues.push(c)},removeCue(c){this.cues.splice(this.cues.indexOf(c),1)}};
  class VTTCue {constructor(startTime,endTime,text){Object.assign(this,{startTime,endTime,text})}}
  const doc = {...events(),defaultView:{VTTCue},querySelectorAll:s=>s==="video"?[video]:[]};
  const video = {...events(),ownerDocument:doc,isConnected:true,addTextTrack:()=>track,currentTime:1.5,
    getBoundingClientRect:()=>({width:720,height:405}),paused:true,playbackRate:1,
    seekable:{length:1,start:()=>0,end:()=>12},
    pause(){this.paused=true;this.emit("pause");}, play(){this.paused=false;this.emit("play");return Promise.resolve()}
  };
  const ctx = {document:doc,location:new URL("https://player.test/play"),
    chrome:{storage:{local:{set:async values=>Object.assign(store,values),get:async()=>store}}},
    __subloaderOverlay:(target,callbacks)=>{
      assert.equal(target,video);
      display.callbacks = callbacks;
      callbacks.fallback(false);
      return {update(view){display.view=view},destroy(){display.destroyed=true}};
    }
  };
  for (const name of ["preferences","playback","player"]) {
    runInNewContext(readFileSync(new URL("../browser/"+name+".js",import.meta.url),"utf8"),ctx);
  }
  const run = ctx.__subloaderPlayer;
  const inspect = ()=>run("inspect");
  inspect();
  const result = run("apply",{index:0,sources,settings});
  assert.ok(result.message,result.error);
  function time(t) {video.currentTime=t;video.emit("timeupdate");}
  return {run,inspect,doc,video,track,display,store,time,prefs:ctx.__subloaderPreferences};
}

test("independent timing, combined nudges, swap, reset and transactional failures",()=>{
  const {run,inspect,display,track}=fixture();
  assert.deepEqual([...display.view.lines],["Eins","واحد"]);
  assert.equal(track.mode,"hidden");
  run("adjust",{value:{index:1,delta:500}});
  assert.deepEqual([...display.view.lines],["Eins",""]);
  run("adjust",{value:{index:2,delta:-250}});
  assert.deepEqual([...inspect().delays],[-250,250]);
  run("swap");
  assert.deepEqual([...inspect().delays],[250,-250]);
  assert.deepEqual([...display.view.lines],["واحد","Eins"]);
  assert.ok(run("adjust",{value:{index:1,delta:-60000}}).error);
  assert.deepEqual([...inspect().delays],[250,-250]);
  assert.ok(run("timing",{delays:[-60000,-60000]}).error);
  assert.deepEqual([...display.view.lines],["واحد","Eins"]);
  run("timing",{delays:[0,0]});
  assert.deepEqual([...inspect().delays],[0,0]);
});

test("replay and loop follow the first track including its offset and stop safely",()=>{
  const {video,run,time,inspect}=fixture();
  run("adjust",{value:{index:0,delta:250}});
  run("replay");
  assert.equal(video.currentTime,1);
  assert.equal(video.paused,false);
  time(1.7);
  run("next");
  assert.equal(video.currentTime,5.25);
  time(5.7);
  run("prev");
  assert.equal(video.currentTime,1.25);
  time(5.7);
  run("loop");
  assert.ok(inspect().loop);
  time(7.16);
  assert.equal(video.currentTime,5.25);
  run("loop");
  assert.equal(inspect().loop,false);
  video.seekable.length=0;
  assert.match(run("replay").error,/seekable/);
});

test("learning mode, hover ownership, user preferences and native fallback",async()=>{
  const {video,run,display,track,inspect,store,prefs,doc}=fixture({pause:true,learn:true});
  const actions=display.callbacks;
  assert.ok(track.cues.every(c=>!c.text.includes("واحد")));
  actions.hover(true);
  actions.hover(false);
  assert.ok(video.paused);
  video.play();
  actions.hover(true);
  assert.ok(video.paused);
  actions.hover(false);
  assert.ok(!video.paused);
  actions.action("settings",{color1:"#22aadd",x:61,y:82,size1:33,privateFile:"hidden",font0:"url(example)"});
  assert.equal((await prefs.load()).x,61);
  assert.equal(store.playbackPrefs.size1,33);
  assert.equal(store.playbackPrefs.font0,"system-ui");
  assert.ok(!("privateFile" in store.playbackPrefs));
  actions.fallback(true);
  assert.equal(track.mode,"showing");
  assert.ok(inspect().native);
  actions.fallback(false);
  assert.equal(track.mode,"hidden");
  run("settings",{value:{native:true,learn:false}});
  assert.equal(track.mode,"showing");
  assert.ok(track.cues.some(c=>c.text.includes("واحد")));
  run("remove");
  assert.ok(display.destroyed);
  assert.equal(doc.handlers.size+video.handlers.size,0);
  assert.equal(track.cues.length,0);
  assert.equal(track.mode,"disabled");
});

test("skips only opted-in gaps or music without jumping over the other language",()=>{
  const {run,video,time}=fixture({},[
    [[50,1500,"[Music]"],[1500,2500,"♪"],[7500,9000,"Hello"]],
    [[1100,1800,"فقط"]]
  ]);
  video.play();
  time(.5);
  assert.equal(video.currentTime,.5);
  run("settings",{value:{skipMusic:true,skipSilence:true}});
  time(.5);
  assert.equal(video.currentTime,1.1);
  time(1.6);
  assert.equal(video.currentTime,1.6);
  time(1.9);
  assert.equal(video.currentTime,2.5);
  time(2.6);
  assert.equal(video.currentTime,7.2);
  time(10);
  assert.equal(video.currentTime,10);
});

test("shortcuts ignore typing, synthetic events and disabled preferences",()=>{
  const {doc,run,inspect}=fixture();
  const key=(extra={})=>doc.emit("keydown",{isTrusted:true,key:"h",altKey:true,preventDefault(){},stopPropagation(){},...extra});
  key({target:{isContentEditable:true}});
  key({target:{closest:()=>true}});
  key({isTrusted:false});
  assert.equal(inspect().delay,0);
  key();
  assert.equal(inspect().delay,250);
  run("settings",{value:{shortcuts:false}});
  key();
  assert.equal(inspect().delay,250);
});
