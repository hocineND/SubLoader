import {fit,checkTrack} from './time-fit.mjs';
import {lexicalPins,vectorPins} from './lexical.mjs';

export const MODEL='qwen3-embedding:0.6b';
const origin='http://127.0.0.1:11434';
const maxBytes=2*1024*1024;
const permission={origins:['http://127.0.0.1/*']};

// Called on a checkbox gesture only. Existing access to a video site never
// implies consent to send dialogue to the local embedding model.
export async function grantLocal(box,status){
  if(!box.checked)return;
  try {
    if(await chrome.permissions.request(permission))return;
  } catch { /* same guidance as a declined request */ }
  box.checked=false;
  status.textContent='Local access declined. Timing and dictionary matching are still available.';
}

async function request(path,body,deadline) {
  const controller=new AbortController();
  const remaining=deadline-Date.now();
  if(remaining<=0)throw Error('Local Qwen3 timed out. Pin lines to continue.');
  const timer=setTimeout(()=>controller.abort(),Math.min(remaining,path==='show'?12000:90000));
  try{
    const response=await fetch(origin+'/api/'+path,{method:'POST',redirect:'error',credentials:'omit',
      cache:'no-store',signal:controller.signal,headers:{'Content-Type':'application/json'},
      body:JSON.stringify({model:MODEL,...body})});
    if(!response.ok)throw Error('http');
    const reader=response.body.getReader();
    const decoder=new TextDecoder();
    let bytes=0,text='';
    for(;;){
      const {value,done}=await reader.read();
      if(done)break;
      bytes+=value.byteLength;
      if(bytes>maxBytes){controller.abort();throw Error('limit');}
      text+=decoder.decode(value,{stream:true});
    }
    const data=JSON.parse(text+decoder.decode());
    if(!data || data.error || [data,data.details,data.model_info].some(item=>item?.remote_host || item?.remote_model))
      throw Error('Expected local model.');
    return data;
  }catch{
    throw Error('Local Qwen3 unavailable. Check Ollama, the installed model and extension origin, or pin matching lines.');
  }finally{clearTimeout(timer);}
}
function sample(cues){
  if(cues.length<=96)return cues.map((_,i)=>i);
  return Array.from({length:96},(_,i)=>Math.round(Math.floor(i/8)*(cues.length-8)/11)+i%8);
}
function unit(vector){
  if(!Array.isArray(vector)||vector.length!==1024||!vector.every(Number.isFinite))throw Error('Invalid Qwen3 vector.');
  const norm=Math.hypot(...vector);
  if(!Number.isFinite(norm)||norm<1e-6)throw Error('Invalid Qwen3 vector norm.');
  return Float32Array.from(vector,x=>x/norm);
}
async function qwenPins(reference,source){
  const deadline=Date.now()+180000;
  const info=await request('show',{},deadline);
  if(!info?.details||typeof info.details!=='object'||Array.isArray(info.details)||
      info.details.format!=='gguf'||info.model_info?.['general.architecture']!=='qwen3'||
      info.model_info?.['qwen3.embedding_length']!==1024||!Array.isArray(info.capabilities)||
      !info.capabilities.includes('embedding'))throw Error('A local Qwen3 model is required.');
  const indices=[sample(reference),sample(source)];
  const lines=[reference,source].map((c,k)=>indices[k].map(i=>Array.from(c[i][2]).slice(0,256).join('')));
  const unique=[...new Set(lines.flat())],cache=new Map();
  for(let i=0;i<unique.length;i+=8){
    const input=unique.slice(i,i+8);
    const response=await request('embed',{input,truncate:false,keep_alive:i+8>=unique.length?0:'30s',options:{num_thread:2}},deadline);
    if(response.model!==MODEL||!Array.isArray(response?.embeddings)||response.embeddings.length!==input.length)throw Error('Incomplete Qwen3 response.');
    input.forEach((s,j)=>cache.set(s,unit(response.embeddings[j])));
  }
  const [a,b]=lines.map(track=>track.map(s=>cache.get(s)));
  return vectorPins(a,b,...indices);
}

// Only auto modes without hand-picked anchors may try additional evidence.
// Timing still has final say, even for model-generated correspondences.
export function cascade(reference,source,options){
  if(!['auto','auto_offset','auto_speed','adaptive'].includes(options.mode)||options.pins?.trim())
    return fit(reference,source,options);
  checkTrack(reference);checkTrack(source);
  if(reference.length===source.length && source.every(([l,r],i)=>l===reference[i][0]&&r===reference[i][1])){
    const result=fit(reference,source,{mode:'combined'});
    result.note='Timing · identical intervals. No correction needed.';
    return result;
  }
  let error;
  try{
    const answer=fit(reference,source,options);
    answer.note='Timing · '+answer.note;
    return answer;
  }catch(e){error=e;}
  if(Math.min(reference.length,source.length)<2)throw error;
  function verify(pins,method){
    if(!pins)throw error;
    const out=fit(reference,source,{...options,pins,inferred:true});
    out.note=method+' · '+out.note;
    return out;
  }
  try{return verify(lexicalPins(reference,source),'Dictionary');}catch{
    if(options.ai!==true)throw Error(error.message+' Dictionary matches were inconclusive. Pin lines or opt into local Qwen3.');
  }
  return qwenPins(reference,source).then(pins=>{
    try{return verify(pins,'Local Qwen3');}
    catch{throw Error('Local Qwen3 found no reliable timing map. Pin matching lines or use Manual.');}
  });
}
