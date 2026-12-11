//! Serveur autoritaire : simule les joueurs, valide les constructions,
//! les éditions et les tirs, puis diffuse l'état aux clients.

use std::collections::HashMap;
use glam::Vec3;
use shared::consts::*;
use shared::physics::{step, Body};
use shared::protocol::*;
use shared::raycast::{ray_ground, ray_player, raycast_world};
use shared::terrain::ground;
use shared::world::{valid_edit, Piece, PieceKey, Slot, World};
use std::collections::VecDeque;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const EVENTS_PER_PACKET: usize = 24;
const TIMEOUT: f64 = 5.0;

struct Client {
    addr: SocketAddr,
    id: u8,
    name: String,
    /// Personnage choisi par le joueur (seulement affiché par les clients).
    character: u8,
    body: Body,
    yaw: f32,
    pitch: f32,
    hp: i16,
    shield: i16,
    alive: bool,
    respawn_at: f64,
    weapon: u8,
    kills: u16,
    deaths: u16,
    ammo: [u8; 7],
    reserve: [u16; AMMO_TYPES],
    items: [u8; 4],
    inv: [u8; INV_SLOTS],
    mats: [u16; 3],
    reload: Option<(usize, f64)>,
    /// Objet de soin en cours d'utilisation : (objet, fin).
    using: Option<(usize, f64)>,
    next_fire: f64,
    last_input: u32,
    last_action: u32,
    input_budget: u32,
    events: VecDeque<(u32, Event)>,
    next_event: u32,
    last_heard: f64,
    /// À bord du véhicule volant (Battle Royale).
    in_bus: bool,
}

/// Événements mis en file depuis le démarrage (mesures).
static PUSHED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Client {
    fn push(&mut self, ev: Event) {
        PUSHED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.next_event += 1;
        self.events.push_back((self.next_event, ev));
    }

    fn spawn(&mut self) {
        let (mut x, mut z, yaw) = spawn_point(self.id as usize);
        // BF_SPAWN="x,z" (essais) : apparition à un endroit précis.
        if let Some((sx, sz)) = std::env::var("BF_SPAWN").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)))) {
            (x, z) = (sx, sz);
        }
        self.body = Body { pos: Vec3::new(x, ground(x, z) + 0.05, z), grounded: true, ..Default::default() };
        self.in_bus = false;
        self.yaw = yaw;
        self.pitch = 0.0;
        // BF_HP (essais) : points de vie à l'apparition, pour vérifier les soins.
        self.hp = std::env::var("BF_HP").ok().and_then(|v| v.parse().ok()).unwrap_or(MAX_HP);
        self.shield = MAX_SHIELD;
        self.alive = true;
        // On réapparaît les mains vides : les objets se ramassent au sol.
        self.ammo = [0; 7];
        self.reserve = [0; AMMO_TYPES];
        self.items = [0; 4];
        self.inv = [0; INV_SLOTS];
        self.weapon = PICKAXE;
        // Battle Royale : on part sans rien, les matériaux se récoltent à la pioche.
        self.mats = [if shared::terrain::is_island() { 0 } else { START_MATS }; 3];
        self.reload = None;
        self.using = None;
    }
}

/// Phase de départ d'une partie. `BF_NOLOBBY` (essais) saute l'attente et la traversée.
fn first_phase() -> u8 {
    if std::env::var_os("BF_NOLOBBY").is_some() { 2 } else { 0 }
}

/// Place un joueur sur l'îlot d'attente.
fn place_in_lobby(c: &mut Client) {
    let (x, z, yaw) = shared::terrain::lobby_spot(c.id as usize);
    c.body = Body { pos: Vec3::new(x, ground(x, z), z), grounded: true, ..Default::default() };
    c.yaw = yaw;
    c.in_bus = false;
}

enum Target {
    Piece(PieceKey),
    Prop(u16),
    Player(usize, bool),
}

/// Objet posé au sol.
struct Loot {
    id: u32,
    item: u8,
    count: u8,
    pos: Vec3,
    /// Emplacement de la carte d'où il vient, s'il n'a pas été lâché par un joueur.
    pad: Option<usize>,
    /// Arme neuve (carte ou coffre) : elle vient avec sa réserve de munitions.
    fresh: bool,
    ttl: f32,
}

/// Emplacement de butin de la carte : réapparaît après avoir été ramassé.
struct Pad {
    pos: Vec3,
    item: u8,
    present: bool,
    timer: f32,
}

struct Rocket {
    id: u32,
    owner: u8,
    pos: Vec3,
    dir: Vec3,
    life: f32,
}

pub struct Server {
    socket: UdpSocket,
    world: World,
    clients: Vec<Client>,
    rockets: Vec<Rocket>,
    next_rocket: u32,
    loot: Vec<Loot>,
    pads: Vec<Pad>,
    /// Coffres et caisses : instant où ils se referment, regarnis (0 = fermé).
    opened: Vec<f64>,
    /// Points de vie des objets du décor déjà abîmés.
    prop_hp: HashMap<u16, f32>,
    /// Feux de camp allumés : instant où chacun s'éteint.
    fires: HashMap<u16, f64>,
    /// Feux qui ont déjà brûlé : les rallumer coûte du bois.
    fire_used: std::collections::HashSet<u16>,
    /// Temps écoulé depuis le dernier soin donné par les feux.
    fire_tick: f32,
    /// Partie sur l'île (Battle Royale) plutôt que dans l'arène.
    island: bool,
    next_loot: u32,
    reset_at: f64,
    /// Battle Royale : 0 = attente sur l'îlot, 1 = traversée en véhicule volant, 2 = jeu.
    phase: u8,
    phase_at: f64,
    lobby_until: f64,
    bus_from: Vec3,
    bus_to: Vec3,
    time: f64,
    ticks: u64,
    rng: u32,
}

impl Server {
    pub fn bind(port: u16) -> std::io::Result<Self> {
        Self::bind_mode(port, false)
    }

    /// `island` : partie de Battle Royale sur l'île, sinon Build Fight dans l'arène.
    /// Le choix vaut pour tout le processus.
    pub fn bind_mode(port: u16, island: bool) -> std::io::Result<Self> {
        shared::terrain::set_island(island);
        let socket = UdpSocket::bind(("0.0.0.0", port))?;
        socket.set_nonblocking(true)?;
        let pads = loot_pads().into_iter().map(|(x, z, item)| Pad { pos: Vec3::new(x, ground(x, z), z), item, present: false, timer: 0.0 }).collect();
        Ok(Server {
            socket,
            world: if island { World::new_island() } else { World::new_map() },
            clients: Vec::new(),
            rockets: Vec::new(),
            next_rocket: 0,
            loot: Vec::new(),
            pads,
            opened: vec![0.0; containers().len()],
            prop_hp: HashMap::new(),
            fires: HashMap::new(),
            fire_used: std::collections::HashSet::new(),
            fire_tick: 0.0,
            island,
            next_loot: 0,
            reset_at: -1.0e9,
            phase: first_phase(),
            phase_at: 0.0,
            lobby_until: 0.0,
            bus_from: Vec3::ZERO,
            bus_to: Vec3::X,
            time: 0.0,
            ticks: 0,
            rng: 0x1234_5678,
        })
    }

    pub fn run(&mut self, stop: &AtomicBool) {
        let start = Instant::now();
        let mut next = 0.0f64;
        while !stop.load(Ordering::Relaxed) {
            self.poll_net();
            let now = start.elapsed().as_secs_f64();
            if now - next > 0.25 {
                next = now; // gros retard : on ne rattrape pas
            }
            while now >= next {
                self.tick();
                next += DT as f64;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn poll_net(&mut self) {
        let mut buf = [0u8; 4096];
        loop {
            match self.socket.recv_from(&mut buf) {
                Ok((n, addr)) => {
                    if let Some(msg) = decode::<ClientMsg>(&buf[..n]) {
                        self.on_msg(addr, msg);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => continue,
            }
        }
    }

    fn on_msg(&mut self, addr: SocketAddr, msg: ClientMsg) {
        let idx = self.clients.iter().position(|c| c.addr == addr);
        match (msg, idx) {
            (ClientMsg::Hello { name, character }, None) => {
                if self.clients.len() >= MAX_PLAYERS {
                    let _ = self.socket.send_to(&encode(&ServerMsg::Full), addr);
                    return;
                }
                let id = (0..MAX_PLAYERS as u8).find(|i| self.clients.iter().all(|c| c.id != *i)).unwrap();
                let name: String = name.chars().take(16).collect();
                let mut c = Client {
                    addr,
                    id,
                    name,
                    character: character.min(MAX_CHARACTER),
                    body: Body::default(),
                    yaw: 0.0,
                    pitch: 0.0,
                    hp: 0,
                    shield: 0,
                    alive: true,
                    respawn_at: 0.0,
                    weapon: PICKAXE,
                    kills: 0,
                    deaths: 0,
                    ammo: [0; 7],
                    reserve: [0; AMMO_TYPES],
                    items: [0; 4],
                    inv: [0; INV_SLOTS],
                    mats: [0; 3],
                    reload: None,
                    using: None,
                    next_fire: 0.0,
                    last_input: 0,
                    last_action: 0,
                    input_budget: 0,
                    events: VecDeque::new(),
                    next_event: 0,
                    last_heard: self.time,
                    in_bus: false,
                };
                c.spawn();
                // La carte d'abord, puis l'état complet du monde pour le nouvel arrivant.
                c.push(Event::Map { island: self.island });
                if self.island {
                    // Selon la phase : sur l'îlot d'attente, à bord du véhicule, ou directement sur l'île.
                    match self.phase {
                        0 => place_in_lobby(&mut c),
                        1 => c.in_bus = true,
                        _ => {}
                    }
                    let secs = if self.phase == 0 && self.lobby_until > 0.0 { (self.lobby_until - self.time) as f32 } else if self.phase == 0 { LOBBY_TIME } else { (self.time - self.phase_at) as f32 };
                    c.push(Event::Match { phase: self.phase, secs, from: self.bus_from, to: self.bus_to });
                }
                if self.island {
                    // Le client connaît déjà les bâtiments de l'île : on n'envoie que les écarts.
                    let base = World::new_island();
                    for (key, b) in &base.pieces {
                        match self.world.pieces.get(key) {
                            None => c.push(Event::PieceRemoved { key: *key }),
                            Some(p) if p.skin == 0 => c.push(Event::PiecePlaced(*p)),
                            Some(p) if p.hp < b.hp => c.push(Event::PieceHp { key: *key, hp: p.hp }),
                            _ => {}
                        }
                    }
                    for p in self.world.pieces.values().filter(|p| !base.pieces.contains_key(&p.key)) {
                        c.push(Event::PiecePlaced(*p));
                    }
                    let gone: Vec<u16> = self.world.gone.iter().copied().collect();
                    for part in gone.chunks(200) {
                        c.push(Event::PropsGone(part.to_vec()));
                    }
                } else {
                    for p in self.world.pieces.values().filter(|p| !p.perm) {
                        c.push(Event::PiecePlaced(*p));
                    }
                }
                for l in &self.loot {
                    c.push(Event::LootSpawn { id: l.id, item: l.item, count: l.count, pos: l.pos });
                }
                for (i, until) in self.opened.iter().enumerate() {
                    if *until > 0.0 {
                        c.push(Event::Container { id: i as u8, open: true });
                    }
                }
                for p in self.world.pieces.values().filter(|p| p.open) {
                    c.push(Event::Door { key: p.key, open: true });
                }
                for id in &self.fire_used {
                    c.push(Event::Fire { id: *id, lit: self.fires.contains_key(id) });
                }
                println!("+ {} (joueur {}) depuis {}", c.name, id, addr);
                self.clients.push(c);
                self.send_roster();
            }
            (ClientMsg::Tick { mut inputs, actions, ack_event }, Some(ci)) => {
                let world = &self.world;
                // Véhicule volant : (direction, secondes depuis le départ).
                let bus = (self.phase == 1).then(|| ((self.bus_to - self.bus_from).normalize_or(Vec3::X), (self.time - self.phase_at) as f32));
                let c = &mut self.clients[ci];
                c.last_heard = self.time;
                while c.events.front().is_some_and(|(id, _)| *id <= ack_event) {
                    c.events.pop_front();
                }
                inputs.sort_by_key(|i| i.seq);
                for inp in inputs {
                    if inp.seq <= c.last_input {
                        continue;
                    }
                    c.last_input = inp.seq;
                    if !inp.yaw.is_finite() || !inp.pitch.is_finite() {
                        continue;
                    }
                    if c.alive && c.in_bus {
                        // À bord : on regarde autour de soi, et la touche de saut fait sauter.
                        c.yaw = inp.yaw;
                        c.pitch = inp.pitch.clamp(-1.55, 1.55);
                        if let (true, Some((dir, since))) = (inp.jump, bus) {
                            if since > 2.0 {
                                c.in_bus = false;
                                c.body.air = 1;
                                c.body.vel = dir * 12.0;
                            }
                        }
                        continue;
                    }
                    if c.alive && c.input_budget > 0 {
                        c.input_budget -= 1;
                        c.yaw = inp.yaw;
                        c.pitch = inp.pitch.clamp(-1.55, 1.55);
                        step(&mut c.body, &inp, world, DT);
                    }
                }
                for (id, action) in actions {
                    if id == self.clients[ci].last_action + 1 {
                        self.clients[ci].last_action = id;
                        self.apply_action(ci, action);
                    }
                }
            }
            (ClientMsg::Bye, Some(ci)) => {
                let c = self.clients.remove(ci);
                println!("- {} (joueur {})", c.name, c.id);
                self.send_roster();
            }
            _ => {}
        }
    }

    fn tick(&mut self) {
        let tick_started = Instant::now();
        self.tick_inner();
        // BF_PROF : toutes les cinq secondes, cadence réelle, pire durée d'un pas, files d'attente.
        static PROF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *PROF.get_or_init(|| std::env::var_os("BF_PROF").is_some()) {
            use std::sync::Mutex;
            static STATE: Mutex<Option<(Instant, f32, u64, u64)>> = Mutex::new(None);
            let mut st = STATE.lock().unwrap();
            let pushed = PUSHED.load(std::sync::atomic::Ordering::Relaxed);
            let (since, worst, ticks0, pushed0) = st.get_or_insert((Instant::now(), 0.0, self.ticks, pushed));
            *worst = worst.max(tick_started.elapsed().as_secs_f32() * 1000.0);
            let span = since.elapsed().as_secs_f32();
            if span >= 5.0 {
                let queues: Vec<usize> = self.clients.iter().map(|c| c.events.len()).collect();
                println!("t={:5.0}s | {:5.1} pas/s | pire pas {:6.2} ms | {:6.0} événements/s | files {:?} | {} pièces, {} objets au sol", self.time, (self.ticks - *ticks0) as f32 / span, *worst, (pushed - *pushed0) as f32 / span, queues, self.world.pieces.len(), self.loot.len());
                *st = Some((Instant::now(), 0.0, self.ticks, pushed));
            }
        }
    }

    fn tick_inner(&mut self) {
        self.time += DT as f64;
        self.ticks += 1;
        self.world.tick_build(DT);
        let time = self.time;
        for c in &mut self.clients {
            // Tolère un peu de rafale réseau, sans permettre d'aller plus vite que le temps.
            c.input_budget = (c.input_budget + 1).min(8);
            if let Some((w, until)) = c.reload {
                if time >= until {
                    // Le chargeur se remplit avec ce que la réserve peut donner.
                    let kind = ammo_type(w as u8 + 1);
                    let take = (WEAPONS[w + 1].mag.saturating_sub(c.ammo[w]) as u16).min(c.reserve[kind]);
                    c.ammo[w] += take as u8;
                    c.reserve[kind] -= take;
                    c.reload = None;
                }
            }
            if let Some((item, until)) = c.using {
                if time >= until {
                    let st = &ITEMS[item];
                    c.hp = (c.hp + st.hp).min(st.cap.max(c.hp)).min(MAX_HP);
                    c.shield = (c.shield + st.shield).min(st.cap.max(c.shield)).min(MAX_SHIELD);
                    c.items[item] -= 1;
                    c.using = None;
                    // Pile vide : la case se libère.
                    if c.items[item] == 0 {
                        let held = FIRST_ITEM + item as u8;
                        for slot in &mut c.inv {
                            if *slot == held {
                                *slot = 0;
                            }
                        }
                        c.weapon = PICKAXE;
                    }
                }
            }
            if !c.alive && time >= c.respawn_at {
                c.spawn();
                if self.island && self.phase == 0 {
                    place_in_lobby(c);
                }
            }
        }
        if self.island {
            self.tick_match();
        }
        self.tick_rockets();
        self.tick_loot();
        for i in 0..self.opened.len() {
            if self.opened[i] > 0.0 && self.time >= self.opened[i] {
                self.opened[i] = 0.0;
                self.broadcast(Event::Container { id: i as u8, open: false });
            }
        }
        self.tick_fires();
        let before = self.clients.len();
        self.clients.retain(|c| {
            let keep = time - c.last_heard < TIMEOUT;
            if !keep {
                println!("- {} (joueur {}) : délai dépassé", c.name, c.id);
            }
            keep
        });
        if self.clients.len() != before {
            self.send_roster();
        }
        if self.ticks % 2 == 0 {
            self.send_snapshots();
        }
    }

    fn send_snapshots(&mut self) {
        let players: Vec<PlayerSnap> = self
            .clients
            .iter()
            .map(|c| PlayerSnap {
                id: c.id,
                pos: c.body.pos,
                vel: c.body.vel,
                yaw: c.yaw,
                pitch: c.pitch,
                grounded: c.body.grounded,
                air: c.body.air,
                bus: c.in_bus,
                crouch: c.body.crouch,
                slide: c.body.slide,
                climb: c.body.climb,
                climb_to: c.body.climb_to,
                spent: c.body.spent,
                tired: c.body.tired,
                hp: c.hp,
                shield: c.shield,
                alive: c.alive,
                weapon: c.weapon,
                kills: c.kills,
                deaths: c.deaths,
                ammo: c.ammo,
                reserve: c.reserve,
                items: c.items,
                inv: c.inv,
                mats: c.mats,
                reloading: c.reload.is_some(),
                using: c.using.is_some(),
            })
            .collect();
        for c in &self.clients {
            let msg = ServerMsg::State {
                your_id: c.id,
                ack_input: c.last_input,
                ack_action: c.last_action,
                players: players.clone(),
                events: c.events.iter().take(EVENTS_PER_PACKET).cloned().collect(),
            };
            let _ = self.socket.send_to(&encode(&msg), c.addr);
        }
    }

    fn send_roster(&mut self) {
        let roster = self.clients.iter().map(|c| (c.id, c.name.clone(), c.character)).collect();
        self.broadcast(Event::Roster(roster));
    }

    /// Envoie un événement aux seuls joueurs proches d'un des points donnés (pertinence par
    /// la distance, comme une grille de réplication) : inutile d'envoyer chaque balle à
    /// quelqu'un qui est à l'autre bout de l'île.
    fn broadcast_near(&mut self, at: &[Vec3], range: f32, ev: Event) {
        for c in &mut self.clients {
            if at.iter().any(|p| p.distance(c.body.pos) <= range) {
                c.push(ev.clone());
            }
        }
    }

    fn broadcast(&mut self, ev: Event) {
        for c in &mut self.clients {
            c.push(ev.clone());
        }
    }

    fn apply_action(&mut self, ci: usize, action: Action) {
        if !self.clients[ci].alive || self.clients[ci].in_bus {
            return;
        }
        let pos = self.clients[ci].body.pos;
        match action {
            Action::Place { key, mat, rot } => {
                let c = &self.clients[ci];
                let ok = c.mats[mat.index()] >= BUILD_COST
                    && key.in_bounds()
                    && key.center().distance(pos) <= BUILD_RANGE
                    && self.world.can_place(key);
                if ok {
                    let piece = Piece::new(key, mat, rot & 3);
                    self.world.pieces.insert(key, piece);
                    self.clients[ci].mats[mat.index()] -= BUILD_COST;
                    self.broadcast(Event::PiecePlaced(piece));
                } else {
                    // Corrige la prédiction du client.
                    let ev = match self.world.pieces.get(&key) {
                        Some(p) => Event::PiecePlaced(*p),
                        None => Event::PieceRemoved { key },
                    };
                    self.clients[ci].push(ev);
                }
            }
            Action::Edit { key, edit, rot } => {
                let valid = key.in_bounds() && key.center().distance(pos) <= EDIT_RANGE && rot < 4 && valid_edit(key, edit);
                match self.world.pieces.get_mut(&key) {
                    Some(p) if valid && !p.perm && p.skin == 0 => {
                        p.edit = edit;
                        p.open = false;
                        if key.slot == Slot::Ramp {
                            p.rot = rot;
                        }
                        let rot = p.rot;
                        self.broadcast(Event::PieceEdited { key, edit, rot });
                    }
                    Some(p) => {
                        // Édition refusée : on renvoie l'état réel de la pièce.
                        let ev = Event::PieceEdited { key, edit: p.edit, rot: p.rot };
                        self.clients[ci].push(ev);
                    }
                    None => self.clients[ci].push(Event::PieceRemoved { key }),
                }
            }
            Action::Fire { dir, weapon, ads, lift } => self.fire(ci, dir, weapon, ads, if lift.is_finite() { lift.clamp(0.0, 0.4) } else { 0.0 }),
            Action::Weapon(w) => {
                let c = &mut self.clients[ci];
                if w < HELD_COUNT && c.weapon != w && (w == PICKAXE || c.inv.contains(&w)) {
                    c.weapon = w;
                    c.reload = None;
                    c.using = None;
                }
            }
            Action::Reload => self.start_reload(ci),
            Action::Use(item) => {
                let time = self.time;
                let c = &mut self.clients[ci];
                let i = item as usize;
                if i >= ITEMS.len() || c.items[i] == 0 || c.using.is_some() || !c.inv.contains(&(FIRST_ITEM + item)) {
                    return;
                }
                let st = &ITEMS[i];
                // Inutile si la vie ou le bouclier dépasse déjà le plafond de l'objet.
                let useful = (st.hp > 0 && c.hp < st.cap) || (st.shield > 0 && c.shield < st.cap);
                if useful {
                    c.weapon = FIRST_ITEM + item;
                    c.reload = None;
                    c.using = Some((i, time + st.time as f64));
                }
            }
            Action::StopUse => self.clients[ci].using = None,
            Action::Pickup(id) => self.pickup(ci, id),
            Action::Open(id) => self.open_container(ci, id as usize),
            Action::Light(id) => self.light_fire(ci, id),
            Action::Character(k) => {
                self.clients[ci].character = k.min(MAX_CHARACTER);
                self.send_roster();
            }
            Action::Door(key) => {
                if let Some(p) = self.world.pieces.get_mut(&key) {
                    if let Some(tiles) = shared::world::door_tiles(key, p.edit) {
                        let (a, b) = shared::world::door_box(key, tiles);
                        if self.clients[ci].alive && ((a + b) * 0.5).distance(pos + Vec3::Y) <= DOOR_RANGE + 0.6 {
                            p.open = !p.open;
                            let open = p.open;
                            self.broadcast(Event::Door { key, open });
                        }
                    }
                }
            }
            Action::ResetBuilds => {
                let near = reset_stations().iter().any(|(x, z)| Vec3::new(*x, pos.y, *z).distance(pos) <= RESET_RANGE);
                if near && self.time - self.reset_at >= RESET_COOLDOWN as f64 {
                    self.reset_at = self.time;
                    self.world.pieces.retain(|_, p| p.perm || p.skin != 0);
                    let by = self.clients[ci].id;
                    self.broadcast(Event::WorldReset { by });
                }
            }
            Action::Drop(slot) => {
                if (slot as usize) < INV_SLOTS {
                    self.drop_slot(ci, slot as usize);
                }
            }
        }
    }

    /// Déroulement d'une partie de Battle Royale : attente, traversée, jeu.
    fn tick_match(&mut self) {
        let time = self.time;
        if self.clients.is_empty() {
            // Plus personne : la prochaine partie repartira de l'îlot d'attente.
            self.phase = first_phase();
            self.lobby_until = 0.0;
            return;
        }
        match self.phase {
            0 => {
                if self.lobby_until == 0.0 {
                    self.lobby_until = time + LOBBY_TIME as f64;
                    self.broadcast(Event::Match { phase: 0, secs: LOBBY_TIME, from: Vec3::ZERO, to: Vec3::X });
                }
                if time >= self.lobby_until {
                    // Départ : une traversée en ligne droite au-dessus du centre de l'île, dans un sens au hasard.
                    let a = self.rand() * std::f32::consts::PI;
                    let dir = Vec3::new(a.cos(), 0.0, a.sin());
                    let c = Vec3::new(shared::terrain::ISLAND_SIZE * 0.5, BUS_ALT, shared::terrain::ISLAND_SIZE * 0.5);
                    (self.bus_from, self.bus_to) = (c - dir * BUS_HALF, c + dir * BUS_HALF);
                    self.phase = 1;
                    self.phase_at = time;
                    for c in self.clients.iter_mut().filter(|c| c.alive) {
                        c.in_bus = true;
                    }
                    self.broadcast(Event::Match { phase: 1, secs: 0.0, from: self.bus_from, to: self.bus_to });
                }
            }
            1 => {
                let since = (time - self.phase_at) as f32;
                let dir = (self.bus_to - self.bus_from).normalize_or(Vec3::X);
                let done = since * BUS_SPEED >= self.bus_from.distance(self.bus_to);
                let pos = self.bus_from + dir * (since * BUS_SPEED).min(self.bus_from.distance(self.bus_to));
                for c in self.clients.iter_mut().filter(|c| c.in_bus) {
                    c.body = Body { pos: pos - Vec3::Y * 1.5, ..Default::default() };
                    if done {
                        // Bout du trajet : tout le monde descend.
                        c.in_bus = false;
                        c.body.air = 1;
                        c.body.vel = dir * 12.0;
                    }
                }
                if done {
                    self.phase = 2;
                    self.phase_at = time;
                    self.broadcast(Event::Match { phase: 2, secs: 0.0, from: self.bus_from, to: self.bus_to });
                }
            }
            _ => {}
        }
    }

    fn start_reload(&mut self, ci: usize) {
        let time = self.time;
        let c = &mut self.clients[ci];
        let w = c.weapon as usize;
        if w == 0 || w >= WEAPONS.len() || WEAPONS[w].mag == 0 {
            return;
        }
        if c.reload.is_none() && c.ammo[w - 1] < WEAPONS[w].mag && c.reserve[ammo_type(w as u8)] > 0 {
            c.reload = Some((w - 1, time + WEAPONS[w].reload as f64));
        }
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    }

    fn fire(&mut self, ci: usize, dir: Vec3, weapon: u8, ads: bool, lift: f32) {
        let time = self.time;
        let w = weapon as usize;
        if w >= WEAPONS.len() {
            return;
        }
        let stats = &WEAPONS[w];
        let dir = dir.normalize_or_zero();
        if dir == Vec3::ZERO || !dir.is_finite() {
            return;
        }
        {
            let c = &mut self.clients[ci];
            if weapon != PICKAXE && !c.inv.contains(&weapon) {
                return;
            }
            if c.weapon != weapon {
                c.weapon = weapon;
                c.reload = None;
            }
            c.using = None;
            if time < c.next_fire - 0.03 || c.reload.is_some() {
                return;
            }
            if stats.mag > 0 {
                if c.ammo[w - 1] == 0 {
                    return;
                }
                c.ammo[w - 1] -= 1;
            }
            c.next_fire = time + stats.interval as f64;
        }
        let shooter = self.clients[ci].id;
        let mut origin = shared::protocol::aim_origin_lift(self.clients[ci].body.pos, self.clients[ci].yaw, dir, lift);
        // Obstacle juste devant le canon (1,5 m) : le tir part alors du canon et le touche.
        let muzzle = self.clients[ci].body.pos + Vec3::Y * 1.40 + right_h(self.clients[ci].yaw) * 0.20;
        if raycast_world(&self.world, muzzle, dir, 1.5).is_some() {
            origin = muzzle;
        }
        if stats.rocket {
            self.next_rocket += 1;
            let id = self.next_rocket;
            let from = origin + dir * 0.8;
            self.rockets.push(Rocket { id, owner: shooter, pos: from, dir, life: ROCKET_LIFE });
            self.broadcast(Event::RocketFired { id, shooter, from, dir });
        } else {
            // En visée, le tir est deux fois plus précis.
            let spread = match (ads, weapon) {
                // Dans la lunette, le sniper tire exactement où l'on vise.
                (true, SNIPER) => 0.0,
                (true, _) => stats.spread * 0.5,
                _ => stats.spread,
            };
            for _ in 0..stats.pellets {
                // Dispersion en cône autour de la direction visée.
                let (off, around) = (self.rand().abs() * spread * 1.2, self.rand() * std::f32::consts::PI);
                let side = dir.cross(Vec3::Y).normalize_or(Vec3::X);
                let up = side.cross(dir);
                let d = (dir * off.cos() + (side * around.cos() + up * around.sin()) * off.sin()).normalize();
                let mut best = stats.range;
                let mut target: Option<Target> = None;
                if let Some(t) = ray_ground(origin, d) {
                    best = best.min(t);
                }
                if let Some(hit) = raycast_world(&self.world, origin, d, best) {
                    best = hit.t;
                    target = Some(Target::Piece(hit.key));
                }
                if let Some((t, id)) = shared::props::raycast(&self.world.gone, origin, d, best) {
                    best = t;
                    target = Some(Target::Prop(id));
                }
                for (i, o) in self.clients.iter().enumerate() {
                    if i == ci || !o.alive {
                        continue;
                    }
                    if let Some((t, head)) = shared::raycast::ray_body(origin, d, o.body.pos, o.body.height()) {
                        if t < best {
                            best = t;
                            target = Some(Target::Player(i, head));
                        }
                    }
                }
                self.broadcast_near(&[origin, origin + d * best], 450.0, Event::Shot { shooter, to: origin + d * best, weapon });
                match target {
                    Some(Target::Piece(key)) => {
                        // À la pioche, les morceaux de bâtiments rendent leur matériau.
                        if weapon == PICKAXE {
                            if let Some(p) = self.world.pieces.get(&key).filter(|p| p.skin != 0) {
                                let (m, gain) = (p.mat.index(), (30.0 * (stats.struct_dmg / p.mat.max_hp()).min(1.0)).ceil() as u16);
                                let c = &mut self.clients[ci];
                                c.mats[m] = (c.mats[m] + gain).min(MATS_MAX);
                            }
                        }
                        self.damage_piece(key, stats.struct_dmg)
                    }
                    Some(Target::Prop(id)) => self.damage_prop(id, stats.struct_dmg, (weapon == PICKAXE).then_some(ci)),
                    Some(Target::Player(vi, head)) => {
                        let (start, end, min) = stats.falloff;
                        let far = ((best - start) / (end - start).max(1e-3)).clamp(0.0, 1.0);
                        let mult = (1.0 - far * (1.0 - min)) * if head { stats.head } else { 1.0 };
                        let dmg = (stats.dmg * mult).round().max(1.0) as i16;
                        let shield = self.clients[vi].shield > 0;
                        self.clients[ci].push(Event::HitMarker { dmg, head: head && stats.head > 1.0, shield });
                        self.damage_player(vi, dmg, ci);
                    }
                    None => {}
                }
            }
        }
        if stats.mag > 0 && self.clients[ci].ammo[w - 1] == 0 {
            self.start_reload(ci);
        }
    }

    /// Allume un feu de camp à portée de main. Le premier allumage est gratuit ; une fois
    /// qu'il a brûlé, le rallumer demande du bois.
    fn light_fire(&mut self, ci: usize, id: u16) {
        let Some(prop) = shared::props::props().get(id as usize) else { return };
        let c = &self.clients[ci];
        if prop.kind != shared::props::PropKind::Campfire || !c.alive || self.world.gone.contains(&id) || self.fires.contains_key(&id) || prop.pos.distance(c.body.pos) > FIRE_RANGE + 0.5 {
            return;
        }
        if self.fire_used.contains(&id) {
            let wood = shared::world::Material::Wood.index();
            if self.clients[ci].mats[wood] < FIRE_WOOD {
                return;
            }
            self.clients[ci].mats[wood] -= FIRE_WOOD;
        }
        self.fire_used.insert(id);
        self.fires.insert(id, self.time + FIRE_TIME as f64);
        self.broadcast(Event::Fire { id, lit: true });
    }

    /// Feux allumés : ils soignent les joueurs tout proches, puis s'éteignent.
    fn tick_fires(&mut self) {
        if self.fires.is_empty() {
            return;
        }
        let out: Vec<u16> = self.fires.iter().filter(|(id, until)| self.time >= **until || self.world.gone.contains(id)).map(|(id, _)| *id).collect();
        for id in out {
            self.fires.remove(&id);
            self.broadcast(Event::Fire { id, lit: false });
        }
        self.fire_tick += DT;
        let step = 1.0 / FIRE_HEAL_PER_S;
        if self.fire_tick < step {
            return;
        }
        self.fire_tick -= step;
        let all = shared::props::props();
        for c in self.clients.iter_mut().filter(|c| c.alive && c.hp < MAX_HP) {
            if self.fires.keys().any(|id| all[*id as usize].pos.distance(c.body.pos) <= FIRE_HEAL_RANGE) {
                c.hp += 1;
            }
        }
    }

    /// Ouvre un coffre (du butin tombe devant) ou une caisse (la réserve du joueur se remplit).
    fn open_container(&mut self, ci: usize, id: usize) {
        let Some(&(x, z, yaw, chest)) = containers().get(id) else { return };
        let c = &self.clients[ci];
        if !c.alive || self.opened[id] > 0.0 || Vec3::new(x, c.body.pos.y, z).distance(c.body.pos) > OPEN_RANGE {
            return;
        }
        self.opened[id] = self.time + if chest { CHEST_REFILL } else { AMMO_BOX_REFILL } as f64;
        self.broadcast(Event::Container { id: id as u8, open: true });
        if chest {
            // Deux armes différentes et un soin, posés en éventail devant le coffre.
            let first = RIFLE + (self.rand() * LAST_GUN as f32) as u8 % LAST_GUN;
            let second = RIFLE + (first - RIFLE + 1 + (self.rand() * (LAST_GUN - 1) as f32) as u8 % (LAST_GUN - 1)) % LAST_GUN;
            let heal = FIRST_ITEM + (self.rand() * 4.0) as u8 % 4;
            for (k, item) in [first, heal, second].into_iter().enumerate() {
                let a = yaw + (k as f32 - 1.0) * 0.7;
                let (lx, lz) = (x + a.sin() * 1.5, z + a.cos() * 1.5);
                let pos = Vec3::new(lx, ground(lx, lz), lz);
                self.spawn_loot_fresh(item, full_count(item), pos, None, true);
            }
        } else {
            let c = &mut self.clients[ci];
            for k in 0..AMMO_TYPES {
                c.reserve[k] = (c.reserve[k] + AMMO_BOX_GIVES[k]).min(AMMO_MAX[k]);
            }
        }
    }

    fn spawn_loot(&mut self, item: u8, count: u8, pos: Vec3, pad: Option<usize>) {
        self.spawn_loot_fresh(item, count, pos, pad, pad.is_some());
    }

    fn spawn_loot_fresh(&mut self, item: u8, count: u8, pos: Vec3, pad: Option<usize>, fresh: bool) {
        self.next_loot += 1;
        let id = self.next_loot;
        self.loot.push(Loot { id, item, count, pos, pad, fresh, ttl: LOOT_TTL });
        self.broadcast(Event::LootSpawn { id, item, count, pos });
    }

    fn remove_loot(&mut self, idx: usize) {
        let l = self.loot.remove(idx);
        if let Some(p) = l.pad {
            self.pads[p].present = false;
            self.pads[p].timer = LOOT_RESPAWN;
        }
        self.broadcast(Event::LootGone { id: l.id });
    }

    /// Fait réapparaître le butin de la carte et disparaître les objets lâchés depuis longtemps.
    fn tick_loot(&mut self) {
        for i in 0..self.pads.len() {
            if self.pads[i].present {
                continue;
            }
            self.pads[i].timer -= DT;
            if self.pads[i].timer <= 0.0 {
                self.pads[i].present = true;
                let (item, pos) = (self.pads[i].item, self.pads[i].pos);
                self.spawn_loot(item, full_count(item), pos, Some(i));
            }
        }
        for l in &mut self.loot {
            if l.pad.is_none() {
                l.ttl -= DT;
            }
        }
        while let Some(i) = self.loot.iter().position(|l| l.ttl <= 0.0) {
            self.remove_loot(i);
        }
    }

    /// Pose au sol le contenu d'une case d'inventaire.
    fn drop_slot(&mut self, ci: usize, slot: usize) {
        let c = &mut self.clients[ci];
        let item = c.inv[slot];
        if item == 0 {
            return;
        }
        c.inv[slot] = 0;
        let count = if item >= FIRST_ITEM {
            std::mem::take(&mut c.items[(item - FIRST_ITEM) as usize])
        } else {
            std::mem::take(&mut c.ammo[item as usize - 1])
        };
        if c.weapon == item {
            c.weapon = PICKAXE;
            c.reload = None;
            c.using = None;
        }
        // Les objets lâchés se répartissent en cercle autour du joueur.
        let a = slot as f32 * 1.256 + c.yaw;
        let pos = Vec3::new(c.body.pos.x + a.sin() * 0.9, c.body.pos.y, c.body.pos.z + a.cos() * 0.9);
        self.spawn_loot(item, count, pos, None);
    }

    fn pickup(&mut self, ci: usize, id: u32) {
        let Some(li) = self.loot.iter().position(|l| l.id == id) else { return };
        let (item, count, pos) = (self.loot[li].item, self.loot[li].count, self.loot[li].pos);
        let fresh = self.loot[li].fresh;
        let c = &mut self.clients[ci];
        if !c.alive || c.body.pos.distance(pos) > PICKUP_RANGE {
            return;
        }
        if c.inv.contains(&item) {
            // Déjà en main : une arme ne se cumule pas, un soin complète la pile.
            if item < FIRST_ITEM {
                return;
            }
            let i = (item - FIRST_ITEM) as usize;
            let take = count.min(ITEMS[i].start.saturating_sub(c.items[i]));
            if take == 0 {
                return;
            }
            c.items[i] += take;
            let (pad, left) = (self.loot[li].pad, count - take);
            self.remove_loot(li);
            if left > 0 {
                self.spawn_loot(item, left, pos, None);
                let _ = pad;
            }
            return;
        }
        let slot = match c.inv.iter().position(|s| *s == 0) {
            Some(s) => s,
            None => {
                // Inventaire plein : l'objet tenu en main est échangé contre celui au sol.
                let Some(s) = c.inv.iter().position(|s| *s == c.weapon) else { return };
                self.drop_slot(ci, s);
                s
            }
        };
        let c = &mut self.clients[ci];
        c.inv[slot] = item;
        if item >= FIRST_ITEM {
            c.items[(item - FIRST_ITEM) as usize] = count;
        } else {
            c.ammo[item as usize - 1] = count;
            if fresh {
                let kind = ammo_type(item);
                c.reserve[kind] = (c.reserve[kind] + weapon_reserve(item)).min(AMMO_MAX[kind]);
            }
        }
        let li = self.loot.iter().position(|l| l.id == id).unwrap();
        self.remove_loot(li);
    }

    /// Fait avancer les roquettes et les fait exploser au premier obstacle.
    fn tick_rockets(&mut self) {
        let mut exploded: Vec<(u32, u8, Vec3)> = Vec::new();
        let step = ROCKET_SPEED * DT;
        let arena = shared::terrain::map_size();
        for r in &mut self.rockets {
            r.life -= DT;
            let mut hit: Option<f32> = None;
            if let Some(t) = ray_ground(r.pos, r.dir).filter(|t| *t <= step) {
                hit = Some(t);
            }
            if let Some(h) = raycast_world(&self.world, r.pos, r.dir, hit.unwrap_or(step)) {
                hit = Some(h.t);
            }
            if let Some((t, _)) = shared::props::raycast(&self.world.gone, r.pos, r.dir, hit.unwrap_or(step)) {
                hit = Some(t);
            }
            for c in self.clients.iter().filter(|c| c.alive && c.id != r.owner) {
                if let Some((t, _)) = ray_player(r.pos, r.dir, c.body.pos) {
                    if t <= hit.unwrap_or(step) {
                        hit = Some(t);
                    }
                }
            }
            let out = r.pos.x < -40.0 || r.pos.z < -40.0 || r.pos.x > arena + 40.0 || r.pos.z > arena + 40.0 || r.pos.y > 140.0;
            match hit {
                Some(t) => exploded.push((r.id, r.owner, r.pos + r.dir * (t - 0.05).max(0.0))),
                None if r.life <= 0.0 || out => exploded.push((r.id, r.owner, r.pos)),
                None => r.pos += r.dir * step,
            }
        }
        for (id, owner, pos) in exploded {
            self.rockets.retain(|r| r.id != id);
            self.broadcast(Event::Explosion { id, pos });
            let stats = &WEAPONS[ROCKET as usize];
            // Les constructions proches encaissent de gros dégâts.
            let keys: Vec<PieceKey> = self.world.pieces_near(pos, ROCKET_RADIUS * 0.8);
            for key in keys {
                self.damage_piece(key, stats.struct_dmg);
            }
            let all = shared::props::props();
            let ids: Vec<u16> = shared::props::near(pos.x, pos.z)
                .filter(|id| !self.world.gone.contains(id))
                .filter(|id| all[*id as usize].shapes().into_iter().flatten().any(|(a, b)| pos.clamp(a, b).distance(pos) <= ROCKET_RADIUS * 0.8))
                .collect();
            for id in ids {
                self.damage_prop(id, stats.struct_dmg, None);
            }
            // Les joueurs aussi, tireur compris, de moins en moins loin du centre.
            let killer = self.clients.iter().position(|c| c.id == owner);
            for vi in 0..self.clients.len() {
                let c = &self.clients[vi];
                let d = (c.body.pos + Vec3::Y * 0.9).distance(pos);
                if !c.alive || d > ROCKET_RADIUS {
                    continue;
                }
                let dmg = (stats.dmg * (1.0 - 0.7 * d / ROCKET_RADIUS)).round() as i16;
                if let Some(k) = killer.filter(|k| *k != vi) {
                    let shield = self.clients[vi].shield > 0;
                    self.clients[k].push(Event::HitMarker { dmg, head: false, shield });
                }
                self.damage_player(vi, dmg, killer.unwrap_or(vi));
            }
        }
    }

    /// Abîme un objet du décor ; `by` : joueur qui le frappe à la pioche et en récolte le matériau.
    fn damage_prop(&mut self, id: u16, dmg: f32, by: Option<usize>) {
        let Some(prop) = shared::props::props().get(id as usize) else { return };
        if self.world.gone.contains(&id) {
            return;
        }
        if let Some(ci) = by {
            let (m, gain) = (prop.mat().index(), prop.harvest(dmg));
            let c = &mut self.clients[ci];
            c.mats[m] = (c.mats[m] + gain).min(MATS_MAX);
        }
        let hp = self.prop_hp.entry(id).or_insert(prop.max_hp());
        *hp -= dmg;
        let hp = *hp;
        if hp > 0.0 {
            self.broadcast_near(&[prop.pos], 300.0, Event::PropHp { id, hp });
        } else {
            self.prop_hp.remove(&id);
            self.world.gone.insert(id);
            self.broadcast(Event::PropGone { id });
        }
    }

    fn damage_piece(&mut self, key: PieceKey, dmg: f32) {
        let Some(p) = self.world.pieces.get_mut(&key) else { return };
        if p.perm {
            return;
        }
        p.hp -= dmg;
        if p.hp > 0.0 {
            let hp = p.hp;
            self.broadcast(Event::PieceHp { key, hp });
            return;
        }
        self.world.pieces.remove(&key);
        self.broadcast(Event::PieceRemoved { key });
        for gone in self.world.collapse_near(key) {
            self.broadcast(Event::PieceRemoved { key: gone });
        }
    }

    fn damage_player(&mut self, vi: usize, dmg: i16, killer: usize) {
        let time = self.time;
        // Pas de dégâts avant que la partie de Battle Royale ait commencé.
        if self.island && (self.phase == 0 || self.clients[vi].in_bus) {
            return;
        }
        let v = &mut self.clients[vi];
        if !v.alive {
            return;
        }
        let absorbed = dmg.min(v.shield);
        v.shield -= absorbed;
        v.hp -= dmg - absorbed;
        if v.hp > 0 {
            return;
        }
        v.hp = 0;
        v.alive = false;
        v.using = None;
        v.reload = None;
        v.deaths += 1;
        v.respawn_at = time + RESPAWN_TIME as f64;
        let victim = v.id;
        // Se tuer soi-même (roquette) ne compte pas comme une élimination.
        if killer != vi {
            self.clients[killer].kills += 1;
        }
        let killer = self.clients[killer].id;
        self.broadcast(Event::Killed { victim, killer });
        // Tout l'inventaire de la victime tombe au sol.
        for slot in 0..INV_SLOTS {
            self.drop_slot(vi, slot);
        }
    }
}
