//! One-shot worker handshake. No shell, no application credentials in the child environment.
//! This is process lifecycle management, not a sandbox.
use crate::extension_protocol::{Request,Response,PROTOCOL_VERSION};
use std::{io::{Read,Write},process::{Child,Command,Stdio},sync::{Arc,atomic::{AtomicBool,Ordering},mpsc},time::{Duration,Instant}};
pub(crate) type Cancel=Arc<AtomicBool>;
struct Guard(Child);
impl Drop for Guard{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
const MAX_RESPONSE:usize=32*1024;
fn read_response(mut r:impl Read)->Result<Response,String>{
    let mut bytes=Vec::new();
    let mut byte=[0u8;1];
    loop{
        let n=r.read(&mut byte).map_err(|e|format!("Worker response failed: {e}"))?;
        if n==0{break;}
        if byte[0]==b'\n'{break;}
        if bytes.len()>=MAX_RESPONSE{return Err("Worker response exceeds 32 KiB".into());}
        bytes.push(byte[0]);
    }
    if bytes.is_empty(){return Err("Worker closed output without a response".into());}
    serde_json::from_slice(&bytes).map_err(|_|"Invalid worker response".into())
}
pub(crate) fn handshake(id:&str,cancel:Cancel)->Result<(),String>{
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
    let mut data=serde_json::to_vec(&Request::Handshake{protocol_version:PROTOCOL_VERSION}).map_err(|e|e.to_string())?;
    data.push(b'\n');
    stdin.write_all(&data).map_err(|e|format!("Handshake write failed: {e}"))?;
    drop(stdin);
    std::thread::spawn(move||{let _=tx.send(read_response(stdout));});
    let start=Instant::now();
    loop{
        if cancel.load(Ordering::Acquire){return Err("Cancelled".into());}
        if start.elapsed()>=Duration::from_secs(10){return Err("Worker handshake timed out (10 seconds)".into());}
        match rx.recv_timeout(Duration::from_millis(50)){
            Ok(Ok(Response::Ready{protocol_version})) if protocol_version==PROTOCOL_VERSION=>return Ok(()),
            Ok(Ok(_))=>return Err("Worker did not confirm the expected protocol version".into()),
            Ok(Err(e))=>return Err(e),
            Err(mpsc::RecvTimeoutError::Disconnected)=>return Err("Worker response reader stopped".into()),
            Err(mpsc::RecvTimeoutError::Timeout)=>{}
        }
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn ready(){assert_eq!(read_response(&b"{\"type\":\"ready\",\"protocol_version\":1}\n"[..]).unwrap(),Response::Ready{protocol_version:1});}
    #[test]fn malformed(){assert!(read_response(&b"not json\n"[..]).is_err());}
    #[test]fn oversized(){assert!(read_response(vec![b'x';MAX_RESPONSE+1].as_slice()).is_err());}
    #[test]fn empty(){assert!(read_response(&b""[..]).is_err());}
}
