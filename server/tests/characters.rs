//! Choix du personnage : un vrai serveur et deux clients automatiques. Chacun voit le
//! personnage de l'autre à la connexion, puis quand il en change en pleine partie.

use shared::protocol::*;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

struct Bot {
    sock: UdpSocket,
    me: Option<PlayerSnap>,
    seq: u32,
    action_seq: u32,
    pending: Vec<(u32, Action)>,
    next_event: u32,
    events: Vec<Event>,
    yaw: f32,
}

impl Bot {
    fn pump(&mut self, mz: i8) {
        self.seq += 1;
        let inp = InputCmd { seq: self.seq, mz, yaw: self.yaw, ..Default::default() };
        let msg = ClientMsg::Tick { inputs: vec![inp], actions: self.pending.clone(), ack_event: self.next_event - 1 };
        self.sock.send(&encode(&msg)).unwrap();
        std::thread::sleep(Duration::from_millis(16));
        let mut buf = [0u8; 4096];
        while let Ok(n) = self.sock.recv(&mut buf) {
            let Some(ServerMsg::State { your_id, ack_action, players, events, .. }) = decode(&buf[..n]) else { continue };
            self.pending.retain(|(id, _)| *id > ack_action);
            self.me = players.iter().find(|p| p.id == your_id).copied();
            for (id, ev) in events {
                if id == self.next_event {
                    self.next_event += 1;
                    self.events.push(ev);
                }
            }
        }
    }
}

/// Dernière liste des joueurs reçue : (identifiant, personnage).
fn roster(bot: &Bot) -> Option<Vec<(u8, u8)>> {
    bot.events.iter().rev().find_map(|e| match e {
        Event::Roster(list) => Some(list.iter().map(|(id, _, k)| (*id, *k)).collect()),
        _ => None,
    })
}

fn join(port: u16, name: &str, character: u8) -> Bot {
    let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
    sock.connect(("127.0.0.1", port)).unwrap();
    sock.set_read_timeout(Some(Duration::from_millis(5))).unwrap();
    sock.send(&encode(&ClientMsg::Hello { name: name.into(), character })).unwrap();
    Bot { sock, me: None, seq: 0, action_seq: 0, pending: vec![], next_event: 1, events: vec![], yaw: 0.0 }
}

#[test]
fn players_see_each_others_character() {
    let port = 47851;
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let mut srv = server::Server::bind_mode(port, false).unwrap();
    let handle = std::thread::spawn(move || srv.run(&stop2));

    let mut a = join(port, "Alice", 3);
    for _ in 0..20 {
        a.pump(0);
    }
    let mut b = join(port, "Bob", 1);
    for _ in 0..30 {
        a.pump(0);
        b.pump(0);
    }
    let (ida, idb) = (a.me.expect("Alice connectée").id, b.me.expect("Bob connecté").id);
    let seen = roster(&b).expect("liste reçue par Bob");
    assert!(seen.contains(&(ida, 3)) && seen.contains(&(idb, 1)), "Bob voit {seen:?}");

    // Alice change de personnage en pleine partie : Bob le voit.
    a.action_seq += 1;
    a.pending.push((a.action_seq, Action::Character(4)));
    for _ in 0..30 {
        a.pump(0);
        b.pump(0);
    }
    let seen = roster(&b).expect("liste mise à jour");
    assert!(seen.contains(&(ida, 4)), "après le changement, Bob voit {seen:?}");

    stop.store(true, Ordering::Relaxed);
    handle.join().unwrap();
}
