//! Versioned, data-only protocol foundation for future isolated extension workers.
//! Process launch and package installation are separate concerns.
#![allow(dead_code)]
use serde::{Deserialize,Serialize};
pub(crate) const PROTOCOL_VERSION:u32=1;
#[derive(Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest{pub protocol_version:u32,pub id:String,pub name:String,pub capabilities:Vec<Capability>}
#[derive(Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub(crate) enum Capability{Translate}
impl Manifest{
    pub(crate) fn validate(&self)->Result<(),String>{
        if self.protocol_version!=PROTOCOL_VERSION{return Err("Unsupported extension protocol".into());}
        if self.id.is_empty()||self.id.len()>80||!self.id.bytes().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||c==b'-'){return Err("Invalid extension ID".into());}
        if self.name.trim().is_empty()||self.name.len()>128||self.name.chars().any(char::is_control)||self.capabilities.len()!=1{return Err("Incomplete extension manifest".into());}
        Ok(())
    }
}
#[derive(Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(tag="type",rename_all="snake_case")]
pub(crate) enum Request{Handshake{protocol_version:u32},Translate{id:u64,source:String,target:String,text:Vec<String>}}
#[derive(Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(tag="type",rename_all="snake_case")]
pub(crate) enum Response{Ready{protocol_version:u32},Translated{id:u64,text:Vec<String>},Error{id:Option<u64>,message:String}}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn manifest_validation(){let mut m=Manifest{protocol_version:1,id:"offline-translate".into(),name:"Offline translation".into(),capabilities:vec![Capability::Translate]};assert!(m.validate().is_ok());m.id="../bad".into();assert!(m.validate().is_err());m.id="ok".into();m.protocol_version=2;assert!(m.validate().is_err());}
    #[test]fn protocol_roundtrip(){let r=Request::Translate{id:1,source:"en".into(),target:"ar".into(),text:vec!["Hello".into()]};assert_eq!(serde_json::from_str::<Request>(&serde_json::to_string(&r).unwrap()).unwrap(),r);}
}
