//! Test de bout en bout : un vrai serveur UDP et deux clients automatiques.

use shared::consts::*;
use shared::glam::Vec3;
use shared::protocol::*;
use shared::world::{Material, PieceKey, Slot, World};
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

struct Bot {
    sock: UdpSocket,
    world: World,
    me: Option<PlayerSnap>,
    others: Vec<PlayerSnap>,
    seq: u32,
    action_seq: u32,
    pending: Vec<(u32, Action)>,
    next_event: u32,
    events: Vec<Event>,
    /// Objets au sol connus : identifiant → (objet, position).
    loot: std::collections::HashMap<u32, (u8, Vec3)>,
    yaw: f32,
    pitch: f32,
}

impl Bot {
    fn new(port: u16, name: &str) -> Bot {
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        sock.connect(("127.0.0.1", port)).unwrap();
        sock.set_read_timeout(Some(Duration::from_millis(5))).unwrap();
        sock.send(&encode(&ClientMsg::Hello { name: name.into(), character: 0 })).unwrap();
        Bot { sock, world: World::new_map(), me: None, others: vec![], seq: 0, action_seq: 0, pending: vec![], next_event: 1, events: vec![], loot: Default::default(), yaw: 0.0, pitch: 0.0 }
    }

    fn act(&mut self, a: Action) {
        self.action_seq += 1;
        self.pending.push((self.action_seq, a));
    }

    /// Un pas de client : envoie une entrée, lit les réponses.
    fn pump(&mut self, mz: i8) {
        self.seq += 1;
        let inp = InputCmd { seq: self.seq, mz, yaw: self.yaw, pitch: self.pitch, ..Default::default() };
        let msg = ClientMsg::Tick { inputs: vec![inp], actions: self.pending.clone(), ack_event: self.next_event - 1 };
        self.sock.send(&encode(&msg)).unwrap();
        std::thread::sleep(Duration::from_millis(16));
        let mut buf = [0u8; 4096];
        while let Ok(n) = self.sock.recv(&mut buf) {
            let Some(ServerMsg::State { your_id, ack_action, players, events, .. }) = decode(&buf[..n]) else { continue };
            self.pending.retain(|(id, _)| *id > ack_action);
            self.me = players.iter().find(|p| p.id == your_id).copied();
            self.others = players.into_iter().filter(|p| p.id != your_id).collect();
            for (id, ev) in events {
                if id != self.next_event {
                    continue;
                }
                self.next_event += 1;
                match &ev {
                    Event::PiecePlaced(p) => {
                        self.world.pieces.insert(p.key, *p);
                    }
                    Event::PieceEdited { key, edit, rot } => {
                        if let Some(p) = self.world.pieces.get_mut(key) {
                            p.edit = *edit;
                            p.rot = *rot;
                        }
                    }
                    Event::PieceHp { key, hp } => {
                        if let Some(p) = self.world.pieces.get_mut(key) {
                            p.hp = *hp;
                        }
                    }
                    Event::PieceRemoved { key } => {
                        self.world.pieces.remove(key);
                    }
                    Event::WorldReset { .. } => self.world.pieces.retain(|_, p| p.perm),
                    Event::LootSpawn { id, item, pos, .. } => {
                        self.loot.insert(*id, (*item, *pos));
                    }
                    Event::LootGone { id } => {
                        self.loot.remove(id);
                    }
                    _ => {}
                }
                self.events.push(ev);
            }
        }
    }

    /// Ramasse l'objet de ce type le plus proche.
    fn grab(&mut self, item: u8) {
        let pos = self.me().pos;
        let nearest = self.loot.iter().filter(|(_, l)| l.0 == item).min_by(|a, b| a.1 .1.distance(pos).total_cmp(&b.1 .1.distance(pos)));
        let id = *nearest.expect("objet présent au sol").0;
        self.act(Action::Pickup(id));
    }

    /// Marche jusqu'à un point de la carte (l'autre client reste en vie pendant ce temps).
    fn goto(&mut self, other: &mut Bot, x: f32, z: f32) {
        for _ in 0..700 {
            let to = Vec3::new(x, 0.0, z) - self.me().pos * Vec3::new(1.0, 0.0, 1.0);
            if to.length() < 0.35 {
                break;
            }
            self.yaw = to.x.atan2(to.z);
            self.pump(1);
            other.pump(0);
        }
        self.pump(0);
    }

    /// Vise un point comme un vrai client : se tourne vers lui, puis renvoie la direction
    /// du tir depuis sa ligne de visée (décalée au-dessus de l'épaule droite).
    fn aim_at(&mut self, target: Vec3) -> Vec3 {
        let pos = self.me().pos;
        let to = target - pos;
        self.yaw = to.x.atan2(to.z);
        let mut dir = (target - (pos + Vec3::Y * EYE)).normalize();
        for _ in 0..3 {
            dir = (target - aim_origin(pos, self.yaw, dir)).normalize();
        }
        self.pump(0);
        dir
    }

    fn me(&self) -> PlayerSnap {
        self.me.expect("état reçu")
    }
}

fn pump_both(a: &mut Bot, b: &mut Bot, n: usize) {
    for _ in 0..n {
        a.pump(0);
        b.pump(0);
    }
}

#[test]
fn build_edit_shoot_over_udp() {
    let port = 47811;
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let mut srv = server::Server::bind(port).unwrap();
    let handle = std::thread::spawn(move || srv.run(&stop2));

    let mut a = Bot::new(port, "A");
    let mut b = Bot::new(port, "B");
    pump_both(&mut a, &mut b, 10);
    let (pa, pb) = (a.me(), b.me());
    assert_ne!(pa.id, pb.id);
    assert_eq!((pa.hp, pa.shield), (100, 100));
    assert_eq!(a.others.len(), 1, "A voit B");

    // Déplacement : A regarde vers +x (son côté est à l'ouest) et avance.
    a.yaw = spawn_point(pa.id as usize).2;
    let x0 = pa.pos.x;
    for _ in 0..30 {
        a.pump(1);
        b.pump(0);
    }
    let moved = a.me().pos.x - x0;
    assert!(moved > 2.0 && moved < 3.6, "A a avancé de {moved} m en 0,5 s");
    assert!(b.others[0].pos.x - x0 > 2.0, "B voit A se déplacer");

    // Butin : on apparaît les mains vides, les objets sont au sol au pied du V central.
    assert_eq!(pa.inv, [0; 5]);
    assert_eq!(a.loot.len(), 22, "deux rangées de onze objets au centre");
    a.act(Action::Fire { dir: Vec3::X, weapon: RIFLE, ads: false, lift: 0.0 }); // refusé : pas de fusil en main
    a.act(Action::Pickup(*a.loot.keys().next().unwrap())); // refusé : trop loin
    pump_both(&mut a, &mut b, 8);
    assert_eq!(a.me().inv, [0; 5]);
    // A va se servir dans la rangée ouest, puis se poste au sud du V.
    a.goto(&mut b, 37.5, 35.0);
    a.grab(RIFLE);
    a.goto(&mut b, 37.5, 39.4);
    a.grab(ROCKET);
    a.grab(PISTOL);
    pump_both(&mut a, &mut b, 6);
    a.goto(&mut b, 37.0, 46.0);
    pump_both(&mut a, &mut b, 10);
    assert_eq!(a.me().inv, [RIFLE, ROCKET, PISTOL, 0, 0]);
    assert_eq!(a.me().ammo[0], 30, "le tir sans arme n'a rien consommé");
    assert_eq!(a.me().reserve[ammo_type(RIFLE)], 60, "une arme neuve vient avec deux chargeurs de réserve");
    assert_eq!(b.loot.len(), 19, "B voit disparaître les objets ramassés");
    // Lâcher puis reprendre le pistolet.
    a.act(Action::Drop(2));
    pump_both(&mut a, &mut b, 8);
    assert_eq!((a.me().inv[2], b.loot.len()), (0, 20));
    a.grab(PISTOL);
    pump_both(&mut a, &mut b, 8);
    assert_eq!(a.me().inv, [RIFLE, ROCKET, PISTOL, 0, 0]);

    // Construction : un mur devant A, dans chaque matériau, puis un sol au-dessus.
    let pos = a.me().pos;
    let (cx, cz) = ((pos.x / CELL).floor() as i32, (pos.z / CELL).floor() as i32);
    let wall = PieceKey::new(Slot::WallX, cx + 1, 0, cz);
    a.act(Action::Place { key: wall, mat: Material::Wood, rot: 0 });
    a.act(Action::Place { key: PieceKey::new(Slot::WallX, cx + 1, 1, cz), mat: Material::Brick, rot: 0 });
    a.act(Action::Place { key: PieceKey::new(Slot::Floor, cx, 2, cz), mat: Material::Metal, rot: 0 });
    a.act(Action::Place { key: PieceKey::new(Slot::Ramp, cx, 0, cz - 2), mat: Material::Wood, rot: 0 });
    a.act(Action::Place { key: PieceKey::new(Slot::Cone, cx, 0, cz + 2), mat: Material::Wood, rot: 0 });
    // Refusés : trop loin, et en l'air.
    a.act(Action::Place { key: PieceKey::new(Slot::WallX, cx + 9, 0, cz), mat: Material::Wood, rot: 0 });
    a.act(Action::Place { key: PieceKey::new(Slot::Floor, cx + 2, 3, cz + 2), mat: Material::Wood, rot: 0 });
    pump_both(&mut a, &mut b, 12);
    assert_eq!(b.world.pieces.len(), 2 + 5, "B reçoit les 5 pièces valides");
    assert_eq!(b.world.pieces[&wall].mat, Material::Wood);
    assert_eq!(a.me().mats, [999 - 30, 999 - 10, 999 - 10]);

    // Le mur arrête les tirs de A vers B.
    let dir = a.aim_at(b.me().pos + Vec3::Y * 1.0);
    a.act(Action::Fire { dir, weapon: 1, ads: false, lift: 0.0 });
    pump_both(&mut a, &mut b, 12);
    assert_eq!(b.me().shield, 100, "B est protégé par le mur");
    let hp_after = b.world.pieces[&wall].hp;
    assert!(hp_after < 100.0, "le mur a pris des dégâts : {hp_after}");
    assert_eq!(a.me().ammo[0], 29);

    // Édition : une fenêtre à hauteur de tir, là où passe la ligne de tir vers B.
    let window = (1 << 4) | (1 << 5);
    a.act(Action::Edit { key: wall, edit: window, rot: 0 });
    a.act(Action::Edit { key: wall, edit: 0x1ff, rot: 0 }); // tout retirer : refusé
    a.act(Action::Edit { key: wall, edit: 0b000_111_000, rot: 0 }); // mur coupé en deux : refusé
    pump_both(&mut a, &mut b, 12);
    assert_eq!(b.world.pieces[&wall].edit, window, "B voit la fenêtre");

    // Édition d'une rampe : escalier tournant dans l'autre sens, puis une forme inconnue refusée.
    let ramp = PieceKey::new(Slot::Ramp, cx, 0, cz - 2);
    a.act(Action::Edit { key: ramp, edit: shared::world::RAMP_UTURN_L, rot: 2 });
    a.act(Action::Edit { key: ramp, edit: 9, rot: 1 });
    // Cône transformé en plan incliné.
    let cone = PieceKey::new(Slot::Cone, cx, 0, cz + 2);
    a.act(Action::Edit { key: cone, edit: 0b0011, rot: 0 });
    pump_both(&mut a, &mut b, 12);
    assert_eq!((b.world.pieces[&ramp].edit, b.world.pieces[&ramp].rot), (shared::world::RAMP_UTURN_L, 2), "B voit l'escalier tournant");
    assert_eq!(b.world.pieces[&cone].edit, 0b0011, "B voit le cône incliné");

    // À travers la fenêtre, les tirs touchent B (la dispersion peut en faire rater quelques-uns).
    let mut shots = 0;
    while b.me().alive && shots < 40 {
        a.act(Action::Fire { dir, weapon: 1, ads: false, lift: 0.0 });
        pump_both(&mut a, &mut b, 14);
        shots += 1;
        if a.me().reloading {
            pump_both(&mut a, &mut b, 80);
        }
    }
    assert!(!b.me().alive, "B éliminé à travers la fenêtre après {shots} tirs");
    assert!(shots >= 5, "même tout à la tête (45), il faut au moins 5 balles pour 200 PV");
    assert!(a.events.iter().any(|e| matches!(e, Event::HitMarker { dmg: 25..=45, .. })));
    assert!(b.events.iter().any(|e| matches!(e, Event::Shot { .. })), "B voit les tirs");
    assert_eq!(a.me().kills, 1);
    assert!(b.events.iter().any(|e| matches!(e, Event::Killed { .. })));
    pump_both(&mut a, &mut b, 110);
    assert!(b.me().alive && b.me().hp == 100, "B réapparaît après 3 s");

    // Destruction à la pioche du mur du bas : le mur du haut et le sol tombent avec.
    a.yaw = std::f32::consts::FRAC_PI_2;
    let to_wall = Vec3::new(1.0, -0.25, -0.3).normalize();
    for _ in 0..4 {
        a.act(Action::Fire { dir: to_wall, weapon: 0, ads: false, lift: 0.0 });
        pump_both(&mut a, &mut b, 28);
    }
    assert!(!b.world.pieces.contains_key(&wall), "mur détruit");
    assert_eq!(b.world.pieces.len(), 2 + 2, "le mur du haut et le sol s'effondrent, rampe et cône restent");

    // Soins : B, blessé au pistolet, boit une mini potion (+25 de bouclier, plafond 50).
    let dir = a.aim_at(b.me().pos + Vec3::Y * 1.0);
    let mut shots = 0;
    while b.me().shield > 49 && shots < 60 {
        a.act(Action::Fire { dir, weapon: PISTOL, ads: true, lift: 0.0 });
        pump_both(&mut a, &mut b, 6);
        shots += 1;
        if a.me().reloading {
            pump_both(&mut a, &mut b, 60);
        }
    }
    // B, réapparu, vient chercher ses potions dans la rangée est.
    b.goto(&mut a, 46.5, 45.4);
    b.grab(FIRST_ITEM + 2);
    b.grab(FIRST_ITEM + 3);
    pump_both(&mut a, &mut b, 8);
    let before = b.me();
    assert_eq!(before.inv, [FIRST_ITEM + 2, FIRST_ITEM + 3, 0, 0, 0]);
    assert!(before.shield <= 49 && before.alive, "B blessé au pistolet après {shots} tirs : {before:?}");
    b.act(Action::Use(3)); // grosse potion : acceptée (bouclier < 100)
    pump_both(&mut a, &mut b, 6);
    assert!(b.me().using && b.me().weapon == FIRST_ITEM + 3);
    b.act(Action::StopUse); // relâchée avant la fin : rien n'est consommé
    b.act(Action::Use(2));
    pump_both(&mut a, &mut b, 6);
    assert!(b.me().using && b.me().items == [0, 0, 6, 3]);
    pump_both(&mut a, &mut b, 75);
    let after = b.me();
    assert_eq!((after.shield, after.items[2], after.using), ((before.shield + 25).min(50), 5, false), "mini potion bue, plafond à 50");
    b.act(Action::Use(0)); // bandage refusé : B n'en a pas ramassé
    pump_both(&mut a, &mut b, 6);
    assert!(!b.me().using);

    // Roquette : A vise un mur neuf posé devant lui ; l'explosion le détruit et blesse A, trop près.
    let pos = a.me().pos;
    let (cx, cz) = ((pos.x / CELL).floor() as i32, (pos.z / CELL).floor() as i32);
    let target = PieceKey::new(Slot::WallX, cx + 1, 0, cz);
    a.act(Action::Place { key: target, mat: Material::Wood, rot: 0 });
    pump_both(&mut a, &mut b, 8);
    assert!(b.world.pieces.contains_key(&target));
    let total = a.me().hp + a.me().shield;
    a.act(Action::Fire { dir: Vec3::X, weapon: ROCKET, ads: false, lift: 0.0 });
    pump_both(&mut a, &mut b, 30);
    assert!(b.events.iter().any(|e| matches!(e, Event::RocketFired { .. })), "B voit partir la roquette");
    assert!(b.events.iter().any(|e| matches!(e, Event::Explosion { .. })), "B voit l'explosion");
    assert!(!b.world.pieces.contains_key(&target), "le mur de bois est soufflé");
    assert!(a.me().hp + a.me().shield < total, "A est pris dans sa propre explosion");
    assert_eq!(a.me().ammo[ROCKET as usize - 1], 0);

    // Un troisième client qui arrive en retard reçoit le monde existant.
    let mut c = Bot::new(port, "C");
    for _ in 0..10 {
        c.pump(0);
        a.pump(0);
    }
    assert_eq!(c.world.pieces.len(), 2 + 2);

    // Borne d'effacement : refusée de loin, acceptée une fois à côté.
    assert!(a.world.pieces.len() > 2);
    a.act(Action::ResetBuilds);
    pump_both(&mut a, &mut c, 8);
    assert!(a.world.pieces.len() > 2, "trop loin de la borne");
    let (sx, sz) = reset_stations()[a.me().id as usize];
    let to = Vec3::new(sx, 0.0, sz) - a.me().pos;
    a.yaw = to.x.atan2(to.z);
    for _ in 0..((to.length() - 2.0).max(0.0) * 10.0) as usize {
        a.pump(1);
        c.pump(0);
    }
    a.act(Action::ResetBuilds);
    pump_both(&mut a, &mut c, 10);
    assert_eq!(a.world.pieces.len(), 2, "il ne reste que les rampes de la carte");
    assert_eq!(c.world.pieces.len(), 2, "tous les joueurs voient la carte vidée");

    // Caisse de munitions : remplit la réserve, une seule fois tant qu'elle est vide.
    let before = a.me().reserve;
    let (bx, bz, _, chest) = containers()[1];
    assert!(!chest);
    a.goto(&mut c, bx - 1.2, bz);
    a.act(Action::Open(1));
    pump_both(&mut a, &mut c, 8);
    let after = a.me().reserve;
    assert_eq!(after[0], (before[0] + AMMO_BOX_GIVES[0]).min(AMMO_MAX[0]));
    assert_eq!(after[4], (before[4] + AMMO_BOX_GIVES[4]).min(AMMO_MAX[4]));
    a.act(Action::Open(1));
    pump_both(&mut a, &mut c, 8);
    assert_eq!(a.me().reserve, after, "une caisse déjà ouverte ne donne plus rien");
    // Coffre : trois objets tombent devant, vus par tous.
    let (on_ground, seen_by_c) = (a.loot.len(), c.loot.len());
    let (cx, cz, _, chest) = containers()[0];
    assert!(chest);
    a.goto(&mut c, cx - 1.2, cz);
    a.act(Action::Open(0));
    pump_both(&mut a, &mut c, 10);
    assert_eq!(a.loot.len(), on_ground + 3);
    assert_eq!(c.loot.len(), seen_by_c + 3);

    stop.store(true, Ordering::Relaxed);
    handle.join().unwrap();
}
