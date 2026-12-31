//! A stand-in for the AI companies: answers like Anthropic's and OpenAI's servers do.
#![allow(dead_code)]

use hyper::{HeaderMap, Response};
use serde_json::{Value, json};
use std::fmt::Write;
use std::sync::{Arc, Mutex, PoisonError};
use unsnag::web::{Body, Server, answer, read};

/// What was asked, in the same words for both kinds of servers.
#[derive(Clone, Debug)]
pub struct Asked {
    /// `claude` or `openai`
    pub style: &'static str,
    pub model: String,
    pub url: String,
    pub headers: HeaderMap,
    pub system: String,
    pub text: String,
    pub images: usize,
    pub schema: Option<Value>,
    pub body: Value,
}

/// What it says.
#[derive(Clone, Debug)]
pub enum Say {
    Text(String),
    /// Ends for another reason than that it is done
    Stop {
        stop: String,
        text: String,
    },
    /// An error
    No {
        status: u16,
        message: String,
    },
    /// It never answers
    Never,
}

impl From<&str> for Say {
    fn from(text: &str) -> Say {
        Say::Text(text.to_string())
    }
}
impl From<String> for Say {
    fn from(text: String) -> Say {
        Say::Text(text)
    }
}
impl From<Value> for Say {
    fn from(data: Value) -> Say {
        Say::Text(data.to_string())
    }
}

/// Runs until it is dropped. `url` belongs into PACENOTE_BASE_URL, with `/v1` behind it.
pub struct Fake {
    pub url: String,
    seen: Arc<Mutex<Vec<Asked>>>,
    server: Server,
}

impl Fake {
    pub async fn start<S: Into<Say>>(reply: impl Fn(&Asked) -> S + Send + Sync + 'static) -> Fake {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (list, reply) = (seen.clone(), Arc::new(reply));
        let server = Server::start(Arc::new(move |req| {
            let (list, reply) = (list.clone(), reply.clone());
            Box::pin(async move {
                let (url, headers) = (req.uri().to_string(), req.headers().clone());
                let raw = read(req.into_body()).await.unwrap_or_default();
                let q = asked(url, headers, serde_json::from_slice(&raw).unwrap_or_default());
                list.lock().unwrap_or_else(PoisonError::into_inner).push(q.clone());
                let say = reply(&q).into();
                if matches!(say, Say::Never) {
                    std::future::pending::<()>().await;
                }
                spoken(&q, say)
            })
        }))
        .await
        .expect("a free port");
        Fake { url: server.url.clone(), seen, server }
    }

    /// Everything it was asked so far.
    pub fn seen(&self) -> Vec<Asked> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn close(&self) {
        self.server.close();
    }
}

fn asked(url: String, headers: HeaderMap, body: Value) -> Asked {
    let claude = url.starts_with("/v1/messages");
    let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let parts = if claude { &body["messages"][0]["content"] } else { &body["messages"][1]["content"] };
    let list = parts.as_array().cloned().unwrap_or_else(|| vec![json!({ "type": "text", "text": parts })]);
    let (texts, others): (Vec<_>, Vec<_>) = list.iter().partition(|x| x["type"] == "text");
    let schema = if claude { &body["output_config"]["format"]["schema"] } else { &body["response_format"]["json_schema"]["schema"] };
    Asked {
        style: if claude { "claude" } else { "openai" },
        model: word(&body["model"]),
        url,
        headers,
        system: word(if claude { &body["system"][0]["text"] } else { &body["messages"][0]["content"] }),
        text: texts.iter().map(|x| word(&x["text"])).collect(),
        images: others.len(),
        schema: Some(schema.clone()).filter(|s| !s.is_null()),
        body,
    }
}

fn spoken(q: &Asked, say: Say) -> Response<Body> {
    let claude = q.style == "claude";
    let (text, stop) = match say {
        Say::Text(text) => (text, "end_turn".to_string()),
        Say::Stop { stop, text } => (text, stop),
        Say::No { status, message } => {
            let error = if claude {
                json!({ "type": "error", "error": { "type": "api_error", "message": message } })
            } else {
                json!({ "error": { "message": message } })
            };
            return answer(status, "application/json", error.to_string());
        }
        Say::Never => unreachable!("it waits before"),
    };
    if !claude {
        let usage = json!({ "prompt_tokens": 120, "completion_tokens": 7, "prompt_tokens_details": { "cached_tokens": 20 } });
        return answer(200, "application/json", json!({ "choices": [{ "message": { "content": text } }], "usage": usage }).to_string());
    }
    let mut out = String::new();
    let mut send = |kind: &str, mut data: Value| {
        data["type"] = json!(kind);
        let _ = write!(out, "event: {kind}\ndata: {data}\n\n");
    };
    let usage = json!({ "input_tokens": 100, "cache_read_input_tokens": 50, "cache_creation_input_tokens": 0, "output_tokens": 1 });
    let message = json!({ "id": "msg_1", "type": "message", "role": "assistant", "model": q.model, "content": [], "stop_reason": null, "stop_sequence": null, "usage": usage });
    send("message_start", json!({ "message": message }));
    send("content_block_start", json!({ "index": 0, "content_block": { "type": "text", "text": "" } }));
    let letters: Vec<char> = text.chars().collect();
    for piece in letters.chunks(9) {
        send("content_block_delta", json!({ "index": 0, "delta": { "type": "text_delta", "text": piece.iter().collect::<String>() } }));
    }
    send("content_block_stop", json!({ "index": 0 }));
    send("message_delta", json!({ "delta": { "stop_reason": stop, "stop_sequence": null }, "usage": { "output_tokens": 9 } }));
    send("message_stop", json!({}));
    answer(200, "text/event-stream", out)
}
