use crate::config::Config;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::time::Duration;

pub static SERVICE: Service = Service {
    id: "callout",
    name: "Web address to call",
    about: "A webhook of another program or service that a rule or a key can call",
    group: "Control the PC",
    help: "Slate sends a POST with a JSON body such as {\"text\": \"the message\"}. Checking sends one",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "the name",
            ask: Ask::Text("Phone alert"),
            needed: true,
        },
        Field {
            key: "address",
            title: "the address",
            ask: Ask::Secret("https://"),
            needed: true,
        },
    ],
    topics: &[],
    check: |account| send(account, "A test from Slate"),
};

fn send(account: &Account, text: &str) -> Result<String, String> {
    let name = account.text("name");
    let address = account
        .secret("address")
        .filter(|address| address.starts_with("http://") || address.starts_with("https://"))
        .ok_or("Give an address that starts with http:// or https://")?;
    post(name, &address, text)
}

fn post(name: &str, address: &str, text: &str) -> Result<String, String> {
    ureq::post(address)
        .config()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .header("User-Agent", "Slate")
        .send_json(json!({"text": text}))
        .map(|_| format!("{name} answered"))
        .map_err(|error| match error {
            ureq::Error::StatusCode(code) => format!("{name} answered {code}"),
            _ => format!("{name} could not be reached"),
        })
}

pub fn act(config: &Config, message: &Value) -> Result<Value, String> {
    if message["act"] != "callout.send" {
        return Err("unknown web address action".to_owned());
    }
    let account = config
        .accounts(SERVICE.id)
        .into_iter()
        .find(|account| message["id"] == account.id.as_str())
        .ok_or("That web address is no longer set up on the PC")?;
    send(&account, message["text"].as_str().unwrap_or_default()).map(Value::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn the_text_is_posted_and_a_refusal_keeps_the_address_private() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/hook/secret", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut heard = Vec::new();
            for status in ["200 OK", "500 No"] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut chunk = [0; 1024];
                while !request.ends_with(b"}") {
                    let read = stream.read(&mut chunk).unwrap();
                    request.extend_from_slice(&chunk[..read]);
                }
                heard.push(String::from_utf8(request).unwrap());
                let reply =
                    format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                stream.write_all(reply.as_bytes()).unwrap();
            }
            heard
        });
        assert_eq!(post("Alert", &address, "hello").unwrap(), "Alert answered");
        assert_eq!(
            post("Alert", &address, "again").unwrap_err(),
            "Alert answered 500"
        );
        let heard = server.join().unwrap();
        let (_, body) = heard[0].split_once("\r\n\r\n").unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(body).unwrap(),
            json!({"text": "hello"})
        );
    }
}
