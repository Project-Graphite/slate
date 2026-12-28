use super::skills::{APART, Exchange, Mind, SYSTEM, Talks, Told, View, Views, small};
use serde_json::{Value, json};
use std::fs::{self, File};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use ureq::Agent;
use windows::Security::Cryptography::Core::{HashAlgorithmNames, HashAlgorithmProvider};
use windows::Security::Cryptography::CryptographicBuffer;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MOST_PIECES: usize = 96;
const START: Duration = Duration::from_secs(20);
const PATIENCE: Duration = Duration::from_secs(15);
const AT_ONCE: usize = 64;
const SIZE: usize = 384;
const PARTS: [&str; 3] = ["llama-server.exe", "words.gguf", "language.gguf"];
const TALK: &str = "talk.gguf";
const TALK_FROM: &str = "https://huggingface.co/LiquidAI/LFM2.5-1.2B-Instruct-GGUF/resolve/8ed288026e23958ad9dfa92d53ed773a8eee7125/LFM2.5-1.2B-Instruct-Q4_0.gguf";
const TALK_SHA256: &str = "2ea801949d760cdf1a2cc04a54262c22c3c0c54f0769d57760c9adeb0e59233f";
const TALK_SIZE: u64 = 695_751_488;
const LONGEST_ANSWER: usize = 130;
const PIECE: usize = 1 << 20;

struct Server {
    child: Child,
    address: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Group {
    folder: PathBuf,
    models: &'static [(&'static str, &'static [&'static str])],
    running: Mutex<Vec<Server>>,
    used: Mutex<Instant>,
}

impl Group {
    fn new(folder: &Path, models: &'static [(&'static str, &'static [&'static str])]) -> Self {
        Self {
            folder: folder.to_owned(),
            models,
            running: Mutex::default(),
            used: Mutex::new(Instant::now()),
        }
    }

    fn rest(&self, after: Duration) {
        if self.used.lock().unwrap().elapsed() >= after {
            self.running.lock().unwrap().clear();
        }
    }
}

#[derive(Default)]
enum Fetching {
    #[default]
    No,
    Now(u64),
    Failed(String),
}

pub struct Models {
    folder: PathBuf,
    agent: Agent,
    key: String,
    understands: Group,
    talks: Group,
    fetching: Mutex<Fetching>,
}

fn free_port() -> io::Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

fn threads() -> usize {
    thread::available_parallelism().map_or(4, |all| (all.get() / 2).clamp(2, 8))
}

fn chosen(pieces: &Value) -> f64 {
    let mut said = String::new();
    let mut sum = 0.;
    for piece in pieces.as_array().into_iter().flatten() {
        let step = said.rsplit(APART).next().unwrap_or_default();
        if !step.trim_start().contains(' ') {
            sum += piece["logprob"].as_f64().unwrap_or_default();
        }
        said += piece["token"].as_str().unwrap_or_default();
    }
    sum.exp()
}

impl Models {
    pub fn new(folder: &Path, own: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            agent: Agent::config_builder()
                .timeout_global(Some(PATIENCE))
                .proxy(None)
                .http_status_as_error(false)
                .build()
                .into(),
            key: format!(
                "{:x}{:x}",
                RandomState::new().hash_one(folder),
                RandomState::new().hash_one(folder)
            ),
            understands: Group::new(
                folder,
                &[
                    (
                        "words.gguf",
                        &[
                            "--embedding",
                            "--pooling",
                            "mean",
                            "--ctx-size",
                            "512",
                            "--ubatch-size",
                            "512",
                        ],
                    ),
                    ("language.gguf", &["--ctx-size", "2048"]),
                ],
            ),
            talks: Group::new(own, &[(TALK, &["--ctx-size", "2048"])]),
            fetching: Mutex::default(),
        }
    }

    fn start(&self, model: &Path, more: &[&str]) -> Result<Server, String> {
        let port = free_port().map_err(|error| error.to_string())?.to_string();
        let child = Command::new(self.folder.join("llama-server.exe"))
            .arg("--model")
            .arg(model)
            .args(["--host", "127.0.0.1", "--port", &port, "--parallel", "1"])
            .args(["--no-webui", "--log-disable"])
            .args(["--threads", &threads().to_string()])
            .args(more)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .env("LLAMA_API_KEY", &self.key)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|error| format!("The language model did not start: {error}"))?;
        Ok(Server {
            child,
            address: format!("http://127.0.0.1:{port}"),
        })
    }

    fn wait(&self, server: &mut Server) -> Result<(), String> {
        let start = Instant::now();
        while start.elapsed() < START {
            if let Ok(Some(status)) = server.child.try_wait() {
                return Err(format!("The language model stopped at once: {status}"));
            }
            let health = self.agent.get(format!("{}/health", server.address)).call();
            if health.is_ok_and(|reply| reply.status() == 200) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(20));
        }
        Err("The language model did not start in time".to_owned())
    }

    fn with<T>(
        &self,
        group: &Group,
        ask: impl Fn(&[Server]) -> Result<T, String>,
    ) -> Result<T, String> {
        *group.used.lock().unwrap() = Instant::now();
        let mut running = group.running.lock().unwrap();
        for _ in 0..2 {
            if running.is_empty() {
                let started = group
                    .models
                    .iter()
                    .map(|(model, more)| self.start(&group.folder.join(model), more));
                let mut servers = started.collect::<Result<Vec<_>, _>>()?;
                for server in &mut servers {
                    self.wait(server)?;
                }
                *running = servers;
            }
            match ask(&running) {
                Err(why) if running.iter_mut().any(Server::stopped) => {
                    eprintln!("{why}");
                    running.clear();
                }
                done => return done,
            }
        }
        Err("The language model stopped".to_owned())
    }

    fn post(&self, address: &str, path: &str, body: &Value) -> Result<Value, String> {
        let mut reply = self
            .agent
            .post(format!("{address}/{path}"))
            .header("Authorization", format!("Bearer {}", self.key))
            .send_json(body)
            .map_err(|error| error.to_string())?;
        let said = reply.body_mut().read_json::<Value>();
        if reply.status() != 200 {
            return Err(format!(
                "The language model answered {}: {}",
                reply.status(),
                said.unwrap_or_default()["error"]["message"]
            ));
        }
        said.map_err(|error| error.to_string())
    }
}

impl Server {
    fn stopped(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }
}

fn fetch(place: &Path, mut came: impl FnMut(u64)) -> Result<(), String> {
    let lost =
        |error: &dyn std::fmt::Display| format!("Could not download the language model: {error}");
    let hash = HashAlgorithmNames::Sha256()
        .and_then(|name| HashAlgorithmProvider::OpenAlgorithm(&name)?.CreateHash())
        .map_err(|error| lost(&error))?;
    let mut reply = ureq::get(TALK_FROM).call().map_err(|error| lost(&error))?;
    let part = place.with_extension("part");
    let mut file = File::create(&part).map_err(|error| lost(&error))?;
    let mut from = reply.body_mut().with_config().limit(TALK_SIZE + 1).reader();
    let mut piece = vec![0; PIECE];
    let mut all = 0;
    loop {
        let read = from.read(&mut piece).map_err(|error| lost(&error))?;
        if read == 0 {
            break;
        }
        file.write_all(&piece[..read])
            .map_err(|error| lost(&error))?;
        CryptographicBuffer::CreateFromByteArray(&piece[..read])
            .and_then(|piece| hash.Append(&piece))
            .map_err(|error| lost(&error))?;
        all += read as u64;
        came(all);
    }
    drop(file);
    let found = hash
        .GetValueAndReset()
        .and_then(|sum| CryptographicBuffer::EncodeToHexString(&sum))
        .map_err(|error| lost(&error))?;
    if found != TALK_SHA256 {
        let _ = fs::remove_file(part);
        return Err(lost(&"incomplete download. Try again"));
    }
    fs::rename(part, place).map_err(|error| lost(&error))
}

fn packed<'a>(views: impl Iterator<Item = (&'a String, &'a View)>) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (sentence, view) in views {
        bytes.extend((sentence.len() as u16).to_le_bytes());
        bytes.extend(sentence.as_bytes());
        bytes.extend(view.iter().map(|one| one.cast_unsigned()));
    }
    bytes
}

fn unpacked(mut bytes: &[u8]) -> Option<Views> {
    let mut views = Views::new();
    while let Some((length, rest)) = bytes.split_first_chunk::<2>() {
        let (sentence, rest) = rest.split_at_checked(u16::from_le_bytes(*length).into())?;
        let (view, rest) = rest.split_at_checked(SIZE)?;
        views.insert(
            String::from_utf8(sentence.to_vec()).ok()?,
            view.iter().map(|one| one.cast_signed()).collect(),
        );
        bytes = rest;
    }
    Some(views)
}

impl Mind for Models {
    fn wake(&self) -> Result<(), String> {
        self.with(&self.understands, |_| Ok(()))
    }

    fn talks(&self) -> Talks {
        if self.talks.folder.join(TALK).is_file() {
            return Talks::Ready;
        }
        match &*self.fetching.lock().unwrap() {
            Fetching::No => Talks::Missing,
            Fetching::Now(came) => Talks::Coming((came * 100 / TALK_SIZE) as u8),
            Fetching::Failed(why) => Talks::Failed(why.clone()),
        }
    }

    fn fetch_talk(&self) {
        let mut fetching = self.fetching.lock().unwrap();
        if matches!(*fetching, Fetching::Now(_)) {
            return;
        }
        *fetching = Fetching::Now(0);
        drop(fetching);
        let done = fetch(&self.talks.folder.join(TALK), |came| {
            *self.fetching.lock().unwrap() = Fetching::Now(came);
        });
        *self.fetching.lock().unwrap() = done.map_or_else(Fetching::Failed, |()| Fetching::No);
    }

    fn drop_talk(&self) -> Result<(), String> {
        self.talks.running.lock().unwrap().clear();
        fs::remove_file(self.talks.folder.join(TALK))
            .map_err(|error| format!("Could not delete the language model: {error}"))
    }

    fn wake_talk(&self) -> Result<(), String> {
        self.with(&self.talks, |_| Ok(()))
    }

    fn talk(&self, system: &str, before: &[Exchange], said: &str) -> Result<String, String> {
        let before = before.iter().map(|(said, answer)| {
            format!(
                "<|im_start|>user\n{said}<|im_end|>\n<|im_start|>assistant\n{answer}<|im_end|>\n"
            )
        });
        let body = json!({
            "prompt": format!(
                "<|startoftext|><|im_start|>system\n{system}<|im_end|>\n{}<|im_start|>user\n{said}<|im_end|>\n<|im_start|>assistant\n",
                before.collect::<String>()
            ),
            "n_predict": LONGEST_ANSWER,
            "temperature": 0.3,
            "top_k": 50,
            "repeat_penalty": 1.05,
            "cache_prompt": true,
        });
        self.with(&self.talks, |running| {
            let reply = self.post(&running[0].address, "completion", &body)?;
            Ok(reply["content"].as_str().unwrap_or_default().to_owned())
        })
    }

    fn check(&self) -> Result<(), String> {
        PARTS
            .iter()
            .find(|part| !self.folder.join(part).is_file())
            .map_or(Ok(()), |part| {
                Err(format!("{part} is missing. Reinstall the Assistant"))
            })
    }

    fn rest(&self, after: Duration) {
        self.understands.rest(after);
        self.talks.rest(after / 5);
    }

    fn views(&self, sentences: &[String]) -> Result<Views, String> {
        let kept = self.folder.join("views.bin");
        let mut views = fs::read(&kept)
            .ok()
            .and_then(|bytes| unpacked(&bytes))
            .unwrap_or_default();
        let missing = sentences
            .iter()
            .filter(|one| !views.contains_key(*one))
            .collect::<Vec<_>>();
        for some in missing.chunks(AT_ONCE) {
            let some = some.iter().map(|one| one.as_str()).collect::<Vec<_>>();
            let read = self.read(&some)?;
            views.extend(
                some.iter()
                    .zip(read)
                    .map(|(one, view)| ((*one).to_owned(), small(&view))),
            );
        }
        if !missing.is_empty() {
            fs::write(&kept, packed(views.iter())).map_err(|error| error.to_string())?;
        }
        Ok(views)
    }

    fn read(&self, sentences: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        self.with(&self.understands, |running| {
            let body = json!({"input": sentences});
            let reply = self.post(&running[0].address, "v1/embeddings", &body)?;
            let views = reply["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|one| serde_json::from_value(one["embedding"].clone()).ok())
                .collect::<Vec<Vec<f32>>>();
            (views.len() == sentences.len())
                .then_some(views)
                .ok_or_else(|| "Unexpected response from the sentence model".to_owned())
        })
    }

    fn answer(&self, prompt: &str, grammar: &str) -> Result<Told, String> {
        self.with(&self.understands, |running| {
            let body = json!({
                "prompt": format!("<|startoftext|><|im_start|>system\n{SYSTEM}<|im_end|>\n<|im_start|>user\n{prompt}<|im_end|>\n<|im_start|>assistant\n"),
                "grammar": grammar,
                "n_predict": MOST_PIECES,
                "n_probs": 1,
                "temperature": 0,
                "cache_prompt": true,
            });
            let reply = self.post(&running[1].address, "completion", &body)?;
            Ok(Told {
                text: reply["content"].as_str().unwrap_or_default().trim().to_owned(),
                sure: chosen(&reply["completion_probabilities"]) as f32,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_choices_count_for_how_sure_it_is() {
        let pieces = json!([
            {"token": "2", "logprob": -0.1},
            {"token": " level", "logprob": -0.2},
            {"token": "=30", "logprob": -5.0},
            {"token": " ; ", "logprob": -5.0},
            {"token": "3", "logprob": -0.3},
        ]);
        assert!((chosen(&pieces) - (-0.6_f64).exp()).abs() < 1e-9);
    }

    #[test]
    fn what_was_learned_is_kept_whole() {
        let views = Views::from([
            ("dim the lamp".to_owned(), vec![-127; SIZE]),
            ("größer".to_owned(), vec![5; SIZE]),
        ]);
        let bytes = packed(views.iter());
        assert_eq!(unpacked(&bytes), Some(views));
        assert_eq!(unpacked(&bytes[..bytes.len() - 1]), None);
    }

    #[test]
    #[ignore = "asks the real models in SLATE_MODELS what the requests in SLATE_ASKED mean"]
    fn show_what_is_understood() {
        use super::super::skills::{Request, Skill, Skills};
        let given = |name: &str| std::env::var(name).unwrap();
        let read = |name: &str| fs::read_to_string(given(name)).unwrap();
        let mut lesson = serde_json::from_str::<Value>(&read("SLATE_LESSON")).unwrap();
        let skills = serde_json::from_value::<Vec<Skill>>(lesson["skills"].take()).unwrap();
        let models = Models::new(Path::new(&given("SLATE_MODELS")), Path::new(""));
        let start = Instant::now();
        models.wake().unwrap();
        println!("started in {} ms", start.elapsed().as_millis());
        let examples = skills.iter().flat_map(Skill::examples).collect::<Vec<_>>();
        let start = Instant::now();
        let views = models.views(&examples).unwrap();
        let skills = Skills::new(skills, &views);
        println!("learned in {} ms", start.elapsed().as_millis());
        let mut times = Vec::new();
        let answers = read("SLATE_ASKED")
            .lines()
            .map(|line| {
                let asked = serde_json::from_str::<Request>(line).unwrap();
                let start = Instant::now();
                let answer = skills.understand(&asked, &models).unwrap();
                times.push(start.elapsed().as_millis());
                json!({"understood": answer}).to_string()
            })
            .collect::<Vec<_>>();
        fs::write(given("SLATE_ANSWERS"), answers.join("\n")).unwrap();
        times.sort_unstable();
        println!(
            "{} requests, half in {} ms, nine of ten in {} ms, the slowest {} ms",
            times.len(),
            times[times.len() / 2],
            times[times.len() * 9 / 10],
            times[times.len() - 1]
        );
    }
}
