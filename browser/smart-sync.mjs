import {align,stamp,srt} from './smart-align.mjs';
import {cascade} from './fallback.mjs';

export function modeFor(method, offset, speed, cuts) {
  if (method === 'pair') return 'pair';
  if (method === 'manual') return 'combined';
  if (cuts) return 'adaptive';
  if (!offset && !speed) throw Error('Select offset, speed or both.');
  return offset ? (speed ? 'auto' : 'auto_offset') : 'auto_speed';
}

// Produce a timeline using both sets of boundaries. A line stays visible
// through the intermediate intervals where only its counterpart changes.
export function merge(reference, corrected) {
  const events = new Map(), active = [new Set(),new Set()], tracks = [reference,corrected];
  for (const [k,track] of tracks.entries()) {
    for (const [i,[start,end]] of track.entries()) {
      for (const t of [start,end]) {
        if (!events.has(t)) events.set(t,[]);
        events.get(t).push([k,i,t===start]);
      }
    }
  }
  const output=[];
  let previous, units=0, work=0;
  for (const t of [...events.keys()].sort((a,b)=>a-b)) {
    const n=active[0].size+active[1].size;
    if (n && t>previous) {
      work+=n;
      if (n>256 || work>2000000) throw Error('Too many overlapping lines. Export the corrected track separately.');
      const parts=[];
      let size=0;
      for (let k=0;k<2;k++) for (const i of active[k]) {
        const part=tracks[k][i][2];
        size+=part.length+1;
        if (size>65536) throw Error('Bilingual line too long. Export the corrected track separately.');
        parts.push(part);
      }
      const text=parts.join('\n'), last=output.at(-1);
      if (last && last[1]===previous && last[2]===text) last[1]=t;
      else {
        units+=size;
        if (units>16*1024*1024) throw Error('Bilingual output too large. Export the corrected track separately.');
        output.push([previous,t,text]);
      }
    }
    for (const [k,i,add] of events.get(t)) {
      if (add) active[k].add(i);
      else active[k].delete(i);
    }
    previous=t;
  }
  return output;
}

export function preview({reference,source,options}) {
  if (options.mode==='pair') {
    const rows=align(reference,source,options.pins);
    const skipped=rows.filter(r=>!r.p).length;
    return {rows, note:skipped+' unmatched translation lines excluded from both exports.', paired:true};
  }
  const answer=cascade(reference,source,options);
  const render=fit=>review(reference,source,options,fit);
  return answer instanceof Promise ? answer.then(render) : render(answer);
}

function review(reference,source,options,{cues,note,cutIndices,factor,offset,endIndices=[]}){
  const ends=new Set(endIndices);
  let i=0;
  const rows=cues.map(([start,end,translation],j)=>{
    while (i+1<reference.length && reference[i+1][0]<=start) i++;
    if (i+1<reference.length && reference[i+1][0]-start<Math.abs(reference[i][0]-start)) i++;
    const delta=start-reference[i][0],cut=cutIndices.includes(j);
    const ref=reference[i][2];
    return {i,j,p:1,q:1,start,end,translation,cut,ref:ref.length>1024?ref.slice(0,1024)+"…":ref,before:source[j][0],
      beforeEnd:ends.has(j)?source[j][1]:undefined,referenceTime:reference[i][0],review:ends.has(j) || cut || Math.abs(delta)>500 || (j>0 && start<cues[j-1][1])};
  });
  return {rows,note,cues,paired:false,estimate:options.mode.startsWith("auto")?{factor,offset}:null};
}

export function exportText(result,reference,dual) {
  if (result.paired) return srt(result.rows,dual);
  const cues=dual ? merge(reference,result.cues) : result.cues;
  return cues.map(([start,end,text],i)=>
    [i+1,stamp(start)+' --> '+stamp(end),text].join('\n')+'\n').join('\n');
}
