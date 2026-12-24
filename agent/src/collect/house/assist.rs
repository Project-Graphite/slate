use super::home::{Assistant, Live};
use crate::apps::base64;
use crate::registry::Pipe;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const LISTENING: Duration = Duration::from_secs(30);
const ANSWERING: Duration = Duration::from_secs(60);
const GONE: &str = "The device stopped listening";

struct Pipeline {
    id: Value,
    hears: bool,
    speaks: bool,
}

struct Voice<'a> {
    pipe: &'a mut dyn Pipe,
    waiting: Vec<u8>,
    ended: bool,
}

impl Voice<'_> {
    fn chunks(&mut self, patience: Duration) -> Result<Vec<Vec<u8>>, String> {
        self.waiting
            .extend(self.pipe.take(patience).map_err(|_| GONE.to_owned())?);
        let mut chunks = Vec::new();
        while !self.ended
            && let [low, high, ..] = self.waiting[..]
        {
            let length = usize::from(u16::from_le_bytes([low, high]));
            if self.waiting.len() < 2 + length {
                break;
            }
            chunks.push(self.waiting[2..2 + length].to_vec());
            self.waiting.drain(..2 + length);
            self.ended = length == 0;
        }
        Ok(chunks)
    }

    fn say(&mut self, line: Value) -> Result<(), String> {
        self.pipe
            .send(format!("{line}\n").as_bytes())
            .map_err(|_| GONE.to_owned())
    }
}

pub fn listen(assistant: Result<Assistant, String>, hello: &Value, pipe: &mut dyn Pipe) {
    let mut voice = Voice {
        pipe,
        waiting: Vec::new(),
        ended: false,
    };
    let mut began = false;
    let done = assistant.and_then(|assistant| hear(&assistant, hello, &mut voice, &mut began));
    let last = match done {
        Ok(answer) => answer,
        Err(why) if began => json!({"why": why}),
        Err(why) => json!({"ok": false, "say": why}),
    };
    if voice.say(last).is_ok() && began {
        let end = Instant::now() + Duration::from_secs(2);
        while !voice.ended
            && Instant::now() < end
            && voice.chunks(Duration::from_millis(100)).is_ok()
        {}
    }
}

fn hear(
    assistant: &Assistant,
    hello: &Value,
    voice: &mut Voice,
    began: &mut bool,
) -> Result<Value, String> {
    let mut live = assistant.live()?;
    let pipeline = pipeline(&mut live, hello["assistant"].as_str().unwrap_or_default())?;
    if !pipeline.hears {
        return Err("This Home Assistant assistant has no speech to text. Add one under Settings, Voice assistants, or type your sentence".to_owned());
    }
    let mut command = json!({
        "type": "assist_pipeline/run",
        "start_stage": "stt",
        "end_stage": if pipeline.speaks { "tts" } else { "intent" },
        "input": {"sample_rate": 16_000},
        "pipeline": pipeline.id,
    });
    if let Some(conversation) = hello["conversation"].as_str().filter(|id| !id.is_empty()) {
        command["conversation_id"] = conversation.into();
    }
    let id = live.command(command)?;
    let handler = loop {
        let started =
            event(&mut live, id, ANSWERING)?.ok_or("Home Assistant did not start listening")?;
        if started["type"] == "run-start" {
            break started["data"]["runner_data"]["stt_binary_handler_id"]
                .as_u64()
                .and_then(|handler| u8::try_from(handler).ok())
                .ok_or("Home Assistant did not ask for any sound")?;
        }
    };
    voice.say(json!({"ok": true, "say": "Listening"}))?;
    *began = true;
    let started = Instant::now();
    let mut speaking = true;
    let (mut heard, mut reply, mut conversation, mut spoken) =
        (Value::Null, Value::Null, Value::Null, Value::Null);
    loop {
        if speaking {
            if !voice.pipe.alive() {
                return Err(GONE.to_owned());
            }
            let mut chunks = voice.chunks(Duration::from_millis(20))?;
            if started.elapsed() >= LISTENING && !voice.ended {
                chunks.push(Vec::new());
            }
            for chunk in chunks {
                speaking = !chunk.is_empty();
                live.sound(handler, &chunk)?;
            }
        }
        if started.elapsed() >= LISTENING + ANSWERING {
            return Err("Home Assistant did not answer".to_owned());
        }
        let patience = Duration::from_millis(if speaking { 1 } else { 200 });
        let Some(mut event) = event(&mut live, id, patience)? else {
            continue;
        };
        let data = event["data"].take();
        match event["type"].as_str() {
            Some("stt-end") => {
                speaking = false;
                heard = data["stt_output"]["text"].clone();
                voice.say(json!({"heard": heard}))?;
            }
            Some("intent-end") => {
                reply = data["intent_output"]["response"]["speech"]["plain"]["speech"].clone();
                conversation = data["intent_output"]["conversation_id"].clone();
            }
            Some("tts-end") => spoken = data["tts_output"].clone(),
            Some("run-end") => break,
            _ => {}
        }
    }
    let mut answer = json!({"heard": heard, "reply": reply, "conversation": conversation});
    add_sound(assistant, &spoken, &mut answer);
    Ok(answer)
}

pub fn aloud(assistant: &Assistant, name: &str, answer: &mut Value) -> Result<(), String> {
    let mut live = assistant.live()?;
    let pipeline = pipeline(&mut live, name)?;
    if !pipeline.speaks {
        return Ok(());
    }
    let id = live.command(json!({
        "type": "assist_pipeline/run",
        "start_stage": "tts",
        "end_stage": "tts",
        "input": {"text": answer["reply"]},
        "pipeline": pipeline.id,
    }))?;
    loop {
        let mut event = event(&mut live, id, ANSWERING)?
            .ok_or("Home Assistant did not make the spoken answer")?;
        if event["type"] == "tts-end" {
            add_sound(assistant, &event["data"]["tts_output"].take(), answer);
            return Ok(());
        }
    }
}

fn add_sound(assistant: &Assistant, spoken: &Value, answer: &mut Value) {
    let Some(url) = spoken["url"].as_str() else {
        return;
    };
    let path = url.split_once("://").map_or(url, |(_, rest)| {
        rest.find('/').map_or("/", |at| &rest[at..])
    });
    match assistant.download(path) {
        Ok(sound) => answer["sound"] = base64(&sound).into(),
        Err(why) => answer["silent"] = why.into(),
    }
}

fn pipeline(live: &mut Live, name: &str) -> Result<Pipeline, String> {
    let listed = live.call(json!({"type": "assist_pipeline/pipeline/list"}))?;
    let found = listed["pipelines"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|pipeline| {
            if name.is_empty() {
                pipeline["id"] == listed["preferred_pipeline"]
            } else {
                pipeline["name"]
                    .as_str()
                    .is_some_and(|known| known.eq_ignore_ascii_case(name))
            }
        })
        .ok_or_else(|| {
            if name.is_empty() {
                "Home Assistant has no voice assistant yet. Add one under Settings, Voice assistants"
                    .to_owned()
            } else {
                format!("Home Assistant has no assistant called {name}")
            }
        })?;
    Ok(Pipeline {
        id: found["id"].clone(),
        hears: found["stt_engine"].is_string(),
        speaks: found["tts_engine"].is_string(),
    })
}

fn event(live: &mut Live, id: u64, patience: Duration) -> Result<Option<Value>, String> {
    let end = Instant::now() + patience;
    loop {
        let Some(mut message) = live.receive(end.saturating_duration_since(Instant::now()))? else {
            return Ok(None);
        };
        if message["id"] == id {
            if message["success"] == false {
                return Err(refusal(&message["error"]));
            }
            if message["event"]["type"] == "error" {
                return Err(refusal(&message["event"]["data"]));
            }
            if message["type"] == "event" {
                return Ok(Some(message["event"].take()));
            }
        }
        if Instant::now() >= end {
            return Ok(None);
        }
    }
}

fn refusal(error: &Value) -> String {
    match error["code"].as_str() {
        Some("stt-no-text-recognized") => "Nothing was heard".to_owned(),
        _ => error["message"]
            .as_str()
            .unwrap_or("Home Assistant refused")
            .to_owned(),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::{self, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    struct Device {
        sends: Vec<u8>,
        told: Vec<u8>,
    }

    impl Pipe for Device {
        fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.told.extend_from_slice(bytes);
            Ok(())
        }

        fn take(&mut self, _: Duration) -> io::Result<Vec<u8>> {
            Ok(std::mem::take(&mut self.sends))
        }

        fn alive(&self) -> bool {
            true
        }

        fn apart(&self) -> crate::registry::Apart {
            unreachable!("Assist answers from one thread")
        }
    }

    impl Device {
        fn lines(&self) -> Vec<Value> {
            String::from_utf8_lossy(&self.told)
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect()
        }
    }

    fn tell(stream: &mut TcpStream, message: Value) {
        let text = message.to_string();
        let mut frame = vec![0x81, 126];
        frame.extend((text.len() as u16).to_be_bytes());
        frame.extend(text.as_bytes());
        stream.write_all(&frame).unwrap();
    }

    fn told(stream: &mut TcpStream) -> (u8, Vec<u8>) {
        let mut head = [0; 2];
        stream.read_exact(&mut head).unwrap();
        let length = match head[1] & 0x7f {
            126 => {
                let mut long = [0; 2];
                stream.read_exact(&mut long).unwrap();
                usize::from(u16::from_be_bytes(long))
            }
            short => short.into(),
        };
        let mut mask = [0; 4];
        stream.read_exact(&mut mask).unwrap();
        let mut body = vec![0; length];
        stream.read_exact(&mut body).unwrap();
        body.iter_mut()
            .zip(mask.iter().cycle())
            .for_each(|(byte, mask)| *byte ^= mask);
        (head[0] & 0x0f, body)
    }

    fn asked(stream: &mut TcpStream) -> Value {
        serde_json::from_slice(&told(stream).1).unwrap()
    }

    fn head(stream: &mut TcpStream) -> String {
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        String::from_utf8(request).unwrap()
    }

    fn greeted(listener: &TcpListener, speech_to_text: Value) -> TcpStream {
        let mut stream = listener.accept().unwrap().0;
        head(&mut stream);
        stream
            .write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n")
            .unwrap();
        tell(&mut stream, json!({"type": "auth_required"}));
        asked(&mut stream);
        tell(&mut stream, json!({"type": "auth_ok"}));
        let id = asked(&mut stream)["id"].clone();
        tell(
            &mut stream,
            json!({"id": id, "type": "result", "success": true, "result": {
                "preferred_pipeline": "one",
                "pipelines": [{"id": "one", "name": "Home", "stt_engine": speech_to_text, "tts_engine": "tts.piper"}],
            }}),
        );
        stream
    }

    fn run(speech_to_text: Value, sends: &[u8]) -> (Vec<Value>, Vec<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hears = speech_to_text.is_string();
        let server = thread::spawn(move || {
            let mut stream = greeted(&listener, speech_to_text);
            let mut sound = Vec::new();
            if !hears {
                return sound;
            }
            let id = asked(&mut stream)["id"].clone();
            let event = |kind: &str, data: Value| json!({"id": id, "type": "event", "event": {"type": kind, "data": data}});
            tell(
                &mut stream,
                json!({"id": id, "type": "result", "success": true}),
            );
            tell(
                &mut stream,
                event(
                    "run-start",
                    json!({"runner_data": {"stt_binary_handler_id": 3}}),
                ),
            );
            loop {
                let (kind, body) = told(&mut stream);
                assert_eq!(kind, 2);
                let last = body.len() == 1;
                sound.push(body);
                if last {
                    break;
                }
            }
            tell(
                &mut stream,
                event("stt-end", json!({"stt_output": {"text": "lights on"}})),
            );
            tell(
                &mut stream,
                event(
                    "intent-end",
                    json!({"intent_output": {"conversation_id": "c1", "response": {"speech": {"plain": {"speech": "Done"}}}}}),
                ),
            );
            tell(
                &mut stream,
                event(
                    "tts-end",
                    json!({"tts_output": {"url": "/api/tts_proxy/a.mp3"}}),
                ),
            );
            tell(&mut stream, event("run-end", Value::Null));
            let mut download = listener.accept().unwrap().0;
            assert!(head(&mut download).starts_with("GET /api/tts_proxy/a.mp3 HTTP/1.1"));
            download
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc")
                .unwrap();
            sound
        });
        let mut device = Device {
            sends: sends.to_vec(),
            told: Vec::new(),
        };
        listen(
            Ok(super::super::home::tests::assistant(port)),
            &json!({}),
            &mut device,
        );
        (device.lines(), server.join().unwrap())
    }

    #[test]
    fn the_sound_goes_to_the_pipeline_and_its_answer_comes_back_spoken() {
        let (lines, sound) = run("stt.whisper".into(), &[2, 0, 7, 8, 0, 0]);
        assert_eq!(sound, [vec![3, 7, 8], vec![3]]);
        assert_eq!(lines[0], json!({"ok": true, "say": "Listening"}));
        assert_eq!(lines[1], json!({"heard": "lights on"}));
        assert_eq!(
            lines[2],
            json!({"heard": "lights on", "reply": "Done", "conversation": "c1", "sound": "YWJj"})
        );
    }

    #[test]
    fn a_pipeline_without_speech_to_text_is_said_plainly() {
        let (lines, _) = run(Value::Null, &[]);
        assert_eq!(lines[0]["ok"], false);
        assert!(
            lines[0]["say"]
                .as_str()
                .unwrap()
                .contains("no speech to text")
        );
    }
}
