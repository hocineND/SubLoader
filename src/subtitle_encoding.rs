//! Strict, local subtitle decoding. Never guess a legacy code page.
use encoding_rs::{WINDOWS_1252,WINDOWS_1256,WINDOWS_1250};
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) enum Encoding{#[default] Auto,Utf8,Utf16Le,Utf16Be,Windows1252,Windows1256,Windows1250}
impl Encoding{
    pub(crate) const ALL:[Self;7]=[Self::Auto,Self::Utf8,Self::Utf16Le,Self::Utf16Be,Self::Windows1252,Self::Windows1256,Self::Windows1250];
    pub(crate) fn label(self)->&'static str{match self{Self::Auto=>"Auto (Unicode only)",Self::Utf8=>"UTF-8",Self::Utf16Le=>"UTF-16 LE",Self::Utf16Be=>"UTF-16 BE",Self::Windows1252=>"Windows-1252 (Western Europe)",Self::Windows1256=>"Windows-1256 (Arabic)",Self::Windows1250=>"Windows-1250 (Central Europe)"}}
}
pub(crate) fn decode(bytes:&[u8],mode:Encoding)->Result<(String,Encoding),String>{
    let bom=if bytes.starts_with(&[0xEF,0xBB,0xBF]){Some((Encoding::Utf8,3))}
        else if bytes.starts_with(&[0xFF,0xFE]){Some((Encoding::Utf16Le,2))}
        else if bytes.starts_with(&[0xFE,0xFF]){Some((Encoding::Utf16Be,2))}
        else{None};
    if bytes.starts_with(&[0xFF,0xFE,0,0])||bytes.starts_with(&[0,0,0xFE,0xFF]){return Err("UTF-32 is not supported.".into());}
    let actual=if mode==Encoding::Auto{bom.map(|b|b.0).unwrap_or(Encoding::Utf8)}else{mode};
    let raw=match bom{Some((kind,n)) if kind==actual=>&bytes[n..],Some(_)=>return Err("Selected encoding conflicts with the file's Unicode BOM.".into()),None=>bytes};
    let text=match actual{
        Encoding::Utf8=>std::str::from_utf8(raw).map_err(|_|"Invalid UTF-8. Select the original encoding manually.")?.to_owned(),
        Encoding::Utf16Le|Encoding::Utf16Be=>{
            if raw.len()%2!=0{return Err("Incomplete UTF-16 code unit.".into());}
            let units:Vec<u16>=raw.chunks_exact(2).map(|p|if actual==Encoding::Utf16Le{u16::from_le_bytes([p[0],p[1]])}else{u16::from_be_bytes([p[0],p[1]])}).collect();
            String::from_utf16(&units).map_err(|_|"Invalid UTF-16 sequence.")?
        }
        Encoding::Windows1252|Encoding::Windows1256|Encoding::Windows1250=>{
            let codec=match actual{Encoding::Windows1252=>WINDOWS_1252,Encoding::Windows1256=>WINDOWS_1256,_=>WINDOWS_1250};
            codec.decode_without_bom_handling_and_without_replacement(raw).ok_or("Invalid legacy byte sequence.")?.into_owned()
        }
        Encoding::Auto=>unreachable!(),
    };
    if text.contains('\0'){return Err("Unexpected NUL characters. Check the encoding (UTF-16 without BOM must be selected manually).".into());}
    Ok((text,actual))
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn unicode_boms(){assert_eq!(decode(&[0xef,0xbb,0xbf,b'A'],Encoding::Auto).unwrap(),("A".into(),Encoding::Utf8));assert_eq!(decode(&[0xff,0xfe,0x41,0],Encoding::Auto).unwrap(),("A".into(),Encoding::Utf16Le));assert_eq!(decode(&[0xfe,0xff,0,0x41],Encoding::Auto).unwrap(),("A".into(),Encoding::Utf16Be));}
    #[test]fn western_arabic_polish(){assert_eq!(decode(b"Gr\xfc\xdfe",Encoding::Windows1252).unwrap().0,"Grüße");assert_eq!(decode(&[0xe3,0xd1,0xcd,0xc8,0xc7],Encoding::Windows1256).unwrap().0,"مرحبا");assert_eq!(decode(&[0xa3,0xf3,0x64,0x9f],Encoding::Windows1250).unwrap().0,"Łódź");}
    #[test]fn invalid_and_conflicts(){assert!(decode(&[0xff],Encoding::Auto).is_err());assert!(decode(&[0xff,0xfe,0],Encoding::Auto).is_err());assert!(decode(&[0xff,0xfe,0x41,0],Encoding::Windows1252).is_err());assert!(decode(&[0x41,0],Encoding::Auto).is_err());}
}
