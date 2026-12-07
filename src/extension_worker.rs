//! One-shot worker handshake. No shell, no application credentials in the child environment.
//! This is process lifecycle management, not a sandbox.
use crate::extension_protocol::{Request,Response,PROTOCOL_VERSION};
use std::{io::{Read,Write},process::{Child,Command,Stdio},sync::{Arc,atomic::{AtomicBool,Ordering},mpsc},time::{Duration,Instant}};
pub(crate) type Cancel=Arc<AtomicBool>;
struct Guard(Child);
impl Drop for Guard{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
const MAX_RESPONSE:usize=1024*1024;
fn read_response(mut r:impl Read)->Result<Response,String>{
    let mut bytes=Vec::new();
    let mut byte=[0u8;1];
    loop{
        let n=r.read(&mut byte).map_err(|e|format!("Worker response failed: {e}"))?;
        if n==0{break;}
        if byte[0]==b'\n'{break;}
        if bytes.len()>=MAX_RESPONSE{return Err("Worker response exceeds 1 MiB".into());}
        bytes.push(byte[0]);
    }
    if bytes.is_empty(){return Err("Worker closed output without a response".into());}
    serde_json::from_slice(&bytes).map_err(|_|"Invalid worker response".into())
}
fn exchange(id:&str,request:Request,cancel:Cancel,timeout:Duration)->Result<Response,String>{
    let entry=crate::extension_registry::resolve(id)?;
    let executable=std::fs::canonicalize(&entry.executable).map_err(|e|e.to_string())?;
    let dir=executable.parent().ok_or("Worker directory unavailable")?;
    let mut command=Command::new(&executable);
    command.current_dir(dir).env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    // Windows loader/runtime compatibility, without forwarding arbitrary user environment.
    for name in ["SystemRoot","WINDIR","TEMP","TMP"]{if let Some(v)=std::env::var_os(name){command.env(name,v);}}
    #[cfg(windows)]{use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
    if cancel.load(Ordering::Acquire){return Err("Cancelled".into());}
    let mut child=Guard(command.spawn().map_err(|e|format!("Worker launch failed: {e}"))?);
    let mut stdin=child.0.stdin.take().ok_or("Worker input unavailable")?;
    let stdout=child.0.stdout.take().ok_or("Worker output unavailable")?;
    let (tx,rx)=mpsc::channel();
    // Handshake is small enough to fit in the OS pipe even if worker never reads.
    let mut data=serde_json::to_vec(&request).map_err(|e|e.to_string())?;
    data.push(b'\n');
    if data.len()>256*1024{return Err("Request exceeds 256 KiB".into());}
    let writer=tx.clone();
    std::thread::spawn(move||{if let Err(e)=stdin.write_all(&data){let _=writer.send(Err(format!("Worker input failed: {e}")));}});
    std::thread::spawn(move||{let _=tx.send(read_response(std::io::BufReader::new(stdout)));});
    let start=Instant::now();
    loop{
        if cancel.load(Ordering::Acquire){return Err("Cancelled".into());}
        if start.elapsed()>=timeout{return Err("Worker request timed out".into());}
        match rx.recv_timeout(Duration::from_millis(50)){
            Ok(Ok(response))=>return Ok(response),
            Ok(Err(e))=>return Err(e),
            Err(mpsc::RecvTimeoutError::Disconnected)=>return Err("Worker response reader stopped".into()),
            Err(mpsc::RecvTimeoutError::Timeout)=>{}
        }
    }
}
pub(crate) fn handshake(id:&str,cancel:Cancel)->Result<(),String>{
    match exchange(id,Request::Handshake{protocol_version:PROTOCOL_VERSION},cancel,Duration::from_secs(10))?{
        Response::Ready{protocol_version} if protocol_version==PROTOCOL_VERSION=>Ok(()),
        _=>Err("Worker did not confirm protocol version".into()),
    }
}
pub(crate) fn translate(id:&str,source:&str,target:&str,text:Vec<String>,cancel:Cancel)->Result<Vec<String>,String>{
    let count=text.len();
    if count==0||count>32||text.iter().any(|t|t.len()>4096){return Err("Invalid translation batch size".into());}
    match exchange(id,Request::Translate{id:1,source:source.into(),target:target.into(),text},cancel,Duration::from_secs(180))?{
        Response::Translated{id:1,text} if text.len()==count&&text.iter().all(|t|!t.trim().is_empty()&&t.len()<=16384&&!t.contains(['\0','\r'])&&!t.ends_with('\n')&&!t.lines().any(|l|l.trim().is_empty()))=>Ok(text),
        Response::Error{message,..}=>Err(format!("Worker error: {}",message.chars().take(500).collect::<String>())),
        _=>Err("Invalid translation response or cue count".into()),
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn ready(){assert_eq!(read_response(&b"{\"type\":\"ready\",\"protocol_version\":1}\n"[..]).unwrap(),Response::Ready{protocol_version:1});}
    #[test]fn malformed(){assert!(read_response(&b"not json\n"[..]).is_err());}
    #[test]fn oversized(){assert!(read_response(vec![b'x';MAX_RESPONSE+1].as_slice()).is_err());}
    #[test]fn empty(){assert!(read_response(&b""[..]).is_err());}
}
