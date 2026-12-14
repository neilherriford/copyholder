//! Claude through the Messages API (research.md "Providers").

use serde_json::{Value, json};

use super::{Http, Provider, Reply};
use crate::error::Error;
use crate::review::config::{Effort, Key};
use crate::review::prompt::Prompt;

pub const URL: &str = "https://api.anthropic.com/v1/messages";
pub const VERSION: &str = "2026-10-21";
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
pub const MAX_TOKENS: u32 = 16000;

pub struct Anthropic<'a> {
    pub http: Http<'a>,
    pub url: String,
    pub model: String,
    pub key: Key,
    pub effort: Effort,
}

impl Anthropic<'_> {
    fn bad(message: String) -> Error {
        Error::Provider { provider: "anthropic".into(), status: 200, message }
    }
}

impl Provider for Anthropic<'_> {
    fn label(&self) -> String {
        format!("anthropic {}", self.model)
    }

    fn prepare(&self) -> Result<(), Error> {
        Ok(())
    }

    fn send(&self, prompt: &Prompt, schema: &Value) -> Result<Reply, Error> {
        let body = json!({
            "model": self.model,
            "max_tokens": MAX_TOKENS,
            "system": prompt.system,
            "messages": [{ "role": "user", "content": prompt.user }],
            "output_config": {
                "format": { "type": "json_schema", "schema": schema },
                "effort": self.effort.name(),
            },
            "fallbacks": "default",
        });
        let headers = [
            ("x-api-key", self.key.expose()),
            ("anthropic-version", VERSION),
            ("anthropic-beta", FALLBACK_BETA),
        ];
        let resp = self.http.post(&self.url, &headers, &body.to_string())?;
        let v: Value = serde_json::from_str(&resp.body).map_err(|e| Self::bad(format!("unreadable reply: {e}")))?;
        match v.get("stop_reason").and_then(Value::as_str) {
            Some("refusal") => {
                let category = v.pointer("/stop_details/category").and_then(Value::as_str).unwrap_or("unspecified");
                return Err(Error::Refused { provider: "anthropic".into(), category: category.into() });
            }
            Some("max_tokens") => return Ok(Reply::Truncated),
            _ => {}
        }
        let text: String = v
            .get("content")
            .and_then(Value::as_array)
            .map(|blocks| {
                blocks
                    .iter()
                    .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                    .filter_map(|b| b.get("text").and_then(Value::as_str))
                    .collect()
            })
            .unwrap_or_default();
        if text.is_empty() {
            return Err(Self::bad("the reply has no text".into()));
        }
        Ok(Reply::Text(text))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::review::config::ReviewConfig;
    use crate::review::provider::tests::{Fake, no_sleep, ok, status};

    const SECRET: &str = "sk-ant-secret-123";

    fn anthropic(t: &Fake) -> Anthropic<'_> {
        let config = ReviewConfig::parse(
            std::path::Path::new("c"),
            "[review]\nprovider = \"anthropic\"\nmodel = \"claude-opus-5-5\"\napi_key_env = \"K\"\n",
        )
        .unwrap();
        Anthropic {
            http: Http { transport: t, sleep: &no_sleep, provider: "anthropic", timeout: Duration::from_secs(1) },
            url: URL.into(),
            model: config.model.clone(),
            key: config.key(&|_| Some(SECRET.into())).unwrap().unwrap(),
            effort: config.effort,
        }
    }

    fn prompt() -> Prompt {
        Prompt { system: "sys".into(), user: "usr".into() }
    }

    fn reply(stop: &str, text: &str) -> String {
        json!({ "content": [{ "type": "thinking", "thinking": "" }, { "type": "text", "text": text }], "stop_reason": stop })
            .to_string()
    }

    #[test]
    fn builds_the_request() {
        let t = Fake::new(vec![ok(&reply("end_turn", "{}"))]);
        let a = anthropic(&t);
        assert_eq!(a.label(), "anthropic claude-opus-5-5");
        a.prepare().unwrap();
        assert_eq!(a.send(&prompt(), &json!({"type": "object"})).unwrap(), Reply::Text("{}".into()));
        let (url, headers, _) = t.requests.borrow()[0].clone();
        assert_eq!(url, URL);
        let header = |k: &str| headers.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        assert_eq!(header("x-api-key").as_deref(), Some(SECRET));
        assert_eq!(header("anthropic-version").as_deref(), Some("2026-10-21"));
        assert_eq!(header("anthropic-beta").as_deref(), Some(FALLBACK_BETA));
        let b = t.body(0);
        assert_eq!(b["max_tokens"], 16000);
        assert_eq!(b["system"], "sys");
        assert_eq!(b["messages"][0]["content"], "usr");
        assert_eq!(b["output_config"]["format"]["schema"], json!({"type": "object"}));
        assert_eq!(b["output_config"]["effort"], "high");
        assert_eq!(b["fallbacks"], "default");
        assert!(b.get("temperature").is_none(), "sampling parameters are rejected on 2026-10-21");
    }

    #[test]
    fn stop_reasons() {
        let refusal = json!({ "content": [], "stop_reason": "refusal", "stop_details": { "category": "cyber" } });
        let t = Fake::new(vec![ok(&reply("max_tokens", "{")), ok(&refusal.to_string()), ok(&reply("end_turn", ""))]);
        let a = anthropic(&t);
        assert_eq!(a.send(&prompt(), &json!({})).unwrap(), Reply::Truncated);
        assert!(matches!(a.send(&prompt(), &json!({})), Err(Error::Refused { ref category, .. }) if category == "cyber"));
        assert!(matches!(a.send(&prompt(), &json!({})), Err(Error::Provider { .. })), "no text");
    }

    #[test]
    fn http_errors_map_and_never_show_the_key() {
        let t = Fake::new(vec![
            status(401, r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#),
            status(400, "not json"),
            ok("not json"),
        ]);
        let a = anthropic(&t);
        for _ in 0..3 {
            let e = a.send(&prompt(), &json!({})).unwrap_err();
            assert!(matches!(e, Error::Provider { .. }));
            assert!(!format!("{e} {} {e:?}", e.help()).contains(SECRET));
        }
        assert!(!format!("{:?}", a.key).contains(SECRET));
    }
}
