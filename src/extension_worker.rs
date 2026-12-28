//! Persistent worker session for one translation job. No shell, no application credentials in the child environment.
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
// A single worker is retained for one translation job. Pipes are handled on
// temporary threads so cancellation and request deadlines also cover blocked writes.
pub(crate) struct Session{
    child:Guard,
    send:mpsc::SyncSender<Vec<u8>>,
    receive:mpsc::Receiver<Result<Response,String>>,
    cancel:Cancel,
    next_id:u64,
    failed:bool,
}
impl Session{
    pub(crate) fn start(id:&str,cancel:Cancel)->Result<Self,String>{
        let entry=crate::extension_registry::resolve(id)?;
        let executable=std::fs::canonicalize(&entry.executable).map_err(|e|e.to_string())?;
        let dir=executable.parent().ok_or("Worker directory unavailable")?;
        let mut command=Command::new(&executable);
        command.current_dir(dir).env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        for name in ["SystemRoot","WINDIR","TEMP","TMP"]{if let Some(v)=std::env::var_os(name){command.env(name,v);}}
        #[cfg(windows)]{use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
        if cancel.load(Ordering::Acquire){return Err("Cancelled".into());}
        let mut child=Guard(command.spawn().map_err(|e|format!("Worker launch failed: {e}"))?);
        let mut stdin=child.0.stdin.take().ok_or("Worker input unavailable")?;
        let stdout=child.0.stdout.take().ok_or("Worker output unavailable")?;
        let (send,requests)=mpsc::sync_channel::<Vec<u8>>(1);
        let (responses,receive)=mpsc::sync_channel(1);
        let writer=responses.clone();
        std::thread::spawn(move||{
            while let Ok(bytes)=requests.recv(){
                if let Err(e)=stdin.write_all(&bytes).and_then(|_|stdin.flush()){
                    let _=writer.send(Err(format!("Worker write failed: {e}")));break;
                }
            }
        });
        std::thread::spawn(move||{
            let mut reader=std::io::BufReader::new(stdout);
            loop{
                let result=read_response(&mut reader);let failed=result.is_err();
                if responses.send(result).is_err()||failed{break;}
            }
        });
        let mut session=Self{child,send,receive,cancel,next_id:1,failed:false};
        match session.exchange(Request::Handshake{protocol_version:PROTOCOL_VERSION},Duration::from_secs(10))?{
            Response::Ready{protocol_version} if protocol_version==PROTOCOL_VERSION=>Ok(session),
            _=>Err("Worker did not confirm protocol version".into()),
        }
    }
    fn exchange(&mut self,request:Request,timeout:Duration)->Result<Response,String>{
        if self.failed{return Err("Worker session is closed".into());}
        let result=self.exchange_inner(request,timeout);
        if result.is_err(){self.failed=true;let _=self.child.0.kill();}
        result
    }
    fn exchange_inner(&mut self,request:Request,timeout:Duration)->Result<Response,String>{
        if self.cancel.load(Ordering::Acquire){return Err("Cancelled".into());}
        let mut data=serde_json::to_vec(&request).map_err(|e|e.to_string())?;
        data.push(b'\n');
        if data.len()>256*1024{return Err("Request exceeds 256 KiB".into());}
        self.send.try_send(data).map_err(|_|"Worker input unavailable")?;
        let start=Instant::now();
        loop{
            if self.cancel.load(Ordering::Acquire){return Err("Cancelled".into());}
            if start.elapsed()>=timeout{return Err("Worker request timed out".into());}
            match self.receive.recv_timeout(Duration::from_millis(50)){
                Ok(result)=>return result,
                Err(mpsc::RecvTimeoutError::Disconnected)=>return Err("Worker stopped".into()),
                Err(mpsc::RecvTimeoutError::Timeout)=>{}
            }
        }
    }
    pub(crate) fn translate(&mut self,source:&str,target:&str,text:Vec<String>)->Result<Vec<String>,String>{
        let count=text.len();
        if count==0||count>32||text.iter().any(|t|t.len()>16384){return Err("Invalid translation batch size".into());}
        let id=self.next_id;self.next_id=self.next_id.checked_add(1).ok_or("Request ID overflow")?;
        match self.exchange(Request::Translate{id,source:source.into(),target:target.into(),text},Duration::from_secs(180))?{
            Response::Translated{id:reply,text} if reply==id&&text.len()==count&&text.iter().all(|t|!t.trim().is_empty()&&t.len()<=16384&&!t.contains(['\0','\r'])&&!t.ends_with('\n')&&!t.lines().any(|l|l.trim().is_empty()))=>Ok(text),
            Response::Error{id:Some(reply),message} if reply==id=>Err(format!("Worker error: {}",message.chars().take(500).collect::<String>())),
            _=>{self.failed=true;let _=self.child.0.kill();Err("Invalid translation response or cue count".into())}
        }
    }
}
pub(crate) fn handshake(id:&str,cancel:Cancel)->Result<(),String>{Session::start(id,cancel).map(|_|())}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn ready(){assert_eq!(read_response(&b"{\"type\":\"ready\",\"protocol_version\":1}\n"[..]).unwrap(),Response::Ready{protocol_version:1});}
    #[test]fn malformed(){assert!(read_response(&b"not json\n"[..]).is_err());}
    #[test]fn oversized(){assert!(read_response(vec![b'x';MAX_RESPONSE+1].as_slice()).is_err());}
    #[test]fn empty(){assert!(read_response(&b""[..]).is_err());}
}
