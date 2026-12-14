//! A local Ollama server (research.md "Providers" and "Ollama cut-off").

use serde_json::{Value, json};

use super::{Http, Provider, Reply};
use crate::error::Error;
use crate::review::prompt::Prompt;

/// Within this many tokens of `context`, a short input count means the input was cut off.
pub const CUT_OFF_MARGIN: usize = 64;

pub struct Ollama<'a> {
    pub http: Http<'a>,
    pub url: String,
    pub model: String,
    pub context: usize,
}

impl Ollama<'_> {
    fn bad(message: String) -> Error {
        Error::Provider { provider: "ollama".into(), status: 200, message }
    }

    /// The model's context length from `/api/show`, if it reports one.
    fn model_context(&self) -> Result<Option<usize>, Error> {
        let body = json!({ "model": self.model }).to_string();
        let resp = self.http.post(&format!("{}/api/show", self.url), &[], &body)?;
        let v: Value = serde_json::from_str(&resp.body).map_err(|e| Self::bad(format!("unreadable /api/show reply: {e}")))?;
        let found = v.get("model_info").and_then(Value::as_object).and_then(|info| {
            info.iter().find(|(k, _)| k.ends_with(".context_length")).and_then(|(_, n)| n.as_u64())
        });
        Ok(found.and_then(|n| usize::try_from(n).ok()))
    }
}

impl Provider for Ollama<'_> {
    fn label(&self) -> String {
        format!("ollama {}", self.model)
    }

    fn prepare(&self) -> Result<(), Error> {
        match self.model_context()? {
            Some(max) if self.context > max => {
                Err(Error::ContextTooBig { model: self.model.clone(), context: self.context, model_max: max })
            }
            _ => Ok(()),
        }
    }

    fn send(&self, prompt: &Prompt, schema: &Value) -> Result<Reply, Error> {
        let body = json!({
            "model": self.model,
            "messages": [
                { "role": "system", "content": prompt.system },
                { "role": "user", "content": prompt.user },
            ],
            "format": schema,
            "stream": false,
            "think": false,
            "options": { "num_ctx": self.context, "temperature": 0, "seed": 0 },
        });
        let resp = self.http.post(&format!("{}/api/chat", self.url), &[], &body.to_string())?;
        let v: Value = serde_json::from_str(&resp.body).map_err(|e| Self::bad(format!("unreadable /api/chat reply: {e}")))?;
        // The MLX engine ignores num_ctx and reads everything (research.md), so only a count at
        // or just under the limit means the input was cut off.
        if let Some(read) = v.get("prompt_eval_count").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok())
            && read <= self.context
            && self.context - read <= CUT_OFF_MARGIN
        {
            return Err(Error::InputCutOff { model: self.model.clone(), read, context: self.context });
        }
        if v.get("done_reason").and_then(Value::as_str) == Some("length") {
            return Ok(Reply::Truncated);
        }
        let text = v
            .pointer("/message/content")
            .and_then(Value::as_str)
            .ok_or_else(|| Self::bad("the reply has no message content".into()))?;
        Ok(Reply::Text(text.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::review::provider::tests::{Fake, no_sleep, ok, status};

    fn ollama(t: &Fake) -> Ollama<'_> {
        Ollama {
            http: Http { transport: t, sleep: &no_sleep, provider: "ollama", timeout: Duration::from_secs(1) },
            url: "http://localhost:11434".into(),
            model: "qwen".into(),
            context: 16384,
        }
    }

    fn prompt() -> Prompt {
        Prompt { system: "sys".into(), user: "usr".into() }
    }

    fn chat(content: &str, done: &str, read: u64) -> String {
        json!({ "message": { "role": "assistant", "content": content }, "done_reason": done, "prompt_eval_count": read })
            .to_string()
    }

    #[test]
    fn sends_the_schema_and_fixed_options() {
        let t = Fake::new(vec![ok(&chat("{}", "stop", 1342))]);
        let o = ollama(&t);
        assert_eq!(o.label(), "ollama qwen");
        assert_eq!(o.send(&prompt(), &json!({"type": "object"})).unwrap(), Reply::Text("{}".into()));
        let (url, _, _) = t.requests.borrow()[0].clone();
        assert_eq!(url, "http://localhost:11434/api/chat");
        let b = t.body(0);
        assert_eq!(b["format"], json!({"type": "object"}));
        assert_eq!((b["stream"].clone(), b["think"].clone()), (json!(false), json!(false)));
        assert_eq!(b["options"], json!({ "num_ctx": 16384, "temperature": 0, "seed": 0 }));
        assert_eq!(b["messages"][0]["content"], "sys");
        assert_eq!(b["messages"][1]["content"], "usr");
    }

    #[test]
    fn length_is_truncated_and_a_count_at_the_limit_is_cut_off() {
        let t = Fake::new(vec![
            ok(&chat("{", "length", 100)),
            ok(&chat("{}", "stop", 16384)),
            ok(&chat("{}", "stop", 16384 - 64)),
            ok(&chat("{}", "stop", 16384 - 65)),
            ok(&chat("{}", "stop", 20000)),
        ]);
        let o = ollama(&t);
        assert_eq!(o.send(&prompt(), &json!({})).unwrap(), Reply::Truncated);
        assert!(matches!(o.send(&prompt(), &json!({})), Err(Error::InputCutOff { read: 16384, .. })));
        assert!(matches!(o.send(&prompt(), &json!({})), Err(Error::InputCutOff { .. })));
        assert!(o.send(&prompt(), &json!({})).is_ok(), "well under the limit");
        assert!(o.send(&prompt(), &json!({})).is_ok(), "above the limit: the engine read everything");
    }

    #[test]
    fn prepare_checks_the_models_context() {
        let show = |n: u64| ok(&json!({ "model_info": { "qwen3.context_length": n } }).to_string());
        let t = Fake::new(vec![show(262_144), show(8192), ok("{}"), status(404, r#"{"error":"model not found"}"#)]);
        let o = ollama(&t);
        o.prepare().unwrap();
        assert!(matches!(o.prepare(), Err(Error::ContextTooBig { model_max: 8192, .. })));
        o.prepare().unwrap();
        assert!(matches!(o.prepare(), Err(Error::Provider { status: 404, .. })));
        assert_eq!(t.requests.borrow()[0].0, "http://localhost:11434/api/show");
    }

    #[test]
    fn unreadable_replies_are_errors() {
        let t = Fake::new(vec![ok("nope"), ok(r#"{"done_reason":"stop"}"#), ok("nope")]);
        let o = ollama(&t);
        assert!(matches!(o.send(&prompt(), &json!({})), Err(Error::Provider { .. })));
        assert!(matches!(o.send(&prompt(), &json!({})), Err(Error::Provider { .. })));
        assert!(matches!(o.prepare(), Err(Error::Provider { .. })));
    }
}
