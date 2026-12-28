// A row owns consecutive ranges from both tracks. Validate the whole partition
// before exporting so a stale edit cannot repeat or silently discard dialogue.
function partition(rows) {
  if (!Array.isArray(rows) || !rows.length) throw Error("No alignment to review.");
  let a = 0, b = 0;
  for (const row of rows) {
    if (row?.a !== a || row.b !== b ||
        !Number.isSafeInteger(row.n) || !Number.isSafeInteger(row.m) ||
        row.n < 0 || row.m < 0 || !(row.n || row.m)) {
      throw Error("Invalid alignment. Each cue must appear exactly once in order.");
    }
    a += row.n;
    b += row.m;
    if (!Number.isSafeInteger(a) || !Number.isSafeInteger(b)) throw Error("Invalid cue count.");
  }
  return {a,b};
}

function validateTrack(track) {
  if (!Array.isArray(track)) throw Error("Expected a subtitle track.");
  let previous = 0;
  for (const [i,cue] of track.entries()) {
    if (!Array.isArray(cue) || !Number.isSafeInteger(cue[0]) || !Number.isSafeInteger(cue[1]) ||
        cue[0] < previous || cue[1] <= cue[0] || typeof cue[2] !== "string" || !cue[2].length) {
      throw Error("Invalid or out-of-order subtitle at cue "+(i+1)+".");
    }
    previous = cue[0];
  }
}

export function retime(reference,target,rows) {
  const size = partition(rows);
  validateTrack(reference);
  validateTrack(target);
  if (size.a !== reference.length || size.b !== target.length) {
    throw Error("Alignment does not cover both files. Match them again.");
  }
  const cues = [], unplaced = [], gaps = [];
  for (const {a,b,n,m} of rows) {
    if (!n) {
      for (let j=0;j<m;j++) unplaced.push(target[b+j].slice());
    } else if (!m) {
      for (let j=0;j<n;j++) gaps.push(reference[a+j].slice());
    } else if (n === m) {
      for (let j=0;j<n;j++) {
        const [start,end] = reference[a+j];
        cues.push([start,end,target[b+j][2]]);
      }
    } else {
      // Preserve whole phrases instead of guessing where to split a translation.
      const text = target.slice(b,b+m).map(c=>c[2]).join("\n");
      cues.push([reference[a][0],reference[a+n-1][1],text]);
    }
  }
  return {cues,unplaced,gaps};
}

function srtTime(ms) {
  const two = n=>String(n).padStart(2,"0");
  const seconds = Math.floor(ms/1000);
  return two(Math.floor(seconds/3600))+":"+two(Math.floor(seconds/60)%60)+":"+
    two(seconds%60)+","+String(ms%1000).padStart(3,"0");
}

export function toSrt(cues) {
  validateTrack(cues);
  if (!cues.length) throw Error("No lines to export.");
  return cues.map(([start,end,text],i)=>{
    const lines = text.split(/\r\n?|\n/);
    if (text.includes("\0") || lines.some(line=>!line.trim())) {
      throw Error("Remove blank lines or null characters in cue "+(i+1)+" before exporting.");
    }
    return (i+1)+"\r\n"+srtTime(start)+" --> "+srtTime(end)+"\r\n"+lines.join("\r\n")+"\r\n\r\n";
  }).join("");
}

function checkIndex(rows,i,neighbor) {
  partition(rows);
  if (!Number.isInteger(i) || i<0 || i>=rows.length) throw Error("Select an alignment row.");
  if (neighbor && i+1>=rows.length) throw Error("There is no following row.");
}

function edited(a,b,n,m) {
  return {a,b,n,m,review:true,reason:"Manual adjustment"};
}

// A positive delta moves the boundary later, giving a cue to the left row.
export function moveBoundary(rows,i,side,delta) {
  checkIndex(rows,i,true);
  if (side!=="a" && side!=="b") throw Error("Choose the timing or wording track.");
  if (delta!==1 && delta!==-1) throw Error("Move one cue at a time.");
  const left = rows[i], right = rows[i+1];
  const dn = side==="a" ? delta : 0, dm = side==="b" ? delta : 0;
  const pair = [
    edited(left.a,left.b,left.n+dn,left.m+dm),
    edited(right.a+dn,right.b+dm,right.n-dn,right.m-dm)
  ];
  if (pair.some(r=>r.n<0 || r.m<0)) throw Error("No cue to move from this side.");
  return [...rows.slice(0,i),...pair.filter(r=>r.n || r.m),...rows.slice(i+2)];
}

export function joinNext(rows,i) {
  checkIndex(rows,i,true);
  const {a,b,n,m} = rows[i], next = rows[i+1];
  return [...rows.slice(0,i),edited(a,b,n+next.n,m+next.m),...rows.slice(i+2)];
}

export function separate(rows,i) {
  checkIndex(rows,i,false);
  const {a,b,n,m} = rows[i];
  const length = Math.max(n,m);
  if (length<2) throw Error("Choose a group containing several cues.");
  if (length>50000) throw Error("Group exceeds the desktop subtitle limit.");
  const result = rows.slice(0,i);
  for (let j=0;j<length;j++) {
    result.push(edited(a+Math.min(j,n),b+Math.min(j,m),Number(j<n),Number(j<m)));
  }
  return result.concat(rows.slice(i+1));
}
