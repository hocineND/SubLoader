// Local, timing-independent candidate anchors. Only high-confidence, ordered
// pairs are returned. The caller must still check the inferred timing map.
import {translations} from './concepts.mjs';
import {lexicon} from './lexicon.mjs';

const replacements = {'أ':'ا','إ':'ا','آ':'ا','ٱ':'ا','ى':'ي','ة':'ه','ä':'ae','ö':'oe','ü':'ue','ß':'ss'};
const clean = text => text.replace(/[\u0640\u064b-\u065f\u0670]/gu,'')
  .replace(/[٠-٩۰-۹]/gu, d => String(d.charCodeAt(0) & 15));
const normalize = token => token.toLowerCase().replace(/[أإآٱىةäöüß]/gu, c => replacements[c]);

// Reject spellings with multiple distinct senses in the compact dictionary.
const concepts = new Map();
function initialize(){
  if(concepts.size)return;
  for (const [id,row] of lexicon.trim().split(/\r?\n/).entries()) {
    for (const word of row.trim().split(/\s+/)) {
      const key = normalize(clean(word));
      concepts.set(key, concepts.has(key) && concepts.get(key) !== id ? null : id);
    }
  }
  const extra = new Map();
  for (const [id,row] of translations.trim().split('\n').entries()) {
    for (const word of row.split('\t')) {
      const key = normalize(clean(word));
      if (key.length < 2 || concepts.has(key)) continue;
      const sense = 1000000 + id;
      extra.set(key, extra.has(key) && extra.get(key) !== sense ? null : sense);
    }
  }
  for (const [key,value] of extra) concepts.set(key,value);
}
function concept(word) {
  if (concepts.has(word)) return concepts.get(word);
  if (word.startsWith('ال') && word.length >= 5 && concepts.has(word.slice(2))) {
    return concepts.get(word.slice(2));
  }
  if (/^[وفبلك]/u.test(word) && word.length >= 4) {
    const bare = word.slice(1);
    if (concepts.has(bare)) return concepts.get(bare);
    if (bare.startsWith('ال') && bare.length >= 5) return concepts.get(bare.slice(2));
  }
}
function features([,,text]) {
  const keys = new Set(), numbers = new Set();
  const line = clean(Array.from(text.slice(0,2000)).slice(0,1000).join(''));
  const words = (line.match(/[\p{L}]+|[0-9]+/gu) || []).slice(0,100);
  for (const token of words) {
    const word = normalize(token);
    const id = concept(word);
    if (/^[0-9]{2,}$/.test(word)) {
      numbers.add(word);
      keys.add(word);
    } else if (typeof id === 'number') keys.add(id);
    else if (id === undefined && /^[A-ZÄÖÜ][a-zA-ZÄÖÜäöüß]{3,}$/.test(token)) keys.add(word);
    if (keys.size >= 32) break;
  }
  return {keys,numbers,length:words.length,question:/[?؟]/u.test(line)};
}

function invertedIndex(rows) {
  const index = new Map();
  for (let i=0; i<rows.length; i++) {
    for (const key of rows[i].keys) {
      if (!index.has(key)) index.set(key, []);
      index.get(key).push(i);
    }
  }
  return index;
}

// Keep the two highest scores on each axis. A time-independent duplicate
// cannot become confident merely because it appears at a convenient index.
const ranks = n => Array.from({length:n}, () => ({best:-Infinity,second:-Infinity,index:-1}));
function update(rank,index,score) {
  if (score > rank.best) {
    rank.second = rank.best;
    rank.best = score;
    rank.index = index;
  } else if (score > rank.second) rank.second = score;
}
function mutual(left,right,min,margin,penalty) {
  const pairs = [];
  for (const [i,r] of left.entries()) {
    const j = r.index;
    if (j < 0 || r.best < min || right[j].index !== i) continue;
    const distance = Math.abs((i+0.5)/left.length - (j+0.5)/right.length);
    const score = r.best - penalty*distance;
    if (score - Math.max(r.second,right[j].second) >= margin) pairs.push({i,j,score});
  }
  return pairs;
}

// Select the maximum-weight increasing chain via prefix maxima over source
// indices. Mutual matches are already unique and ordered by reference index.
function chain(pairs,n) {
  const tree = new Int32Array(n+1).fill(-1);
  function better(a,b) {
    if (a < 0) return b;
    if (b < 0) return a;
    if (pairs[a].total === pairs[b].total) return Math.min(a,b);
    return pairs[a].total > pairs[b].total ? a : b;
  }
  let end = -1;
  for (const [k,p] of pairs.entries()) {
    let prev = -1;
    for (let t=p.j; t>0; t-=t&-t) prev = better(prev,tree[t]);
    p.prev = prev;
    p.total = p.score + (prev < 0 ? 0 : pairs[prev].total);
    for (let t=p.j+1; t<=n; t+=t&-t) tree[t] = better(tree[t],k);
    end = better(end,k);
  }
  const result = [];
  for (let i=end; i>=0; i=pairs[i].prev) result.push(pairs[i]);
  return result.reverse();
}

function pins(pairs) {
  if (pairs.length < 2) return '';
  const count = Math.min(100,pairs.length);
  return Array.from({length:count}, (_,k) => {
    const {i,j} = pairs[Math.round(k*(pairs.length-1)/(count-1))];
    return (i+1) + '=' + (j+1);
  }).join(',');
}

export function lexicalPins(reference,source) {
  if (reference.length < 2 || source.length < 2) return '';
  initialize();
  const a = reference.map(features), b = source.map(features);
  const ai = invertedIndex(a), bi = invertedIndex(b);
  const cap = n => Math.min(32,Math.max(3,Math.floor(n*0.12)));
  for (const row of [...a,...b]) {
    for (const key of row.keys) {
      if (ai.get(key)?.length > cap(a.length) || bi.get(key)?.length > cap(b.length))
        row.keys.delete(key);
    }
  }
  const left = ranks(a.length), right = ranks(b.length);
  const weights = new Float64Array(b.length), hits = new Uint8Array(b.length);
  const unique = new Uint8Array(b.length);
  for (const [i,x] of a.entries()) {
    const touched = [];
    for (const key of x.keys) {
      const postings = bi.get(key);
      if (!postings) continue;
      const weight = (typeof key === 'string' ? 3 : 2) / (ai.get(key).length + postings.length);
      for (const j of postings) {
        if (!hits[j]) {
          touched.push(j);
          unique[j] = ai.get(key).length === 1 && postings.length === 1;
        }
        weights[j] += weight;
        hits[j]++;
      }
    }
    for (const j of touched) {
      const y = b[j], count = hits[j], weight = weights[j];
      weights[j] = hits[j] = 0;
      const len = Math.max(x.length,y.length);
      if (count === 1 && (!unique[j] || (weight < 1.5 && len > 5))) continue;
      if (x.numbers.size && y.numbers.size && ![...x.numbers].some(d => y.numbers.has(d))) continue;
      const score = weight + 0.8*count/(x.keys.size+y.keys.size) +
        0.15*Math.min(x.length,y.length)/len + (x.question && y.question ? 0.10 : 0);
      update(left[i],j,score);
      update(right[j],i,score);
    }
  }
  let r = -1, s = -1;
  return pins(chain(mutual(left,right,1.10,0.14,0.35),b.length).filter(({i,j}) => {
    if (reference[i][0] <= r || source[j][0] <= s) return false;
    r = reference[i][0];
    s = source[j][0];
    return true;
  }));
}

// Vectors are already normalized by the embedding model. Refuse malformed
// batches rather than emitting plausible-looking pins at the wrong positions.
export function vectorPins(refVectors, srcVectors, refIndices, srcIndices) {
  const dimensions = refVectors?.[0]?.length;
  if (!dimensions || dimensions > 4096) return '';
  for (const [vectors,indices] of [[refVectors,refIndices],[srcVectors,srcIndices]]) {
    if (!vectors || vectors.length < 2 || vectors.length > 256 || vectors.length !== indices?.length) return '';
    for (let i=0; i<vectors.length; i++) {
      if (!Number.isSafeInteger(indices[i]) || indices[i] < 0 || (i && indices[i] <= indices[i-1])) return '';
      const v = vectors[i];
      if (v?.length !== dimensions) return '';
      let norm = 0;
      for (let h=0; h<dimensions; h++) norm += v[h]*v[h];
      if (!(Math.abs(norm-1) < 0.02)) return '';
    }
  }
  const left = ranks(refVectors.length), right = ranks(srcVectors.length);
  for (let i=0; i<left.length; i++) {
    for (let j=0; j<right.length; j++) {
      const u = refVectors[i], v = srcVectors[j];
      let score = 0;
      for (let h=0; h<dimensions; h++) score += u[h]*v[h];
      update(left[i],j,score);
      update(right[j],i,score);
    }
  }
  const matches = chain(mutual(left,right,0.65,0.05,0.10),right.length);
  return pins(matches.map(({i,j}) => ({i:refIndices[i],j:srcIndices[j]})));
}
