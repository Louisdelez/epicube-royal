//! Socket UDP du client.

use shared::protocol::{decode, encode, ClientMsg, ServerMsg};
use std::net::UdpSocket;

pub struct Net {
    sock: UdpSocket,
}

impl Net {
    pub fn connect(addr: &str) -> std::io::Result<Net> {
        let sock = UdpSocket::bind("0.0.0.0:0")?;
        sock.connect(addr)?;
        sock.set_nonblocking(true)?;
        Ok(Net { sock })
    }

    pub fn send(&self, msg: &ClientMsg) {
        let _ = self.sock.send(&encode(msg));
    }

    pub fn recv(&self) -> Option<ServerMsg> {
        let mut buf = [0u8; 8192];
        loop {
            match self.sock.recv(&mut buf) {
                Ok(n) => {
                    if let Some(msg) = decode(&buf[..n]) {
                        return Some(msg);
                    }
                    if std::env::var_os("BF_TRACE").is_some() {
                        eprintln!("paquet illisible : {n} octets");
                    }
                }
                // Rien à lire, ou serveur injoignable pour l'instant.
                Err(_) => return None,
            }
        }
    }
}
