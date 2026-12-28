//! Optional, explicit local embedding pass. No model discovery, pulls, remote
//! hosts, redirects or disk cache. Call from the existing background worker.
use crate::subtitle_text::Cue;
use reqwest::{blocking::Client, redirect::Policy};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::Read,
    time::{Duration, Instant},
};

const API: &str = "http://127.0.0.1:11434/api";
const MODEL: &str = "qwen3-embedding:0.6b";
const DIM: usize = 1024;
const BATCH: usize = 8;
const INVALID: &str =
    "Invalid response from local Ollama. Check the installed Qwen3 embedding model.";
const UNAVAILABLE: &str =
    "Cannot reach Ollama at 127.0.0.1:11434. Start local Ollama or choose offline matching.";
const LOCAL_ONLY: &str =
    "This requires a local qwen3-embedding:0.6b model. Remote models are disabled.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    Show,
    Embed,
}
impl Operation {
    fn path(self) -> &'static str {
        match self {
            Self::Show => "/show",
            Self::Embed => "/embed",
        }
    }
    fn limit(self) -> u64 {
        match self {
            Self::Show => 2 * 1024 * 1024,
            Self::Embed => 1024 * 1024,
        }
    }
}

fn read_json(reader: impl Read, limit: u64) -> Result<Value, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() as u64 > limit {
        return Err(INVALID.into());
    }
    serde_json::from_slice(&bytes).map_err(|_| INVALID.to_owned())
}

fn send(client: &Client, deadline: Instant, op: Operation, body: Value) -> Result<Value, String> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err("Local embedding job timed out.".into());
    }
    let timeout = if op == Operation::Show {
        Duration::from_secs(12)
    } else {
        Duration::from_secs(90)
    };
    let response = client
        .post(format!("{API}{}", op.path()))
        .timeout(timeout.min(remaining))
        .json(&body)
        .send()
        .map_err(|e| {
            if e.is_timeout() {
                "Local embedding request timed out."
            } else {
                UNAVAILABLE
            }
        })?;
    if !response.status().is_success() {
        return Err(if op == Operation::Show {
            LOCAL_ONLY
        } else {
            "Ollama could not embed this batch. Check the local model and available memory."
        }
        .into());
    }
    if response.content_length().is_some_and(|n| n > op.limit()) {
        return Err(INVALID.into());
    }
    // Never echo server-provided error strings or raw subtitle content.
    read_json(response, op.limit())
}

fn check_local(value: &Value) -> Result<(), String> {
    let obj = value.as_object().ok_or(INVALID)?;
    for item in [Some(value), obj.get("details"), obj.get("model_info")]
        .into_iter()
        .flatten()
    {
        for key in ["remote_host", "remote_model"] {
            if item
                .get(key)
                .is_some_and(|v| !v.is_null() && v.as_str() != Some(""))
            {
                return Err(LOCAL_ONLY.to_owned());
            }
        }
    }
    if obj.contains_key("error") {
        return Err(INVALID.to_owned());
    }
    Ok(())
}

fn check_model(value: &Value) -> Result<(), String> {
    check_local(value)?;
    let supports = value
        .get("capabilities")
        .and_then(Value::as_array)
        .is_some_and(|v| v.iter().any(|x| x.as_str() == Some("embedding")));
    if !supports
        || value.pointer("/details/format").and_then(Value::as_str) != Some("gguf")
        || value
            .pointer("/model_info/general.architecture")
            .and_then(Value::as_str)
            != Some("qwen3")
        || value
            .pointer("/model_info/qwen3.embedding_length")
            .and_then(Value::as_u64)
            != Some(DIM as u64)
    {
        return Err(LOCAL_ONLY.to_owned());
    }
    Ok(())
}

fn vectors(value: &Value, expected: usize) -> Result<Vec<Vec<f32>>, String> {
    check_local(value)?;
    if value.get("model").and_then(Value::as_str) != Some(MODEL) {
        return Err(INVALID.into());
    }
    let rows = value
        .get("embeddings")
        .and_then(Value::as_array)
        .ok_or(INVALID)?;
    if rows.len() != expected {
        return Err(INVALID.into());
    }
    rows.iter()
        .map(|row| {
            let numbers = row.as_array().ok_or(INVALID)?;
            if numbers.len() != DIM {
                return Err(INVALID.into());
            }
            let mut v = Vec::with_capacity(DIM);
            let mut sum = 0_f64;
            for number in numbers {
                let x = number.as_f64().ok_or(INVALID)? as f32;
                if !x.is_finite() {
                    return Err(INVALID.into());
                }
                sum += f64::from(x).powi(2);
                v.push(x);
            }
            let norm = sum.sqrt();
            if !norm.is_finite() || norm <= 0. {
                return Err(INVALID.into());
            }
            for x in &mut v {
                *x = (f64::from(*x) / norm) as f32
            }
            Ok(v)
        })
        .collect()
}

// Keep adjacent captions within each sample so neighboring dialogue can help
// disambiguate repeated phrases. All indices refer to the unmodified tracks.
fn sample_indices(length: usize) -> Vec<usize> {
    if length <= 96 {
        return (0..length).collect();
    }
    (0..12)
        .flat_map(|group| {
            let start = (group * (length - 8) + 5) / 11;
            start..start + 8
        })
        .collect()
}

fn run(
    reference: &[Cue],
    source: &[Cue],
    mut request: impl FnMut(Operation, Value) -> Result<Value, String>,
) -> Result<String, String> {
    if reference.len() < 2 || source.len() < 2 {
        return Err("Select two tracks with at least two cues each.".into());
    }
    // Verify metadata before the first subtitle string is sent to the daemon.
    check_model(&request(Operation::Show, json!({"model": MODEL}))?)?;
    let a = sample_indices(reference.len());
    let b = sample_indices(source.len());
    let mut unique = Vec::new();
    let mut cache = HashMap::new();
    let mut rows = |track: &[Cue], indices: &[usize]| -> Result<Vec<usize>, String> {
        indices
            .iter()
            .map(|&i| {
                let text: String = track[i].text.chars().take(256).collect();
                if text.trim().is_empty() {
                    return Err("A sampled cue is empty. Check the subtitle files.".into());
                }
                Ok(*cache.entry(text.clone()).or_insert_with(|| {
                    unique.push(text);
                    unique.len() - 1
                }))
            })
            .collect()
    };
    let ar = rows(reference, &a)?;
    let br = rows(source, &b)?;
    let mut encoded = Vec::with_capacity(unique.len());
    for chunk in unique.chunks(BATCH) {
        let final_batch = encoded.len() + chunk.len() == unique.len();
        let body = json!({
            "model":MODEL,
            "input":chunk,
            "truncate":false,
            "options":{"num_thread":2},
            "keep_alive": if final_batch {json!(0)} else {json!("30s")},
        });
        encoded.extend(vectors(&request(Operation::Embed, body)?, chunk.len())?);
    }
    let gather = |indices: &[usize]| {
        indices
            .iter()
            .map(|&i| encoded[i].clone())
            .collect::<Vec<_>>()
    };
    Ok(crate::lexical::vector_pins(
        &gather(&ar),
        &gather(&br),
        &a,
        &b,
    ))
}

pub fn qwen_pins(reference: &[Cue], source: &[Cue]) -> Result<String, String> {
    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|_| UNAVAILABLE)?;
    let deadline = Instant::now() + Duration::from_secs(180);
    run(reference, source, |op, body| {
        send(&client, deadline, op, body)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn track(lines: &[&str]) -> Vec<Cue> {
        lines
            .iter()
            .enumerate()
            .map(|(i, t)| Cue {
                start_ms: i as u64 * 1000,
                end_ms: i as u64 * 1000 + 700,
                text: t.to_string(),
            })
            .collect()
    }
    fn model() -> Value {
        json!({"details":{"format":"gguf","family":"qwen3"},"model_info":{"general.architecture":"qwen3","qwen3.embedding_length":1024},"capabilities":["embedding"]})
    }
    fn axis(i: usize) -> Vec<f32> {
        let mut vector = vec![0.; DIM];
        vector[i] = 3.;
        vector
    }
    #[test]
    fn sampling_preserves_runs_and_endpoints() {
        for n in [2, 8, 90, 96, 97, 128, 432, 50000] {
            let p = sample_indices(n);
            assert_eq!(p.len(), n.min(96));
            assert_eq!(p[0], 0);
            assert_eq!(p.last(), Some(&(n - 1)));
            assert!(p.windows(2).all(|pair| pair[0] < pair[1]));
            assert!(p.chunks(8).all(|v| v[v.len() - 1] - v[0] == v.len() - 1));
        }
    }
    #[test]
    fn reject_remote_or_incompatible_models_before_sending_text() {
        let a = track(&["never", "transmit"]);
        for k in [
            "remote_host",
            "remote_model",
            "model_info",
            "details",
            "capabilities",
        ] {
            let mut info = model();
            info[k] = json!("remote");
            let mut count = 0;
            let response = run(&a, &a, |op, body| {
                assert_eq!(op, Operation::Show);
                assert_eq!(body, json!({"model":MODEL}));
                count += 1;
                Ok(info.clone())
            });
            assert!(response.is_err());
            assert_eq!(count, 1);
        }
    }
    #[test]
    fn batches_cache_unicode_and_compute_pins() {
        let long = "ش".repeat(300);
        let a = track(&[&long, "2", "3", "4", "5", "6", "7", "8", "9", "10"]);
        let b = track(&[&long, "2", "3", "4", "5", "6", "7", "8", "9", "10"]);
        let mut processed = 0;
        let pins = run(&a, &b, |op, body| {
            if op == Operation::Show {
                return Ok(model());
            }
            assert_eq!(body["model"], MODEL);
            assert_eq!(body["truncate"], false);
            assert_eq!(body["options"]["num_thread"], 2);
            let input = body["input"].as_array().unwrap();
            if processed == 0 {
                assert_eq!(input[0], "ش".repeat(256));
                assert_eq!(input.len(), 8);
                assert_eq!(body["keep_alive"], "30s");
            } else {
                assert_eq!(input.len(), 2);
                assert_eq!(body["keep_alive"], 0);
            }
            let rows = (processed..processed + input.len())
                .map(axis)
                .collect::<Vec<_>>();
            processed += input.len();
            Ok(json!({"model":MODEL,"embeddings":rows}))
        })
        .unwrap();
        assert_eq!(processed, 10);
        assert_eq!(pins, "1=1,2=2,3=3,4=4,5=5,6=6,7=7,8=8,9=9,10=10");
    }
    #[test]
    fn reject_wrong_size_invalid_or_oversized_payloads() {
        assert!(read_json(&b"{}"[..], 1).is_err());
        assert!(read_json(&b"{!"[..], 2).is_err());
        assert!(read_json(&b"{}"[..], 2).is_ok());
        let reply = json!({"model":MODEL,"embeddings":[axis(0)]});
        assert_eq!(vectors(&reply, 1).unwrap()[0][0], 1.);
        assert!(vectors(&reply, 2).is_err());
        for v in [
            json!({"model":MODEL,"embeddings":[[1,2,3]]}),
            json!({"model":"other","embeddings":[axis(0)]}),
            json!({"model":MODEL,"embeddings":[vec![0.;DIM]]}),
            json!({"model":MODEL,"embeddings":[axis(0)],"remote_host":"cloud"}),
        ] {
            assert!(vectors(&v, 1).is_err())
        }
    }
}
