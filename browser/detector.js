// Isolated listener in each permitted document. Nothing runs on the page
// between popup requests. Re-injecting on an already-open tab is harmless.
(() => {
  if (globalThis.__subloaderListener) return;
  const popup = chrome.runtime.getURL("popup.html");
  const commands = new Set(["apply", "auto-inspect", "toggle", "swap", "timing", "remove",
    "settings", "adjust", "prev", "next", "replay", "loop"]);
  const receive = (msg, sender, reply) => {
    if (sender.id !== chrome.runtime.id || sender.url?.split(/[?#]/)[0] !== popup) return;
    if (msg?.kind === "subloader:scan" && typeof msg.id === "string") {
      // A tabs.sendMessage broadcast can only resolve once. Return every
      // candidate independently, with the browser supplying its document ID.
      const info = globalThis.__subloaderPlayer("auto-inspect");
      if (info && (info.videos.length || info.count)) {
        chrome.runtime.sendMessage({kind:"subloader:videos",id:msg.id,info}).catch(()=>{});
      }
      reply(true);
    } else if (msg?.kind === "subloader:command" && commands.has(msg.command)) {
      reply(globalThis.__subloaderPlayer(msg.command,{...msg.options,auto:true}));
    }
  };
  chrome.runtime.onMessage.addListener(receive);
  globalThis.__subloaderListener = receive;
})();
