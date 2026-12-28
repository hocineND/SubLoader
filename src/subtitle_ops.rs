//! Local subtitle operations, independent of the UI.
use crate::subtitle_text::Cue;
use std::collections::{BTreeMap,BTreeSet};
pub(crate) fn shift(cues:&[Cue],offset:i64)->Result<Vec<Cue>,String>{
    let mut out=Vec::new();
    for cue in cues{
        let start=i128::from(cue.start_ms)+i128::from(offset);
        let end=i128::from(cue.end_ms)+i128::from(offset);
        if end<=0{continue;}
        out.push(Cue{start_ms:u64::try_from(start.max(0)).map_err(|_|"Timestamp overflow")?,end_ms:u64::try_from(end).map_err(|_|"Timestamp overflow")?,text:cue.text.clone()});
    }
    Ok(out)
}
// Keep the top track as timing reference. Only align already-overlapping,
// approximately matching boundaries; never discard short or unmatched cues.
#[cfg(test)]
fn merge_with_tolerance(top: &[Cue], bottom: &[Cue], tolerance_ms: u64) -> Result<Vec<Cue>, String> {
    let mut adjusted=bottom.to_vec();
    align_bottom(top,&mut adjusted,tolerance_ms)?;
    merge(top,&adjusted)
}

pub(crate) fn align_bottom(top:&[Cue], bottom:&mut [Cue], tolerance_ms:u64) -> Result<(),String> {
    if tolerance_ms == 0 {return Ok(());}
    if top.iter().chain(bottom.iter()).any(|c| c.end_ms <= c.start_ms) {
        return Err("Merge requires positive-duration cues.".into());
    }
    let tolerance_ms = tolerance_ms.min(1000);
    let mut starts: Vec<_> = top.iter().collect();
    let mut ends = starts.clone();
    starts.sort_unstable_by_key(|c| c.start_ms);
    ends.sort_unstable_by_key(|c| c.end_ms);

    let mut order: Vec<_> = (0..bottom.len()).collect();
    order.sort_unstable_by_key(|&i| (bottom[i].start_ms, bottom[i].end_ms));
    let mut previous_end = 0;
    for (pos, &i) in order.iter().enumerate() {
        let c = &bottom[i];
        let next_start = order.get(pos + 1).map(|&j| bottom[j].start_ms).unwrap_or(u64::MAX);
        // Existing same-track overlaps are left untouched.
        if previous_end > c.start_ms || next_start < c.end_ms {
            previous_end = previous_end.max(c.end_ms);
            continue;
        }
        let start = nearby_boundary(&starts, c, true, tolerance_ms).unwrap_or(c.start_ms);
        let end = nearby_boundary(&ends, c, false, tolerance_ms).unwrap_or(c.end_ms);
        if start >= previous_end && end <= next_start && start < end
            && start < c.end_ms && c.start_ms < end {
            bottom[i].start_ms = start;
            bottom[i].end_ms = end;
        }
        previous_end = previous_end.max(bottom[i].end_ms);
    }
    Ok(())
}

fn nearby_boundary(sorted: &[&Cue], cue: &Cue, start: bool, tolerance: u64) -> Option<u64> {
    let boundary = |c: &Cue| if start { c.start_ms } else { c.end_ms };
    let target = boundary(cue);
    let lo = sorted.partition_point(|c| boundary(c) < target.saturating_sub(tolerance));
    let hi = sorted.partition_point(|c| boundary(c) <= target.saturating_add(tolerance));
    if hi - lo > 32 { return None; }
    let mut best: Option<(u64, u64)> = None;
    let mut ambiguous = false;
    for c in &sorted[lo..hi] {
        if c.start_ms >= cue.end_ms || cue.start_ms >= c.end_ms { continue; }
        let value = boundary(c);
        let distance = target.abs_diff(value);
        match best {
            None => { best = Some((distance, value)); ambiguous = false; }
            Some((d, _)) if distance < d => { best = Some((distance, value)); ambiguous = false; }
            Some((d, v)) if distance == d && value != v => ambiguous = true,
            _ => {}
        }
    }
    if ambiguous { None } else { best.map(|(_, value)| value) }
}

#[cfg(test)]
fn merge(top: &[Cue], bottom: &[Cue]) -> Result<Vec<Cue>, String> {
    Ok(merge_tracks(top, bottom)?.cues)
}

// Keep the exact UTF-8 boundary of the top track in each combined cue.
// Either source can itself contain line breaks. Avoid duplicating all text for comparison.
#[derive(Debug)]
pub(crate) struct Merged {
    pub cues: Vec<Cue>,
    top_bytes: Vec<usize>,
}

impl Merged {
    pub fn lines(&self, index: usize) -> (&str, &str) {
        let (top, rest) = self.cues[index].text.split_at(self.top_bytes[index]);
        let bottom = if top.is_empty() {
            rest
        } else {
            rest.strip_prefix('\n').unwrap_or(rest)
        };
        (top, bottom)
    }
}

// Sweep cue boundaries: preserve both tracks, including unmatched intervals.
pub(crate) fn merge_tracks(top: &[Cue], bottom: &[Cue]) -> Result<Merged, String> {
    const MAX_OUTPUT_BYTES: usize = 16 * 1024 * 1024;
    let mut output_bytes = 0usize;
    let mut work = 0usize;
    let mut events: BTreeMap<u64, Vec<(bool, bool, usize)>> = BTreeMap::new();
    for (second, track) in [(false, top), (true, bottom)] {
        for (i, c) in track.iter().enumerate() {
            if c.end_ms <= c.start_ms {
                return Err("Merge requires positive-duration cues.".into());
            }
            events.entry(c.start_ms).or_default().push((second, true, i));
            events.entry(c.end_ms).or_default().push((second, false, i));
        }
    }
    let mut active = [BTreeSet::<usize>::new(), BTreeSet::<usize>::new()];
    let mut previous = None;
    let mut out: Vec<Cue> = Vec::new();
    let mut top_bytes = Vec::new();
    for (time, changes) in events {
        if let Some(start) = previous {
            if start < time && (!active[0].is_empty() || !active[1].is_empty()) {
                let count = active[0].len() + active[1].len();
                work = work.saturating_add(count);
                if count > 256 || work > 2_000_000 {
                    return Err("Too many overlapping cues for a safe merge.".into());
                }
                let bytes = active[0]
                    .iter()
                    .map(|&i| top[i].text.len())
                    .chain(active[1].iter().map(|&i| bottom[i].text.len()))
                    .fold(count.saturating_sub(1), usize::saturating_add);
                if bytes > MAX_OUTPUT_BYTES.saturating_sub(output_bytes) {
                    return Err("Merged subtitle exceeds the 16 MiB text limit.".into());
                }
                if bytes > 64 * 1024 {
                    return Err("Merged cue exceeds 64 KiB.".into());
                }
                let mut text = String::with_capacity(bytes);
                for &i in &active[0] {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&top[i].text);
                }
                let split = text.len();
                for &i in &active[1] {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&bottom[i].text);
                }
                // Identical adjacent dialogue can switch speakers or tracks.
                if let Some(last) = out
                    .last_mut()
                    .filter(|c| c.end_ms == start && c.text == text && top_bytes.last() == Some(&split))
                {
                    last.end_ms = time;
                } else {
                    output_bytes += bytes;
                    top_bytes.push(split);
                    out.push(Cue {
                        start_ms: start,
                        end_ms: time,
                        text,
                    });
                }
            }
        }
        for (second, add, i) in changes {
            let set = &mut active[usize::from(second)];
            if add {
                set.insert(i);
            } else {
                set.remove(&i);
            }
        }
        previous = Some(time);
    }
    Ok(Merged { cues: out, top_bytes })
}

#[cfg(test)]mod tests{
    use super::*;
    fn c(a:u64,b:u64,t:&str)->Cue{Cue{start_ms:a,end_ms:b,text:t.into()}}
    #[test]fn shifts_and_clips(){assert_eq!(shift(&[c(100,300,"a"),c(0,20,"b")],-200).unwrap(),vec![c(0,100,"a")]);assert_eq!(shift(&[c(0,100,"a")],500).unwrap(),vec![c(500,600,"a")]);}
    #[test]fn merge_preserves_unmatched_and_overlap(){assert_eq!(merge(&[c(0,200,"Hallo")],&[c(100,300,"مرحبا")]).unwrap(),vec![c(0,100,"Hallo"),c(100,200,"Hallo\nمرحبا"),c(200,300,"مرحبا")]);}
    #[test]fn tolerance_eliminates_micro_fragments(){assert_eq!(merge_with_tolerance(&[c(18060,20062,"Hallo")],&[c(17976,20144,"مرحبا")],150).unwrap(),vec![c(18060,20062,"Hallo\nمرحبا")]);}
    #[test]fn short_tail_is_absorbed_without_losing_dialogue(){
        let a=[c(42376,45169,"Top")];
        let b=[c(42376,45003,"Bottom")];
        assert_eq!(merge_with_tolerance(&a,&b,200).unwrap(),vec![c(42376,45169,"Top\nBottom")]);
        assert_eq!(merge_with_tolerance(&a,&b,0).unwrap().len(),2);
    }
    #[test]fn tolerance_can_be_disabled(){let a=[c(100,300,"a")];let b=[c(90,310,"b")];assert_eq!(merge_with_tolerance(&a,&b,0),merge(&a,&b));}
    #[test]fn preserves_unmatched_short_cue(){assert_eq!(merge_with_tolerance(&[c(1000,2000,"a")],&[c(900,950,"b")],150).unwrap(),vec![c(900,950,"b"),c(1000,2000,"a")]);}
    #[test]fn one_to_many_keeps_internal_boundary(){assert_eq!(merge_with_tolerance(&[c(1000,3000,"a")],&[c(950,2000,"b"),c(2000,3050,"c")],150).unwrap(),vec![c(1000,2000,"a\nb"),c(2000,3000,"a\nc")]);}
    #[test]fn rejects_excessive_overlap(){let track=vec![c(0,100,"x");257];assert!(merge(&track,&[]).is_err());}
    #[test]fn rejects_zero_duration(){assert!(merge(&[c(1,1,"x")],&[]).is_err());}
    #[test]fn merge_same_track_overlap(){assert_eq!(merge(&[c(0,100,"a"),c(50,150,"b")],&[]).unwrap(),vec![c(0,50,"a"),c(50,100,"a\nb"),c(100,150,"b")]);}
}
