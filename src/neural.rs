//! Only a user-started, local Ollama instance. Model management never receives dialogue.
use crate::{extension_worker::Cancel, subtitle_text::Cue};
use reqwest::blocking::{Client, RequestBuilder};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};

pub const TRANSLATE: &str = "translategemma:4b";
pub const MATCH: &str = "qwen3-embedding:0.6b";
pub type Progress = Arc<AtomicUsize>;
pub struct Local {
    client: Client,
    base: String,
    cancel: Cancel,
}
fn check(cancel: &Cancel) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) {
        Err("Cancelled".into())
    } else {
        Ok(())
    }
}
fn installed(tags: &Value, name: &str) -> bool {
    tags["models"].as_array().is_some_and(|models| {
        models.iter().any(|m| {
            (m["name"] == name || m["model"] == name)
                && m["remote_host"].is_null()
                && m["remote_model"].is_null()
                && m["size"].as_u64().unwrap_or(0) > 0
        })
    })
}
impl Local {
    pub fn new(cancel: Cancel) -> Result<Self, String> {
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(180))
            .build()
            .map_err(|_| "Could not initialize the local model client")?;
        Ok(Self {
            client,
            base: "http://127.0.0.1:11434/api".into(),
            cancel,
        })
    }
    fn send(&self, q: RequestBuilder) -> Result<reqwest::blocking::Response, String> {
        check(&self.cancel)?;
        let r = q
            .send()
            .map_err(|_| "Cannot reach local Ollama. Start Ollama and retry.")?;
        if !r.status().is_success() {
            return Err(format!(
                "Local Ollama returned HTTP {}. Check the model and available memory.",
                r.status()
            ));
        }
        Ok(r)
    }
    fn request<T: serde::de::DeserializeOwned>(&self, q: RequestBuilder) -> Result<T, String> {
        let mut bytes = Vec::new();
        self.send(q)?
            .take(2_097_153)
            .read_to_end(&mut bytes)
            .map_err(|_| "Local request interrupted")?;
        check(&self.cancel)?;
        if bytes.len() > 2_097_152 {
            return Err("Oversized model response".into());
        }
        serde_json::from_slice(&bytes).map_err(|_| "Invalid local model response".into())
    }
    fn tags(&self) -> Result<Value, String> {
        self.request(self.client.get(format!("{}/tags", self.base)))
    }
    pub fn status(&self) -> Result<[bool; 2], String> {
        let tags = self.tags()?;
        Ok([installed(&tags, TRANSLATE), installed(&tags, MATCH)])
    }
    pub fn require(&self, name: &str) -> Result<(), String> {
        if ![TRANSLATE, MATCH].contains(&name) || !installed(&self.tags()?, name) {
            return Err(format!("Install {name} in Translate → Local models first."));
        }
        let info: Value = self.request(
            self.client
                .post(format!("{}/show", self.base))
                .json(&json!({"model":name})),
        )?;
        if !info["remote_host"].is_null() || !info["remote_model"].is_null() || !info["details"].is_object()
        {
            return Err("Expected a local model. Remote or unknown models are disabled.".into());
        }
        Ok(())
    }
    pub fn pull(&self, name: &str, progress: &Progress) -> Result<(), String> {
        if ![TRANSLATE, MATCH].contains(&name) {
            return Err("Unknown model".into());
        }
        let r = self.send(
            self.client
                .post(format!("{}/pull", self.base))
                .timeout(Duration::from_secs(14400))
                .json(&json!({"model":name,"stream":true})),
        )?;
        read_pull(BufReader::new(r), &self.cancel, progress)?;
        self.require(name)
    }
    pub fn translate(
        &self,
        cues: &[Cue],
        source: &str,
        target: &str,
        progress: &Progress,
    ) -> Result<Vec<String>, String> {
        self.require(TRANSLATE)?;
        let mut cache = std::collections::HashMap::<&str, String>::new();
        let mut out = Vec::new();
        let mut size = 0;
        for cue in cues {
            check(&self.cancel)?;
            let value = if let Some(value) = cache.get(cue.text.as_str()) {
                value.clone()
            } else {
                let prompt = prompt(source, target, &cue.text)?;
                let q=self.client.post(format!("{}/chat",self.base)).json(&json!({"model":TRANSLATE,"messages":[{"role":"user","content":prompt}],"stream":false,"options":{"temperature":0,"num_predict":2048}}));
                let reply: Value = self.request(q)?;
                let value = answer(&reply).map_err(|e| format!("Cue {} · {e}", out.len() + 1))?;
                cache.insert(&cue.text, value.clone());
                value
            };
            size += value.len();
            if size > 16 * 1024 * 1024 {
                return Err("Translation exceeds 16 MiB".into());
            }
            out.push(value);
            progress.store(out.len(), Ordering::Release);
        }
        Ok(out)
    }
    pub fn embed(&self, texts: &[String], progress: &Progress) -> Result<Vec<Vec<f32>>, String> {
        #[derive(Deserialize)]
        struct Response {
            embeddings: Vec<Vec<f32>>,
        }
        let mut all = Vec::with_capacity(texts.len());
        for batch in texts.chunks(16) {
            let q = self
                .client
                .post(format!("{}/embed", self.base))
                .json(&json!({"model":MATCH,"input":batch,"truncate":false}));
            let mut r: Response = self.request(q)?;
            if r.embeddings.len() != batch.len() {
                return Err("Incomplete embedding batch".into());
            }
            for vector in &mut r.embeddings {
                if vector.len() != 1024 {
                    return Err("Unexpected embedding dimensions".into());
                }
                let norm = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
                if !norm.is_finite() || norm < 1e-6 {
                    return Err("Invalid embedding".into());
                }
                for v in vector {
                    *v /= norm;
                }
            }
            all.extend(r.embeddings);
            progress.fetch_add(batch.len(), Ordering::Release);
        }
        Ok(all)
    }
}
fn read_pull(mut stream: impl BufRead, cancel: &Cancel, progress: &Progress) -> Result<(), String> {
    let mut line = Vec::new();
    loop {
        check(cancel)?;
        line.clear();
        let n = stream
            .by_ref()
            .take(65537)
            .read_until(b'\n', &mut line)
            .map_err(|_| "Model download interrupted")?;
        if n == 0 || n > 65536 {
            return Err("Model download ended without confirmation".into());
        }
        let v: Value = serde_json::from_slice(&line).map_err(|_| "Invalid download status")?;
        if !v["error"].is_null() {
            return Err("Ollama could not install the model. Check free space and network access.".into());
        }
        if v["status"] == "success" {
            return check(cancel);
        }
        if let (Some(done), Some(total)) = (v["completed"].as_u64(), v["total"].as_u64()) {
            if total > 0 {
                progress.store(
                    (done.saturating_mul(100) / total).min(100) as usize,
                    Ordering::Release,
                );
            }
        }
    }
}
fn prompt(source: &str, target: &str, text: &str) -> Result<String, String> {
    let language = |code: &str| {
        crate::language::SUPPORTED
            .iter()
            .find(|(id, _)| *id == code)
            .map(|p| p.1)
            .ok_or("Unsupported language")
    };
    let (a, b) = (language(source)?, language(target)?);
    if a == b || text.contains("<start_of_turn>") || text.contains("<end_of_turn>") {
        return Err("Check language selection and dialogue".into());
    }
    Ok(format!("You are a professional {a} ({}) to {b} ({}) translator. Preserve the dialogue's meaning, tone, names and line breaks in natural {b}.\nReturn only the {b} translation. Translate this {a} subtitle into {b}:\n\n\n{text}",source.to_ascii_lowercase(),target.to_ascii_lowercase()))
}
fn answer(v: &Value) -> Result<String, String> {
    if v["done"] != true || v["done_reason"] != "stop" {
        return Err("Incomplete model response".into());
    }
    let t = v["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .replace("\r\n", "\n");
    if t.is_empty() || t.len() > 16384 || t.contains(['\0', '\r']) || t.lines().any(|l| l.trim().is_empty())
    {
        return Err("Invalid translated dialogue".into());
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_installed_local_models() {
        assert!(installed(
            &json!({"models":[{"model":TRANSLATE,"size":42}]}),
            TRANSLATE
        ));
        for m in [
            json!({"model":"other","size":1}),
            json!({"name":TRANSLATE,"size":1,"remote_host":"remote"}),
            json!({"model":TRANSLATE,"size":0}),
        ] {
            assert!(!installed(&json!({"models":[m]}), TRANSLATE))
        }
    }
    #[test]
    fn incomplete_pulls_never_look_ready() {
        let cancel = Cancel::default();
        let p = Progress::default();
        let data = b"{\"total\":200,\"completed\":120}\n";
        assert!(read_pull(&data[..], &cancel, &p).is_err());
        assert_eq!(p.load(Ordering::Relaxed), 60);
        let ok = b"{\"status\":\"success\"}\n";
        assert!(read_pull(&ok[..], &cancel, &p).is_ok());
        cancel.store(true, Ordering::Release);
        assert!(read_pull(&ok[..], &cancel, &p).is_err());
    }
    #[test]
    fn rejects_truncated_or_malformed_translations() {
        let mut v = json!({"done":true,"done_reason":"stop","message":{"content":"مرحبا\r\nبكم"}});
        assert_eq!(answer(&v).unwrap(), "مرحبا\nبكم");
        v["done_reason"] = json!("length");
        assert!(answer(&v).is_err());
        v["done_reason"] = json!("stop");
        v["message"]["content"] = json!("a\n\nb");
        assert!(answer(&v).is_err());
        assert!(prompt("DE", "AR", "Guten Tag")
            .unwrap()
            .ends_with("\n\n\nGuten Tag"));
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;
    use std::{io::Write, net::TcpListener};
    // A real loopback socket with deterministic API replies. No runtime or external network needed.
    fn service(steps: Vec<(&'static str, Value)>) -> (Local, std::thread::JoinHandle<Vec<Value>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut local = Local::new(Cancel::default()).unwrap();
        local.base = format!("http://{}/api", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let mut requests = vec![];
            for (op, reply) in steps {
                let (mut socket, _) = listener.accept().unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut stream = BufReader::new(&socket);
                let mut line = String::new();
                stream.read_line(&mut line).unwrap();
                assert!(line.starts_with(op), "{line}");
                let mut len = 0;
                loop {
                    line.clear();
                    assert_ne!(stream.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(n) = line.to_lowercase().strip_prefix("content-length: ") {
                        len = n.trim().parse::<usize>().unwrap()
                    }
                }
                let mut payload = vec![0; len];
                stream.read_exact(&mut payload).unwrap();
                if len > 0 {
                    requests.push(serde_json::from_slice(&payload).unwrap())
                }
                let body = format!("{reply}\n");
                write!(socket,"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",body.len(),body).unwrap();
            }
            requests
        });
        (local, handle)
    }
    #[test]
    fn local_install_and_translation_reuse_duplicate_dialogue() {
        let tags = json!({"models":[{"name":TRANSLATE,"size":1000}]});
        let info = json!({"details":{"family":"gemma3"}});
        let (client, server) = service(vec![
            ("POST /api/pull ", json!({"status":"success"})),
            ("GET /api/tags ", tags.clone()),
            ("POST /api/show ", info.clone()),
            ("GET /api/tags ", tags),
            ("POST /api/show ", info),
            (
                "POST /api/chat ",
                json!({"done":true,"done_reason":"stop","message":{"content":"صباح الخير!"}}),
            ),
        ]);
        let p = Progress::default();
        client.pull(TRANSLATE, &p).unwrap();
        let cue = Cue {
            text: "Guten Morgen!".into(),
            start_ms: 1000,
            end_ms: 2000,
        };
        let out = client.translate(&[cue.clone(), cue], "DE", "AR", &p).unwrap();
        assert_eq!(out, ["صباح الخير!", "صباح الخير!"]);
        assert_eq!(p.load(Ordering::Acquire), 2);
        let bodies = server.join().unwrap();
        assert_eq!(bodies.len(), 4);
        assert!(bodies.last().unwrap()["messages"][0]["content"]
            .as_str()
            .unwrap()
            .ends_with("Guten Morgen!"));
        assert!(!bodies[0].to_string().contains("Morgen"));
    }
    #[test]
    fn local_embedding_normalization_and_dimension_guard() {
        let (client, server) = service(vec![
            ("POST /api/embed ", json!({"embeddings":[vec![1.;1024]]})),
            ("POST /api/embed ", json!({"embeddings":[[0.]]})),
        ]);
        let input = vec!["Hallo".into()];
        let p = Progress::default();
        let r = client.embed(&input, &p).unwrap();
        assert_eq!(r[0][0], 1. / 32.);
        assert!(client.embed(&input, &p).is_err());
        let requests = server.join().unwrap();
        assert_eq!(requests[0]["truncate"], false);
    }
    #[test]
    fn reject_remote_model_before_sending_text() {
        let (client, server) = service(vec![
            ("GET /api/tags ", json!({"models":[{"name":TRANSLATE,"size":1}]})),
            (
                "POST /api/show ",
                json!({"details":{},"remote_host":"https://example.invalid"}),
            ),
        ]);
        assert!(client.require(TRANSLATE).is_err());
        assert_eq!(server.join().unwrap().len(), 1);
    }
}

#[test]
#[ignore = "Requires running local Ollama with both models already installed. No downloads."]
fn installed_local_models() {
    let client = Local::new(Cancel::default()).unwrap();
    let progress = Progress::default();
    let cue = Cue {
        text: "Warte hier. Ich hole den Schlüssel.".into(),
        start_ms: 1000,
        end_ms: 4000,
    };
    let text = client
        .translate(std::slice::from_ref(&cue), "DE", "AR", &progress)
        .unwrap();
    assert!(text[0].chars().any(|c| matches!(c, '\u{0621}'..='\u{064a}')));
    client.require(MATCH).unwrap();
    let v = client
        .embed(
            &[
                cue.text,
                "انتظر هنا. سأحضر المفتاح.".into(),
                "اليوم الجو حار جداً.".into(),
            ],
            &progress,
        )
        .unwrap();
    let score = |n: usize| v[0].iter().zip(&v[n]).map(|(x, y)| x * y).sum::<f32>();
    assert!(score(1) > score(2));
}
