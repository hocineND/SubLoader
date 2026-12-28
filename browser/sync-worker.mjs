import {preview} from './smart-sync.mjs';
self.onmessage=async({data})=>{
  try { self.postMessage({result:await preview(data)}); }
  catch(e) { self.postMessage({error:e.message}); }
};
