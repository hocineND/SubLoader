//! Conservative same-language reference synchronization using unique exact normalized dialogue.
use crate::subtitle_text::Cue;
use std::collections::HashMap;
#[derive(Debug)]
pub(crate) struct Estimate{pub offset_ms:f64,pub scale:f64,pub anchors:usize,pub matched:usize,pub residual_ms:f64}
fn key(text:&str)->String{text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()}
fn unique(cues:&[Cue])->HashMap<String,Option<u64>>{
    let mut map=HashMap::new();
    for c in cues{
        let k=key(&c.text);
        if k.chars().count()<8{continue;}
        map.entry(k).and_modify(|v|*v=None).or_insert(Some(c.start_ms));
    }
    map
}
fn median(mut values:Vec<f64>)->f64{
    values.sort_by(f64::total_cmp);
    let n=values.len();
    if n%2==0{(values[n/2-1]+values[n/2])/2.0}else{values[n/2]}
}
pub(crate) fn synchronize(source:&[Cue],reference:&[Cue],drift:bool)->Result<(Vec<Cue>,Estimate),String>{
    if source.iter().chain(reference).any(|c|c.end_ms<=c.start_ms||c.end_ms>7*24*3600*1000){return Err("Synchronization requires positive-duration cues within a seven-day timeline.".into());}
    let a=unique(source);let b=unique(reference);
    let mut anchors:Vec<(f64,f64)>=a.iter().filter_map(|(k,x)|Some(((*x)? as f64,(*b.get(k)?)? as f64))).collect();
    anchors.sort_by(|a,b|a.0.total_cmp(&b.0).then_with(||a.1.total_cmp(&b.1)));
    if anchors.len()<6{return Err("Need at least six unique matching dialogue cues in the same language.".into());}
    let span=anchors.last().unwrap().0-anchors[0].0;
    if span<30_000.0{return Err("Matching cues must span at least 30 seconds.".into());}
    let matched=anchors.len();
    let mut scale=1.0;
    if drift{
        // Fixed-size deterministic sample, robust median of slopes across distant anchors.
        if span<120_000.0{return Err("Drift estimation requires matching cues spanning at least two minutes.".into());}
        let n=anchors.len().min(64);
        let sampled:Vec<_>=(0..n).map(|i|anchors[i*(anchors.len()-1)/(n-1)]).collect();
        let mut slopes=Vec::new();
        for i in 0..n{for j in i+1..n{
            let dx=sampled[j].0-sampled[i].0;
            if dx>=60_000.0{slopes.push((sampled[j].1-sampled[i].1)/dx);}
        }}
        if slopes.is_empty(){return Err("Not enough separated anchors for drift estimation.".into());}
        scale=median(slopes);
        if !(0.9..=1.1).contains(&scale){return Err("Estimated speed change exceeds safe range (±10%).".into());}
    }
    let offset=median(anchors.iter().map(|(x,y)|y-scale*x).collect());
    if offset.abs()>600_000.0{return Err("Estimated offset exceeds ±10 minutes.".into());}
    let residuals:Vec<f64>=anchors.iter().map(|(x,y)|(y-(scale*x+offset)).abs()).collect();
    let inliers:Vec<_>=anchors.iter().zip(&residuals).filter(|(_,r)|**r<=350.0).map(|(a,_)|*a).collect();
    if inliers.len()<6||inliers.len()*5<matched*4||inliers.last().unwrap().0-inliers[0].0<30_000.0{
        return Err("Inconsistent timing matches: synchronization refused. Check the reference or use manual timing.".into());
    }
    if drift&&inliers.last().unwrap().0-inliers[0].0<120_000.0{return Err("Reliable drift matches do not cover two minutes.".into());}
    let earliest=source.iter().map(|c|c.start_ms).min().ok_or("Empty source")? as f64;
    let latest=source.iter().map(|c|c.start_ms).max().unwrap() as f64;
    let total_span=latest-earliest;
    // Do not extrapolate a fit from a tiny shared fragment of a different cut.
    if inliers[0].0-earliest>total_span*0.25||latest-inliers.last().unwrap().0>total_span*0.25{
        return Err("Reliable matches do not cover the beginning and end of the source timeline.".into());
    }
    let residual=median(residuals);
    let transform=|ms:u64|->Result<u64,String>{
        let v=(scale*ms as f64+offset).round();
        if !v.is_finite()||v<0.0||v>=u64::MAX as f64{return Err("Adjusted timestamps would be negative or overflow; no cues were removed.".into());}
        Ok(v as u64)
    };
    let mut out=Vec::with_capacity(source.len());
    for c in source{
        let start_ms=transform(c.start_ms)?;let end_ms=transform(c.end_ms)?;
        if end_ms<=start_ms{return Err("Adjusted cue duration would be nonpositive.".into());}
        out.push(Cue{start_ms,end_ms,text:c.text.clone()});
    }
    Ok((out,Estimate{offset_ms:offset,scale,anchors:inliers.len(),matched,residual_ms:residual}))
}
#[cfg(test)]mod tests{
    use super::*;
    fn track()->Vec<Cue>{(0..10).map(|i|Cue{start_ms:20_000+i*20_000,end_ms:21_000+i*20_000,text:format!("Unique dialogue number {i}")}).collect()}
    #[test]fn offset(){let a=track();let mut b=a.clone();for c in &mut b{c.start_ms+=2500;c.end_ms+=2500;}let (out,e)=synchronize(&a,&b,false).unwrap();assert_eq!(out,b);assert_eq!(e.offset_ms,2500.0);}
    #[test]fn drift(){let a=track();let mut b=a.clone();for c in &mut b{c.start_ms=c.start_ms*104/100+1000;c.end_ms=c.end_ms*104/100+1000;}let (out,e)=synchronize(&a,&b,true).unwrap();assert_eq!(out,b);assert!((e.scale-1.04).abs()<0.00001);}
    #[test]fn rejects_inconsistent(){let a=track();let mut b=a.clone();for (i,c) in b.iter_mut().enumerate(){c.start_ms+=i as u64*1000;c.end_ms+=i as u64*1000;}assert!(synchronize(&a,&b,false).is_err());}
    #[test]fn rejects_unrelated(){let a=track();let mut b=a.clone();for c in &mut b{c.text="Other dialogue".into();}assert!(synchronize(&a,&b,false).is_err());}
    #[test]fn rejects_partial_coverage(){let mut a=track();a.push(Cue{start_ms:900_000,end_ms:901_000,text:"Unmatched later scene".into()});assert!(synchronize(&a,&track(),false).is_err());}
    #[test]fn rejects_negative(){let mut a=track();a.insert(0,Cue{start_ms:0,end_ms:1000,text:"Unmatched opening line".into()});let mut b=track();for c in &mut b{c.start_ms-=5000;c.end_ms-=5000;}assert!(synchronize(&a,&b,false).is_err());}
}
