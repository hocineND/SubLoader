// Match the timing pattern, never the spelling. The path is a partition of the
// inputs so that omissions and split dialogue are inspectable, never discarded.
const limit = 12000;
const band = 48;
const omit = 1.65;
const nearRate = rate => rate >= 0.92 && rate <= 1.08 ? rate : 1;

function check(track) {
  if (!Array.isArray(track) || track.length > limit) throw Error("Use up to 12,000 cues per track.");
  let previous = -1;
  for (const cue of track) {
    if (!Array.isArray(cue) || !Number.isSafeInteger(cue[0]) || !Number.isSafeInteger(cue[1]) ||
        cue[0] < 0 || cue[1] <= cue[0] || typeof cue[2] !== "string") throw Error("Invalid subtitle cue.");
    if (cue[0] < previous) throw Error("Sort subtitles by start time before aligning.");
    previous = cue[0];
  }
}

// A distinctive run of pauses is useful even across a long opening sequence
// or a cut. Sample at most 160 seven-cue windows per unpinned section. These
// hints guide the search but never force a match.
function landmarks(a,b) {
  const hints = [], step = Math.max(2,Math.ceil(a.length/160));
  for (let i=3;i<a.length-3;i+=step) {
    const span = a[i+3][0]-a[i-3][0];
    if (span < 3000) continue;
    let best = Infinity, runner = Infinity, match = -1;
    for (let j=3;j<b.length-3;j++) {
      const rate = (b[j+3][0]-b[j-3][0])/span;
      if (rate < 0.91 || rate > 1.09) continue;
      let error = 0;
      for (let k=-3;k<=3;k++) {
        const shift = (b[j+k][0]-b[j][0])-rate*(a[i+k][0]-a[i][0]);
        const duration = (b[j+k][1]-b[j+k][0])-rate*(a[i+k][1]-a[i+k][0]);
        error += Math.min(1,Math.abs(shift)/650) + Math.min(.25,Math.abs(duration)/3000);
      }
      if (error < best) { runner = best; best = error; match = j; }
      else if (error < runner) runner = error;
    }
    if (best < 2.8 && runner-best > .55) hints.push({i,j:match,weight:3.8-best});
  }
  // Strongest order-preserving subsequence. Supporting the same clock over
  // several windows beats a chance match elsewhere in the movie.
  let end = -1;
  for (const [k,p] of hints.entries()) {
    p.total = p.weight;
    p.prev = -1;
    for (let l=0;l<k;l++) {
      const q = hints[l];
      if (q.j >= p.j) continue;
      const elapsed = a[p.i][0]-a[q.i][0];
      const jump = Math.abs(b[p.j][0]-b[q.j][0]-elapsed);
      const total = q.total+p.weight+(jump<600+elapsed*.06 ? 1 : -1);
      if (total > p.total) { p.total = total; p.prev = l; }
    }
    if (end < 0 || p.total > hints[end].total) end = k;
  }
  const chain = [];
  for (let k=end;k>=0;k=hints[k].prev) chain.push(hints[k]);
  return chain.reverse();
}

// For matching costs, predict the other clock locally. Do not spread an
// abrupt edit over an entire scene as if it were a frame-rate change.
function guide(a,b,left,right) {
  const chain = landmarks(a,b);
  const anchors = chain.map(({i,j})=>[a[i][0],b[j][0]]);
  if (left) anchors.unshift(left);
  if (right) anchors.push(right);
  let rate = nearRate((b.at(-1)[1]-b[0][0])/(a.at(-1)[1]-a[0][0]));
  if (anchors.length > 1) {
    const [x,y] = anchors[0], [u,v] = anchors.at(-1);
    rate = nearRate((v-y)/(u-x));
  }
  if (!anchors.length) {
    const first = b[0][0]-rate*a[0][0], last = b.at(-1)[1]-rate*a.at(-1)[1];
    let offset = (first+last)/2;
    if (Math.abs(first-last) > 800) {
      const offsets = [first,last];
      for (let k=1;k<10;k++) {
        offsets.push(b[Math.floor(b.length*k/10)][0]-rate*a[Math.floor(a.length*k/10)][0]);
      }
      offset = offsets.sort((x,y)=>x-y)[5];
    }
    anchors.push([0,offset]);
  }
  const start = [], end = [], center = [0];
  let p = 0;
  for (const [x,y] of a) {
    while (p<anchors.length && anchors[p][0]<x) p++;
    const lo = anchors[p-1], hi = anchors[p];
    const nearest = lo && (!hi || x-lo[0]<hi[0]-x) ? lo : hi;
    let scale = rate;
    if (lo && hi) {
      const local = (hi[1]-lo[1])/(hi[0]-lo[0]);
      if (local >= .92 && local <= 1.08) scale = local;
    }
    start.push(nearest[1]+(x-nearest[0])*scale);
    end.push(nearest[1]+(y-nearest[0])*scale);
  }
  // A monotone index corridor bounds memory independently of the timestamps.
  let from = {i:-1,j:-1};
  for (const to of [...chain,{i:a.length-1,j:b.length-1}]) {
    for (let k=from.i+1;k<=to.i;k++) {
      center.push(1+from.j+Math.round((to.j-from.j)*(k-from.i)/(to.i-from.i)));
    }
    from = to;
  }
  return {start,end,center,rate};
}

function windows(cues,rate) {
  const spans = [null,[],[],[]];
  for (let i=0;i<cues.length;i++) {
    const start = cues[i][0], before = i ? Math.max(0,start-cues[i-1][1])*rate : null;
    let end = cues[i][1], penalty = 0;
    for (let k=i;k<Math.min(cues.length,i+3);k++) {
      if (k>i) {
        const gap = cues[k][0]-end;
        if (gap>1300 || gap < -350) break;
        penalty += 1.04+Math.abs(gap)/1500;
        end = Math.max(end,cues[k][1]);
      }
      const after = k+1<cues.length ? Math.max(0,cues[k+1][0]-end)*rate : null;
      spans[k-i+1][k+1] = {start,end,duration:(end-start)*rate,before,after,penalty};
    }
  }
  return spans;
}
function pauseCost(a,b) {
  return a===null || b===null ? 0 : Math.min(.42,Math.abs(a-b)/2200);
}
function cost(a,b,start,end) {
  const position = (Math.abs(start-b.start)+Math.abs(end-b.end))/2400;
  const length = Math.abs(a.duration-b.duration)/Math.max(800,a.duration,b.duration);
  return a.penalty+b.penalty+2.7*length+Math.min(1.05,position)
    +pauseCost(a.before,b.before)+pauseCost(a.after,b.after);
}

function section(a,b,left,right) {
  if (!a.length) return b.map(()=>[0,1]);
  if (!b.length) return a.map(()=>[1,0]);
  const {start,end,center,rate} = guide(a,b,left,right);
  const upper = windows(a,rate), lower = windows(b,1);
  // Only four rows of scores survive. For traceback, each cell stores the
  // two counts in a single byte. Include the previous row's center to keep a
  // connected path even for a chapter with wildly different cue counts.
  const path = [], scores = [], first = [];
  for (let i=0;i<=a.length;i++) {
    const low = first[i] = Math.max(0,center[Math.max(0,i-1)]-band);
    const high = Math.min(b.length,center[i]+band);
    const dirs = path[i] = new Uint8Array(high-low+1);
    const row = scores[i%4] = new Float64Array(high-low+1);
    for (let j=low;j<=high;j++) {
      if (!i && !j) continue;
      let best = j>low ? row[j-1-low]+omit : Infinity;
      let direction = 1;
      if (i) {
        const prev = scores[(i-1)%4][j-first[i-1]]+omit;
        if (prev<best) { best=prev; direction=4; }
      }
      if (i && j) {
        // One-to-one, then a short group on either side. An off-band
        // predecessor is undefined and therefore cannot improve the score.
        for (const code of moves) {
          const n=code>>2, m=code&3;
          const x=upper[n][i], y=lower[m][j];
          if (!x || !y) continue;
          const prior=scores[(i-n)%4][j-m-first[i-n]];
          if (!(prior<best)) continue;
          const total=prior+cost(x,y,start[i-n],end[i-1]);
          if (total<best) { best=total; direction=code; }
        }
      }
      row[j-low]=best;
      dirs[j-low]=direction;
    }
  }
  const result=[];
  for (let i=a.length,j=b.length;i || j;) {
    const code=path[i][j-first[i]];
    if (!code) throw Error("Alignment needs another pinned pair.");
    const n=code>>2, m=code&3;
    result.push([n,m]);
    i-=n;
    j-=m;
  }
  return result.reverse();
}
const moves = [5,6,9,7,13]; // n * 4 + m

// A uniformly repeated cadence offers no clue which identical slot was
// omitted. With no pin, two different offsets can explain the same evidence.
function uniform(cues) {
  if (cues.length<3) return false;
  const step = cues[1][0]-cues[0][0], duration = cues[0][1]-cues[0][0];
  return cues.every(([x,y],i)=>Math.abs(y-x-duration)<100 &&
    (!i || Math.abs(x-cues[i-1][0]-step)<100));
}

function flag(rows,a,b) {
  const ambiguous = a.length!==b.length && uniform(a) && uniform(b) &&
    !rows.some(row=>row.reason==="Pinned");
  const mark = (row,reason)=>{
    if (row && !row.reason) { row.review=true; row.reason=reason; }
  };
  let prior;
  for (const [k,row] of rows.entries()) {
    if (!row.n || !row.m) {
      mark(row,row.n ? "No wording match" : "Extra wording line");
      continue;
    }
    const x=a[row.a], y=b[row.b];
    if (row.n>1 || row.m>1) mark(row,"Split or joined line");
    else {
      const d=x[1]-x[0], e=y[1]-y[0];
      if (ambiguous) mark(row,"Repeated timing pattern");
      if (Math.abs(d-e)>Math.max(500,.42*Math.max(d,e))) mark(row,"Different duration");
      if (a.length<3 || b.length<3) mark(row,"Limited timing evidence");
      if (rows[k-1]?.n===0 || rows[k-1]?.m===0 || rows[k+1]?.n===0 || rows[k+1]?.m===0) {
        mark(row,"Near unmatched dialogue");
      }
    }
    if (prior) {
      const elapsed=x[0]-a[prior.a][0];
      const jump=Math.abs(y[0]-b[prior.b][0]-elapsed);
      if (jump>650+.06*elapsed) {
        mark(prior,"Timing jump");
        mark(row,"Timing jump");
      }
    }
    prior=row;
  }
}

/**
 * Each row consumes n reference cues from a, m translation cues from b.
 * A zero count means an unmatched line. Pins are user-confirmed pairs of
 * zero-based cue indices and must respect dialogue order.
 */
export function align(reference,target,pins=[]) {
  check(reference);
  check(target);
  if (!Array.isArray(pins) || pins.length>Math.min(reference.length,target.length)) {
    throw Error("Invalid pinned pairs.");
  }
  for (const pin of pins) {
    if (!Array.isArray(pin) || pin.length!==2 || !pin.every(Number.isInteger) ||
        pin[0]<0 || pin[0]>=reference.length || pin[1]<0 || pin[1]>=target.length) {
      throw Error("Pinned line outside these tracks.");
    }
  }
  const sorted = pins.slice().sort((x,y)=>x[0]-y[0]);
  const rows=[];
  let a=0, b=0, left;
  for (const [i,j] of [...sorted,[reference.length,target.length]]) {
    if (i<a || j<b) throw Error("Pinned pairs cannot cross or reuse a line.");
    const right=i<reference.length ? [reference[i][0],target[j][0]] : undefined;
    const steps=section(reference.slice(a,i),target.slice(b,j),left,right);
    for (const [n,m] of steps) {
      rows.push({a,b,n,m,review:false,reason:""});
      a+=n;
      b+=m;
    }
    if (right) {
      rows.push({a,b,n:1,m:1,review:false,reason:"Pinned"});
      a++; b++;
    }
    left=right;
  }
  flag(rows,reference,target);
  return rows;
}
