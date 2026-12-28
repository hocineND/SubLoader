import {test} from "node:test";
import assert from "node:assert/strict";
import {spawnSync} from "node:child_process";
import {mkdtempSync,readFileSync,rmSync,statSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {isAbsolute,join} from "node:path";
import {pathToFileURL} from "node:url";

function browserPath() {
  const override = process.env.SUBLOADER_BROWSER_BIN;
  const installed = path => statSync(path,{throwIfNoEntry:false})?.isFile();
  if (override) {
    assert.ok(isAbsolute(override),"SUBLOADER_BROWSER_BIN must be an absolute executable path.");
    return installed(override) ? override : undefined;
  }
  if (process.platform !== "win32" || process.env.GITHUB_ACTIONS !== "true") return;
  return [process.env["ProgramFiles(x86)"],process.env.ProgramFiles,process.env.LOCALAPPDATA]
    .filter(Boolean).map(base => join(base,"Microsoft","Edge","Application","msedge.exe"))
    .find(installed);
}

// Runs synchronously in a local document. With no media source the paused
// video stays at 0, so a quarter-second shift changes which lines are visible.
function smoke() {
  const result = document.getElementById("result");
  function check(condition,message) {
    if (!condition) throw Error(message);
  }
  function run(command,options) {
    const reply = globalThis.__subloaderPlayer(command,options);
    check(reply && !reply.error,command + ": " + reply?.error);
    return reply;
  }
  try {
    const video = document.querySelector("video");
    check(video instanceof HTMLVideoElement && video.paused && video.currentTime === 0,"Media clock");
    check(globalThis.__subloaderPlayer("auto-inspect") === null,"Local documents must not auto-attach");
    check(run("inspect").videos.length === 1,"Visible player");

    // Keep a test reference to the real, still closed, shadow tree.
    let root;
    const attach = Element.prototype.attachShadow;
    try {
      Element.prototype.attachShadow = function(options) {
        root = attach.call(this,options);
        return root;
      };
      run("apply",{index:0,sources:[[[0,2000,"Hallo"]],[[0,2000,"مرحبا"]]]});
    } finally {
      Element.prototype.attachShadow = attach;
    }

    const track = video.textTracks[0];
    check(track?.mode === "hidden" && track.cues.length === 1,"Hidden native track");
    const cue = track.cues[0];
    check(cue instanceof VTTCue && cue.startTime === 0 && cue.endTime === 2,"Native VTTCue");
    check(cue.text.includes("Hallo") && cue.text.includes("مرحبا"),"Bilingual cue");
    check(root?.mode === "closed" && root.host.isConnected && !root.host.hidden,"Overlay attachment");
    const lines = root.querySelectorAll(".line");
    check(lines[0].textContent === "Hallo" && lines[1].textContent === "مرحبا","Overlay text");
    check(lines[0].getBoundingClientRect().width > 0,"Overlay layout");

    run("toggle");
    check(track.mode === "disabled" && lines[0].hidden && lines[1].hidden,"Hide both lines");
    run("toggle");
    run("swap");
    check(lines[0].textContent === "مرحبا" && lines[1].textContent === "Hallo","Swap languages");
    run("adjust",{value:{index:0,delta:250}});
    check(lines[0].hidden && !lines[1].hidden && lines[1].textContent === "Hallo","Individual delay");
    check(track.cues.length === 3 && track.cues[1].startTime === 0.25,"Native cue re-timing");

    video.hidden = true;
    window.dispatchEvent(new Event("resize"));
    check(root.host.hidden && track.mode === "showing","Native fallback");
    video.hidden = false;
    window.dispatchEvent(new Event("resize"));
    check(!root.host.hidden && track.mode === "hidden","Overlay recovery");
    run("remove");
    check(!root.host.isConnected && track.mode === "disabled" && run("inspect").count === 0,"Cleanup");
    track.mode = "hidden"; // Disabled text tracks may expose a null cues list.
    check(track.cues.length === 0,"Remove all native cues");
    result.textContent = "PASS";
  } catch (error) {
    result.textContent = "FAIL " + error.message;
  }
}

test("Edge DOM smoke: local video, bilingual overlay and native TextTrack lifecycle",t => {
  const browser = browserPath();
  if (!browser) return t.skip("Requires Edge on Windows Actions or SUBLOADER_BROWSER_BIN.");
  const dir = mkdtempSync(join(tmpdir(),"subloader-dom-"));
  t.after(() => rmSync(dir,{recursive:true,force:true,maxRetries:5,retryDelay:150}));
  const scripts = ["preferences","overlay","playback","player"].map(name =>
    readFileSync(new URL("../browser/" + name + ".js",import.meta.url),"utf8"));
  const page = join(dir,"smoke.html");
  writeFileSync(page,`<!doctype html><meta charset="utf-8">
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'">
    <video width="640" height="360" preload="none"></video>
    <output id="result">NOT RUN</output>
    <script>${scripts.join("\n;\n")}\n;(${smoke})();</script>`);
  const run = spawnSync(browser,[
    "--headless","--dump-dom","--no-first-run","--no-default-browser-check",
    "--disable-background-networking","--disable-sync","--disable-component-update",
    "--host-resolver-rules=MAP * ~NOTFOUND","--user-data-dir=" + join(dir,"profile"),
    pathToFileURL(page).href
  ],{encoding:"utf8",timeout:30000,killSignal:"SIGKILL",maxBuffer:2*1024*1024,windowsHide:true});
  if (run.error) throw run.error;
  assert.equal(run.status,0,run.stderr.slice(-1500));
  const result = run.stdout.match(/<output id="result">([^<]*)<\/output>/)?.[1];
  assert.equal(result,"PASS",result || "No DOM result. " + run.stderr.slice(-1500));
});
