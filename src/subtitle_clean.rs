//! Conservative, opt-in SRT cleanup. No dialogue or timing inference.
use crate::subtitle_text::Cue;
use std::collections::HashSet;
#[derive(Clone,Copy,Debug)]
pub(crate) struct Options{pub trim:bool,pub duplicates:bool,pub sort:bool}
impl Default for Options{fn default()->Self{Self{trim:true,duplicates:true,sort:false}}}
#[derive(Default,Debug,PartialEq,Eq)]
pub(crate) struct Stats{pub trimmed:usize,pub duplicates:usize,pub reordered:bool}
pub(crate) fn clean(mut cues:Vec<Cue>,options:Options)->(Vec<Cue>,Stats){
    let mut stats=Stats::default();
    if options.trim{
        for c in &mut cues{
            // Preserve leading indentation, internal spacing, tags and direction marks.
            let text=c.text.split('\n').map(|l|l.trim_end_matches([' ','\t'])).collect::<Vec<_>>().join("\n");
            if text!=c.text{c.text=text;stats.trimmed+=1;}
        }
    }
    if options.duplicates{
        // Borrow text keys during the scan; only remove cues with identical text AND interval.
        let mut seen=HashSet::with_capacity(cues.len());
        let keep:Vec<bool>=cues.iter().map(|c|seen.insert((c.start_ms,c.end_ms,c.text.as_str()))).collect();
        drop(seen);
        let before=cues.len();let mut i=0;
        cues.retain(|_|{let retain=keep[i];i+=1;retain});
        stats.duplicates=before-cues.len();
    }
    if options.sort&&!cues.windows(2).all(|p|p[0].start_ms<=p[1].start_ms){
        cues.sort_by_key(|c|c.start_ms);stats.reordered=true;
    }
    (cues,stats)
}
#[cfg(test)]mod tests{
    use super::*;
    fn c(a:u64,b:u64,t:&str)->Cue{Cue{start_ms:a,end_ms:b,text:t.into()}}
    #[test]fn exact_duplicates_only(){
        let a=c(0,1000,"Hallo");let b=c(1000,2000,"Hallo");let d=c(0,1000,"مرحبا");let e=c(0,1100,"Hallo");
        let (out,s)=clean(vec![a.clone(),b.clone(),a.clone(),d.clone(),e.clone()],Options::default());
        assert_eq!(out,vec![a,b,d,e]);assert_eq!(s.duplicates,1);
    }
    #[test]fn trims_without_destroying_dialogue(){
        let (out,s)=clean(vec![c(0,100,"  Hallo \t\nمرحبا  ")],Options::default());
        assert_eq!(out[0].text,"  Hallo\nمرحبا");assert_eq!(s.trimmed,1);
    }
    #[test]fn sort_is_opt_in_and_stable(){
        let a=c(100,200,"a");let b=c(0,100,"b");let d=c(0,150,"d");
        let (out,s)=clean(vec![a.clone(),b.clone(),d.clone()],Options{trim:false,duplicates:false,sort:true});
        assert_eq!(out,vec![b,d,a]);assert!(s.reordered);
    }
    #[test]fn disabled_options_preserve_input(){
        let a=c(100,200," x ");let input=vec![a.clone(),a,c(0,100,"b")];
        let (out,s)=clean(input.clone(),Options{trim:false,duplicates:false,sort:false});
        assert_eq!(out,input);assert_eq!(s,Stats::default());
    }
}
