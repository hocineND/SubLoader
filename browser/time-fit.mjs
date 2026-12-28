// Timing-only correction. The reference file is read-only. Points map a
// source start x (milliseconds) onto a reference start y (milliseconds).
const LIMIT = 3600000000;
const BAD_PINS = 'Use increasing reference=translation cue numbers with distinct start times, e.g. 12=15, 30=34.';
const UNCERTAIN = 'Timing patterns are ambiguous. Pin matching cues near the beginning and end, or use manual correction.';
const INCONSISTENT = 'Timings disagree. Check your pins or use adaptive correction for scene changes.';

function anchors(reference, source, pins) {
  if (!pins.trim()) return [];
  const points = [];
  for (const pair of pins.split(',')) {
    if (points.length >= 500) throw Error('Use up to 500 pins.');
    const m = /^\s*(\d+)\s*=\s*(\d+)\s*$/.exec(pair);
    if (!m) throw Error(BAD_PINS);
    const x = source[Number(m[2]) - 1]?.[0], y = reference[Number(m[1]) - 1]?.[0];
    const prev = points.at(-1);
    if (x == null || y == null || (prev && (x <= prev.x || y <= prev.y))) throw Error(BAD_PINS);
    points.push({x,y});
  }
  return points;
}

function median(values) {
  if (!values.length) throw Error(UNCERTAIN);
  values.sort((a,b) => a - b);
  return (values[(values.length - 1) >> 1] + values[values.length >> 1]) / 2;
}

function through(a, b) {
  const k = (b.y - a.y) / (b.x - a.x);
  return {k, b: a.y - k * a.x};
}

const at = (line, x) => line.k * x + line.b;
const error = (line, p) => Math.abs(at(line, p.x) - p.y);

// Sample windows evenly, including both ends. A distinctive rhythm of four
// gaps can survive a video rate conversion, missing dialogue, or an intro.
function fingerprints(reference, source) {
  const n = source.length - 4, m = reference.length - 4;
  if (n < 1 || m < 1) throw Error('Automatic sync needs at least five cues in each track. Add matching cue numbers or use manual timing.');
  const pts = [], count = Math.min(n, 160);
  for (let h = 0; h < count; h++) {
    const i = Math.round(h * (n - 1) / Math.max(1, count - 1));
    const dx = source[i+4][0] - source[i][0];
    if (dx <= 0) continue;
    let best = Infinity, second = Infinity, index;
    for (let j = 0; j < m; j++) {
      const rate = (reference[j+4][0] - reference[j][0]) / dx;
      if (rate < 0.85 || rate > 1.18) continue;
      let distance = 0;
      for (let z = 0; z < 4; z++) {
        const s = source[i+z+1][0] - source[i+z][0];
        const r = reference[j+z+1][0] - reference[j+z][0];
        distance += Math.abs(r - rate * s);
      }
      if (distance < best) {
        second = best;
        best = distance;
        index = j;
      } else if (distance < second) second = distance;
    }
    if (best <= 1000 && second >= best + 180) {
      pts.push({x:source[i+2][0], y:reference[index+2][0]});
    }
  }
  if (n === m && n <= 2 && pts.length) {
    return [{x:source[0][0],y:reference[0][0]}, {x:source.at(-1)[0],y:reference.at(-1)[0]}];
  }
  // A split or missing cue can turn a local rhythm into an unrelated match
  // elsewhere. Retain the match only if a nearby window supports its pace.
  if (pts.length >= 5) {
    const filtered = pts.filter((p, i) => {
      for (let j = Math.max(0,i-4); j <= Math.min(i+4,pts.length-1); j++) {
        const dx = pts[j].x-p.x, dy = pts[j].y-p.y;
        if (dx * dy > 0 && Math.abs(dy) >= 0.85 * Math.abs(dx) - 1000 &&
            Math.abs(dy) <= 1.18 * Math.abs(dx) + 1000) return true;
      }
      return false;
    });
    pts.splice(0,pts.length,...filtered);
  }
  if (pts.length < 3 || (source.length >= 10 &&
      pts.at(-1).x - pts[0].x < 0.4 * (source.at(-1)[0] - source[0][0]))) throw Error(UNCERTAIN);
  return pts;
}

// Median pair slopes resist isolated false matches. Avoid dividing by short
// elapsed times because small caption jitter would dominate those ratios.
function slope(pts, local = false) {
  const span = pts.at(-1).x - pts[0].x;
  const slopes = [];
  for (let i = 0; i < pts.length; i++) {
    for (let j = i + 1; j < pts.length; j++) {
      const dx = pts[j].x - pts[i].x;
      if (dx <= 0 || dx < span * (local ? 0.05 : 0.20) || (local && dx > 0.3 * span)) continue;
      slopes.push((pts[j].y - pts[i].y) / dx);
    }
  }
  return slopes.length ? median(slopes) : NaN;
}

function estimate(pts, mode) {
  if (mode === 'auto_speed') {
    const ratios = pts.filter(p => p.x > 0).map(p => p.y / p.x);
    if (!ratios.length) throw Error('A speed pin must be after time zero.');
    return {k:median(ratios), b:0};
  }
  const k = mode === 'auto_offset' || pts.length === 1 ? 1 : slope(pts);
  return {k, b:median(pts.map(p => p.y - k * p.x))};
}

function globalFit(pts, mode, pinned) {
  let line = estimate(pts, mode);
  let inliers = pts.filter(p => error(line,p) <= 600);
  const min = pinned && pts.length === 3 ? 2 : Math.ceil(pts.length * 7 / 10);
  if (inliers.length < min) throw Error(INCONSISTENT);
  if (inliers.length !== pts.length) {
    line = estimate(inliers, mode);
    inliers = pts.filter(p => error(line,p) <= 600);
    if (inliers.length < min) throw Error(INCONSISTENT);
  }
  if (!Number.isFinite(line.k) || line.k < (pinned ? 0.1 : 0.85) || line.k > (pinned ? 10 : 1.18)) {
    throw Error(INCONSISTENT);
  }
  return {line, matches:inliers.length, residual:median(inliers.map(p => error(line,p)))};
}

// A step in the residuals indicates an edit rather than a speed change.
// Demand stable evidence on both sides so a single mismatch cannot create a cut.
function automaticSections(pts, reference, source) {
  let k = slope(pts, true);
  if (!(k >= 0.85 && k <= 1.18)) k = 1;
  const offsets = pts.map(p => p.y - k * p.x);
  const boundaries = [0];
  for (let i = 3; i + 3 <= pts.length; i++) {
    if (i - boundaries.at(-1) < 3) continue;
    const left = offsets.slice(i - 3,i), right = offsets.slice(i,i + 3);
    const before = median(left), after = median(right);
    if (Math.abs(after - before) > 800 && left.every(b => Math.abs(b - before) <= 400) &&
        right.every(b => Math.abs(b - after) <= 400)) boundaries.push(i);
  }
  const sections = boundaries.map((i, section) => ({
    from:-Infinity, ...globalFit(pts.slice(i, boundaries[section+1]), 'auto', false)
  }));
  for (let j = 1; j < sections.length; j++) {
    const i = boundaries[j];
    sections[j].from = locateCut(reference, source, pts[i-1].x, pts[i].x, sections[j-1].line, sections[j].line);
  }
  return sections;
}

// The cut itself destroys the nearby rhythm. Among all start times between
// the last good pair and the next, choose the switch with least timing error.
function locateCut(reference, source, left, right, oldLine, newLine) {
  function distance(t) {
    let lo = 0, hi = reference.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (reference[mid][0] < t) lo = mid + 1;
      else hi = mid;
    }
    return Math.min(1000, lo ? t - reference[lo-1][0] : Infinity,
      lo < reference.length ? reference[lo][0] - t : Infinity);
  }
  const middle = (left + right) / 2;
  let candidate = middle, best = Infinity, score = 0, previous;
  for (const [t] of source) {
    if (t <= left) continue;
    if (t > right) break;
    if (t !== previous && (score < best ||
        (score === best && Math.abs(t-middle) < Math.abs(candidate-middle)))) {
      best = score;
      candidate = t;
    }
    previous = t;
    score += distance(at(oldLine,t)) - distance(at(newLine,t));
  }
  return candidate;
}

// Manual control points specify a continuous map. Extend extreme first/last
// slopes as constant offsets outside the pinned region to avoid runaway drift.
function pinnedSections(pts) {
  if (pts.length < 2) throw Error('Adaptive timing needs at least two pins, or leave pins blank for automatic detection.');
  const result = pts.slice(1).map((p,i) => ({from:pts[i].x, line:through(pts[i],p)}));
  const outer = (p, {k}) => {
    if (k < 0.85 || k > 1.18) k = 1;
    return {k,b:p.y - k * p.x};
  };
  return [
    {from:-Infinity, line:outer(pts[0],result[0].line)},
    ...result,
    {from:pts.at(-1).x, line:outer(pts.at(-1),result.at(-1).line)}
  ];
}

function manual(mode, factor, offset) {
  let k = 1, b = 0;
  if (mode !== 'offset') {
    const s = String(factor).trim().replace(',', '.');
    k = Number(s);
    if (!/^(?:\d+(?:\.\d*)?|\.\d+)$/.test(s) || k < 0.1 || k > 10)
      throw Error('Enter a factor from 0.1 to 10, e.g. 0.97 or 0,97.');
  }
  if (mode !== 'speed') {
    const s = String(offset).trim();
    b = Number(s);
    if (!/^[+-]?\d+$/.test(s) || !Number.isSafeInteger(b))
      throw Error('Enter an offset in whole milliseconds, e.g. -350.');
  }
  return {k,b};
}

function countNear(reference, cues) {
  let i = 0, matched = 0;
  for (const [t] of cues) {
    while (i < reference.length && reference[i][0] < t - 500) i++;
    if (i < reference.length && reference[i][0] <= t + 500) {
      matched++;
      i++;
    }
  }
  return matched;
}

export function checkTrack(track) {
  if (!Array.isArray(track) || !track.length || track.length > 12000)
    throw Error('Select a subtitle with 1 to 12,000 cues.');
  if (track.some(([l,r],i) => !Number.isSafeInteger(l) || !Number.isSafeInteger(r) ||
      l < 0 || r <= l || r >= LIMIT || (i && l < track[i-1][0])))
    throw Error('Use valid subtitles sorted by start time.');
}

export function fit(reference, source, {mode='auto', pins='', factor='1', offset='0', inferred=false} = {}) {
  const direct = ['offset','speed','combined'].includes(mode);
  if (!direct && !['auto','auto_offset','auto_speed','adaptive'].includes(mode))
    throw Error('Choose a timing mode.');
  checkTrack(source);
  checkTrack(reference);
  const pinned = !direct && !inferred && Boolean(pins.trim());
  const adaptive = mode === 'adaptive';
  let sections, points;
  if (direct) {
    sections = [{from:-Infinity,line:manual(mode,factor,offset)}];
  } else {
    points = pinned || inferred ? anchors(reference,source,pins) : fingerprints(reference,source);
    if(inferred){
      const long=Math.max(reference.length,source.length)>10;
      const span=t=>t[t.length-1][0]-t[0][0];
      if(points.length<(long?3:2) || points.at(-1).x-points[0].x < span(source)*0.35 ||
         points.at(-1).y-points[0].y < span(reference)*0.35) throw Error(UNCERTAIN);
    }
    if (adaptive && !pinned) {
      // Windows spanning a scene cut may happen to resemble another scene.
      // Remove only isolated matches outside both neighbors in reference time.
      points = points.filter(({y},i) => {
        if (!i || i + 1 === points.length) return true;
        const before = points[i-1].y, after = points[i+1].y;
        return before >= after || (y > before && y < after);
      });
      if (points.length < 2) throw Error(UNCERTAIN);
    }
    sections = adaptive ? (pinned ? pinnedSections(points) : automaticSections(points,reference,source))
      : [{from:-Infinity,...globalFit(points,mode,pinned)}];
  }
  function lineAt(t) {
    let i = 0;
    while (i + 1 < sections.length && t >= sections[i+1].from) i++;
    return sections[i].line;
  }
  let clipped = 0, previous = -1;
  const cues = source.map(([start,end,text]) => {
    const line = lineAt(start);
    const mapped = at(line,start);
    let l = Math.sign(mapped) * Math.round(Math.abs(mapped)) || 0;
    const r = Math.round(at(adaptive && pinned ? lineAt(end) : line,end));
    if (l < 0) { l = 0; clipped++; }
    if (!Number.isSafeInteger(l) || !Number.isSafeInteger(r) || r <= l || r >= LIMIT || l < previous)
      throw Error('Correction would erase, reorder or invalidate cues. Adjust the timing or add pins.');
    previous = l;
    return [l,r,text];
  });
  const matches = countNear(reference || [], cues);
  if (!direct && !pinned && matches < 0.55 * Math.min(reference.length, cues.length)) throw Error(UNCERTAIN);
  const {k,b} = sections[0].line;
  const evidence = sections.reduce((sum,s) => sum + (s.matches || 0),0);
  const residual = sections[0].residual ?? 0;
  const note = [
    adaptive && pinned ? 'Adaptive · ' + points.length + ' pins'
      : sections.length > 1 ? 'Adaptive · ' + sections.length + ' timing sections · Check cut boundaries'
      : '×' + k.toFixed(7) + ' ' + (b >= 0 ? '+' : '') + Math.round(b) + ' ms',
    !direct && !adaptive ? evidence + '/' + points.length + (pinned ? ' pins used' : ' patterns used') : '',
    !direct && !(adaptive && pinned) && evidence < points.length ? (points.length - evidence) + ' inconsistent matches ignored' : '',
    !direct && !adaptive ? 'Median error ' + Math.round(residual) + ' ms' : '',
    reference?.length ? matches + ' starts within 500 ms' : '',
    clipped ? clipped + ' starts clipped at zero' : ''
  ].filter(Boolean).join(' · ');
  const cutIndices=adaptive&&!pinned?sections.slice(1).map(s=>source.findIndex(c=>c[0]>=s.from)):[];
  return {cues,note,factor:k,offset:b,matches,residual,sections:sections.length,cutIndices};
}
