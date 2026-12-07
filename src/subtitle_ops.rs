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
// Sweep cue boundaries: preserve both tracks, including unmatched intervals.
pub(crate) fn merge(top:&[Cue],bottom:&[Cue])->Result<Vec<Cue>,String>{
    const MAX_OUTPUT_BYTES:usize=16*1024*1024;
    let mut output_bytes=0usize;
    let mut work=0usize;
    let mut events:BTreeMap<u64,Vec<(bool,bool,usize)>>=BTreeMap::new();
    for (second,track) in [(false,top),(true,bottom)]{
        for (i,c) in track.iter().enumerate(){
            if c.end_ms<=c.start_ms{return Err("Merge requires positive-duration cues.".into());}
            events.entry(c.start_ms).or_default().push((second,true,i));
            events.entry(c.end_ms).or_default().push((second,false,i));
        }
    }
    let mut active=[BTreeSet::<usize>::new(),BTreeSet::<usize>::new()];
    let mut previous=None;
    let mut out:Vec<Cue>=Vec::new();
    for (time,changes) in events{
        if let Some(start)=previous{
            if start<time&&(!active[0].is_empty()||!active[1].is_empty()){
                let count=active[0].len()+active[1].len();
                work=work.saturating_add(count);
                if count>256||work>2_000_000{return Err("Too many overlapping cues for a safe merge.".into());}
                let bytes=active[0].iter().map(|&i|top[i].text.len()).chain(active[1].iter().map(|&i|bottom[i].text.len())).fold(count.saturating_sub(1),usize::saturating_add);
                if bytes>MAX_OUTPUT_BYTES.saturating_sub(output_bytes){return Err("Merged subtitle exceeds the 16 MiB text limit.".into());}
                if bytes>64*1024{return Err("Merged cue exceeds 64 KiB.".into());}
                let text=active[0].iter().map(|&i|top[i].text.as_str()).chain(active[1].iter().map(|&i|bottom[i].text.as_str())).collect::<Vec<_>>().join("\n");
                if let Some(last)=out.last_mut(){
                    if last.end_ms==start&&last.text==text{last.end_ms=time;}else{output_bytes+=bytes;out.push(Cue{start_ms:start,end_ms:time,text});}
                }else{output_bytes+=bytes;out.push(Cue{start_ms:start,end_ms:time,text});}
            }
        }
        for (second,add,i) in changes{
            let set=&mut active[usize::from(second)];
            if add{set.insert(i);}else{set.remove(&i);}
        }
        previous=Some(time);
    }
    Ok(out)
}
#[cfg(test)]mod tests{
    use super::*;
    fn c(a:u64,b:u64,t:&str)->Cue{Cue{start_ms:a,end_ms:b,text:t.into()}}
    #[test]fn shifts_and_clips(){assert_eq!(shift(&[c(100,300,"a"),c(0,20,"b")],-200).unwrap(),vec![c(0,100,"a")]);assert_eq!(shift(&[c(0,100,"a")],500).unwrap(),vec![c(500,600,"a")]);}
    #[test]fn merge_preserves_unmatched_and_overlap(){assert_eq!(merge(&[c(0,200,"Hallo")],&[c(100,300,"مرحبا")]).unwrap(),vec![c(0,100,"Hallo"),c(100,200,"Hallo\nمرحبا"),c(200,300,"مرحبا")]);}
    #[test]fn rejects_excessive_overlap(){let track=vec![c(0,100,"x");257];assert!(merge(&track,&[]).is_err());}
    #[test]fn rejects_zero_duration(){assert!(merge(&[c(1,1,"x")],&[]).is_err());}
    #[test]fn merge_same_track_overlap(){assert_eq!(merge(&[c(0,100,"a"),c(50,150,"b")],&[]).unwrap(),vec![c(0,50,"a"),c(50,100,"a\nb"),c(100,150,"b")]);}
}
