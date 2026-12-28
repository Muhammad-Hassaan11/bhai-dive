//! Advice only. The model has no path to the command parser or file writer.
use super::State;
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::json;
use std::{env, time::Duration};

pub struct Request {
    pub epoch: u64,
    pub prompt: String,
}

impl Request {
    pub fn new(state: &State, epoch: u64) -> Result<Self> {
        let goal = state.active()?;
        ensure!(
            goal.report.is_none(),
            "Invoice work is local. Use run to review the remaining files."
        );
        Ok(Self {
            epoch,
            prompt: goal.status(),
        })
    }

    pub fn plan(&self) -> Result<String> {
        let model = env::var("BHAI_MODEL").unwrap_or_else(|_| "qwen3:4b".into());
        ensure!(
            !model.is_empty() && !model.to_lowercase().contains("cloud"),
            "Use a local Ollama model for planning"
        );
        request(11434, &model, &self.prompt).with_context(|| {
            format!("Local planner unavailable. Check Ollama and the installed model {model}")
        })
    }
}

#[derive(Deserialize)]
struct Response {
    response: String,
}

fn request(port: u16, model: &str, prompt: &str) -> Result<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into();
    let mut response=agent.post(format!("http://127.0.0.1:{port}/api/generate"))
        .send_json(json!({
            "model":model,
            "stream":false,
            "system":"You are Bhai, a planning assistant. Give one useful next step and how to verify it. Respect all previous requirements. Ask a focused question if needed. You cannot see the screen or perform actions. Never claim execution.",
            "prompt":prompt
        }))?;
    ensure!(
        response.status().is_success(),
        "Unexpected planner response"
    );
    let answer: Response = response.body_mut().with_config().limit(65536).read_json()?;
    let text: String = answer
        .response
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect();
    ensure!(!text.trim().is_empty(), "Empty suggestion");
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        thread,
    };

    #[test]
    fn accepts_advice_from_loopback_without_treating_it_as_a_command() -> Result<()> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&socket);
            let mut len = 0;
            for line in reader.by_ref().lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
            }
            let mut data = vec![0; len];
            reader.read_exact(&mut data).unwrap();
            let payload: serde_json::Value = serde_json::from_slice(&data).unwrap();
            assert_eq!(payload["prompt"], "Research taxes");
            let body = r#"{"response":"cancel everything"}"#;
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        });
        let answer = request(port, "test", "Research taxes")?;
        server.join().unwrap();
        assert_eq!(answer, "cancel everything");
        Ok(())
    }
}
