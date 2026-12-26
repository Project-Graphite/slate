use super::engine::window;
use serde_json::{Value, json};
use std::time::Duration;
use ureq::Agent;
use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
use windows::Win32::Foundation::{CloseHandle, STATUS_INFO_LENGTH_MISMATCH, UNICODE_STRING};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows::Win32::Networking::WinSock::AF_INET;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

const ENDPOINTS: usize = 8;

#[derive(Debug, PartialEq)]
pub struct Endpoint {
    pub url: String,
    pub csrf: String,
}

#[repr(C)]
struct Entry {
    next: u32,
    threads: u32,
    before_name: [u64; 6],
    name: UNICODE_STRING,
    priority: i32,
    id: usize,
}

struct Running {
    id: u32,
    name: String,
}

fn snapshot() -> Vec<Running> {
    let mut buffer = vec![0_u64; 128 * 1024];
    loop {
        let mut needed = 0;
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 8) as u32,
                &mut needed,
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH {
            buffer = vec![0; needed as usize / 8 + 8 * 1024];
            continue;
        }
        if status.is_err() {
            return Vec::new();
        }
        break;
    }
    let start = buffer.as_ptr().cast::<u8>();
    std::iter::successors(Some(start), |at| {
        let next = unsafe { &*at.cast::<Entry>() }.next;
        (next != 0).then(|| unsafe { at.add(next as usize) })
    })
    .map(|at| unsafe { &*at.cast::<Entry>() })
    .filter(|entry| entry.id != 0 && !entry.name.Buffer.is_null())
    .map(|entry| Running {
        id: entry.id as u32,
        name: unsafe { entry.name.Buffer.to_string() }.unwrap_or_default(),
    })
    .collect()
}

fn flag(command: &str, names: &[&str]) -> Option<String> {
    let mut words = command.split_whitespace();
    let mut found = None;
    while let Some(word) = words.next() {
        let Some(word) = word.trim_matches('"').strip_prefix("--") else {
            continue;
        };
        let (name, value) = match word.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (word, None),
        };
        if names.iter().any(|wanted| wanted.eq_ignore_ascii_case(name)) {
            found = value
                .or_else(|| words.next())
                .map(|value| value.trim_matches(['"', '\'']).to_owned())
                .filter(|value| !value.is_empty());
        }
    }
    found
}

fn endpoints_of(command: &str, listening: impl Fn() -> Vec<u16>) -> Vec<Endpoint> {
    let mut endpoints = Vec::new();
    let hub = flag(command, &["hub-port", "hub_port", "port"]);
    let plain = match hub {
        Some(_) => flag(command, &["csrf_token", "csrfToken"]),
        None => flag(
            command,
            &["extension_server_csrf_token", "csrf_token", "csrfToken"],
        ),
    };
    let port = hub
        .or_else(|| flag(command, &["extension_server_port"]))
        .and_then(|port| port.parse::<u16>().ok());
    if let (Some(port), Some(csrf)) = (port.filter(|port| *port > 0), plain) {
        endpoints.push(Endpoint {
            url: format!("http://127.0.0.1:{port}"),
            csrf,
        });
    }
    let csrf = flag(
        command,
        &["csrf_token", "csrfToken", "extension_server_csrf_token"],
    );
    let secure = flag(command, &["https_server_port", "https-server-port"])
        .and_then(|port| port.parse::<u16>().ok());
    if let (Some(port), Some(csrf)) = (secure, csrf) {
        let ports = if port > 0 { vec![port] } else { listening() };
        endpoints.extend(ports.into_iter().map(|port| Endpoint {
            url: format!("https://127.0.0.1:{port}"),
            csrf: csrf.clone(),
        }));
    }
    endpoints
}

pub fn running() -> Vec<Endpoint> {
    snapshot()
        .into_iter()
        .filter(|process| {
            let name = process.name.to_ascii_lowercase();
            ["agy", "language_server", "language-server", "antigravity"]
                .iter()
                .any(|known| name.starts_with(known))
        })
        .filter_map(|process| Some((command_line(process.id)?, process)))
        .filter(|(command, process)| {
            process.name.to_ascii_lowercase().starts_with("agy")
                || command.to_ascii_lowercase().contains("antigravity")
        })
        .flat_map(|(command, process)| endpoints_of(&command, || listening(process.id)))
        .take(ENDPOINTS)
        .collect()
}

fn command_line(process: u32) -> Option<String> {
    let mut buffer = vec![0_u64; 8_192];
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut used = 0;
        let status = NtQueryInformationProcess(
            handle,
            ProcessCommandLineInformation,
            buffer.as_mut_ptr().cast(),
            (buffer.len() * 8) as u32,
            &mut used,
        );
        let _ = CloseHandle(handle);
        status.ok().ok()?;
        let text = &*buffer.as_ptr().cast::<UNICODE_STRING>();
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(
            text.Buffer.0,
            usize::from(text.Length / 2),
        )))
    }
}

fn listening(process: u32) -> Vec<u16> {
    let mut size = 0;
    let mut buffer: Vec<u32> = Vec::new();
    for _ in 0..3 {
        let status = unsafe {
            GetExtendedTcpTable(
                (!buffer.is_empty()).then(|| buffer.as_mut_ptr().cast()),
                &mut size,
                false,
                u32::from(AF_INET.0),
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if status == 0 && !buffer.is_empty() {
            let rows = unsafe {
                let table = buffer.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
                std::slice::from_raw_parts(
                    (&raw const (*table).table).cast::<MIB_TCPROW_OWNER_PID>(),
                    (*table).dwNumEntries as usize,
                )
            };
            return rows
                .iter()
                .filter(|row| row.dwOwningPid == process)
                .map(|row| u16::from_be(row.dwLocalPort as u16))
                .collect();
        }
        buffer = vec![0; size as usize / 4 + 1];
    }
    Vec::new()
}

pub fn read(endpoints: &[Endpoint], now: u64) -> Option<Value> {
    let local: Agent = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(3)))
        .user_agent("Slate")
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .disable_verification(true)
                .build(),
        )
        .build()
        .into();
    endpoints.iter().find_map(|endpoint| {
        let ask = |method: &str| {
            local
                .post(format!(
                    "{}/exa.language_server_pb.LanguageServerService/{method}",
                    endpoint.url
                ))
                .header("X-Codeium-Csrf-Token", &endpoint.csrf)
                .header("Connect-Protocol-Version", "1")
                .send_json(json!({}))
                .ok()?
                .body_mut()
                .read_json::<Value>()
                .ok()
        };
        let summary = ask("RetrieveUserQuotaSummary");
        let status = ask("GetUserStatus");
        let mut windows = summary.as_ref().map(grouped).unwrap_or_default();
        if windows.is_empty() {
            windows = status.as_ref().map(by_model).unwrap_or_default();
        }
        if windows.is_empty() {
            return None;
        }
        let user = status.as_ref().map(|status| &status["userStatus"]);
        let plan = user.and_then(|user| {
            user["planStatus"]["planInfo"]["planName"]
                .as_str()
                .or_else(|| user["userTier"]["name"].as_str())
        });
        Some(json!({"id": "antigravity", "name": "Antigravity", "plan": plan, "at": now, "windows": windows}))
    })
}

fn used(left: f64) -> f64 {
    (1. - left) * 100.
}

fn grouped(reply: &Value) -> Vec<Value> {
    let root = if reply["response"].is_object() {
        &reply["response"]
    } else {
        reply
    };
    root["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|group| {
            let name = group["displayName"]
                .as_str()
                .or_else(|| group["name"].as_str())
                .unwrap_or_default();
            let models = if name.contains("Gemini") {
                "Gemini"
            } else {
                "Claude and GPT"
            };
            group["buckets"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|bucket| bucket["disabled"] != true)
                .filter_map(move |bucket| {
                    let id = bucket["bucketId"].as_str().unwrap_or_default();
                    let kind = bucket["window"].as_str().unwrap_or_default();
                    let (span, minutes) = if kind == "5h" || id.contains("5h") {
                        ("5 hours", 300)
                    } else if kind == "weekly" || id.contains("weekly") {
                        ("Week", 10_080)
                    } else {
                        return None;
                    };
                    let left = bucket["remaining"]["remainingFraction"]
                        .as_f64()
                        .or_else(|| bucket["remainingFraction"].as_f64())
                        .filter(|left| (0. ..=1.).contains(left))?;
                    Some(window(
                        &format!("{span}, {models}"),
                        used(left),
                        bucket["resetTime"].clone(),
                        Some(minutes),
                    ))
                })
        })
        .collect()
}

fn by_model(reply: &Value) -> Vec<Value> {
    reply["userStatus"]["cascadeModelConfigData"]["clientModelConfigs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| {
            let left = model["quotaInfo"]["remainingFraction"]
                .as_f64()
                .filter(|left| (0. ..=1.).contains(left))?;
            Some(window(
                model["label"].as_str()?,
                used(left),
                model["quotaInfo"]["resetTime"].clone(),
                None,
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::engine::fake;
    use super::*;

    #[test]
    fn a_language_server_names_its_port_and_token_on_its_command_line() {
        let found = endpoints_of(
            r#""C:\x\language_server.exe" --app_data_dir antigravity --csrf_token abc --extension_server_port=1234 --https_server_port 0"#,
            || vec![5678],
        );
        assert_eq!(found[0].url, "http://127.0.0.1:1234");
        assert_eq!(found[1].url, "https://127.0.0.1:5678");
        assert!(found.iter().all(|endpoint| endpoint.csrf == "abc"));
        assert!(endpoints_of("language_server --port 5", Vec::new).is_empty());
    }

    #[test]
    fn the_quota_summary_of_a_running_editor_is_read() {
        let url = fake::serve(vec![
            (200, "", json!({"response": {"groups": [{"displayName": "Gemini", "buckets": [{"window": "5h", "remaining": {"remainingFraction": 0.75}}]}]}}).to_string()),
            (200, "", json!({"userStatus": {"userTier": {"name": "Pro"}}}).to_string()),
        ]);
        let card = read(
            &[Endpoint {
                url,
                csrf: "made-up".to_owned(),
            }],
            3,
        )
        .unwrap();
        assert_eq!(card["plan"], "Pro");
        assert_eq!(card["windows"][0]["used"], 25.);
        assert_eq!(card["windows"][0]["name"], "5 hours, Gemini");
    }

    #[test]
    fn this_process_has_a_command_line_and_may_listen() {
        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(command_line(std::process::id()).unwrap().len() > 3);
        assert!(listening(std::process::id()).contains(&held.local_addr().unwrap().port()));
    }
}
