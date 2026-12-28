import {preferSecond} from './library.mjs';
import {grantLocal} from './fallback.mjs';
import {stamp} from './smart-align.mjs';
import {readSubtitle} from './formats.mjs';
import {modeFor,preview,exportText} from './smart-sync.mjs';
const $=id=>document.getElementById(id);
let result, page=0, revision=0, pending, reference, source, cache;
const encodings={auto:'Auto','utf-8':'UTF-8','windows-1256':'Arabic 1256','windows-1252':'Western 1252',
  'windows-1250':'Central 1250','windows-1251':'Cyrillic 1251','utf-16le':'UTF-16 LE','utf-16be':'UTF-16 BE'};
for(const id of ['ea','eb']) for(const [v,k] of Object.entries(encodings)) $(id).add(new Option(k,v));

function controls(){
  const auto=$('method').value==='auto', manual=$('method').value==='manual';
  $('autoOptions').hidden=!auto;
  $('fallback').hidden=!auto||Boolean($('pins').value.trim());
  $('manualOptions').hidden=!manual;
  $('anchorBox').hidden=manual;
  const cuts=$('cuts').checked;
  $('detectOffset').disabled=$('detectSpeed').disabled=cuts;
  if(cuts) $('detectOffset').checked=$('detectSpeed').checked=true;
  $('direction').textContent=$('ra').checked?'Keep A · correct B':'Keep B · correct A';
  $('hint').textContent=manual?'Both ends of each line move. Use 0,97 or 0.97 for the factor. A negative offset moves subtitles earlier.':
    !auto?'Match by timing and copy reference intervals. This can join split lines. Check excluded lines before export.':
    cuts?'Look for sudden jumps after edits. For manual control, pin matching lines on each side of a cut. Timing changes gradually between pins.':
    'Leave the field blank for automatic matching. With both options on, one pair sets the delay and two pairs also set speed. Add more to check consistency.';
}
function invalidate(reset=false){
  revision++;pending?.cancel();pending=undefined;
  result=null;$('run').disabled=false;$('cancel').hidden=true;$('results').hidden=true;$('status').textContent='';
  if(reset){
    $('ai').checked=false;
    cache=null;source=reference=null;$('pins').value='';
    $('refIndex').value=$('srcIndex').value='1';
    $('refText').textContent=$('srcText').textContent='';
  }
  controls();
  if(reset && $('choose').open) void showLines();
}
let explicitReference=false;
for(const id of ['ra','rb']) $(id).onclick=()=>{explicitReference=true;};
for(const id of ['a','b','ea','eb','ra','rb','method','detectOffset','detectSpeed','cuts','matchEndings']){
  $(id).onchange=()=>{
    if(id==='ra'||id==='rb')explicitReference=true;
    if((id==='a'||id==='b')&&!explicitReference&&$('a').files.length&&$('b').files.length){
      $('rb').checked=preferSecond($('a').files[0].name,$('b').files[0].name);
      $('ra').checked=!$('rb').checked;
    }
    invalidate(['a','b','ea','eb','ra','rb'].includes(id));
  };
}
for(const id of ['offset','factor','pins']) $(id).oninput=()=>{
  if(id==='factor') $('fpsPreset').value='';
  invalidate();
};
$('fpsPreset').onchange=()=>{
  if($('fpsPreset').value) $('factor').value=$('fpsPreset').value;
  invalidate();
};
controls();
$('ai').checked=false;
$('ai').onchange=()=>{invalidate();return grantLocal($('ai'),$('status'));};
$('cancel').onclick=()=>{invalidate();$('status').textContent='Preview cancelled.';};
async function load(){
  if(!cache){
    if(!$('a').files.length||!$('b').files.length)throw Error('Choose both subtitle files.');
    cache=Promise.all(['a','b'].map(async id=>{
      try{return (await readSubtitle($(id).files[0],$('e'+id).value)).cues;}
      catch(e){throw Error('Track '+id.toUpperCase()+' · '+e.message);}
    }));
  }
  const current=cache, tracks=await current;
  if(cache!==current) return false;
  [reference,source]=$('ra').checked?tracks:[tracks[1],tracks[0]];
  return true;
}
async function showLines(){
  const token=revision;
  try {
    if(!await load()) return;
    for(const [key,cues] of [['ref',reference],['src',source]]){
      const input=$(key+'Index'); input.max=cues.length;
      const line=cues[Number(input.value)-1];
      $(key+'Text').textContent=line?stamp(line[0])+' · '+line[2]:'Choose a line from 1 to '+cues.length+'.';
    }
  } catch(e){if(token===revision)$('status').textContent=e.message;}
}
$('choose').ontoggle=()=>{if($('choose').open)void showLines();};
for(const id of ['refIndex','srcIndex']) $(id).oninput=showLines;
$('pin').onclick=async()=>{
  const token=revision;
  try {
    if(!await load()||token!==revision)return;
    const i=Number($('refIndex').value),j=Number($('srcIndex').value);
    if(!reference[i-1]||!source[j-1])throw Error('Choose a valid line in each track.');
    const values=$('pins').value.trim();
    const pairs=values?values.split(',').map(p=>p.split('=').map(Number)):[];
    pairs.push([i,j]);pairs.sort((a,b)=>a[0]-b[0]);
    if(pairs.some(([x,y,...rest],k)=>rest.length||!reference[x-1]||!source[y-1]||
      (k&&(x<=pairs[k-1][0]||y<=pairs[k-1][1])))) throw Error('Each pair must move forward in both tracks.');
    $('pins').value=pairs.map(p=>p.join('=')).join(', ');
    invalidate();
  } catch(e){if(token===revision)$('status').textContent=e.message;}
};
function compute(data){
  if(typeof Worker==='undefined')return preview(data);
  return new Promise((resolve,reject)=>{
    const worker=new Worker('sync-worker.mjs',{type:'module'});
    const finish=(answer,error)=>{
      worker.terminate();pending=undefined;
      if(error)reject(Error(error));else resolve(answer);
    };
    pending={cancel:()=>finish(null)};
    worker.onmessage=({data})=>finish(data.result,data.error);
    worker.onerror=()=>finish(null,'Could not start the sync worker. Reload the extension.');
    worker.postMessage(data);
  });
}
$('run').onclick=async()=>{
  invalidate();const token=revision;
  $('run').disabled=true;
  try{
    const mode=modeFor($('method').value,$('detectOffset').checked,$('detectSpeed').checked,$('cuts').checked);
    const options={mode,matchEndings:$('matchEndings').checked,ai:$('ai').checked&&!$('fallback').hidden,pins:$('pins').value,offset:$('offset').value,factor:$('factor').value};
    $('cancel').hidden=false;$('status').textContent=options.ai?'Checking timing, then dictionary. Local Qwen3 may take a few minutes if needed.':'Checking timing…';
    if(!await load()||token!==revision)return;
    const ready=await compute({reference,source,options});
    if(token!==revision)return;
    result=ready;
    $('tune').hidden=!result.estimate;
    $('status').textContent=result.note+'\n'+result.rows.filter(r=>r.review).length+' rows to review.';
    $('note').textContent=result.paired?'Confirm the line pairs. The reference supplies the timing.':
      'Each corrected line appears beside the nearest reference start. Review matched endings, possible cuts, gaps over 500 ms and overlapping lines. Timing alone cannot verify meaning.';
    page=0;$('filter').checked=false;$('results').hidden=false;render();
  }catch(e){if(token===revision)$('status').textContent=e.message;}
  finally{if(token===revision){$('run').disabled=false;$('cancel').hidden=true;}}
};
$('tune').onclick=()=>{
  if(!result?.estimate)return;
  const {factor,offset}=result.estimate;
  $('method').value='manual';$('factor').value=String(factor);
  $('offset').value=String(Math.sign(offset)*Math.round(Math.abs(offset)));
  $('fpsPreset').value='';
  invalidate();$('offset').focus();
};
function render(){
  const data=result.rows.filter(r=>!$('filter').checked||r.review);
  $('list').replaceChildren();
  for(const r of data.slice(page*40,page*40+40)){
    const row=document.createElement('article');
    if(r.review)row.className='warn';
    function cell(label,text){
      const el=document.createElement('div'),small=document.createElement('small'),span=document.createElement('span');
      small.textContent=label;span.dir='auto';span.textContent=text||'—';el.append(small,span);row.append(el);
    }
    const range=(i,n)=>n?'#'+(i+1)+(n>1?'–'+(i+n):''):'Missing';
    const ending=r.beforeEnd!==undefined;
    const time=result.paired?(r.p?stamp(r.start):'Excluded'):stamp(r.before)+' →\n'+stamp(r.start);
    cell(r.cut?'Possible cut':r.pinned?'Pinned':ending?'Matched end':r.review?'Review':result.paired?'Paired':'Corrected',
      ending?time+'\nEnd '+stamp(r.beforeEnd)+' →\n'+stamp(r.end):time);
    cell('Reference · '+range(r.i,r.p)+(result.paired?'':' · '+stamp(r.referenceTime)),r.ref);
    cell('Other · '+range(r.j,r.q),r.translation);
    $('list').append(row);
  }
  $('prev').disabled=!page;$('next').disabled=(page+1)*40>=data.length;
  $('page').textContent=data.length?(page+1)+' / '+Math.ceil(data.length/40):'No rows to review';
  $('single').disabled=!result.rows.some(r=>r.p&&r.q);
}
$('filter').onchange=()=>{page=0;render();};
for(const id of ['prev','next'])$(id).onclick=()=>{page+=id==='next'?1:-1;render();$('results').scrollIntoView();};
for(const id of ['single','dual'])$(id).onclick=()=>{
  if(!result)return;
  try{
    const link=document.createElement('a');
    link.href=URL.createObjectURL(new Blob([exportText(result,reference,id==='dual')],{type:'text/plain;charset=utf-8'}));
    link.download=$($('ra').checked?'b':'a').files[0].name.replace(/\.[^.]*$/,'')+(id==='dual'?'.bilingual':'.aligned')+'.srt';
    link.click();setTimeout(()=>URL.revokeObjectURL(link.href),30000);
  }catch(e){$('status').textContent=e.message;}
};
