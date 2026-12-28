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

function stage(imports,other,source,{cues,note,cutIndices,endIndices=[]}){
  const tracks=imports.slice();
  tracks[other]={...imports[other],cues};
  const examples=[...new Set([0,...cutIndices.slice(0,3),...endIndices.slice(0,2),
    Math.floor(cues.length/2),cues.length-1])].sort((a,b)=>a-b).map(i=>{
    const end=endIndices.includes(i);
    const start=source[i][0]!==cues[i][0] || !end;
    const changes=[];
    if(start)changes.push(stamp(source[i][0])+' → '+stamp(cues[i][0]));
    if(end)changes.push('End '+stamp(source[i][1])+' → '+stamp(cues[i][1]));
    return (cutIndices.includes(i)?'Cut? ':'')+'#'+(i+1)+'   '+changes.join(' · ');
  });
  return {tracks,summary:(other?'Bottom':'Top')+' track · '+note+'\n'+examples.join('\n')};
}
