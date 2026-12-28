import {cascade} from './fallback.mjs';
import {stamp} from './smart-align.mjs';

// Keep the exact preview in popup memory until the user applies it.
// Any change of files, reference, player or options invalidates that copy.
export function quickSync(imports,referenceIndex,options){
  if(imports.length!==2 || ![0,1].includes(referenceIndex)) throw Error('Choose both tracks before syncing.');
  const other=1-referenceIndex;
  const source=imports[other].cues;
  const answer=cascade(imports[referenceIndex].cues,source,options);
  const render=fit=>stage(imports,other,source,fit);
  return answer instanceof Promise ? answer.then(render) : render(answer);
}

function stage(imports,other,source,{cues,note,cutIndices}){
  const tracks=imports.slice();
  tracks[other]={...imports[other],cues};
  const examples=[...new Set([0,...cutIndices.slice(0,3),Math.floor(cues.length/2),cues.length-1])].sort((a,b)=>a-b).map(i=>
    (cutIndices.includes(i)?"Cut? ":"")+'#'+(i+1)+'   '+stamp(source[i][0])+' → '+stamp(cues[i][0]));
  return {tracks,summary:(other?'Bottom':'Top')+' track · '+note+'\n'+examples.join('\n')};
}
