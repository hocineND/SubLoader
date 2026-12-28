// Also loaded as a classic script in a selected video's isolated world.
globalThis.__subloaderPreferences = (() => {
  const fonts = ["system-ui","Arial","Tahoma","Verdana","Georgia","Segoe UI","Times New Roman","monospace"];
  const defaults = {
    x:50,y:83,font0:"system-ui",font1:"Tahoma",size0:30,size1:26,
    color0:"#ffffff",color1:"#ffdf9a",bg0:65,bg1:65,
    learn:false,pause:false,skipSilence:false,skipMusic:false,shortcuts:true,native:false
  };
  function clean(input) {
    const out = {...defaults};
    for (const [key,base] of Object.entries(defaults)) {
      const value = input?.[key];
      if (typeof value !== typeof base) continue;
      if (typeof base === "boolean") out[key] = value;
      else if (key.startsWith("color")) {
        if (/^#[0-9a-f]{6}$/i.test(value)) out[key] = value;
      } else if (key.startsWith("font")) {
        if (fonts.includes(value)) out[key] = value;
      } else if (Number.isFinite(value)) {
        const [low,high] = key.startsWith("size") ? [14,64] : [0,100];
        out[key] = Math.min(high,Math.max(low,Math.round(value)));
      }
    }
    return out;
  }
  async function load() {
    const data = await globalThis.chrome?.storage?.local?.get("playbackPrefs");
    return clean(data?.playbackPrefs);
  }
  async function save(settings) {
    await globalThis.chrome?.storage?.local?.set({playbackPrefs:clean(settings)});
  }
  return {fonts,clean,load,save};
})();
void 0; // No function or controller object is returned to executeScript.
