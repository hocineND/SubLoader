// Minimum-cost monotone alignment with hard, one-based user anchors.
export function align(a,b,pins=''){
 const n=a.length,m=b.length, rows=[];
 if(!n||!m||n*m>20000000)throw Error('Use two nonempty tracks under 20 million cue combinations. Split long films into parts.');
 for(const t of [a,b])if(t.some((c,i)=>i&&c[0]<t[i-1][0]))throw Error('Sort both tracks by start time first.');
 let x=0,y=0;
 function block(u,v){
  const w=v-y+1,h=u-x+1, path=new Uint8Array(w*h);
  const costs=Array.from({length:3},()=>new Float64Array(w));
  const A=a[x]?.[0],B=b[y]?.[0];
  const rate=h>2&&w>2?(a[u-1][1]-A)/(b[v-1][1]-B):1;
  const scale=rate>.85&&rate<1.18?rate:1;
  for(let i=0;i<h;i++)for(let j=0;j<w;j++){
   let best=i||j?Infinity:0,code=0;
   for(const step of [4,5,7,3,1]){
    const p=Math.floor(step/3),q=step%3;
    if(i<p||j<q)continue;
    let d=2.4;
    if(p&&q){
     const l=a[x+i-p][0],r=b[y+j-q][0],da=a[x+i-1][1]-l,db=(b[y+j-1][1]-r)*scale;
     d=Math.min(3,Math.abs(l-A-(r-B)*scale)/1500)+Math.min(2,Math.abs(da-db)/900)+(p+q-2)*1.15;
     if(p===2&&a[x+i-1][0]-a[x+i-2][1]>1500)d+=3;
     if(q===2&&b[y+j-1][0]-b[y+j-2][1]>1500)d+=3;
    }
    const c=costs[(i-p)%3][j-q]+d;
    if(c<best){best=c;code=step}
   }
   costs[i%3][j]=best;path[i*w+j]=code;
  }
  const part=[];
  for(let i=h-1,j=w-1;i||j;){
   const code=path[i*w+j],p=Math.floor(code/3),q=code%3;
   i-=p;j-=q;
   part.push({i:x+i,j:y+j,p,q,review:code!==4||Math.abs(a[x+i][0]-A-(b[y+j][0]-B)*scale)>1000||Math.abs(a[x+i][1]-a[x+i][0]-(b[y+j][1]-b[y+j][0])*scale)>900});
  }
  rows.push(...part.reverse());
 }
 for(const s of pins.trim()?pins.split(','):[]){
  const [i,j,...extra]=s.split('=').map(Number);
  if(extra.length||!Number.isInteger(i)||!Number.isInteger(j)||i<=x||j<=y||i>n||j>m)throw Error('Use increasing reference=translation cue numbers, e.g. 12=15, 30=34.');
  block(i-1,j-1);rows.push({i:i-1,j:j-1,p:1,q:1,pinned:true});x=i;y=j;
 }
 block(n,m);
 return rows.map(t=>{
  const aa=a.slice(t.i,t.i+t.p),bb=b.slice(t.j,t.j+t.q);
  return {...t,start:aa[0]?.[0],end:t.p?Math.max(...aa.map(c=>c[1])):undefined,ref:aa.map(c=>c[2]).join('\n'),translation:bb.map(c=>c[2]).join('\n')};
 });
}
export function stamp(t){
 return [Math.floor(t/3600000),Math.floor(t/60000)%60,Math.floor(t/1000)%60].map(v=>String(v).padStart(2,'0')).join(':')+','+String(t%1000).padStart(3,'0');
}
export function srt(rows,dual){
 return rows.filter(r=>r.p&&(dual||r.q)).map((r,i)=>[i+1,stamp(r.start)+' --> '+stamp(r.end),[dual?r.ref:'',r.translation].filter(Boolean).join('\n')].join('\n')+'\n').join('\n');
}
