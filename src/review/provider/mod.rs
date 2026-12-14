//! Model providers over a replaceable HTTP [`Transport`] (research.md "Providers").

pub mod anthropic;
pub mod ollama;

use std::time::Duration;

use serde_json::Value;

use super::prompt::Prompt;
use crate::error::Error;

/// An HTTP response: status, headers (lowercase names) and body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl HttpResponse {
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// Sends a JSON POST. Tests replace it with a fake; [`Ureq`] is the real one.
pub trait Transport {
    /// # Errors
    /// A description of a network failure (no response at all).
    fn post(&self, url: &str, headers: &[(&str, &str)], body: &str, timeout: Duration) -> Result<HttpResponse, String>;
    /// # Errors
    /// A description of a network failure (no response at all).
    fn get(&self, url: &str, timeout: Duration) -> Result<HttpResponse, String>;
}

fn read(mut resp: ureq::http::Response<ureq::Body>) -> Result<HttpResponse, String> {
    let headers = resp
        .headers()
        .iter()
        .map(|(k, v)| (k.as_str().to_string(), v.to_str().unwrap_or_default().to_string()))
        .collect();
    let status = resp.status().as_u16();
    let body = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
    Ok(HttpResponse { status, headers, body })
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).http_status_as_error(false).build().into()
}

/// The real transport.
pub struct Ureq;

impl Transport for Ureq {
    fn post(&self, url: &str, headers: &[(&str, &str)], body: &str, timeout: Duration) -> Result<HttpResponse, String> {
        let mut req = agent(timeout).post(url).header("content-type", "application/json");
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        read(req.send(body).map_err(|e| e.to_string())?)
    }

    fn get(&self, url: &str, timeout: Duration) -> Result<HttpResponse, String> {
        read(agent(timeout).get(url).call().map_err(|e| e.to_string())?)
    }
}

/// What a provider got back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// The answer text, to be parsed.
    Text(String),
    /// The answer was cut off by the output limit.
    Truncated,
}

/// A configured model.
pub trait Provider {
    /// `provider model`, e.g. `ollama qwen3.8:27b-mlx`.
    fn label(&self) -> String;
    /// Checks that run after consent, before sending (e.g. ollama's context check).
    ///
    /// # Errors
    /// A provider or network error.
    fn prepare(&self) -> Result<(), Error>;
    /// Sends the prompt and returns the reply.
    ///
    /// # Errors
    /// A provider, network, refusal or cut-off error.
    fn send(&self, prompt: &Prompt, schema: &Value) -> Result<Reply, Error>;
}

/// Retries after these waits when there's no `retry-after` (research.md "Retries").
pub const BACKOFF: [u64; 3] = [2, 4, 8];

/// HTTP with retries for one provider.
pub struct Http<'a> {
    pub transport: &'a dyn Transport,
    pub sleep: &'a dyn Fn(Duration),
    pub provider: &'static str,
    pub timeout: Duration,
}

fn retryable(status: u16) -> bool {
    status == 429 || status == 529 || (500..600).contains(&status)
}

/// The provider's own error message from a JSON error body, or the start of the body.
#[must_use]
pub fn error_message(body: &str) -> String {
    let v: Option<Value> = serde_json::from_str(body).ok();
    let found = v.as_ref().and_then(|v| {
        v.pointer("/error/message").or_else(|| v.get("error")).and_then(Value::as_str).map(str::to_string)
    });
    found.unwrap_or_else(|| body.chars().take(200).collect())
}

impl Http<'_> {
    /// Posts `body`, retrying rate limits, overloads and server errors.
    ///
    /// # Errors
    /// [`Error::Network`], [`Error::RateLimited`] or [`Error::Provider`].
    pub fn post(&self, url: &str, headers: &[(&str, &str)], body: &str) -> Result<HttpResponse, Error> {
        let mut attempt = 0;
        loop {
            let resp = self
                .transport
                .post(url, headers, body, self.timeout)
                .map_err(|message| Error::Network { provider: self.provider.into(), message })?;
            if (200..300).contains(&resp.status) {
                return Ok(resp);
            }
            if retryable(resp.status) && attempt < BACKOFF.len() {
                let wait = resp.header("retry-after").and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(BACKOFF[attempt]);
                (self.sleep)(Duration::from_secs(wait.min(60)));
                attempt += 1;
                continue;
            }
            if resp.status == 429 {
                return Err(Error::RateLimited { provider: self.provider.into(), attempts: attempt + 1 });
            }
            return Err(Error::Provider {
                provider: self.provider.into(),
                status: resp.status,
                message: error_message(&resp.body),
            });
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use super::*;

    /// One recorded request: URL, headers and body.
    pub(crate) type Sent = (String, Vec<(String, String)>, String);

    /// A transport that replays canned responses and records each request.
    #[derive(Default)]
    pub(crate) struct Fake {
        pub replies: RefCell<Vec<Result<HttpResponse, String>>>,
        pub requests: RefCell<Vec<Sent>>,
    }

    pub(crate) fn ok(body: &str) -> Result<HttpResponse, String> {
        status(200, body)
    }

    #[allow(clippy::unnecessary_wraps)] // the fake replays `Result`s, so helpers build them
    pub(crate) fn status(status: u16, body: &str) -> Result<HttpResponse, String> {
        Ok(HttpResponse { status, headers: vec![], body: body.into() })
    }

    impl Fake {
        pub(crate) fn new(replies: Vec<Result<HttpResponse, String>>) -> Self {
            Self { replies: RefCell::new(replies), requests: RefCell::default() }
        }

        pub(crate) fn count(&self) -> usize {
            self.requests.borrow().len()
        }

        pub(crate) fn body(&self, i: usize) -> Value {
            serde_json::from_str(&self.requests.borrow()[i].2).unwrap()
        }
    }

    impl Transport for Fake {
        fn post(&self, url: &str, headers: &[(&str, &str)], body: &str, _: Duration) -> Result<HttpResponse, String> {
            let headers = headers.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect();
            self.requests.borrow_mut().push((url.into(), headers, body.into()));
            let mut replies = self.replies.borrow_mut();
            assert!(!replies.is_empty(), "unexpected request to {url}");
            replies.remove(0)
        }

        fn get(&self, url: &str, timeout: Duration) -> Result<HttpResponse, String> {
            self.post(url, &[], "", timeout)
        }
    }

    pub(crate) fn no_sleep(_: Duration) {}

    fn http<'a>(t: &'a Fake, sleep: &'a dyn Fn(Duration)) -> Http<'a> {
        Http { transport: t, sleep, provider: "test", timeout: Duration::from_secs(1) }
    }

    #[test]
    fn retries_then_succeeds_honouring_retry_after() {
        let waits = RefCell::new(Vec::new());
        let sleep = |d: Duration| waits.borrow_mut().push(d.as_secs());
        let t = Fake::new(vec![
            Ok(HttpResponse { status: 429, headers: vec![("Retry-After".into(), "7".into())], body: String::new() }),
            status(529, ""),
            status(503, ""),
            ok("done"),
        ]);
        let resp = http(&t, &sleep).post("u", &[], "{}").unwrap();
        assert_eq!(resp.body, "done");
        assert_eq!(*waits.borrow(), [7, 4, 8]);
        assert_eq!(t.count(), 4);
    }

    #[test]
    fn gives_up_after_three_retries() {
        let t = Fake::new(vec![status(429, ""), status(429, ""), status(429, ""), status(429, "")]);
        let e = http(&t, &no_sleep).post("u", &[], "{}").unwrap_err();
        assert!(matches!(e, Error::RateLimited { attempts: 4, .. }), "{e}");
        let t = Fake::new(vec![status(500, ""), status(500, ""), status(500, ""), status(500, r#"{"error":"boom"}"#)]);
        let e = http(&t, &no_sleep).post("u", &[], "{}").unwrap_err();
        assert!(matches!(e, Error::Provider { status: 500, ref message, .. } if message == "boom"));
    }

    #[test]
    fn other_failures_are_not_retried() {
        let t = Fake::new(vec![status(400, r#"{"error":{"message":"bad request"}}"#)]);
        let e = http(&t, &no_sleep).post("u", &[], "{}").unwrap_err();
        assert!(matches!(e, Error::Provider { status: 400, ref message, .. } if message == "bad request"));
        let t = Fake::new(vec![Err("connection refused".into())]);
        let e = http(&t, &no_sleep).post("u", &[], "{}").unwrap_err();
        assert!(matches!(e, Error::Network { ref message, .. } if message == "connection refused"));
        assert_eq!(error_message("plain text"), "plain text");
    }

    #[test]
    fn real_transport_reports_network_failures() {
        // Port 9 on localhost is closed on any normal machine; nothing leaves the machine.
        let e = Ureq.post("http://127.0.0.1:9/x", &[("a", "b")], "{}", Duration::from_secs(2)).unwrap_err();
        assert!(!e.is_empty());
        assert!(Ureq.get("http://127.0.0.1:9/x", Duration::from_secs(2)).is_err());
    }
}
