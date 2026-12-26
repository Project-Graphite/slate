use super::skills::{APART, Mind, SYSTEM, Told, View, Views, small};
use serde_json::{Value, json};
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::net::TcpListener;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use ureq::Agent;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MOST_PIECES: usize = 96;
const START: Duration = Duration::from_secs(20);
const PATIENCE: Duration = Duration::from_secs(15);
const AT_ONCE: usize = 64;
const SIZE: usize = 384;
const PARTS: [&str; 3] = ["llama-server.exe", "words.gguf", "language.gguf"];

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

struct Running {
    words: Server,
    language: Server,
}

pub struct Models {
    folder: PathBuf,
    agent: Agent,
    key: String,
    running: Mutex<Option<Running>>,
    used: Mutex<Instant>,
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
    pub fn new(folder: &Path) -> Self {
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
            running: Mutex::default(),
            used: Mutex::new(Instant::now()),
        }
    }

    fn start(&self, model: &str, more: &[&str]) -> Result<Server, String> {
        let port = free_port().map_err(|error| error.to_string())?.to_string();
        let child = Command::new(self.folder.join("llama-server.exe"))
            .arg("--model")
            .arg(self.folder.join(model))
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

    fn with<T>(&self, ask: impl Fn(&Running) -> Result<T, String>) -> Result<T, String> {
        *self.used.lock().unwrap() = Instant::now();
        let mut running = self.running.lock().unwrap();
        for _ in 0..2 {
            if running.is_none() {
                let size = SIZE + SIZE / 3;
                let size = size.to_string();
                let mut words = self.start(
                    "words.gguf",
                    &[
                        "--embedding",
                        "--pooling",
                        "mean",
                        "--ctx-size",
                        &size,
                        "--ubatch-size",
                        &size,
                    ],
                )?;
                let mut language = self.start("language.gguf", &["--ctx-size", "2048"])?;
                self.wait(&mut words)?;
                self.wait(&mut language)?;
                *running = Some(Running { words, language });
            }
            match running.as_ref().map(&ask) {
                Some(Err(why)) if running.as_mut().is_some_and(Running::broke) => {
                    eprintln!("{why}");
                    *running = None;
                }
                Some(done) => return done,
                None => {}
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

impl Running {
    fn broke(&mut self) -> bool {
        [&mut self.words, &mut self.language]
            .into_iter()
            .any(|one| !matches!(one.child.try_wait(), Ok(None)))
    }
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
        self.with(|_| Ok(()))
    }

    fn check(&self) -> Result<(), String> {
        PARTS
            .iter()
            .find(|part| !self.folder.join(part).is_file())
            .map_or(Ok(()), |part| {
                Err(format!("{part} is missing. Get the assistant again"))
            })
    }

    fn rest(&self, after: Duration) {
        if self.used.lock().unwrap().elapsed() >= after {
            *self.running.lock().unwrap() = None;
        }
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
        self.with(|running| {
            let body = json!({"input": sentences});
            let reply = self.post(&running.words.address, "v1/embeddings", &body)?;
            let views = reply["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|one| serde_json::from_value(one["embedding"].clone()).ok())
                .collect::<Vec<Vec<f32>>>();
            (views.len() == sentences.len())
                .then_some(views)
                .ok_or_else(|| "The sentence model answered something else".to_owned())
        })
    }

    fn answer(&self, prompt: &str, grammar: &str) -> Result<Told, String> {
        self.with(|running| {
            let body = json!({
                "prompt": format!("<|startoftext|><|im_start|>system\n{SYSTEM}<|im_end|>\n<|im_start|>user\n{prompt}<|im_end|>\n<|im_start|>assistant\n"),
                "grammar": grammar,
                "n_predict": MOST_PIECES,
                "n_probs": 1,
                "temperature": 0,
                "cache_prompt": true,
            });
            let reply = self.post(&running.language.address, "completion", &body)?;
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
        let models = Models::new(Path::new(&given("SLATE_MODELS")));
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
