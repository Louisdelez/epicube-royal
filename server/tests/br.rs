//! Battle Royale de bout en bout : un vrai serveur sur l'île et un client automatique qui
//! va récolter le décor à la pioche. Processus à part : le choix de la carte est global.

use shared::consts::*;
use shared::glam::Vec3;
use shared::props::props;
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

#[test]
fn harvesting_scenery_with_the_pickaxe() {
    // Sans attente ni traversée : on apparaît directement sur l'île.
    std::env::set_var("BF_NOLOBBY", "1");
    let port = 47833;
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let mut srv = server::Server::bind_mode(port, true).unwrap();
    let handle = std::thread::spawn(move || srv.run(&stop2));

    let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
    sock.connect(("127.0.0.1", port)).unwrap();
    sock.set_read_timeout(Some(Duration::from_millis(5))).unwrap();
    sock.send(&encode(&ClientMsg::Hello { name: "Bot".into(), character: 0 })).unwrap();
    let mut bot = Bot { sock, me: None, seq: 0, action_seq: 0, pending: vec![], next_event: 1, events: vec![], yaw: 0.0 };
    for _ in 0..40 {
        bot.pump(0);
    }
    let me = bot.me.expect("état reçu");
    assert!(bot.events.iter().any(|e| matches!(e, Event::Map { island: true })));
    assert_eq!(me.mats, [0; 3], "on commence sans matériaux");
    assert!(!me.bus && me.pos.y > 1.0);

    // L'objet solide le plus proche : on marche jusqu'à buter dessus.
    let (id, prop) = props().iter().enumerate().filter(|(_, p)| p.body().is_some()).min_by(|a, b| a.1.pos.distance(me.pos).total_cmp(&b.1.pos.distance(me.pos))).unwrap();
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
    for _ in 0..900 {
        let pos = bot.me.unwrap().pos;
        let to = flat(prop.pos - pos);
        if to.length() < 2.2 {
            break;
        }
        bot.yaw = to.x.atan2(to.z);
        bot.pump(1);
    }
    let pos = bot.me.unwrap().pos;
    assert!(flat(prop.pos - pos).length() < 3.2, "objet non atteint : joueur en {pos:?}, {:?} en {:?}", prop.kind, prop.pos);

    // Coups de pioche jusqu'à ce qu'il casse.
    let m = prop.mat().index();
    let mut dir = (prop.center() - (pos + Vec3::Y * EYE)).normalize();
    for _ in 0..3 {
        dir = (prop.center() - aim_origin(pos, bot.yaw, dir)).normalize();
    }
    let gone = |b: &Bot| b.events.iter().any(|e| matches!(e, Event::PropGone { id: g } if *g as usize == id));
    for _ in 0..40 {
        if gone(&bot) {
            break;
        }
        bot.action_seq += 1;
        bot.pending.push((bot.action_seq, Action::Fire { dir, weapon: PICKAXE, ads: false, lift: 0.0 }));
        for _ in 0..28 {
            bot.pump(0);
        }
    }
    assert!(bot.events.iter().any(|e| matches!(e, Event::PropHp { id: h, .. } if *h as usize == id)), "aucun dégât sur {:?}", prop.kind);
    assert!(gone(&bot), "{:?} toujours debout", prop.kind);
    let got = bot.me.unwrap().mats[m];
    assert!(got as f32 >= prop.total_yield() && got <= prop.total_yield() as u16 + 12, "récolte : {got} pour {:?}", prop.kind);

    stop.store(true, Ordering::Relaxed);
    handle.join().unwrap();
}
