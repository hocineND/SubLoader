//! Shared SRT cue representation and strict parser.
#![allow(dead_code)]
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct Cue {pub start_ms:u64,pub end_ms:u64,pub text:String}
pub(crate) fn timestamp(s:&str)->Result<u64,String>{
    let (h,rest)=s.split_once(':').ok_or("Invalid timestamp")?;
    let (m,rest)=rest.split_once(':').ok_or("Invalid timestamp")?;
    let (sec,ms)=rest.split_once(',').ok_or("Invalid timestamp")?;
    if h.len()<2||m.len()!=2||sec.len()!=2||ms.len()!=3||![h,m,sec,ms].iter().all(|v|v.bytes().all(|c|c.is_ascii_digit())){return Err("Invalid timestamp".into());}
    let parse=|v:&str|v.parse::<u64>().map_err(|_|"Invalid timestamp".to_owned());
    let (h,m,sec,ms)=(parse(h)?,parse(m)?,parse(sec)?,parse(ms)?);
    if m>=60||sec>=60{return Err("Invalid timestamp range".into());}
    h.checked_mul(3600000).and_then(|n|n.checked_add(m*60000+sec*1000+ms)).ok_or("Timestamp overflow".into())
}
pub(crate) fn format_time(ms:u64)->String{format!("{:02}:{:02}:{:02},{:03}",ms/3600000,ms/60000%60,ms/1000%60,ms%1000)}
pub(crate) fn parse_srt(input:&str)->Result<Vec<Cue>,String>{
    let normalized=input.trim_start_matches('\u{feff}').replace("\r\n","\n").replace('\r',"\n");
    let mut cues=Vec::new();
    let mut lines=normalized.lines().peekable();
    while lines.peek().is_some(){
        while lines.peek().is_some_and(|s|s.trim().is_empty()){lines.next();}
        let Some(index)=lines.next()else{break;};
        index.trim().parse::<u64>().map_err(|_|"Invalid cue index")?;
        let timing=lines.next().ok_or("Missing timing")?;
        let (start,end)=timing.split_once("-->").ok_or("Invalid timing")?;
        let start_ms=timestamp(start.trim())?;
        let end_ms=timestamp(end.trim())?;
        if end_ms<=start_ms{return Err("Cue end must be after start".into());}
        let mut text=Vec::new();
        while lines.peek().is_some_and(|s|!s.trim().is_empty()){text.push(lines.next().unwrap());}
        if text.is_empty(){return Err("Empty cue".into());}
        if cues.len()>=50_000{return Err("SRT exceeds 50,000 cues.".into());}
        let text=text.join("\n");
        if text.len()>64*1024{return Err("A cue exceeds 64 KiB.".into());}
        cues.push(Cue{start_ms,end_ms,text});
    }
    Ok(cues)
}
pub(crate) fn write_srt(cues:&[Cue])->String{
    cues.iter().enumerate().map(|(i,c)|format!("{}\n{} --> {}\n{}\n\n",i+1,format_time(c.start_ms),format_time(c.end_ms),c.text)).collect::<Vec<_>>().join("")
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn unicode_multiline_roundtrip(){let s="\u{feff}1\r\n00:00:01,000 --> 00:00:02,005\r\nHallo\r\nمرحبا\r\n\r\n";let cues=parse_srt(s).unwrap();assert_eq!(cues[0].text,"Hallo\nمرحبا");assert_eq!(parse_srt(&write_srt(&cues)).unwrap(),cues);}
    #[test]fn rejects_oversized_cue(){let s=format!("1\n00:00:01,000 --> 00:00:02,000\n{}", "x".repeat(65537));assert!(parse_srt(&s).is_err());}
    #[test]fn rejects_bad_timing(){assert!(parse_srt("1\n00:01:00,000 --> 00:00:00,000\nX").is_err());assert!(timestamp("00:99:00,000").is_err());}
}
