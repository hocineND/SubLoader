//! Group only observed results; never invent missing episodes or presume a season is complete.
use crate::model::Subtitle;
#[derive(Clone,Debug,PartialEq,Eq,PartialOrd,Ord,Hash)]
pub(crate) enum Group{SeasonPack,Episode(u32),MultiEpisode,SeasonUnspecified}
impl Group{
    pub(crate) fn label(&self)->String{match self{
        Self::SeasonPack=>"Season packs".into(),
        Self::Episode(e)=>format!("Episode {e:02}"),
        Self::MultiEpisode=>"Multi-episode releases".into(),
        Self::SeasonUnspecified=>"Unspecified episode".into(),
    }}
}
fn digits(b:&[u8],start:usize,max:usize)->Option<(u32,usize)>{
    let mut end=start;
    while end<b.len()&&b[end].is_ascii_digit(){end+=1;}
    if end==start||end-start>max{return None;}
    let n=std::str::from_utf8(&b[start..end]).ok()?.parse().ok()?;
    Some((n,end))
}
fn boundary(b:&[u8],i:usize)->bool{i>=b.len()||!b[i].is_ascii_alphanumeric()}
fn separator(b:u8)->bool{matches!(b,b'.'|b' '|b'_'|b'-')}
pub(crate) fn parse_name(name:&str)->Option<(u32,Group)>{
    let b=name.as_bytes();
    for i in 0..b.len(){
        if i>0&&!boundary(b,i-1){continue;}
        if b[i].eq_ignore_ascii_case(&b's'){
            let Some((s,end))=digits(b,i+1,3)else{continue;};
            let mut j=end;while j<b.len()&&separator(b[j]){j+=1;}
            if b.get(j).is_some_and(|c|c.eq_ignore_ascii_case(&b'e')){
                if let Some((e,after))=digits(b,j+1,4){
                    let multi=b.get(after).is_some_and(|c|c.eq_ignore_ascii_case(&b'e'))&&digits(b,after+1,4).is_some()
                        || b.get(after)==Some(&b'-')&&(digits(b,after+1,4).is_some()||b.get(after+1).is_some_and(|c|c.eq_ignore_ascii_case(&b'e'))&&digits(b,after+2,4).is_some());
                    if multi{return Some((s,Group::MultiEpisode));}
                    if boundary(b,after)&&e>0{return Some((s,Group::Episode(e)));}
                }
            }else if boundary(b,end){return Some((s,Group::SeasonPack));}
        }else if b[i].is_ascii_digit(){
            if let Some((s,end))=digits(b,i,2){
                if b.get(end).is_some_and(|c|c.eq_ignore_ascii_case(&b'x')){
                    if let Some((e,after))=digits(b,end+1,2){
                        // Reject typical video dimensions, e.g. 16x9 is ambiguous.
                        if s<=50&&e>0&&boundary(b,after)&&!(s==16&&e==9)&&!(s==4&&e==3){return Some((s,Group::Episode(e)));}
                    }
                }
            }
        }
    }
    None
}
pub(crate) fn classify(sub:&Subtitle)->Option<(u32,Group)>{
    if sub.media == crate::model::Media::Movie { return None; }
    let parsed=parse_name(&sub.release_name).or_else(||parse_name(&sub.name));
    if sub.season == Some(0) && sub.episode.unwrap_or(0) == 0 {
        return parsed;
    }
    if let Some(s)=sub.season{
        if let Some(e)=sub.episode.filter(|e|*e>0){
            if parsed==Some((s,Group::MultiEpisode)){return parsed;}
            return Some((s,Group::Episode(e)));
        }
        if let Some((season,group))=parsed{if season==s{return Some((s,group));}}
        return Some((s,Group::SeasonUnspecified));
    }
    parsed
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn patterns(){
        assert_eq!(parse_name("Westworld.S01E03.1080p"),Some((1,Group::Episode(3))));
        assert_eq!(parse_name("Westworld.S01.720p"),Some((1,Group::SeasonPack)));
        assert_eq!(parse_name("Westworld.2x04.WEB-DL"),Some((2,Group::Episode(4))));
        assert_eq!(parse_name("Westworld.S04E01E02"),Some((4,Group::MultiEpisode)));
        assert_eq!(parse_name("Westworld.S04E01-E02"),Some((4,Group::MultiEpisode)));
        assert_eq!(parse_name("Film.1920x1080"),None);
        assert_eq!(parse_name("Film.16x9"),None);
    }
    #[test]fn metadata_precedes_name(){
        let sub:Subtitle=serde_json::from_str(r#"{"release_name":"Show.S01E02","season":3,"episode":5}"#).unwrap();
        assert_eq!(classify(&sub),Some((3,Group::Episode(5))));
        assert_eq!(conflict(&sub),Some((1,2)));
    }
    #[test]fn metadata_without_episode_is_not_pack(){
        let sub:Subtitle=serde_json::from_str(r#"{"release_name":"Show","season":2}"#).unwrap();
        assert_eq!(classify(&sub),Some((2,Group::SeasonUnspecified)));
    }
}

#[cfg(test)]
mod movie_tests {
    use super::*;
    #[test]
    fn zero_is_not_a_season_without_episode_evidence() {
        let mut row:Subtitle=serde_json::from_str(r#"{"release_name":"Film","season":0,"episode":0}"#).unwrap();
        assert_eq!(classify(&row),None);
        row.episode=Some(2);
        assert_eq!(classify(&row),Some((0,Group::Episode(2))));
        row.media=crate::model::Media::Movie;
        assert_eq!(classify(&row),None);
    }
}

pub(crate) fn conflict(sub:&Subtitle) -> Option<(u32,u32)> {
    let (season, Group::Episode(episode)) = classify(sub)? else {return None};
    for text in [&sub.release_name, &sub.name] {
        if let Some((s,Group::Episode(e))) = parse_name(text) {
            if (s,e) != (season,episode) {return Some((s,e));}
        }
    }
    None
}
