//! Read-only SRT diagnostics. Blank lines delimit blocks; malformed blocks are reported independently.
use crate::subtitle_text::timestamp;
use std::collections::HashSet;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Severity{Error,Warning}
#[derive(Debug)]
pub(crate) struct Issue{pub severity:Severity,pub cue:usize,pub line:usize,pub message:String}
#[derive(Default,Debug)]
pub(crate) struct Report{pub cues:usize,pub errors:usize,pub warnings:usize,pub issues:Vec<Issue>}
impl Report{
    fn add(&mut self,severity:Severity,cue:usize,line:usize,message:impl Into<String>){
        match severity{Severity::Error=>self.errors+=1,Severity::Warning=>self.warnings+=1}
        // Count all findings but bound the retained diagnostic list.
        if self.issues.len()<2000{self.issues.push(Issue{severity,cue,line,message:message.into()});}
    }
}
pub(crate) fn validate(input:&str)->Report{
    use Severity::{Error,Warning};
    let text=input.trim_start_matches('\u{feff}').replace("\r\n","\n").replace('\r',"\n");
    let mut report=Report::default();
    let mut lines=text.lines().enumerate().peekable();
    let mut seen=HashSet::new();
    let mut intervals=Vec::new();
    let mut previous_start=None;
    while lines.peek().is_some(){
        while lines.peek().is_some_and(|(_,s)|s.trim().is_empty()){lines.next();}
        let Some((line,index))=lines.next()else{break;};
        if report.cues>=50_000{report.add(Error,0,line+1,"Validation stopped at 50,000 blocks");break;}
        report.cues+=1;
        let cue=report.cues;
        match index.trim().parse::<u64>(){
            Ok(n) if n!=cue as u64=>report.add(Warning,cue,line+1,format!("Expected cue number {cue}, found {n}")),
            Err(_)=>report.add(Error,cue,line+1,"Invalid or missing numeric cue index"),
            _=>{}
        }
        let mut block=Vec::new();
        while lines.peek().is_some_and(|(_,s)|!s.trim().is_empty()){block.push(lines.next().unwrap());}
        // Recover timing when the index is missing and the first line is a timing line.
        let (timing_line,timing,dialogue)=if index.contains("-->"){(line,index,&block[..])}
        else if let Some((n,t))=block.first(){(*n,*t,&block[1..])}
        else{report.add(Error,cue,line+1,"Missing timing and dialogue");continue;};
        let content=dialogue.iter().map(|(_,s)|*s).collect::<Vec<_>>().join("\n");
        if content.trim().is_empty(){report.add(Error,cue,line+1,"Empty dialogue");}
        if content.contains('\0'){report.add(Error,cue,line+1,"Dialogue contains a NUL character");}
        if content.len()>64*1024{report.add(Error,cue,line+1,"Dialogue exceeds 64 KiB");}
        if dialogue.windows(2).any(|w|w[0].1.trim().parse::<u64>().is_ok()&&w[1].1.contains("-->")){report.add(Error,cue,line+1,"Possible missing blank separator before next cue");}
        let Some((a,b))=timing.split_once("-->")else{report.add(Error,cue,timing_line+1,"Missing timestamp arrow");continue;};
        let (Ok(start),Ok(end))=(timestamp(a.trim()),timestamp(b.trim()))else{report.add(Error,cue,timing_line+1,"Invalid timestamp");continue;};
        if end<=start{report.add(Error,cue,timing_line+1,"End must be after start");continue;}
        if previous_start.is_some_and(|p|start<p){report.add(Warning,cue,timing_line+1,"Start time is earlier than the previous cue");}
        previous_start=Some(start);
        if !seen.insert((start,end,content.clone())){report.add(Warning,cue,line+1,"Exact duplicate cue");}
        intervals.push((start,end,cue,timing_line+1));
        let duration=end-start;
        if duration<500{report.add(Warning,cue,timing_line+1,"Display duration below 0.5 seconds");}
        if duration>7000{report.add(Warning,cue,timing_line+1,"Display duration above 7 seconds");}
        let count=content.chars().filter(|c|!c.is_control()).count();
        let cps=count as f64*1000.0/duration as f64;
        if cps>20.0{report.add(Warning,cue,line+1,format!("{cps:.1} characters per second (above 20)"));}
    }
    // Sort once and track the furthest end to detect nested and out-of-order overlaps.
    intervals.sort_unstable_by_key(|i|(i.0,i.2));
    let mut furthest:Option<(u64,usize)>=None;
    for (start,end,cue,line) in intervals{
        if let Some((prior,other))=furthest{if start<prior{report.add(Warning,cue,line,format!("Overlaps cue {other} by up to {} ms",end.min(prior)-start));}}
        if furthest.is_none_or(|(prior,_)|end>prior){furthest=Some((end,cue));}
    }
    if report.cues==0{report.add(Error,0,1,"No subtitle blocks found");}
    report
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn valid(){let r=validate("1\n00:00:01,000 --> 00:00:03,000\nمرحبا\n");assert_eq!((r.cues,r.errors,r.warnings),(1,0,0));}
    #[test]fn malformed_blocks_recover(){let r=validate("1\nbad --> invalid\nx\n\n2\n00:00:03,000 --> 00:00:02,000\nx\n\n3\n00:00:04,000 --> 00:00:06,000\n");assert_eq!(r.cues,3);assert_eq!(r.errors,3);}
    #[test]fn duplicate_nested_and_numbering(){let r=validate("1\n00:00:00,000 --> 00:00:06,000\nA\n\n3\n00:00:01,000 --> 00:00:02,000\nB\n\n4\n00:00:01,000 --> 00:00:02,000\nB\n");assert_eq!(r.errors,0);assert!(r.issues.iter().any(|i|i.message.contains("duplicate")));assert_eq!(r.issues.iter().filter(|i|i.message.contains("Overlaps")).count(),2);}
    #[test]fn adjacent_not_overlapping(){let r=validate("1\n00:00:00,000 --> 00:00:01,000\nA\n\n2\n00:00:01,000 --> 00:00:02,000\nB\n");assert_eq!(r.warnings,0);}
    #[test]fn missing_index(){let r=validate("00:00:01,000 --> 00:00:02,000\nA\n");assert_eq!(r.errors,1);}
    #[test]fn missing_separator(){let r=validate("1\n00:00:01,000 --> 00:00:02,000\nA\n2\n00:00:02,000 --> 00:00:03,000\nB");assert!(r.errors>0);}
    #[test]fn bounded_findings(){let input=(0..3000).map(|_|"bad\nbad\nx\n\n").collect::<String>();let r=validate(&input);assert_eq!(r.errors,6000);assert_eq!(r.issues.len(),2000);}
    #[test]fn reading_speed(){let r=validate("1\n00:00:01,000 --> 00:00:01,100\nVery long dialogue\n");assert_eq!(r.errors,0);assert_eq!(r.warnings,2);}
}
