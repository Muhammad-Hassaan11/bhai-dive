//! Two-way speech through Gemini Live. It can steer the goal. It cannot approve anything or move the mouse.
use super::{config::Provider, lock, words, Shared};
use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    SampleFormat, Stream,
};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    io::ErrorKind,
    net::{TcpStream, ToSocketAddrs},
    sync::{
        atomic::Ordering::SeqCst,
        mpsc::{self, Receiver},
        Arc, Mutex,
    },
    thread::sleep,
    time::Duration,
};
use tungstenite::{Message, WebSocket};

const HOST: &str = "generativelanguage.googleapis.com";
const RULES: &str = "You are the voice of Bhai, an assistant that operates the user's Windows computer. Speak briefly and warmly in the user's language: English, Urdu or Roman Urdu. A separate worker moves the mouse. You pass on instructions with the tools and report what the tools return. When the user states something they want done and nothing is running, call start_goal. While a goal is running, any correction, detail or extra wish is steer. Use side_task only for an explicit 'do this first' and queue_task for 'do this later'. Call pause at once for stop, ruko or bas. Call status before saying how far along the work is. Never claim something happened unless a tool result or a [Bhai] message says so. You cannot approve risky actions: tell the user to press Allow or Deny on the panel. Listening: the user mixes Urdu, Roman Urdu and English in one sentence and may pause while thinking. Wait until the request is complete. Pass on every detail exactly: names, numbers, file names, limits such as sirf or only, bans such as mat karna or don't, the order given by pehle and phir, and how they will know it is done. Write it in Roman Urdu or English and never summarize or add wishes of your own. If a name, a number or the target app was unclear, or the words make no sense, ask one short question before calling a tool. After start_goal, repeat the goal in one short sentence so a misheard word is noticed. Words for you: ruk jao or bas is pause, aage barho or continue is resume, kahan tak pohancha is status, cancel karo is cancel_goal, naya goal is replace_goal. Ignore background speech and unfinished sentences. Messages starting with [Bhai] come from the app, so relay them in one short sentence.";

type Played = Arc<Mutex<VecDeque<f32>>>;

pub fn run(shared: &'static Shared) {
    loop {
        while !shared.voice_on.load(SeqCst) {
            sleep(Duration::from_millis(120));
        }
        shared.view().voice = "Connecting".into();
        let ended = session(shared);
        let mut v = shared.view();
        v.news.clear();
        match ended {
            // The service ends long calls on its own. Reconnect while the user keeps voice on.
            Ok(()) => v.voice.clear(),
            Err(e) => {
                shared.voice_on.store(false, SeqCst);
                v.voice = format!("{e:#}");
            }
        }
    }
}

fn setup(model: &str, status: &str) -> Value {
    let text = |name: &str, about: &str| {
        json!({"name": name, "description": about, "parameters": {"type": "OBJECT",
            "properties": {"text": {"type": "STRING", "description": "The whole request in the user's own words, with every name, number, limit and condition"}}, "required": ["text"]}})
    };
    let plain = |name: &str, about: &str| json!({"name": name, "description": about});
    json!({"setup": {
        "model": format!("models/{model}"),
        "generationConfig": {"responseModalities": ["AUDIO"]},
        "systemInstruction": {"parts": [{"text": format!("{RULES}\n\nState when this call began:\n{status}")}]},
        // A short pause for thought does not end the sentence.
        "realtimeInputConfig": {"automaticActivityDetection": {
            "endOfSpeechSensitivity": "END_SENSITIVITY_LOW", "prefixPaddingMs": 300, "silenceDurationMs": 1000
        }},
        "inputAudioTranscription": {},
        "outputAudioTranscription": {},
        "contextWindowCompression": {"slidingWindow": {}},
        "tools": [{"functionDeclarations": [
            text("start_goal", "Start a new goal when none is running"),
            text("replace_goal", "Give up the running goal and start this one. Only when the user clearly says new goal or naya goal"),
            text("steer", "Add an instruction, correction or answer to the running goal"),
            text("side_task", "Do this first, then return to the running goal"),
            text("several_goals", "The user gives a list of separate goals. Put a semicolon between them"),
            plain("repeat_last", "Do the last finished goal once more. Only when nothing is running"),
            text("queue_task", "Do this after the running goal"),
            plain("pause", "Stop moving the mouse now and keep the goal"),
            plain("resume", "Continue after a pause or after the user took over"),
            plain("cancel_goal", "Abandon the current goal. Only when clearly asked"),
            plain("status", "What is running, what is done and what is waiting")
        ]}]
    }})
}

fn tool(shared: &Shared, name: &str, args: &Value) -> Value {
    let text = args["text"].as_str().unwrap_or("").trim();
    let running = shared.engine().state.current().is_some();
    let line = match name {
        "several_goals" if !text.is_empty() => format!("goals: {text}"),
        "repeat_last" => "phir se karo".into(),
        "start_goal" if running => return json!({"error": "A goal is already running. Use steer, side_task or queue_task."}),
        "steer" if !running => return json!({"error": "Nothing is running. Use start_goal."}),
        "replace_goal" if !text.is_empty() => format!("naya goal: {text}"),
        "start_goal" | "steer" if !text.is_empty() => text.to_string(),
        "side_task" if !text.is_empty() => format!("first {text}"),
        "queue_task" if !text.is_empty() => format!("later {text}"),
        "pause" | "resume" => name.into(),
        "cancel_goal" => "cancel".into(),
        "status" => {
            let v = shared.view();
            let now = format!("{:?}. {}. Waiting for: {}", v.phase, v.doing,
                v.request.as_ref().map(|r| format!("Allow or Deny on the panel for {}", r.what))
                    .or(v.question.clone()).unwrap_or_else(|| "nothing".into()));
            drop(v);
            return json!({"goal": shared.engine().state.status(), "now": now});
        }
        _ => return json!({"error": "Say what is needed"}),
    };
    match shared.say(&line) {
        Ok(s) => json!({"result": s}),
        Err(e) => json!({"error": format!("{e:#}")}),
    }
}

type Line = WebSocket<native_tls::TlsStream<TcpStream>>;

fn connect(model: &str, status: &str) -> Result<(Line, TcpStream)> {
    let key = Provider::Gemini.key().context("Voice needs a Gemini key in settings")?;
    let address = (HOST, 443).to_socket_addrs().ok().and_then(|mut a| a.next()).context("No internet connection")?;
    let tcp = TcpStream::connect_timeout(&address, Duration::from_secs(8)).context("Cannot reach Gemini")?;
    tcp.set_nodelay(true)?;
    tcp.set_read_timeout(Some(Duration::from_secs(12)))?;
    let handle = tcp.try_clone()?;
    let tls = native_tls::TlsConnector::new()?.connect(HOST, tcp).context("Secure connection failed")?;
    let url = format!("wss://{HOST}/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent?key={key}");
    // The address holds the key, so never show the library's own error text.
    let (mut ws, _) = tungstenite::client(url.as_str(), tls)
        .map_err(|_| anyhow::anyhow!("Gemini refused the voice connection. Check the API key"))?;

    ws.send(Message::text(setup(model, status).to_string()))?;
    loop {
        match ws.read().map_err(|_| anyhow::anyhow!("Gemini did not start the voice session"))? {
            Message::Close(c) => bail!("Gemini refused voice: {}", c.map(|c| c.reason.to_string()).unwrap_or_default()),
            m => {
                if value(&m).is_some_and(|v| v.get("setupComplete").is_some()) {
                    break;
                }
            }
        }
    }
    Ok((ws, handle))
}

fn session(shared: &Shared) -> Result<()> {
    let model = shared.config().voice_model.clone();
    let status = shared.engine().state.status();
    let (mut ws, handle) = connect(&model, &status)?;
    // Short reads let one thread both listen and send.
    handle.set_read_timeout(Some(Duration::from_millis(15)))?;

    let speaker: Played = Arc::default();
    let _out = play(speaker.clone())?;
    let (_in, mic) = record(speaker.clone())?;
    shared.view().voice = "Listening".into();
    let mut heard = String::new();
    while shared.voice_on.load(SeqCst) {
        for mut chunk in mic.try_iter() {
            if shared.muted.load(SeqCst) {
                // Silence keeps the call open without sending what is said.
                chunk.fill(0);
            }
            let bytes: Vec<u8> = chunk.iter().flat_map(|s| s.to_le_bytes()).collect();
            push(&mut ws, json!({"realtimeInput": {"audio": {"data": STANDARD.encode(bytes), "mimeType": "audio/pcm;rate=16000"}}}))?;
        }
        let news = shared.view().news.pop_front();
        if let Some(n) = news {
            push(&mut ws, json!({"realtimeInput": {"text": format!("[Bhai] {n}")}}))?;
        }
        let message = match ws.read() {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
            Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => return Ok(()),
            Err(_) => bail!("The voice connection dropped. Press the microphone to reconnect"),
        };
        if let Message::Close(c) = &message {
            let why = c.as_ref().map(|c| c.reason.to_string()).unwrap_or_default();
            if why.is_empty() {
                return Ok(());
            }
            bail!("Gemini ended voice: {why}");
        }
        let Some(v) = value(&message) else { continue };
        if v.get("goAway").is_some() {
            break;
        }
        let content = &v["serverContent"];
        if content["interrupted"] == true {
            lock(&speaker).clear();
        }
        if let Some(t) = content["inputTranscription"]["text"].as_str() {
            heard.push_str(t);
            shared.view().heard = heard.trim().to_string();
            // "Ruko" must work even if the model is slow to call a tool.
            if words::is_stop(&heard) && shared.engine().state.current().is_some() {
                lock(&speaker).clear();
                let _ = shared.say("pause");
                heard.clear();
            }
        }
        for part in content["modelTurn"]["parts"].as_array().into_iter().flatten() {
            if let Some(audio) = part["inlineData"]["data"].as_str().and_then(|d| STANDARD.decode(d).ok()) {
                lock(&speaker).extend(audio.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32768.));
            }
        }
        if content["turnComplete"] == true {
            heard.clear();
        }
        if let Some(calls) = v["toolCall"]["functionCalls"].as_array() {
            let replies: Vec<_> = calls
                .iter()
                .map(|c| json!({"id": c["id"], "name": c["name"], "response": tool(shared, c["name"].as_str().unwrap_or(""), &c["args"])}))
                .collect();
            push(&mut ws, json!({"toolResponse": {"functionResponses": replies}}))?;
        }
    }
    let _ = ws.close(None);
    let _ = ws.flush();
    Ok(())
}

fn push<S: std::io::Read + std::io::Write>(ws: &mut WebSocket<S>, v: Value) -> Result<()> {
    ws.send(Message::text(v.to_string())).map_err(|_| anyhow::anyhow!("The voice connection dropped"))
}

fn value(m: &Message) -> Option<Value> {
    match m {
        Message::Text(t) => serde_json::from_str(t.as_str()).ok(),
        Message::Binary(b) => serde_json::from_slice(b).ok(),
        _ => None,
    }
}

/// Streaming linear resampler to 16-bit mono.
struct Resampler {
    step: f64,
    at: f64,
    last: f32,
}

impl Resampler {
    fn new(from: u32, to: u32) -> Self {
        Self { step: from as f64 / to as f64, at: 0., last: 0. }
    }
    fn feed(&mut self, input: &[f32]) -> Vec<f32> {
        let mut out = vec![];
        // Position 0 is the last sample of the previous block.
        while self.at < input.len() as f64 {
            let i = self.at as usize;
            let a = if i == 0 { self.last } else { input[i - 1] };
            out.push(a + (input[i] - a) * (self.at - i as f64) as f32);
            self.at += self.step;
        }
        self.at -= input.len() as f64;
        self.last = input.last().copied().unwrap_or(self.last);
        out
    }
}

fn record(speaker: Played) -> Result<(Stream, Receiver<Vec<i16>>)> {
    let device = cpal::default_host().default_input_device().context("No microphone found")?;
    let supported = device.default_input_config().context("Cannot use the microphone")?;
    let channels = supported.channels().max(1) as usize;
    let mut resample = Resampler::new(supported.sample_rate(), 16_000);
    let (tx, rx) = mpsc::sync_channel(64);
    let mut block = vec![];
    let mut feed = move |samples: &mut dyn Iterator<Item = f32>| {
        let all: Vec<f32> = samples.collect();
        let mut mono: Vec<f32> = all.chunks_exact(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect();
        // Laptop speakers leak into the microphone. While Bhai talks, only clearly louder speech counts.
        if !lock(&speaker).is_empty() {
            let level = (mono.iter().map(|s| s * s).sum::<f32>() / mono.len().max(1) as f32).sqrt();
            if level < 0.045 {
                mono.fill(0.);
            }
        }
        block.extend(resample.feed(&mono).into_iter().map(|s| (s.clamp(-1., 1.) * 32767.) as i16));
        while block.len() >= 1600 {
            let _ = tx.try_send(block.drain(..1600).collect());
        }
    };
    let config = supported.config();
    let failed = |_| {};
    let stream = match supported.sample_format() {
        SampleFormat::F32 => device.build_input_stream(config, move |d: &[f32], _: &_| feed(&mut d.iter().copied()), failed, None),
        SampleFormat::I16 => device.build_input_stream(config, move |d: &[i16], _: &_| feed(&mut d.iter().map(|s| *s as f32 / 32768.)), failed, None),
        SampleFormat::I32 => device.build_input_stream(config, move |d: &[i32], _: &_| feed(&mut d.iter().map(|s| *s as f32 / 2147483648.)), failed, None),
        other => bail!("Unsupported microphone format {other}"),
    }
    .context("Windows blocked the microphone. Check Settings > Privacy > Microphone")?;
    stream.play()?;
    Ok((stream, rx))
}

fn play(queue: Played) -> Result<Stream> {
    let device = cpal::default_host().default_output_device().context("No speaker found")?;
    let supported = device.default_output_config().context("Cannot use the speaker")?;
    let channels = supported.channels().max(1) as usize;
    let mut resample = Resampler::new(24_000, supported.sample_rate());
    let mut ready: VecDeque<f32> = VecDeque::new();
    let mut fill = move |frames: usize| -> Vec<f32> {
        {
            let mut q = lock(&queue);
            while ready.len() < frames && !q.is_empty() {
                let n = q.len().min(240);
                let block: Vec<f32> = q.drain(..n).collect();
                ready.extend(resample.feed(&block));
            }
        }
        (0..frames).map(|_| ready.pop_front().unwrap_or(0.)).collect()
    };
    let config = supported.config();
    let failed = |_| {};
    let stream = match supported.sample_format() {
        SampleFormat::F32 => device.build_output_stream(config, move |d: &mut [f32], _: &_| {
            let samples = fill(d.len() / channels);
            for (f, s) in d.chunks_mut(channels).zip(samples) { f.fill(s) }
        }, failed, None),
        SampleFormat::I16 => device.build_output_stream(config, move |d: &mut [i16], _: &_| {
            let samples = fill(d.len() / channels);
            for (f, s) in d.chunks_mut(channels).zip(samples) { f.fill((s.clamp(-1., 1.) * 32767.) as i16) }
        }, failed, None),
        SampleFormat::I32 => device.build_output_stream(config, move |d: &mut [i32], _: &_| {
            let samples = fill(d.len() / channels);
            for (f, s) in d.chunks_mut(channels).zip(samples) { f.fill((s.clamp(-1., 1.) as f64 * 2147483647.) as i32) }
        }, failed, None),
        other => bail!("Unsupported speaker format {other}"),
    }?;
    stream.play()?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_steers_but_has_no_way_to_approve() {
        let dir = tempfile::tempdir().unwrap();
        let s = Shared::open(dir.path()).unwrap();
        assert!(tool(&s, "steer", &json!({"text": "x"}))["error"].is_string());
        tool(&s, "start_goal", &json!({"text": "Open the invoice"}));
        assert!(tool(&s, "start_goal", &json!({"text": "Something else"}))["error"].is_string());
        tool(&s, "steer", &json!({"text": "the July one"}));
        assert_eq!(s.engine().state.current().unwrap().additions, ["the July one"]);
        tool(&s, "pause", &Value::Null);
        assert!(s.control.held());
        assert!(tool(&s, "approve", &Value::Null)["error"].is_string());
        let tools = setup("m", "")["setup"]["tools"].to_string();
        assert!(!tools.contains("approve") && !tools.contains("click"));
    }

    /// Only checks that Gemini accepts the settings. No microphone, no sound.
    /// cargo test voice_settings -- --ignored
    #[test]
    #[ignore]
    fn voice_settings_are_accepted() {
        connect(&crate::live::config::Config::default().voice_model, "Nothing is running").unwrap();
    }

    #[test]
    fn resampling_keeps_length_and_level() {
        let mut r = Resampler::new(48_000, 16_000);
        let n: usize = (0..100).map(|_| r.feed(&[0.5; 441]).len()).sum();
        assert!((14_699..=14_701).contains(&n), "{n}");
        assert!(r.feed(&[0.5; 30]).iter().all(|s| (s - 0.5).abs() < 1e-6));
    }
}
