//! Plain dialogue and timestamp conversion; rich format metadata is not retained.
use crate::subtitle_text::{Cue,parse_srt,write_srt,timestamp,format_time};
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) enum Format{#[default] Srt,Vtt,Ass,Ssa}
impl Format{
    pub(crate) const ALL:[Self;4]=[Self::Srt,Self::Vtt,Self::Ass,Self::Ssa];
    pub(crate) fn ext(self)->&'static str{match self{Self::Srt=>"srt",Self::Vtt=>"vtt",Self::Ass=>"ass",Self::Ssa=>"ssa"}}
    pub(crate) fn label(self)->&'static str{match self{Self::Srt=>"SubRip (SRT)",Self::Vtt=>"WebVTT",Self::Ass=>"Advanced SubStation Alpha (ASS)",Self::Ssa=>"SubStation Alpha (SSA)"}}
    pub(crate) fn from_path(p:&std::path::Path)->Result<Self,String>{
        let ext=p.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
        Self::ALL.into_iter().find(|f|f.ext()==ext).ok_or("Unsupported subtitle extension".into())
    }
}
fn push(cues:&mut Vec<Cue>,start_ms:u64,end_ms:u64,text:String)->Result<(),String>{
    if end_ms<=start_ms{return Err("Cue end must be after start".into());}
    if text.trim().is_empty()||text.lines().any(|l|l.trim().is_empty())||text.ends_with('\n')||text.contains('\0'){return Err("Empty or invalid dialogue lines".into());}
    if cues.len()>=50_000||text.len()>64*1024{return Err("Subtitle cue limit exceeded".into());}
    cues.push(Cue{start_ms,end_ms,text});Ok(())
}
fn vtt_time(s:&str)->Result<u64,String>{
    if !s.contains('.')||s.contains(','){return Err("Invalid WebVTT timestamp".into());}
    let s=s.replace('.',",");
    if s.matches(':').count()==1{timestamp(&format!("00:{s}"))}else{timestamp(&s)}
}
fn ass_time(s:&str)->Result<u64,String>{
    let (h,rest)=s.trim().split_once(':').ok_or("Invalid ASS/SSA timestamp")?;
    let (clock,cs)=rest.split_once('.').ok_or("Invalid ASS/SSA timestamp")?;
    if h.is_empty()||cs.len()!=2{return Err("Invalid ASS/SSA timestamp".into());}
    let h=h.parse::<u64>().map_err(|_|"Invalid hour")?;
    timestamp(&format!("{h:02}:{clock},{cs}0"))
}
pub(crate) const ASS_HEADER:&str="[Script Info]\nScriptType: v4.00+\nPlayResX: 384\nPlayResY: 288\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
pub(crate) fn ass_stamp(ms:u64)->String{
    format!("{}:{:02}:{:02}.{:02}",ms/3_600_000,ms/60_000%60,ms/1000%60,ms/10%100)
}
fn plain_markup(s:&str)->String{
    // Remove known HTML-style subtitle markup only; preserve ordinary angle brackets.
    let mut out=String::new();let mut rest=s;
    while let Some(i)=rest.find('<'){
        out.push_str(&rest[..i]);rest=&rest[i..];
        if let Some(j)=rest[1..].find(['<','>']).map(|i|i+1).filter(|&i|rest.as_bytes()[i]==b'>'){
            let tag=&rest[1..j];let low=tag.to_ascii_lowercase();
            let known=["b","/b","i","/i","u","/u","c","/c","/v","/lang","/font","ruby","/ruby","rt","/rt"].contains(&low.as_str())
                ||["c.","v ","lang ","font "].iter().any(|p|low.starts_with(p))
                ||vtt_time(tag).is_ok();
            if known{rest=&rest[j+1..];continue;}
        }
        out.push('<');rest=&rest[1..];
    }
    out.push_str(rest);
    out.replace("&lt;","<").replace("&gt;",">").replace("&nbsp;","\u{a0}").replace("&lrm;","\u{200e}").replace("&rlm;","\u{200f}").replace("&amp;","&")
}
fn ass_plain(s:&str)->Result<String,String>{
    let mut out=String::new();let mut rest=s;
    while let Some(i)=rest.find('{'){
        out.push_str(&rest[..i]);rest=&rest[i..];
        if rest.starts_with("{\\"){
            let j=rest.find('}').ok_or("Unclosed ASS override block")?;
            // Drawing events are not text and must not silently become dialogue.
            if rest[..j].split('\\').skip(1).any(|tag|tag.strip_prefix('p').is_some_and(|s|s.starts_with(|c:char|c.is_ascii_digit())||s.starts_with('-'))) {return Err("ASS drawing overrides are not supported".into());}
            rest=&rest[j+1..];
        }else{out.push('{');rest=&rest[1..];}
    }
    out.push_str(rest);
    Ok(out.replace("\\N","\n").replace("\\n","\n").replace("\\h","\u{a0}"))
}
pub(crate) fn parse(input:&str,format:Format)->Result<Vec<Cue>,String>{
    if format==Format::Srt{
        let mut cues=parse_srt(input)?;
        if cues.is_empty(){return Err("No dialogue cues found".into());}
        for c in &mut cues{c.text=plain_markup(&c.text);if c.text.trim().is_empty()||c.text.lines().any(|l|l.trim().is_empty())||c.text.ends_with('\n')||c.text.contains('\0'){return Err("Invalid dialogue after removing markup".into());}}
        return Ok(cues);
    }
    let input=input.trim_start_matches('\u{feff}').replace("\r\n","\n").replace('\r',"\n");
    let mut cues=Vec::new();
    if format==Format::Vtt{
        let mut lines=input.lines().peekable();
        let header=lines.next().ok_or("Missing WEBVTT header")?;
        if header!="WEBVTT"&&!header.starts_with("WEBVTT ")&&!header.starts_with("WEBVTT\t"){return Err("Missing WEBVTT header".into());}
        // Header metadata ends at first blank line.
        while lines.peek().is_some_and(|s|!s.trim().is_empty()){if lines.next().unwrap().contains("-->"){return Err("Missing blank line after WEBVTT header".into());}}
        while lines.peek().is_some(){
            while lines.peek().is_some_and(|s|s.trim().is_empty()){lines.next();}
            let Some(first)=lines.next()else{break;};
            if first=="NOTE"||first.starts_with("NOTE ")||first.starts_with("NOTE\t")||first=="STYLE"||first=="REGION"{
                while lines.peek().is_some_and(|s|!s.trim().is_empty()){lines.next();}continue;
            }
            let timing=if first.contains("-->"){first}else{lines.next().ok_or("Missing WebVTT timing")?};
            let (start,end)=timing.split_once("-->").ok_or("Invalid WebVTT cue")?;
            let end=end.split_whitespace().next().ok_or("Missing WebVTT end")?;
            let mut text=Vec::new();
            while lines.peek().is_some_and(|s|!s.trim().is_empty()){text.push(lines.next().unwrap());}
            push(&mut cues,vtt_time(start.trim())?,vtt_time(end)?,plain_markup(&text.join("\n")))?;
        }
    }else{
        let mut events=false;let mut columns:Vec<String>=Vec::new();
        for line in input.lines().map(str::trim_start){
            if line.starts_with('['){events=line.trim_end().eq_ignore_ascii_case("[Events]");columns.clear();continue;}
            if !events{continue;}
            let Some((kind,value))=line.split_once(':')else{continue;};
            if kind.trim().eq_ignore_ascii_case("Format"){
                columns=value.split(',').take(65).map(|s|s.trim().to_ascii_lowercase()).collect();
                if columns.len()>64{return Err("Too many ASS/SSA event columns".into());}
            }else if kind.trim().eq_ignore_ascii_case("Dialogue"){
                if columns.last().map(String::as_str)!=Some("text"){return Err("ASS/SSA event Format with final Text column required".into());}
                let a=columns.iter().position(|s|s=="start").ok_or("Missing Start column")?;
                let b=columns.iter().position(|s|s=="end").ok_or("Missing End column")?;
                let parts:Vec<&str>=value.trim_start().splitn(columns.len(),',').collect();
                if parts.len()!=columns.len(){return Err("Malformed Dialogue event".into());}
                push(&mut cues,ass_time(parts[a])?,ass_time(parts[b])?,ass_plain(parts[columns.len()-1])?)?;
            }
        }
    }
    if cues.is_empty(){return Err("No dialogue cues found".into());}
    Ok(cues)
}
fn export_cost(c:&Cue)->Result<usize,String>{
        if c.end_ms<=c.start_ms||c.text.len()>64*1024||c.text.trim().is_empty()||c.text.contains(['\0','\r'])||c.text.ends_with('\n')||c.text.lines().any(|l|l.trim().is_empty()){return Err("Invalid cue for format export".into());}
        Ok(c.text.len().saturating_mul(6).saturating_add(160))
}

fn ass_event(out:&mut String,c:&Cue,layer:&str,style:&str)->Result<(),String>{
            if c.text.contains("{\\")||c.text.contains("\\N")||c.text.contains("\\n")||c.text.contains("\\h"){return Err("Dialogue contains literal ASS control sequences; cannot export safely".into());}
            let start=c.start_ms/10*10;
            let end=c.end_ms.checked_add(9).ok_or("Timestamp overflow")?/10*10;
            out.push_str(&format!("Dialogue: {},{},{},{style},,0,0,0,,{}\n",layer,ass_stamp(start),ass_stamp(end),c.text.replace('\n',"\\N")));
    Ok(())
}

// Keep the original track boundaries. A source may already contain many lines.
pub(crate) fn positioned_ass(top:&[Cue],bottom:&[Cue])->Result<String,String>{
    if top.is_empty() || bottom.is_empty() {return Err("Select two nonempty tracks".into());}
    if top.len().saturating_add(bottom.len())>50_000 {return Err("ASS export exceeds 50,000 events".into());}
    let mut events=Vec::with_capacity(top.len()+bottom.len());
    let mut budget=0usize;
    for (track, style) in [(top,"Top"),(bottom,"Bottom")] {
        for cue in track {
            budget=budget.saturating_add(export_cost(cue)?);
            if budget>40*1024*1024 {return Err("Conservative format export size limit exceeded".into());}
            events.push((cue,style));
        }
    }
    events.sort_by_key(|(c,_)|c.start_ms);
    let mut out=String::from("[Script Info]\nScriptType: v4.00+\nPlayResX: 384\nPlayResY: 288\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Top,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,8,10,10,10,1\nStyle: Bottom,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");
    for (cue,style) in events {ass_event(&mut out,cue,"0",style)?;}
    Ok(out)
}

#[test]
fn separate_events_preserve_multiline_and_unmatched_dialogue() {
    let cue=|start_ms,end_ms,text:&str|Cue{start_ms,end_ms,text:text.to_owned()};
    let top=[cue(1001,1009,"Hallo\nGuten Morgen")];
    let bottom=[cue(1001,1009,"صباح الخير"),cue(2500,3000,"إلى اللقاء")];
    let export=positioned_ass(&top,&bottom).unwrap();
    assert_eq!(export.matches("Dialogue: ").count(),3);
    assert!(export.contains("0:00:01.00,0:00:01.01,Top,,0,0,0,,Hallo\\NGuten Morgen"));
    assert!(export.contains(",Bottom,,0,0,0,,صباح الخير"));
    assert!(export.contains(",Bottom,,0,0,0,,إلى اللقاء"));
    assert!(positioned_ass(&top,&[cue(0,1000,"{\\pos(0,0)}")]).is_err());
}

pub(crate) fn write(cues:&[Cue],format:Format)->Result<String,String>{
    if cues.is_empty(){return Err("No dialogue cues found".into());}
    if cues.len()>50_000{return Err("Output exceeds 50,000 cues".into());}
    let mut budget=0usize;
    for c in cues{
        budget=budget.saturating_add(export_cost(c)?);
    }
    if budget>40*1024*1024{return Err("Conservative format export size limit exceeded".into());}
    if format==Format::Srt{return Ok(write_srt(cues));}
    let mut out=String::new();
    if format==Format::Vtt{
        out.push_str("WEBVTT\n\n");
        for c in cues{
            let text=c.text.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;");
            out.push_str(&format!("{} --> {}\n{}\n\n",format_time(c.start_ms).replace(',',"."),format_time(c.end_ms).replace(',',"."),text));
        }
    }else{
        if format==Format::Ass{
            out.push_str(ASS_HEADER);
        }else{
            out.push_str("[Script Info]\nScriptType: v4.00\nPlayResX: 384\nPlayResY: 288\n\n[V4 Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding\nStyle: Default,Arial,20,16777215,65535,0,0,0,0,1,2,0,2,10,10,10,0,1\n\n[Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");
        }
        for c in cues{
            ass_event(&mut out,c,if format==Format::Ass{"0"}else{"Marked=0"},"Default")?;
        }
    }
    Ok(out)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn roundtrip(){let c=vec![Cue{start_ms:1010,end_ms:2040,text:"Hallo, Welt\nمرحبا".into()}];for f in Format::ALL{assert_eq!(parse(&write(&c,f).unwrap(),f).unwrap(),c);}}
    #[test]fn bilingual_export_keeps_hard_line_breaks(){let c=[Cue{start_ms:1000,end_ms:2000,text:"Guten Morgen!\nصباح الخير!".into()}];assert!(write(&c,Format::Srt).unwrap().contains("Guten Morgen!\nصباح الخير!"));assert!(write(&c,Format::Vtt).unwrap().contains("Guten Morgen!\nصباح الخير!"));assert!(write(&c,Format::Ass).unwrap().contains("Guten Morgen!\\Nصباح الخير!"));}
    #[test]fn vtt_metadata(){let v="WEBVTT\n\nNOTE comment\nignore\n\ncue-a\n00:01.000 --> 00:02.500 align:start\n<i>Hello</i> &amp; world\n";let c=parse(v,Format::Vtt).unwrap();assert_eq!(c[0].text,"Hello & world");assert_eq!(c[0].end_ms,2500);}
    #[test]fn ass_overrides(){let a="[Events]\nFormat: Layer, Start, End, Text\nDialogue: 0,0:00:01.00,0:00:02.00,{\\i1}Hello, world\\NSecond\n";assert_eq!(parse(a,Format::Ass).unwrap()[0].text,"Hello, world\nSecond");}
    #[test]fn position_override_is_not_drawing(){assert_eq!(ass_plain("{\\pos(100,200)}Hello").unwrap(),"Hello");}
    #[test]fn literal_brackets(){assert_eq!(plain_markup("a <<<< <i>hello</i>"),"a <<<< hello");}
    #[test]fn missing_vtt_separator(){assert!(parse("WEBVTT\n00:01.000 --> 00:02.000\nA\n",Format::Vtt).is_err());}
    #[test]fn rejects_empty_srt(){assert!(parse("",Format::Srt).is_err());}
    #[test]fn rounding_outward(){let c=vec![Cue{start_ms:1011,end_ms:1012,text:"A".into()}];let out=parse(&write(&c,Format::Ass).unwrap(),Format::Ass).unwrap();assert_eq!((out[0].start_ms,out[0].end_ms),(1010,1020));}
    #[test]fn rejects_drawing(){assert!(ass_plain("{\\p1}m 0 0").is_err());}
}
