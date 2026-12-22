use crate::server::{PORT, Server, VERSION, computer_name, hex, is_local};
use serde_json::{Value, json};
use std::io;
use std::net::{IpAddr, UdpSocket};
use std::sync::Arc;

pub const PORT_UDP: u16 = 47831;

pub fn answer(address: IpAddr, server: Arc<Server>) -> io::Result<()> {
    let socket = UdpSocket::bind((address, PORT_UDP))?;
    let mut buffer = [0; 512];
    loop {
        let Ok((length, peer)) = socket.recv_from(&mut buffer) else {
            continue;
        };
        if !is_local(peer.ip()) {
            continue;
        }
        let Ok(question) = serde_json::from_slice::<Value>(&buffer[..length]) else {
            continue;
        };
        if question["t"] == "slate?" && question["v"] == VERSION {
            let reply = json!({
                "t": "slate",
                "v": VERSION,
                "pc": computer_name(),
                "port": PORT,
                "id": hex(&server.fingerprint),
                "pairing": server.pairing_open(),
            });
            let _ = socket.send_to(reply.to_string().as_bytes(), peer);
        }
    }
}
