//! État du jeu côté client : prédiction du joueur, construction, édition, tir,
//! et génération de ce qui est affiché.

use crate::audio::Sfx;
use crate::character::{self, Anim, Held};
use crate::gfx::{ModelDraw, SkinDraw};
use crate::fx::Fx;
use crate::hud::{Atlas, Color, Ui};
use crate::mesh::{self, PieceLook, Vertex};
use crate::net::Net;
use crate::settings::{Bind, Settings, BINDS, SLOT_BINDS};
use glam::{Mat4, Vec3};
use shared::consts::*;
use shared::physics::{step, Body};
use shared::protocol::*;
use shared::raycast::{ray_ground, ray_piece, ray_player, raycast_world};
use shared::world::{ramp_dir, ramp_st, valid_edit, Material, Piece, PieceKey, Slot, World};
use shared::world::{RAMP_FULL, RAMP_HALF_L, RAMP_HALF_R, RAMP_TURN_L, RAMP_TURN_R, RAMP_UTURN_L, RAMP_UTURN_R};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;
use winit::keyboard::KeyCode;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Weapon(u8),
    /// 0 = mur, 1 = sol, 2 = rampe, 3 = cône.
    Build(u8),
}

struct Remote {
    snap: PlayerSnap,
    from: Vec3,
    to: Vec3,
    at: Instant,
}

impl Remote {
    fn pos(&self) -> Vec3 {
        let k = (self.at.elapsed().as_secs_f32() / 0.05).min(1.0);
        self.from.lerp(self.to, k)
    }
}

struct EditState {
    key: PieceKey,
    /// Édition en cours : masque de cases, ou code de forme pour une rampe.
    mask: u16,
    /// Sens de montée (rampes).
    rot: u8,
    /// Valeur appliquée pendant un glisser (retirer ou remettre des cases).
    paint: Option<bool>,
    /// Rampes : cases parcourues par le tracé en cours.
    path: Vec<u8>,
    /// Faux si le tracé ou la combinaison de cases ne donne aucune forme permise.
    valid: bool,
}

/// Interprète un tracé sur la grille 3×3 d'une rampe : (sens de montée, forme).
/// Une ligne droite au milieu oriente la rampe, sur un bord elle la réduit de moitié ;
/// un coude donne un escalier en angle, un demi-tour un escalier tournant.
fn classify_ramp_path(path: &[u8]) -> Option<(u8, u16)> {
    let cell = |t: u8| ((t % 3) as i32, (t / 3) as i32);
    let mut runs: Vec<(i32, i32)> = Vec::new();
    for w in path.windows(2) {
        let (a, b) = (cell(w[0]), cell(w[1]));
        let d = (b.0 - a.0, b.1 - a.1);
        if d.0.abs() + d.1.abs() != 1 {
            return None;
        }
        if runs.last() != Some(&d) {
            runs.push(d);
        }
    }
    let rot_of = |d: (i32, i32)| match d {
        (1, 0) => 0u8,
        (0, 1) => 1,
        (-1, 0) => 2,
        _ => 3,
    };
    let first = *runs.first()?;
    let rot = rot_of(first);
    let (c, r) = cell(path[0]);
    let (_, t) = ramp_st(rot, (c as f32 + 0.5) / 3.0, (r as f32 + 0.5) / 3.0);
    let side = if t < 0.34 { Some(true) } else if t > 0.66 { Some(false) } else { None };
    let shape = match (runs.len(), side) {
        (1, None) => RAMP_FULL,
        (1, Some(true)) => RAMP_HALF_L,
        (1, Some(false)) => RAMP_HALF_R,
        (2, Some(true)) => RAMP_TURN_L,
        (2, Some(false)) => RAMP_TURN_R,
        (3, Some(left)) if runs[2] == (-first.0, -first.1) => {
            if left {
                RAMP_UTURN_L
            } else {
                RAMP_UTURN_R
            }
        }
        _ => return None,
    };
    Some((rot, shape))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Main,
    Playing,
    Pause,
    Settings,
}

/// Ce que le jeu demande à la fenêtre.
pub enum UiRequest {
    Quit,
    Fullscreen(bool),
    Vsync(bool),
}

#[derive(Clone, Copy, Default)]
struct Mouse {
    x: f32,
    y: f32,
    down: bool,
    clicked: bool,
}

pub struct Game {
    net: Option<Net>,
    pub settings: Settings,
    pub screen: Screen,
    settings_back: Screen,
    mouse: Mouse,
    pub requests: Vec<UiRequest>,
    /// Sons à jouer cette image : (son, position ou None pour l'interface).
    pub cues: Vec<crate::audio::Cue>,
    /// Distance parcourue depuis le dernier bruit de pas, par joueur.
    strides: HashMap<u8, f32>,
    on_ground: bool,
    /// Champ de texte actif du menu : 0 = pseudo, 1 = serveur.
    focus: Option<u8>,
    /// Action dont on attend la nouvelle touche.
    rebinding: Option<usize>,
    /// Onglet des paramètres : 0 = jeu et affichage, 1 = construction.
    settings_tab: u8,
    /// Objets au sol : identifiant → (objet, quantité, position).
    loot: HashMap<u32, (u8, u8, Vec3)>,
    /// Coffres et caisses de la carte : ouverts (vides) ou fermés.
    opened: Vec<bool>,
    /// Feux de camp allumés, et ceux qui ont déjà brûlé (les rallumer coûte du bois).
    fires: std::collections::HashSet<u16>,
    fires_spent: std::collections::HashSet<u16>,
    /// Mode demandé au menu : Battle Royale (port du serveur + 1) plutôt que Build Fight.
    want_br: bool,
    /// Battle Royale : phase de la partie (0 attente, 1 traversée, 2 jeu), instant de
    /// référence (fin de l'attente, ou départ du véhicule) et trajet du véhicule volant.
    match_phase: u8,
    match_at: f32,
    bus_from: Vec3,
    bus_to: Vec3,
    menu_msg: String,
    connect_at: Option<f32>,
    /// Délai accordé au serveur pour répondre (plus long quand le jeu vient de le lancer).
    connect_wait: f32,
    names: HashMap<u8, String>,
    /// Personnage de chaque joueur, d'après la liste du serveur.
    characters: HashMap<u8, u8>,
    sent: VecDeque<(u32, Instant)>,
    ping: f32,
    banner: Option<(String, f32)>,
    /// Visée au clic droit.
    ads: bool,
    /// Mise en rotation du minigun, de 0 à 1.
    spin: f32,
    /// Roquettes en vol : (identifiant, position, direction).
    rockets: Vec<(u32, Vec3, Vec3)>,
    /// Recul visuel de la caméra, qui retombe tout seul.
    view_kick: f32,
    /// Tremblement de caméra après une explosion.
    shake: f32,
    use_at: Option<f32>,
    lmb_prev: bool,
    pub world: World,
    world_dirty: bool,
    my_id: Option<u8>,
    me: Option<PlayerSnap>,
    pub full: bool,
    body: Body,
    prev_pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    was_alive: bool,
    inputs: VecDeque<InputCmd>,
    seq: u32,
    actions: VecDeque<(u32, Action)>,
    action_seq: u32,
    next_event: u32,
    remotes: HashMap<u8, Remote>,
    pub mode: Mode,
    mat: usize,
    edit: Option<EditState>,
    keys: HashSet<KeyCode>,
    pub lmb: bool,
    fire_cd: f32,
    build_cd: f32,
    hello_cd: f32,
    tracers: Vec<(Vec3, Vec3, f32)>,
    hit_flash: f32,
    sprint_t: f32,
    /// Grande carte affichée (touche Carte).
    pub map_open: bool,
    /// Inventaire affiché (touche Inventaire).
    pub inv_open: bool,
    /// Zones cliquables des écrans carte et inventaire, relevées à chaque image :
    /// cases de l'inventaire (rectangle, rang) et carte (rectangle, coin du monde, largeur en mètres).
    ui_slots: std::cell::RefCell<Vec<([f32; 4], usize)>>,
    ui_map: std::cell::Cell<Option<([f32; 4], f32, f32, f32)>>,
    /// Repère posé sur la carte (x, z).
    pub marker: Option<(f32, f32)>,
    /// Grande carte : grossissement (1 = toute l'île) et centre de la vue, en mètres.
    map_zoom: f32,
    map_center: (f32, f32),
    /// Glisser-déposer en cours sur la carte : position du curseur à l'appui, et s'il a bougé.
    map_drag: Option<(f32, f32, bool)>,
    feed: Vec<(String, f32)>,
    /// Emplacements des pièces dans le tampon du décor de la carte graphique.
    world_buf: WorldBuf,
    /// Apparence de chaque pièce lors de son dernier envoi : on ne renvoie que ce qui change.
    piece_sigs: HashMap<PieceKey, (u16, u8, u32, u8)>,
    clock: Instant,
    /// Instant de pose des pièces encore en construction.
    built: HashMap<PieceKey, f32>,
    anims: HashMap<u8, Anim>,
    fx: Fx,
    /// Chiffres de dégâts flottants : (position, dégâts, tête, temps restant).
    /// Chiffres de dégâts : (point, dégâts, tête, durée restante, bouclier).
    dmg_nums: Vec<(Vec3, i16, bool, f32, bool)>,
    last_aim: Vec3,
    died_at: Option<f32>,
    reload_at: Option<f32>,
    hurt: f32,
    /// Écartement du réticule après un tir.
    kick: f32,
    /// Décalage de la caméra autour du joueur (captures de démonstration).
    pub cam_orbit: f32,
    /// Visée au clic droit : la caméra se rapproche par-dessus l'épaule (0 à 1).
    ads_t: f32,
    /// Objet tenu et personnage imposés (captures de démonstration).
    pub demo_held: Option<u8>,
    /// Posture imposée pour les captures (1 accroupi, 2 glissade, 3 nage, 4 chute libre, 5 planeur, 6-7 escalade).
    pub demo_pose: u8,
    /// Vue aérienne de la carte, à cette hauteur (captures de démonstration).
    pub demo_aerial: Option<f32>,
    /// Position de la caméra lors du dernier calcul des maillages (île).
    meshed_at: Vec3,
    slow: String,
    /// Décor de l'île, par zones de 64 m : objets de chaque zone, finesse affichée
    /// (255 = pas encore dessinée) et zones à redessiner.
    prop_zones: Vec<Vec<u16>>,
    prop_lod: Vec<u8>,
    /// Dernier objet du décor frappé : (rang, points de vie, instant).
    prop_hit: Option<(u16, f32, f32)>,
    /// Relief : finesse affichée de chaque zone (255 = pas encore dessinée).
    land_lod: Vec<u8>,
    /// Bâtiments de l'île : chargé en détail (proche) ou remplacé par sa version lointaine,
    /// version lointaine affichée, et bâtiment de chaque cellule au sol.
    bld_near: Vec<bool>,
    bld_proxy: Vec<bool>,
    bld_of: HashMap<(i16, i16), u16>,
    pub demo_skin: Option<u8>,
    /// Échelle de rendu réduite automatiquement, à afficher près des FPS.
    pub shown_scale: Option<f32>,
}

impl Game {
    /// `auto` : se connecte tout de suite, sans passer par le menu principal.
    pub fn new(settings: Settings, auto: bool) -> Game {
        let mut game = Game {
            net: None,
            settings,
            screen: Screen::Main,
            settings_back: Screen::Main,
            mouse: Mouse::default(),
            requests: Vec::new(),
            cues: Vec::new(),
            strides: HashMap::new(),
            on_ground: true,
            focus: None,
            rebinding: None,
            settings_tab: 0,
            loot: HashMap::new(),
            opened: vec![false; 4],
            fires: Default::default(),
            fires_spent: Default::default(),
            want_br: false,
            match_phase: 2,
            match_at: 0.0,
            bus_from: Vec3::ZERO,
            bus_to: Vec3::X,
            menu_msg: String::new(),
            connect_at: None,
            connect_wait: 6.0,
            names: HashMap::new(),
            characters: HashMap::new(),
            sent: VecDeque::new(),
            ping: 0.0,
            banner: None,
            ads: false,
            spin: 0.0,
            rockets: Vec::new(),
            view_kick: 0.0,
            shake: 0.0,
            use_at: None,
            lmb_prev: false,
            world: World::new_map(),
            world_dirty: true,
            my_id: None,
            me: None,
            full: false,
            body: Body::default(),
            prev_pos: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            was_alive: false,
            inputs: VecDeque::new(),
            seq: 0,
            actions: VecDeque::new(),
            action_seq: 0,
            next_event: 1,
            remotes: HashMap::new(),
            mode: Mode::Weapon(PICKAXE),
            mat: 0,
            edit: None,
            keys: HashSet::new(),
            lmb: false,
            fire_cd: 0.0,
            build_cd: 0.0,
            hello_cd: 0.0,
            tracers: Vec::new(),
            hit_flash: 0.0,
            sprint_t: 0.0,
            map_open: false,
            inv_open: false,
            ui_slots: Default::default(),
            ui_map: Default::default(),
            marker: None,
            map_zoom: 1.0,
            map_center: (shared::terrain::ISLAND_SIZE * 0.5, shared::terrain::ISLAND_SIZE * 0.5),
            map_drag: None,
            feed: Vec::new(),
            world_buf: WorldBuf::default(),
            piece_sigs: HashMap::new(),
            clock: Instant::now(),
            built: HashMap::new(),
            anims: HashMap::new(),
            fx: Fx::default(),
            dmg_nums: Vec::new(),
            last_aim: Vec3::ZERO,
            died_at: None,
            reload_at: None,
            hurt: 0.0,
            kick: 0.0,
            cam_orbit: 0.0,
            ads_t: 0.0,
            demo_held: None,
            demo_pose: 0,
            demo_aerial: None,
            meshed_at: Vec3::splat(-1.0e6),
            slow: String::new(),
            prop_zones: Vec::new(),
            prop_lod: Vec::new(),
            prop_hit: None,
            land_lod: Vec::new(),
            bld_near: Vec::new(),
            bld_proxy: Vec::new(),
            bld_of: HashMap::new(),
            demo_skin: None,
            shown_scale: None,
        };
        // Hors partie, la carte est l'arène ; le serveur annonce la sienne à la connexion.
        shared::terrain::set_island(false);
        if auto {
            game.connect();
        }
        game
    }

    fn send(&self, msg: &ClientMsg) {
        if let Some(net) = &self.net {
            net.send(msg);
        }
    }

    fn connect(&mut self) {
        let mut addr = self.settings.server.trim().to_string();
        // Le serveur de Battle Royale écoute sur le port suivant celui du Build Fight.
        if self.want_br || std::env::var_os("BF_BR").is_some() {
            let (host, port) = match addr.rsplit_once(':') {
                Some((h, p)) => (h.to_string(), p.parse().unwrap_or(PORT)),
                None => (addr.clone(), PORT),
            };
            addr = format!("{host}:{}", port + 1);
        }
        if !addr.contains(':') {
            addr = format!("{addr}:{PORT}");
        }
        // Rien n'écoute à cette adresse locale : le jeu lance son propre serveur.
        let island = self.want_br || std::env::var_os("BF_BR").is_some();
        self.connect_wait = if crate::local_server::ensure(&addr, island) { 20.0 } else { 6.0 };
        match Net::connect(&addr) {
            Ok(net) => {
                self.net = Some(net);
                self.screen = Screen::Playing;
                // Le délai de connexion ne part qu'au premier message envoyé (le chargement
                // des modèles peut prendre plusieurs secondes avant le premier pas de jeu).
                self.connect_at = None;
                self.menu_msg.clear();
                self.focus = None;
                self.settings.save();
            }
            Err(_) => self.menu_msg = format!("Adresse de serveur invalide : {addr}"),
        }
    }

    /// Quitte la partie et revient au menu principal.
    fn disconnect(&mut self, msg: &str) {
        self.send(&ClientMsg::Bye);
        let settings = self.settings.clone();
        *self = Game::new(settings, false);
        self.menu_msg = msg.to_string();
    }

    /// Ferme les paramètres et revient d'où l'on venait.
    fn close_submenu(&mut self) {
        self.settings.save();
        self.open(self.settings_back);
    }

    fn open(&mut self, screen: Screen) {
        self.screen = screen;
        self.keys.clear();
        self.lmb = false;
        self.focus = None;
        self.rebinding = None;
    }

    /// La souris doit-elle être capturée pour viser ?
    /// La souris pilote la vue en jeu ; avec la carte ou l'inventaire ouvert, elle redevient
    /// un curseur libre.
    pub fn wants_grab(&self) -> bool {
        self.screen == Screen::Playing && !self.map_open && !self.inv_open
    }

    /// Fenêtre de l'île affichée par la grande carte : (coin ouest, coin nord, largeur en mètres).
    fn map_window(&self) -> (f32, f32, f32) {
        let island = shared::terrain::ISLAND_SIZE;
        let span = island / self.map_zoom.clamp(1.0, MAP_ZOOM_MAX);
        let half = span * 0.5;
        let c = |v: f32| v.clamp(half, island - half);
        (c(self.map_center.0) - half, c(self.map_center.1) - half, span)
    }

    /// Molette sur la grande carte : grossit ou réduit, le point sous le curseur restant en place.
    pub fn on_map_wheel(&mut self, by: f32) {
        let Some((r, wx0, wz0, span)) = self.ui_map.get() else { return };
        let (fx, fz) = (((self.mouse.x - r[0]) / r[2]).clamp(0.0, 1.0), ((self.mouse.y - r[1]) / r[3]).clamp(0.0, 1.0));
        let (px, pz) = (wx0 + fx * span, wz0 + fz * span);
        self.map_zoom = (self.map_zoom * 1.25f32.powf(by.clamp(-3.0, 3.0))).clamp(1.0, MAP_ZOOM_MAX);
        let span2 = shared::terrain::ISLAND_SIZE / self.map_zoom;
        self.map_center = (px - (fx - 0.5) * span2, pz - (fz - 0.5) * span2);
        let (x0, z0, sp) = self.map_window();
        self.map_center = (x0 + sp * 0.5, z0 + sp * 0.5);
    }

    /// Clic avec le curseur libre, carte ou inventaire ouvert. Inventaire : clic gauche pour
    /// prendre une case en main, clic droit pour lâcher son contenu. Carte : clic gauche
    /// pour poser un repère, clic droit pour l'enlever.
    pub fn on_ui_click(&mut self, right: bool) {
        let (mx, my) = (self.mouse.x, self.mouse.y);
        let inside = |r: [f32; 4]| mx >= r[0] && mx <= r[0] + r[2] && my >= r[1] && my <= r[1] + r[3];
        if self.inv_open {
            let hit = self.ui_slots.borrow().iter().find(|(r, _)| inside(*r)).map(|(_, i)| *i);
            if let Some(i) = hit {
                let Some(id) = self.slot_item(i) else { return };
                if !right {
                    self.set_mode(Mode::Weapon(id));
                    self.sound(Sfx::Click, None);
                } else if i > 0 {
                    self.act(Action::Drop(i as u8 - 1));
                }
            }
        } else if self.map_open {
            if right {
                self.marker = None;
            } else if let Some((r, wx0, wz0, span)) = self.ui_map.get().filter(|m| inside(m.0)) {
                self.marker = Some((wx0 + (mx - r[0]) / r[2] * span, wz0 + (my - r[1]) / r[3] * span));
                self.sound(Sfx::Click, None);
            }
        }
    }

    pub fn on_focus_lost(&mut self) {
        if self.screen == Screen::Playing && self.connected() {
            self.open(Screen::Pause);
        }
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        // Carte agrandie : en maintenant le bouton, on la fait glisser.
        if let (Some((sx, sy, moved)), Some((r, _, _, span))) = (self.map_drag, self.ui_map.get()) {
            if moved || (x - sx).hypot(y - sy) > 6.0 {
                self.map_center.0 -= (x - self.mouse.x) / r[2] * span;
                self.map_center.1 -= (y - self.mouse.y) / r[3] * span;
                let (x0, z0, sp) = self.map_window();
                self.map_center = (x0 + sp * 0.5, z0 + sp * 0.5);
                self.map_drag = Some((sx, sy, true));
            }
        }
        self.mouse.x = x;
        self.mouse.y = y;
    }

    pub fn on_mouse_left(&mut self, pressed: bool) {
        if self.screen == Screen::Playing && self.map_open {
            // Appui : début d'un glisser. Relâchement sans avoir bougé : c'est un clic (repère).
            self.lmb = false;
            if pressed {
                self.map_drag = Some((self.mouse.x, self.mouse.y, false));
            } else if let Some((_, _, moved)) = self.map_drag.take() {
                if !moved {
                    self.on_ui_click(false);
                }
            }
        } else if self.screen == Screen::Playing && self.inv_open {
            self.lmb = false;
            if pressed {
                self.on_ui_click(false);
            }
        } else if self.screen == Screen::Playing {
            self.lmb = pressed;
        } else {
            self.mouse.down = pressed;
            self.mouse.clicked |= pressed;
        }
    }

    /// Mouvement de souris en jeu : tourne la vue.
    pub fn look(&mut self, dx: f32, dy: f32) {
        if self.screen != Screen::Playing {
            return;
        }
        let k = 0.0022 * self.settings.sens * if self.scoped() { 0.25 } else if self.zoomed() { 0.65 } else { 1.0 };
        let dy = if self.settings.invert_y { -dy } else { dy };
        self.yaw -= dx * k;
        self.pitch = (self.pitch - dy * k).clamp(-1.5, 1.5);
    }

    fn name_of(&self, id: u8) -> String {
        self.names.get(&id).cloned().unwrap_or_else(|| format!("Joueur {}", id + 1))
    }

    /// Objet rangé dans une case de la barre : la case 0 est la pioche, les cinq
    /// autres sont l'inventaire (None si la case est vide).
    fn slot_item(&self, slot: usize) -> Option<u8> {
        if slot == 0 {
            return Some(PICKAXE);
        }
        self.me.map(|m| m.inv[slot - 1]).filter(|id| *id != 0)
    }

    /// À portée d'une borne d'effacement des constructions ?
    fn near_reset(&self) -> bool {
        let p = self.body.pos;
        reset_stations().iter().any(|(x, z)| Vec3::new(*x, p.y, *z).distance(p) <= RESET_RANGE)
    }

    /// Objet au sol le plus proche, à portée de ramassage.
    /// Porte la plus proche à portée de main : (mur, ouverte).
    fn near_door(&self) -> Option<(PieceKey, bool)> {
        let me = self.body.pos + Vec3::Y;
        self.world
            .pieces_near(self.body.pos, DOOR_RANGE)
            .into_iter()
            .filter_map(|key| {
                let p = self.world.pieces.get(&key)?;
                let (a, b) = shared::world::door_box(key, shared::world::door_tiles(key, p.edit)?);
                Some((key, p.open, ((a + b) * 0.5).distance(me)))
            })
            .filter(|d| d.2 <= DOOR_RANGE)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            // Un objet à ramasser plus proche que la porte passe avant elle ; plus loin (posé
            // derrière la porte fermée, par exemple), c'est la porte qui répond.
            .filter(|d| self.loot.values().all(|l| l.2.distance(self.body.pos) > PICKUP_RANGE || l.2.distance(me) > d.2))
            .map(|d| (d.0, d.1))
    }

    /// Feu de camp éteint à portée de main.
    fn near_fire(&self) -> Option<u16> {
        shared::props::campfire_near(&self.world.gone, self.body.pos, FIRE_RANGE).filter(|id| !self.fires.contains(id))
    }

    /// Coffre ou caisse fermé à portée de main.
    fn near_container(&self) -> Option<u8> {
        let p = self.body.pos;
        containers().iter().enumerate().find(|(i, c)| !self.opened[*i] && Vec3::new(c.0, p.y, c.1).distance(p) <= OPEN_RANGE).map(|(i, _)| i as u8)
    }

    fn nearest_loot(&self) -> Option<(u32, u8)> {
        let pos = self.body.pos;
        self.loot
            .iter()
            .map(|(id, l)| (*id, l.0, l.2.distance(pos)))
            .filter(|l| l.2 <= PICKUP_RANGE)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|l| (l.0, l.1))
    }

    fn key_label(&self, b: Bind) -> String {
        self.settings.label(self.settings.key(b))
    }

    pub fn connected(&self) -> bool {
        self.my_id.is_some()
    }

    fn now(&self) -> f32 {
        self.clock.elapsed().as_secs_f32()
    }

    fn alive(&self) -> bool {
        self.me.is_some_and(|m| m.alive)
    }

    pub fn quit(&self) {
        self.send(&ClientMsg::Bye);
    }

    fn act(&mut self, a: Action) {
        self.action_seq += 1;
        self.actions.push_back((self.action_seq, a));
    }

    // ----------------------------------------------------------------- entrées

    pub fn on_key(&mut self, code: KeyCode, pressed: bool, text: Option<&str>) {
        if let (true, Some(t)) = (pressed, text) {
            self.settings.learn(code, t);
        }
        if self.screen != Screen::Playing {
            if pressed {
                self.menu_key(code, text);
            }
            return;
        }
        if !pressed {
            self.keys.remove(&code);
            return;
        }
        if !self.keys.insert(code) {
            return; // répétition automatique
        }
        if code == KeyCode::Escape && (self.map_open || self.inv_open) {
            (self.map_open, self.inv_open) = (false, false);
            return;
        }
        if code == KeyCode::Escape {
            if self.edit.take().is_some() {
                self.world_dirty = true;
            } else if self.connected() {
                self.open(Screen::Pause);
            } else {
                self.disconnect("");
            }
            return;
        }
        match self.settings.bind_of(code) {
            Some(Bind::Wall) => self.set_mode(Mode::Build(0)),
            Some(Bind::Floor) => self.set_mode(Mode::Build(1)),
            Some(Bind::Ramp) => self.set_mode(Mode::Build(2)),
            Some(Bind::Cone) => self.set_mode(Mode::Build(3)),
            Some(b) if SLOT_BINDS.contains(&b) => {
                let i = SLOT_BINDS.iter().position(|x| *x == b).unwrap();
                // Une case vide ne se sélectionne pas.
                if let Some(id) = self.slot_item(i) {
                    self.set_mode(Mode::Weapon(id));
                }
            }
            // Carte (avec les scores) et inventaire : un seul des deux à la fois.
            Some(Bind::Map) => {
                (self.map_open, self.inv_open) = (!self.map_open, false);
                self.lmb = false;
                // La carte s'ouvre toujours sur l'île entière.
                (self.map_zoom, self.map_drag) = (1.0, None);
            }
            Some(Bind::Scores) => {
                (self.inv_open, self.map_open) = (!self.inv_open, false);
                self.lmb = false;
            }
            Some(Bind::Pickup) => {
                if let Some((key, _)) = self.near_door() {
                    self.act(Action::Door(key));
                } else if let Some((id, _)) = self.nearest_loot() {
                    self.act(Action::Pickup(id));
                    self.sound(Sfx::Pickup, None);
                } else if let Some(id) = self.near_container() {
                    self.act(Action::Open(id));
                } else if let Some((key, _)) = self.near_door() {
                    self.act(Action::Door(key));
                } else if let Some(id) = self.near_fire() {
                    self.act(Action::Light(id));
                } else if self.near_reset() {
                    self.act(Action::ResetBuilds);
                }
            }
            Some(Bind::Drop) => {
                if let (Mode::Weapon(w), Some(me)) = (self.mode, self.me) {
                    if let Some(slot) = me.inv.iter().position(|x| *x == w && w != PICKAXE) {
                        self.act(Action::Drop(slot as u8));
                    }
                }
            }
            Some(Bind::Edit) => self.toggle_edit(),
            Some(Bind::Reload) => {
                if self.edit.is_none() {
                    self.act(Action::Reload);
                }
            }
            _ => {}
        }
    }

    fn menu_key(&mut self, code: KeyCode, text: Option<&str>) {
        // Réassignation d'une touche.
        if let Some(i) = self.rebinding {
            if code != KeyCode::Escape && Settings::can_bind(code) {
                // La touche était déjà prise : les deux actions échangent leurs touches.
                if let Some(j) = self.settings.keys.iter().position(|k| *k == code) {
                    self.settings.keys[j] = self.settings.keys[i];
                }
                self.settings.keys[i] = code;
                self.settings.save();
            }
            self.rebinding = None;
            return;
        }
        // Saisie dans un champ de texte.
        if let Some(f) = self.focus {
            let (field, max) = if f == 0 { (&mut self.settings.name, 16) } else { (&mut self.settings.server, 40) };
            match code {
                KeyCode::Backspace => {
                    field.pop();
                }
                KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape => self.focus = None,
                KeyCode::Tab => self.focus = Some(1 - f),
                _ => {
                    for c in text.unwrap_or("").chars() {
                        if !c.is_control() && c != '=' && field.chars().count() < max {
                            field.push(c);
                        }
                    }
                }
            }
            return;
        }
        match (code, self.screen) {
            (KeyCode::Escape, Screen::Settings) => self.close_submenu(),
            (KeyCode::Escape, Screen::Pause) => self.open(Screen::Playing),
            (KeyCode::Enter, Screen::Main) => self.connect(),
            _ => {}
        }
    }

    fn sound(&mut self, sfx: Sfx, at: Option<Vec3>) {
        if self.cues.len() < 64 {
            self.cues.push((sfx, at));
        }
    }

    fn set_mode(&mut self, mode: Mode) {
        if mode != self.mode {
            self.sound(Sfx::Swap, None);
        }
        self.edit = None;
        self.world_dirty = true;
        self.mode = mode;
        self.ads = false;
        self.spin = 0.0;
        if let Mode::Weapon(w) = mode {
            self.act(Action::Weapon(w));
            self.fire_cd = self.fire_cd.max(0.15);
        }
    }

    /// Clic droit : réinitialise l'édition en cours, sinon change de matériau.
    /// Clic droit : réinitialise l'édition, change de matériau en construction,
    /// ou vise avec une arme à feu (tant que le bouton est tenu).
    pub fn on_rmb(&mut self, pressed: bool) {
        if !pressed {
            self.ads = false;
            return;
        }
        if let Some(e) = &mut self.edit {
            e.mask = 0;
            e.path.clear();
            e.valid = true;
            // « Confirmer au relâchement » : la remise à zéro est validée tout de suite.
            if self.settings.edit_on_release {
                self.confirm_edit();
            }
        } else if let Mode::Weapon(w) = self.mode {
            self.ads = (RIFLE..=LAST_GUN).contains(&w);
        } else {
            self.cycle_material(1);
        }
    }

    /// Molette : matériau en construction, objet tenu sinon.
    pub fn on_wheel(&mut self, by: i32) {
        match self.mode {
            Mode::Weapon(w) if self.edit.is_none() => {
                // On saute les cases vides.
                let cur = (0..6).position(|i| self.slot_item(i) == Some(w)).unwrap_or(0) as i32;
                for step in 1..=6 {
                    let next = (cur + by * step).rem_euclid(6) as usize;
                    if let Some(id) = self.slot_item(next) {
                        self.set_mode(Mode::Weapon(id));
                        break;
                    }
                }
            }
            _ => self.cycle_material(by),
        }
    }

    /// Dans la lunette du sniper : vue à la première personne, fort grossissement.
    fn scoped(&self) -> bool {
        self.zoomed() && self.mode == Mode::Weapon(SNIPER) && self.alive()
    }

    fn ads_style(&self) -> character::AdsStyle {
        character::ads_style(match self.mode {
            Mode::Weapon(w) => w,
            _ => RIFLE,
        })
    }

    /// Hauteur actuelle de la ligne de visée au-dessus des yeux (envoyée avec chaque tir).
    fn aim_lift(&self) -> f32 {
        let k = self.ads_t * self.ads_t * (3.0 - 2.0 * self.ads_t);
        self.ads_style().lift * k
    }

    fn zoomed(&self) -> bool {
        self.ads && self.edit.is_none() && matches!(self.mode, Mode::Weapon(w) if (RIFLE..=LAST_GUN).contains(&w))
    }

    pub fn cycle_material(&mut self, by: i32) {
        self.mat = (self.mat as i32 + by).rem_euclid(3) as usize;
    }

    // ------------------------------------------------------------------ caméra

    /// Caméra à la troisième personne, rapprochée si un obstacle la gêne.
    /// Renvoie (position, direction du regard, point de pivot aux yeux du joueur).
    fn camera(&self, pos: Vec3) -> (Vec3, Vec3, Vec3) {
        let fwd = look_dir(self.yaw + self.cam_orbit, self.pitch);
        let pivot = pos + Vec3::Y * EYE;
        // La caméra regarde le long de la ligne de visée de l'arme, au-dessus de l'épaule
        // droite : le viseur de l'arme est donc sur le réticule, que l'on vise ou non.
        // En visée (clic droit), elle se rapproche simplement sur cette même ligne.
        let k = self.ads_t * self.ads_t * (3.0 - 2.0 * self.ads_t);
        // Chaque arme a sa façon de viser : distance et hauteur de la caméra.
        let style = self.ads_style();
        let (mut side, mut up, mut back) = (character::AIM_SIDE, character::AIM_UP + style.lift * k, 3.35 + 0.55 * self.sprint_t + (style.back - 3.35 - 0.55 * self.sprint_t) * k);
        // À bord du véhicule volant : vue large, de l'arrière.
        if self.me.is_some_and(|m| m.bus) {
            (side, up, back) = (0.0, 5.0, 22.0);
        }
        let offset = right_h(self.yaw + self.cam_orbit) * side + Vec3::Y * up - fwd * back;
        let len = offset.length();
        let dir = offset / len;
        let mut t = len;
        if let Some(h) = raycast_world(&self.world, pivot, dir, len + 0.3) {
            t = t.min(h.t - 0.3);
        }
        // La caméra a une épaisseur : quatre rayons autour du premier l'empêchent de se
        // loger dans un linteau ou un montant en passant par une porte ou une fenêtre.
        let side = dir.cross(Vec3::Y).normalize_or(Vec3::X);
        for off in [Vec3::Y * 0.30, Vec3::Y * -0.22, side * 0.26, side * -0.26] {
            let to = dir * len + off;
            let (l2, d2) = (to.length(), to.normalize_or(dir));
            if let Some(h) = raycast_world(&self.world, pivot, d2, l2 + 0.15) {
                t = t.min(h.t - 0.3);
            }
        }
        if let Some(g) = ray_ground(pivot, dir) {
            t = t.min(g - 0.25);
        }
        (pivot + dir * t.max(0.2), fwd, pivot)
    }

    /// Origine du rayon de visée : sur l'axe de la caméra, à hauteur du joueur,
    /// pour ne pas viser ce qui se trouve entre la caméra et lui.
    fn aim_ray(&self) -> (Vec3, Vec3, Vec3) {
        let (cam, fwd, pivot) = self.camera(self.body.pos);
        let t0 = (pivot - cam).dot(fwd).max(0.0);
        (cam + fwd * t0, fwd, pivot)
    }

    // ------------------------------------------------------------ construction

    fn standing_ramp(&self) -> Option<(PieceKey, u8)> {
        if !self.body.grounded {
            return None;
        }
        let p = self.body.pos;
        let lvl = ((p.y - 0.4) / LEVEL).floor().max(0.0) as i32;
        let key = PieceKey::new(Slot::Ramp, (p.x / CELL).floor() as i32, lvl, (p.z / CELL).floor() as i32);
        self.world.pieces.get(&key).map(|r| (key, r.rot))
    }

    /// Emplacement visé pour la pièce `kind`, et sa rotation.
    fn build_target(&self, kind: u8) -> (PieceKey, u8) {
        let pos = self.body.pos;
        let dir = look_dir(self.yaw, self.pitch);
        let hd = forward_h(self.yaw);
        let eye_y = pos.y + EYE;
        let cell = |v: f32| (v / CELL).floor() as i32;
        let level = |y: f32| (y / LEVEL).floor() as i32;
        let x_major = hd.x.abs() > hd.z.abs();
        let rot = match (x_major, hd.x > 0.0, hd.z > 0.0) {
            (true, true, _) => 0,
            (true, false, _) => 2,
            (false, _, true) => 1,
            _ => 3,
        };
        match kind {
            0 => {
                // Mur : la prochaine ligne de grille devant soi, à l'étage visé.
                let lvl = level(eye_y + dir.y * 4.5).max(0);
                if x_major {
                    let x = ((pos.x + hd.x.signum() * 2.0) / CELL).round() as i32;
                    (PieceKey::new(Slot::WallX, x, lvl, cell(pos.z + hd.z)), 0)
                } else {
                    let z = ((pos.z + hd.z.signum() * 2.0) / CELL).round() as i32;
                    (PieceKey::new(Slot::WallZ, cell(pos.x + hd.x), lvl, z), 0)
                }
            }
            1 => {
                let lvl = (((eye_y + dir.y * 3.0) / LEVEL).round() as i32).max(1);
                (PieceKey::new(Slot::Floor, cell(pos.x + dir.x * 2.5), lvl, cell(pos.z + dir.z * 2.5)), 0)
            }
            2 => {
                let mut q = pos + hd * 2.5;
                let mut lvl = level(pos.y + 0.5).max(0);
                if let Some((rk, rrot)) = self.standing_ramp() {
                    if cell(q.x) == rk.x as i32 && cell(q.z) == rk.z as i32 {
                        q = pos + hd * (2.5 + CELL);
                    }
                    // En montant une rampe, la suivante se pose un étage plus haut.
                    let along = hd.dot(ramp_dir(rrot));
                    lvl = rk.y as i32 + if along > 0.5 { 1 } else { 0 };
                }
                (PieceKey::new(Slot::Ramp, cell(q.x), lvl, cell(q.z)), rot)
            }
            _ => {
                let lvl = level(eye_y + dir.y * 4.5).max(0);
                (PieceKey::new(Slot::Cone, cell(pos.x + dir.x * 2.5), lvl, cell(pos.z + dir.z * 2.5)), 0)
            }
        }
    }

    fn can_build(&self, key: PieceKey) -> bool {
        self.me.is_some_and(|m| m.mats[self.mat] >= BUILD_COST)
            && key.center().distance(self.body.pos) <= BUILD_RANGE
            && self.world.can_place(key)
    }

    // ----------------------------------------------------------------- édition

    fn toggle_edit(&mut self) {
        if self.edit.is_some() {
            self.confirm_edit();
            return;
        }
        if !self.alive() {
            return;
        }
        let (o, d, _) = self.aim_ray();
        let Some(hit) = raycast_world(&self.world, o, d, EDIT_RANGE) else { return };
        let Some(p) = self.world.pieces.get(&hit.key) else { return };
        if p.perm || p.skin != 0 || hit.key.center().distance(self.body.pos) > EDIT_RANGE {
            return;
        }
        if self.settings.simple_edit && hit.key.is_box() {
            // Édition simple : la case visée est retirée d'un seul appui (porte si l'on vise
            // le bas du milieu d'un mur) ; viser une case déjà retirée remet la pièce entière.
            let (key, old, rot) = (hit.key, p.edit, p.rot);
            let Some((_, tile, _)) = ray_piece(o, d, key, rot, 0) else { return };
            let bit = 1u16 << tile;
            let wall = key.slot != Slot::Floor;
            let mask = if old & bit != 0 {
                0
            } else if wall && tile == 1 {
                old | 0b000_010_010
            } else {
                old | bit
            };
            if mask != old && valid_edit(key, mask) {
                if let Some(p) = self.world.pieces.get_mut(&key) {
                    p.edit = mask;
                }
                self.act(Action::Edit { key, edit: mask, rot });
                self.world_dirty = true;
                self.sound(Sfx::EditConfirm, None);
            }
            return;
        }
        self.edit = Some(EditState { key: hit.key, mask: p.edit, rot: p.rot, paint: None, path: Vec::new(), valid: true });
        self.world_dirty = true;
    }

    fn confirm_edit(&mut self) {
        // Une forme invalide ne se valide pas : on reste en édition.
        if self.edit.as_ref().is_some_and(|e| !e.valid) {
            return;
        }
        let Some(e) = self.edit.take() else { return };
        self.world_dirty = true;
        if let Some(p) = self.world.pieces.get_mut(&e.key) {
            p.edit = e.mask;
            p.rot = e.rot;
            self.act(Action::Edit { key: e.key, edit: e.mask, rot: e.rot });
            self.sound(Sfx::EditConfirm, None);
        }
    }

    fn edit_hover(&self) -> Option<u8> {
        let e = self.edit.as_ref()?;
        let p = self.world.pieces.get(&e.key)?;
        let (o, d, _) = self.aim_ray();
        if !e.key.is_box() {
            // Escalier et cône : la grille est à plat, à la base de la pièce.
            let base = e.key.origin();
            if d.y.abs() < 1e-4 {
                return None;
            }
            let t = (base.y + 0.10 - o.y) / d.y;
            let hit = o + d * t;
            let inside = hit.x >= base.x && hit.x <= base.x + CELL && hit.z >= base.z && hit.z <= base.z + CELL;
            return (t > 0.0 && inside).then(|| e.key.tile_at(hit));
        }
        ray_piece(o, d, e.key, p.rot, 0).map(|(_, tile, _)| tile)
    }

    // ---------------------------------------------------------------- simulation

    /// Un pas de jeu à 60 Hz.
    pub fn tick(&mut self) {
        if self.net.is_none() {
            return;
        }
        self.net_recv();
        if self.full {
            self.disconnect("Serveur complet");
            return;
        }
        if self.my_id.is_none() {
            self.hello_cd -= DT;
            if self.hello_cd <= 0.0 {
                self.send(&ClientMsg::Hello { name: self.settings.name.clone(), character: self.settings.character });
                self.hello_cd = 0.5;
                if self.connect_at.is_none() {
                    self.connect_at = Some(self.now());
                }
            }
            if self.connect_at.is_some_and(|t| self.now() - t > self.connect_wait) {
                self.disconnect("Serveur injoignable. Est-il lancé ?");
            }
            return;
        }
        if let Some(b) = &mut self.banner {
            b.1 -= DT;
        }
        let alive = self.alive();
        // Dans un menu, le personnage ne reçoit plus d'entrées.
        let playing = self.screen == Screen::Playing;
        let st = &self.settings;
        let k = |b: Bind| (playing && self.keys.contains(&st.key(b))) as i8;
        self.seq += 1;
        let cmd = InputCmd {
            seq: self.seq,
            mx: k(Bind::Right) - k(Bind::Left),
            mz: k(Bind::Forward) - k(Bind::Back),
            jump: k(Bind::Jump) == 1,
            sprint: k(Bind::Sprint) == 1,
            crouch: k(Bind::Crouch) == 1,
            ads: self.zoomed(),
            yaw: self.yaw,
            pitch: self.pitch,
        };
        self.prev_pos = self.body.pos;
        if alive {
            if !self.me.is_some_and(|m| m.bus) {
                step(&mut self.body, &cmd, &self.world, DT);
            }
        }
        self.inputs.push_back(cmd);
        while self.inputs.len() > 180 {
            self.inputs.pop_front();
        }

        self.fire_cd -= DT;
        self.build_cd -= DT;
        self.hit_flash -= DT;
        self.hurt -= DT;
        self.kick *= 0.86;
        self.view_kick *= 0.82;
        self.shake *= 0.88;
        // Roquettes : même trajectoire que sur le serveur, avec une traînée de fumée.
        for r in &mut self.rockets {
            r.1 += r.2 * ROCKET_SPEED * DT;
        }
        let trail: Vec<Vec3> = self.rockets.iter().map(|r| r.1 - r.2 * 0.5).collect();
        for p in trail {
            self.fx.smoke(p);
        }
        let minigun = playing && self.lmb && self.mode == Mode::Weapon(MINIGUN) && self.edit.is_none();
        self.spin = (self.spin + if minigun { DT / WEAPONS[MINIGUN as usize].spin } else { -DT * 2.5 }).clamp(0.0, 1.0);
        for d in &mut self.dmg_nums {
            d.3 -= DT;
        }
        self.dmg_nums.retain(|d| d.3 > 0.0);
        for t in &mut self.tracers {
            t.2 -= DT;
        }
        self.tracers.retain(|t| t.2 > 0.0);
        for f in &mut self.feed {
            f.1 -= DT;
        }
        self.feed.retain(|f| f.1 > 0.0);
        self.world.tick_build(DT);

        if alive && playing {
            self.update_actions();
        } else if alive {
            self.lmb = false;
        } else {
            self.edit = None;
        }

        let inputs: Vec<InputCmd> = self.inputs.iter().rev().take(3).rev().copied().collect();
        let actions: Vec<(u32, Action)> = self.actions.iter().take(16).cloned().collect();
        self.sent.push_back((self.seq, Instant::now()));
        while self.sent.len() > 240 {
            self.sent.pop_front();
        }
        self.send(&ClientMsg::Tick { inputs, actions, ack_event: self.next_event - 1 });
    }

    fn update_actions(&mut self) {
        if self.edit.is_some() {
            let hover = self.edit_hover();
            let gone = self.edit.as_ref().is_some_and(|e| {
                !self.world.pieces.contains_key(&e.key) || e.key.center().distance(self.body.pos) > EDIT_RANGE + 2.0
            });
            if gone {
                self.edit = None;
                self.world_dirty = true;
                return;
            }
            let lmb = self.lmb;
            let on_release = self.settings.edit_on_release;
            let e = self.edit.as_mut().unwrap();
            if !lmb {
                // Clic relâché après avoir choisi des cases : l'édition est validée d'office.
                let painted = e.paint.take().is_some();
                if painted && on_release && e.valid {
                    self.confirm_edit();
                    return;
                }
                let e = self.edit.as_mut().unwrap();
                e.paint = None;
            } else if let Some(tile) = hover {
                if e.key.slot == Slot::Ramp {
                    // Rampe : on trace un chemin, case par case.
                    if e.paint.is_none() {
                        e.paint = Some(true);
                        e.path.clear();
                    }
                    if e.path.last() != Some(&tile) {
                        e.path.push(tile);
                        self.cues.push((Sfx::EditTile, None));
                    }
                    if e.path.len() >= 2 {
                        match classify_ramp_path(&e.path) {
                            Some((rot, shape)) => {
                                e.rot = rot;
                                e.mask = shape;
                                e.valid = true;
                            }
                            None => e.valid = false,
                        }
                    }
                } else {
                    let bit = 1u16 << tile;
                    let remove = *e.paint.get_or_insert(e.mask & bit == 0);
                    let before = e.mask;
                    if remove {
                        e.mask |= bit;
                    } else {
                        e.mask &= !bit;
                    }
                    e.valid = valid_edit(e.key, e.mask);
                    if e.mask != before {
                        self.cues.push((Sfx::EditTile, None));
                    }
                }
            }
            return;
        }
        let pressed = self.lmb && !self.lmb_prev;
        self.lmb_prev = self.lmb;
        // Objet de soin : on l'utilise tant que le clic est tenu.
        if let (Mode::Weapon(w @ FIRST_ITEM..), Some(me)) = (self.mode, self.me) {
            let i = (w - FIRST_ITEM) as usize;
            let st = &ITEMS[i];
            let useful = (st.hp > 0 && me.hp < st.cap) || (st.shield > 0 && me.shield < st.cap);
            if pressed && !me.using && me.items[i] > 0 && useful {
                self.act(Action::Use(i as u8));
            } else if !self.lmb && me.using {
                self.act(Action::StopUse);
            }
            return;
        }
        if !self.lmb {
            return;
        }
        match self.mode {
            Mode::Build(kind) => {
                // Sans construction turbo, il faut un clic par pièce.
                if self.build_cd > 0.0 || (!pressed && !self.settings.turbo_build) {
                    return;
                }
                // Matériau épuisé : on passe au suivant qui reste.
                if let (true, Some(me)) = (self.settings.auto_material, self.me) {
                    if me.mats[self.mat] < BUILD_COST {
                        if let Some(next) = (1..3).map(|k| (self.mat + k) % 3).find(|m| me.mats[*m] >= BUILD_COST) {
                            self.mat = next;
                        }
                    }
                }
                let (key, rot) = self.build_target(kind);
                if self.can_build(key) {
                    let mat = Material::ALL[self.mat];
                    // Pose immédiate en local ; le serveur confirme ou corrige.
                    self.world.pieces.insert(key, Piece::new(key, mat, rot));
                    self.built.insert(key, self.now());
                    self.fx.puff(key.center(), 1.0, [0.75, 0.88, 1.0]);
                    self.world_dirty = true;
                    self.act(Action::Place { key, mat, rot });
                    self.build_cd = 0.06;
                    self.sound(place_sound(mat), Some(key.center()));
                }
            }
            Mode::Weapon(w) => {
                let Some(me) = self.me else { return };
                if w != PICKAXE && !me.inv.contains(&w) {
                    return;
                }
                let stats = &WEAPONS[w as usize];
                // Chargeur et réserve vides : un clic à sec.
                if pressed && stats.mag > 0 && w != PICKAXE && me.ammo[w as usize - 1] == 0 && me.reserve[ammo_type(w)] == 0 {
                    self.sound(Sfx::Empty, None);
                }
                if self.fire_cd > 0.0 || me.reloading || (stats.mag > 0 && me.ammo[w as usize - 1] == 0) {
                    return;
                }
                // Le minigun ne tire qu'une fois lancé.
                if stats.spin > 0.0 && self.spin < 1.0 {
                    return;
                }
                let (o, d, pivot) = self.aim_ray();
                let mut best = 300.0f32;
                if let Some(h) = raycast_world(&self.world, o, d, best) {
                    best = h.t;
                }
                if let Some(g) = ray_ground(o, d) {
                    best = best.min(g);
                }
                for r in self.remotes.values().filter(|r| r.snap.alive) {
                    if let Some((t, _)) = ray_player(o, d, r.pos()) {
                        best = best.min(t);
                    }
                }
                // Le tir part de la ligne de visée de la caméra, dans sa direction exacte.
                let target = o + d * best;
                let _ = pivot;
                let dir = d;
                self.last_aim = target;
                self.act(Action::Fire { dir, weapon: w, ads: self.zoomed(), lift: self.aim_lift() });
                self.fire_cd = stats.interval;
                let (kick, view) = match w {
                    SHOTGUN => (1.7, 0.035),
                    SNIPER => (2.0, 0.06),
                    ROCKET => (1.8, 0.05),
                    SMG | MINIGUN => (0.7, 0.006),
                    PISTOL => (1.0, 0.014),
                    PICKAXE => (0.6, 0.0),
                    _ => (1.0, 0.010),
                };
                self.kick = (self.kick + kick).min(2.2);
                self.view_kick += view;
                if let Some(id) = self.my_id {
                    self.anims.entry(id).or_default().shoot(w);
                }
            }
        }
    }

    // ------------------------------------------------------------------ réseau

    fn net_recv(&mut self) {
        while let Some(msg) = self.net.as_ref().and_then(|n| n.recv()) {
            match msg {
                ServerMsg::Full => self.full = true,
                ServerMsg::State { your_id, ack_input, ack_action, players, events } => {
                    self.my_id = Some(your_id);
                    // Ping : temps entre l'envoi d'une entrée et son accusé de réception.
                    while self.sent.front().is_some_and(|(seq, _)| *seq <= ack_input) {
                        let (seq, at) = self.sent.pop_front().unwrap();
                        if seq == ack_input {
                            let ms = at.elapsed().as_secs_f32() * 1000.0;
                            self.ping = if self.ping == 0.0 { ms } else { self.ping + (ms - self.ping) * 0.1 };
                        }
                    }
                    while self.actions.front().is_some_and(|(id, _)| *id <= ack_action) {
                        self.actions.pop_front();
                    }
                    for (id, ev) in events {
                        if id == self.next_event {
                            self.next_event += 1;
                            self.on_event(ev);
                        }
                    }
                    self.remotes.retain(|id, _| players.iter().any(|p| p.id == *id));
                    for p in players {
                        if p.id == your_id {
                            self.reconcile(p, ack_input);
                        } else {
                            let now = Instant::now();
                            self.remotes
                                .entry(p.id)
                                .and_modify(|r| {
                                    r.from = r.pos();
                                    r.to = p.pos;
                                    r.at = now;
                                    r.snap = p;
                                })
                                .or_insert(Remote { snap: p, from: p.pos, to: p.pos, at: now });
                        }
                    }
                }
            }
        }
    }

    /// Recale le joueur local sur l'état du serveur, puis rejoue les entrées non acquittées.
    fn reconcile(&mut self, snap: PlayerSnap, ack_input: u32) {
        let now = self.now();
        // L'objet tenu a été lâché, consommé ou perdu : retour à la pioche.
        if let Mode::Weapon(w) = self.mode {
            if w != PICKAXE && !snap.inv.contains(&w) && self.me.is_some_and(|p| p.inv.contains(&w)) {
                self.mode = Mode::Weapon(PICKAXE);
                self.ads = false;
            }
        }
        if snap.using && self.me.is_none_or(|p| !p.using) {
            self.use_at = Some(now);
        }
        if !snap.using {
            self.use_at = None;
        }
        if let Some(prev) = self.me {
            if snap.hp + snap.shield < prev.hp + prev.shield {
                self.hurt = 0.4;
                self.sound(Sfx::Hurt, None);
            }
            if snap.reloading && !prev.reloading {
                self.reload_at = Some(now);
                let sfx = match snap.weapon {
                    PISTOL => Sfx::ReloadPistol,
                    SHOTGUN | ROCKET => Sfx::ReloadShotgun,
                    _ => Sfx::Reload,
                };
                self.sound(sfx, None);
            }
            if prev.using && !snap.using && snap.hp + snap.shield > prev.hp + prev.shield {
                self.sound(Sfx::Heal, None);
            }
            if !snap.alive && prev.alive {
                self.died_at = Some(now);
            }
        }
        if !snap.reloading {
            self.reload_at = None;
        }
        self.me = Some(snap);
        if snap.alive && !self.was_alive {
            self.yaw = spawn_point(snap.id as usize).2;
            self.pitch = 0.0;
            self.prev_pos = snap.pos;
        }
        self.was_alive = snap.alive;
        while self.inputs.front().is_some_and(|i| i.seq <= ack_input) {
            self.inputs.pop_front();
        }
        self.body = Body { pos: snap.pos, vel: snap.vel, grounded: snap.grounded, air: snap.air, crouch: snap.crouch, slide: snap.slide, climb: snap.climb, climb_to: snap.climb_to, spent: snap.spent, tired: snap.tired };
        // À bord du véhicule volant, c'est le serveur qui nous déplace.
        if snap.alive && !snap.bus {
            for inp in &self.inputs {
                step(&mut self.body, inp, &self.world, DT);
            }
        }
    }

    fn player_pos(&self, id: u8) -> Option<(Vec3, f32, f32)> {
        if Some(id) == self.my_id {
            Some((self.body.pos, self.yaw, self.pitch))
        } else {
            self.remotes.get(&id).map(|r| (r.pos(), r.snap.yaw, r.snap.pitch))
        }
    }

    fn on_event(&mut self, ev: Event) {
        let now = self.now();
        match ev {
            Event::PiecePlaced(p) => {
                if self.world.pieces.insert(p.key, p).is_none() {
                    self.fx.puff(p.key.center(), 1.0, [0.75, 0.88, 1.0]);
                    self.sound(place_sound(p.mat), Some(p.key.center()));
                }
                // Pièce déjà en cours de construction (arrivée tardive) : on recale son avancement.
                let progress = ((p.hp - p.mat.start_hp()) / (p.mat.max_hp() - p.mat.start_hp())).clamp(0.0, 1.0);
                let start = if p.building { now - progress * p.mat.build_time() } else { -1.0e4 };
                self.built.entry(p.key).or_insert(start);
                self.world_dirty = true;
            }
            Event::PieceEdited { key, edit, rot } => {
                let mut changed = false;
                if let Some(p) = self.world.pieces.get_mut(&key) {
                    // Notre propre édition est déjà appliquée (et son son déjà joué).
                    changed = p.edit != edit || p.rot != rot;
                    if changed {
                        p.open = false;
                    }
                    p.edit = edit;
                    p.rot = rot;
                    self.world_dirty = true;
                }
                if changed {
                    self.sound(Sfx::EditConfirm, Some(key.center()));
                }
            }
            Event::PieceHp { key, hp } => {
                if let Some(p) = self.world.pieces.get_mut(&key) {
                    p.hp = hp;
                    self.world_dirty = true;
                }
            }
            Event::PropHp { id, hp } => {
                if let Some(p) = shared::props::props().get(id as usize) {
                    let col = mesh::material_color(p.mat());
                    self.fx.burst(p.center(), Vec3::splat(0.5), col, 6);
                    self.sound(Sfx::PickHit, Some(p.center()));
                    if p.pos.distance(self.body.pos) < 7.0 {
                        self.prop_hit = Some((id, hp, now));
                    }
                }
            }
            Event::PropGone { id } => {
                if self.world.gone.insert(id) {
                    if let Some(p) = shared::props::props().get(id as usize) {
                        let (a, b) = p.shapes()[0].unwrap_or((p.pos, p.pos + Vec3::Y));
                        self.fx.burst((a + b) * 0.5, (b - a) * 0.5, mesh::material_color(p.mat()), 22);
                        self.sound(Sfx::Break, Some(p.center()));
                        self.zone_dirty(p.pos);
                    }
                }
                self.fires.remove(&id);
                if self.prop_hit.is_some_and(|h| h.0 == id) {
                    self.prop_hit = None;
                }
            }
            Event::PropsGone(ids) => {
                for id in ids {
                    self.world.gone.insert(id);
                    if let Some(p) = shared::props::props().get(id as usize) {
                        self.zone_dirty(p.pos);
                    }
                }
            }
            Event::PieceRemoved { key } => {
                if let Some(p) = self.world.pieces.remove(&key) {
                    let (a, b) = key.aabb();
                    self.fx.burst(key.center(), (b - a) * 0.45, mesh::material_color(p.mat), 16);
                    self.sound(Sfx::Break, Some(key.center()));
                }
                self.built.remove(&key);
                self.world_dirty = true;
            }
            Event::Shot { shooter, to, weapon } => {
                let Some((pos, yaw, pitch)) = self.player_pos(shooter) else { return };
                if Some(shooter) != self.my_id {
                    self.anims.entry(shooter).or_default().shoot(weapon);
                }
                if weapon == 0 {
                    self.sound(Sfx::Swing, Some(pos + Vec3::Y * 1.2));
                    if to.distance(pos + Vec3::Y * EYE) < WEAPONS[0].range - 0.05 {
                        self.fx.impact(to);
                        self.sound(Sfx::PickHit, Some(to));
                    }
                    return;
                }
                // Le trait part de la vraie bouche du canon, pointé sur le point touché.
                let anim = self.anims.get(&shooter).copied().unwrap_or_default();
                let _ = pitch;
                let muzzle = character::muzzle(pos, yaw, Held::from_weapon(weapon), &anim, to);
                self.tracers.push((muzzle, to, 0.07));
                self.fx.muzzle_flash(muzzle);
                let aim_dir = (to - muzzle).normalize_or(Vec3::Z);
                self.fx.casing(muzzle - aim_dir * 0.45, right_h(yaw));
                let shot = match weapon {
                    SHOTGUN => Sfx::Shotgun,
                    SMG => Sfx::Smg,
                    MINIGUN => Sfx::Minigun,
                    PISTOL => Sfx::Pistol,
                    SNIPER => Sfx::Sniper,
                    _ => Sfx::Rifle,
                };
                // Un fusil à pompe envoie plusieurs plombs : un seul coup de feu par image.
                if !self.cues.iter().any(|c| c.0 == shot && c.1.is_some_and(|p| p.distance(muzzle) < 0.5)) {
                    self.sound(shot, Some(muzzle));
                }
                self.fx.impact(to);
            }
            Event::LootSpawn { id, item, count, pos } => {
                self.loot.insert(id, (item, count, pos));
            }
            Event::LootGone { id } => {
                self.loot.remove(&id);
            }
            Event::Door { key, open } => {
                if let Some(p) = self.world.pieces.get_mut(&key) {
                    if p.open != open {
                        p.open = open;
                        self.world_dirty = true;
                        self.sound(Sfx::EditConfirm, Some(key.center()));
                    }
                }
            }
            Event::Fire { id, lit } => {
                self.fires_spent.insert(id);
                if lit {
                    if self.fires.insert(id) {
                        if let Some(p) = shared::props::props().get(id as usize) {
                            self.fx.puff(p.pos + Vec3::Y * 0.5, 0.9, [1.0, 0.7, 0.3]);
                            self.sound(Sfx::Pickup, Some(p.pos));
                        }
                    }
                } else {
                    self.fires.remove(&id);
                }
            }
            Event::Container { id, open } => {
                if let Some(slot) = self.opened.get_mut(id as usize) {
                    *slot = open;
                }
                if let (true, Some(&(x, z, _, chest))) = (open, containers().get(id as usize)) {
                    self.sound(if chest { Sfx::Chest } else { Sfx::AmmoBox }, Some(Vec3::new(x, 0.5, z)));
                }
            }
            Event::WorldReset { by } => {
                self.world.pieces.retain(|_, p| p.perm || p.skin != 0);
                self.built.clear();
                self.edit = None;
                self.world_dirty = true;
                self.feed.push((format!("{} a effacé les constructions", self.name_of(by)), 5.0));
            }
            Event::RocketFired { id, shooter, from, dir } => {
                self.rockets.push((id, from, dir));
                self.fx.muzzle_flash(from);
                self.sound(Sfx::Launcher, Some(from));
                if Some(shooter) != self.my_id {
                    self.anims.entry(shooter).or_default().shoot(ROCKET);
                }
            }
            Event::Explosion { id, pos } => {
                self.rockets.retain(|r| r.0 != id);
                self.fx.explosion(pos);
                self.sound(Sfx::Explosion, Some(pos));
                let d = pos.distance(self.body.pos);
                self.shake = self.shake.max((1.0 - d / 30.0).clamp(0.0, 1.0));
            }
            Event::HitMarker { dmg, head, shield } => {
                self.hit_flash = 0.18;
                self.sound(if head { Sfx::Headshot } else { Sfx::Hit }, None);
                self.dmg_nums.push((self.last_aim, dmg, head, 0.9, shield));
            }
            Event::Killed { victim, killer } => {
                if let Some((pos, _, _)) = self.player_pos(victim) {
                    self.fx.burst(pos + Vec3::Y * 1.0, Vec3::new(0.3, 0.8, 0.3), mesh::PLAYER_COLORS[victim as usize % 8], 26);
                }
                let (k, v) = (self.name_of(killer), self.name_of(victim));
                if Some(killer) == self.my_id && killer != victim {
                    self.sound(Sfx::Kill, None);
                    self.banner = Some((v.clone(), 2.8));
                }
                self.feed.push((format!("{k} a éliminé {v}"), 5.0));
            }
            Event::Match { phase, secs, from, to } => {
                self.match_phase = phase;
                self.match_at = if phase == 0 { now + secs } else { now - secs };
                (self.bus_from, self.bus_to) = (from, to);
            }
            Event::Map { island } => {
                // Changement de carte : on repart d'un décor vide (l'île envoie ses bâtiments).
                if island != shared::terrain::is_island() {
                    shared::terrain::set_island(island);
                    // Les bâtiments de l'île sont connus d'avance : le serveur n'envoie que les écarts.
                    self.world = if island { World::new_island() } else { World::new_map() };
                    self.world_buf = WorldBuf::default();
                    self.prop_zones.clear();
                    self.prop_lod.clear();
                    self.land_lod.clear();
                    self.bld_near.clear();
                    self.bld_proxy.clear();
                    self.bld_of.clear();
                    self.meshed_at = Vec3::splat(-1.0e6);
                    self.piece_sigs.clear();
                    self.built.clear();
                    self.world_dirty = true;
                }
                self.opened = vec![false; containers().len()];
            }
            Event::Roster(list) => {
                self.characters = list.iter().map(|(id, _, k)| (*id, *k)).collect();
                self.names = list.into_iter().map(|(id, name, _)| (id, name)).collect();
            }
        }
    }

    // ------------------------------------------------------------------ rendu

    /// Marque à redessiner la zone de décor qui contient ce point.
    fn zone_dirty(&mut self, pos: Vec3) {
        let i = zone_of(pos);
        if let Some(l) = self.prop_lod.get_mut(i) {
            *l = 255;
            self.world_dirty = true;
        }
    }

    fn look_of(&self, p: &Piece, now: f32) -> PieceLook {
        let (start, max) = (p.mat.start_hp(), p.mat.max_hp());
        let mut build = None;
        let mut expected = max;
        if p.building {
            if let Some(t0) = self.built.get(&p.key) {
                let dur = p.mat.build_time();
                expected = start + (max - start) * ((now - t0) / dur).clamp(0.0, 1.0);
                // La matérialisation visuelle est rapide ; les PV, eux, montent sur `dur`.
                build = Some((*t0, 0.40 + 0.20 * p.mat.index() as f32));
            }
        }
        PieceLook { tint: None, build, health: p.hp / expected }
    }

    /// Construit tout ce qu'il faut dessiner pour cette image.
    /// `alpha` : avancement entre deux pas de simulation, pour un mouvement fluide.
    #[allow(clippy::too_many_arguments)]
    pub fn build_frame(&mut self, alpha: f32, dt: f32, w: f32, h: f32, ui: f32, info: &str, fps: f32, atlas: &Atlas) -> FrameData {
        let now = self.now();
        let mut pos = self.prev_pos.lerp(self.body.pos, alpha);
        // À bord du dirigeable : la position est calculée ici en continu, sur la même formule
        // que le serveur, au lieu de suivre ses mises à jour (30 par seconde, donc saccadées).
        if self.match_phase == 1 && self.me.is_some_and(|m| m.bus) {
            let len = self.bus_from.distance(self.bus_to);
            let dir = (self.bus_to - self.bus_from).normalize_or(Vec3::X);
            pos = self.bus_from + dir * ((now - self.match_at).max(0.0) * BUS_SPEED).min(len);
        }
        let (mut cam, mut fwd, pivot) = self.camera(pos);
        let scoped = self.scoped();
        if scoped {
            cam = pivot + fwd * 0.25;
        }
        if let Some(hgt) = self.demo_aerial {
            // BF_VUE="x,z" (essais) : point survolé, au lieu du centre de la carte.
            let mid = shared::terrain::map_size() * 0.5;
            let (vx, vz) = std::env::var("BF_VUE").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)))).unwrap_or((mid, mid));
            let c = Vec3::new(vx, shared::terrain::ground(vx, vz), vz);
            cam = c + Vec3::new(0.0, hgt, hgt * 0.75);
            fwd = (c - cam).normalize();
        }
        if self.me.is_none() {
            // Hors partie : la caméra tourne lentement autour de la plateforme.
            let c = Vec3::new(ARENA as f32 * CELL * 0.5, 2.0, ARENA as f32 * CELL * 0.5);
            let a = now * 0.07;
            cam = c + Vec3::new(a.cos() * 30.0, 9.0, a.sin() * 30.0);
            fwd = (c - cam).normalize();
        }
        // Onglet « Personnage » des paramètres : caméra de présentation, face au personnage choisi,
        // qui apparaît dans la moitié droite de l'écran (le panneau occupe la gauche).
        let showcase = self.screen == Screen::Settings && self.settings_tab == 2;
        let showcase_spot = showcase.then(|| match self.me {
            Some(_) => pos,
            None => Vec3::new(ARENA as f32 * CELL * 0.5, 0.0, ARENA as f32 * CELL * 0.5 + 14.0),
        });
        if let Some(spot) = showcase_spot {
            let d = if self.me.is_some() { Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos()) } else { Vec3::Z };
            cam = spot + d * 3.4 + Vec3::Y * 1.25;
            let right = (-d).cross(Vec3::Y).normalize_or(Vec3::X);
            fwd = (spot + Vec3::Y * 0.95 - right * 1.15 - cam).normalize();
        }
        if self.me.is_some() && !showcase {
            // Recul et tremblement : purement visuels, la visée ne bouge pas.
            let t = now * 47.0;
            let jitter = Vec3::new(t.sin(), (t * 1.3).cos(), (t * 0.7).sin()) * self.shake * 0.05;
            fwd = (fwd + Vec3::Y * self.view_kick + jitter).normalize();
        }
        let view = Mat4::look_to_rh(cam, fwd, Vec3::Y);
        // En visée, le champ de vision se resserre d'environ un sixième (90° → 75° dans
        // l'étude de référence), la lunette du sniper mise à part.
        let sight = 0.83;
        let zoom = if self.scoped() { 0.22 } else { 1.0 + (sight - 1.0) * self.ads_t };
        let proj = Mat4::perspective_rh((self.settings.fov * zoom).to_radians(), w / h.max(1.0), 0.1, 6000.0);
        let view_proj = proj * view;
        let cam_right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
        let cam_up = cam_right.cross(fwd);

        // Île : seules les pièces des environs ont un maillage ; on le refait en se déplaçant.
        let island_map = shared::terrain::is_island();
        if island_map && cam.distance(self.meshed_at) > 25.0 {
            self.meshed_at = cam;
            self.world_dirty = true;
        }

        let t_mesh = std::time::Instant::now();
        if self.world_dirty {
            self.world_dirty = false;
            if self.world_buf.high == 0 {
                // Le décor fixe de la carte occupe le début du tampon, une fois pour toutes.
                let mut arena = Vec::new();
                if shared::terrain::is_island() {
                    mesh::sea_floor_mesh(&mut arena);
                } else {
                    mesh::arena_mesh(&mut arena);
                }
                self.world_buf.push_fixed(arena);
                self.world_buf.fixed = self.world_buf.high;
                // Relief de l'île, par zones : seules celles que l'on voit seront dessinées.
            }
            // Après le premier passage, le travail est étalé : pas plus de quelques millisecondes
            // par image, le reste attend l'image suivante (pas d'à-coup en se déplaçant).
            let started = std::time::Instant::now();
            let first_pass = self.piece_sigs.is_empty() && self.prop_zones.is_empty();
            let mut late = false;
            let over = move || !first_pass && started.elapsed().as_secs_f32() > 0.0025;
            // Hauteur de la caméra au-dessus du sol : vu du ciel (dirigeable, chute libre), le
            // décor est loin même à la verticale, il passe donc en version simplifiée.
            let alt = (cam.y - shared::terrain::ground(cam.x, cam.z).max(0.0)).max(0.0);
            if island_map {
                // Relief, par zones de 128 m : toujours chargé, mais de moins en moins fin avec
                // la distance (un point sur 1, 2 puis 4).
                if self.land_lod.is_empty() {
                    self.land_lod = vec![255; LAND_ZONES * LAND_ZONES];
                }
                let side = mesh::LAND_ZONE as f32 * shared::terrain::NODE;
                for z in 0..LAND_ZONES * LAND_ZONES {
                    let center = Vec3::new((z % LAND_ZONES) as f32 + 0.5, 0.0, (z / LAND_ZONES) as f32 + 0.5) * side;
                    let d = Vec3::new(cam.x, 0.0, cam.z).distance(center).hypot(alt * 1.5);
                    let lod = match self.land_lod[z] {
                        0 if d < LAND_FINE * 1.12 => 0,
                        1 if d > LAND_FINE * 0.9 && d < LAND_MID * 1.12 => 1,
                        2 if d > LAND_MID * 0.9 => 2,
                        _ => (d > LAND_FINE) as u8 + (d > LAND_MID) as u8,
                    };
                    if self.land_lod[z] != lod {
                        if over() {
                            late = true;
                            continue;
                        }
                        self.land_lod[z] = lod;
                        let mut verts = Vec::new();
                        mesh::island_mesh(&mut verts, Some((z % LAND_ZONES, z / LAND_ZONES)), 1 << lod);
                        let key = PieceKey { slot: Slot::Cone, x: (z % LAND_ZONES) as i16, y: i16::MIN + 1, z: (z / LAND_ZONES) as i16 };
                        if verts.is_empty() {
                            self.world_buf.release(key);
                        } else {
                            self.world_buf.put(key, verts);
                        }
                    }
                }
                // Bâtiments : en détail dans la portée de chargement, sinon une version simplifiée
                // d'un seul bloc, visible de toute l'île.
                let blds = shared::world::island_buildings();
                if self.bld_near.is_empty() {
                    self.bld_near = vec![false; blds.len()];
                    self.bld_proxy = vec![false; blds.len()];
                    for (i, b) in blds.iter().enumerate() {
                        for x in b.x..=b.x + b.w {
                            for z in b.z..=b.z + b.d {
                                self.bld_of.insert((x as i16, z as i16), i as u16);
                            }
                        }
                    }
                }
                for (i, b) in blds.iter().enumerate() {
                    let c = (b.spot(0, 0) + b.spot(b.w - 1, b.d - 1)) * 0.5;
                    let d = c.distance(cam);
                    self.bld_near[i] = if self.bld_near[i] { d < BUILD_RANGE * 1.12 } else { d < BUILD_RANGE };
                    // La version lointaine disparaît si le bâtiment a perdu la moitié de ses murs du bas.
                    let key = PieceKey { slot: Slot::Cone, x: i as i16, y: i16::MIN + 2, z: 0 };
                    let want = !self.bld_near[i] && {
                        let walls = (b.x..b.x + b.w).flat_map(|x| [PieceKey::new(Slot::WallZ, x, b.y, b.z), PieceKey::new(Slot::WallZ, x, b.y, b.z + b.d)]).chain((b.z..b.z + b.d).flat_map(|z| [PieceKey::new(Slot::WallX, b.x, b.y, z), PieceKey::new(Slot::WallX, b.x + b.w, b.y, z)]));
                        let (mut all, mut left) = (0, 0);
                        for k in walls {
                            all += 1;
                            left += self.world.pieces.contains_key(&k) as i32;
                        }
                        left * 2 >= all
                    };
                    if want != self.bld_proxy[i] {
                        self.bld_proxy[i] = want;
                        if want {
                            let mut verts = Vec::new();
                            crate::scenery::building_proxy(&mut verts, b);
                            self.world_buf.put(key, verts);
                        } else {
                            self.world_buf.release(key);
                        }
                    }
                }
            }
            // Décor de l'île, zone par zone : détaillé près de la caméra, simplifié au loin.
            if island_map {
                let all = shared::props::props();
                if self.prop_zones.is_empty() {
                    self.prop_zones = vec![Vec::new(); ZONES * ZONES];
                    for (i, p) in all.iter().enumerate() {
                        self.prop_zones[zone_of(p.pos)].push(i as u16);
                    }
                    self.prop_lod = vec![255; ZONES * ZONES];
                }
                for z in 0..ZONES * ZONES {
                    let center = Vec3::new((z % ZONES) as f32 + 0.5, 0.0, (z / ZONES) as f32 + 0.5) * ZONE;
                    // Zone vide et trop loin pour avoir de l'herbe : rien à dessiner.
                    if self.prop_zones[z].is_empty() && Vec3::new(cam.x, 0.0, cam.z).distance(center) > 130.0 && self.prop_lod[z] != 0 {
                        continue;
                    }
                    let d = Vec3::new(cam.x, 0.0, cam.z).distance(center).hypot(alt * 1.7);
                    // Un peu de marge autour du seuil, pour ne pas redessiner sans cesse.
                    // Trois finesses : avec herbe (tout près), détaillé, simplifié.
                    let lod = match self.prop_lod[z] {
                        0 if d < 120.0 => 0,
                        1 if d > 90.0 && d < 300.0 => 1,
                        2 if d > 240.0 => 2,
                        _ => (d > 100.0) as u8 + (d > 270.0) as u8,
                    };
                    if self.prop_lod[z] != lod {
                        if over() {
                            late = true;
                            break;
                        }
                        self.prop_lod[z] = lod;
                        let mut verts = Vec::new();
                        for id in &self.prop_zones[z] {
                            if !self.world.gone.contains(id) {
                                crate::scenery::prop_mesh(&mut verts, &all[*id as usize], lod == 2, lod == 0);
                            }
                        }
                        if lod == 0 {
                            crate::scenery::grass_mesh(&mut verts, z % ZONES, z / ZONES, ZONE);
                        }
                        let key = PieceKey { slot: Slot::Cone, x: (z % ZONES) as i16, y: i16::MIN, z: (z / ZONES) as i16 };
                        self.world_buf.put(key, verts);
                    }
                }
            }
            let editing = self.edit.as_ref().map(|e| e.key);
            // Pièces disparues (ou en cours d'édition, dessinées à part) : leur place est libérée.
            // Hors de portée : un morceau de bâtiment suit son bâtiment (remplacé par sa version
            // lointaine), une pièce de joueur suit sa propre distance.
            let (bld_of, bld_near) = (&self.bld_of, &self.bld_near);
            let far = |p: &Piece, limit: f32| {
                island_map
                    && match bld_of.get(&(p.key.x, p.key.z)).filter(|_| p.skin != 0) {
                        Some(i) => !bld_near[*i as usize],
                        None => p.key.center().distance(cam) > limit,
                    }
            };
            let gone: Vec<PieceKey> = self.piece_sigs.keys().filter(|k| Some(**k) == editing || self.world.pieces.get(k).is_none_or(|p| far(p, PIECE_RANGE * 1.12))).copied().collect();
            for k in gone {
                self.piece_sigs.remove(&k);
                self.world_buf.release(k);
            }
            // Seules les pièces dont l'apparence a changé sont régénérées et renvoyées.
            for p in self.world.pieces.values() {
                if Some(p.key) == editing || far(p, PIECE_RANGE) {
                    continue;
                }
                let look = self.look_of(p, now);
                let sig = (p.edit | (p.open as u16) << 15, (look.health * 6.0).round() as u8, look.build.map_or(0, |b| b.0.to_bits()), p.mat.index() as u8 | p.rot << 4 | (p.skin != 0) as u8 * 8);
                if self.piece_sigs.get(&p.key) != Some(&sig) {
                    // Ce qui se construit ou se trouve près du joueur n'attend jamais.
                    if over() && !p.building && p.key.center().distance(cam) > 40.0 {
                        late = true;
                        continue;
                    }
                    self.piece_sigs.insert(p.key, sig);
                    let mut verts = Vec::new();
                    mesh::piece_mesh(&mut verts, p, p.edit, &look);
                    crate::scenery::door_mesh(&mut verts, p);
                    self.world_buf.put(p.key, verts);
                }
            }
            if late {
                self.world_dirty = true;
            }
        }

        let ms_mesh = t_mesh.elapsed().as_secs_f32() * 1000.0;
        let t_rest = std::time::Instant::now();
        // Animations.
        if let Some(me) = self.me {
            let vel = if me.alive { self.body.vel } else { Vec3::ZERO };
            let ads = self.zoomed();
            // Passage en visée : la caméra glisse vers l'épaule en un tiers de seconde environ.
            self.ads_t += (if ads { 1.0 } else { 0.0 } - self.ads_t) * (1.0 - (-9.0 * dt).exp());
            // En sprint, la caméra prend un peu de recul.
            let fast = if me.alive && self.body.grounded && vel.x.hypot(vel.z) > 7.2 { 1.0 } else { 0.0 };
            self.sprint_t += (fast - self.sprint_t) * (1.0 - (-5.0 * dt).exp());
            let anim = self.anims.entry(me.id).or_default();
            anim.ads = ads;
            anim.update(dt, vel, self.yaw, self.body.grounded);
            anim.look(dt, self.yaw, self.pitch);
            let mut moves = if me.alive { character::Moves::of(&self.body) } else { Default::default() };
            match self.demo_pose {
                1 => moves.crouch = true,
                2 => moves.slide = true,
                3 => moves.swim = true,
                4 => moves.air = 1,
                5 => moves.air = 2,
                6 => moves.climb = Some(0.25),
                7 => moves.climb = Some(0.80),
                _ => {}
            }
            anim.moves(dt, moves, vel, self.yaw, self.body.grounded);
            // Saut et réception.
            if me.alive && self.body.grounded != self.on_ground {
                let (sfx, at) = (if self.body.grounded { Sfx::Land } else { Sfx::Jump }, self.body.pos);
                self.sound(sfx, Some(at));
            }
            self.on_ground = self.body.grounded;
        }
        for r in self.remotes.values() {
            let anim = self.anims.entry(r.snap.id).or_default();
            anim.update(dt, r.snap.vel, r.snap.yaw, r.snap.grounded);
            anim.look(dt, r.snap.yaw, r.snap.pitch);
            let body = Body { pos: r.pos(), vel: r.snap.vel, grounded: r.snap.grounded, air: r.snap.air, crouch: r.snap.crouch, slide: r.snap.slide, climb: r.snap.climb, climb_to: r.snap.climb_to, ..Default::default() };
            anim.moves(dt, character::Moves::of(&body), r.snap.vel, r.snap.yaw, r.snap.grounded);
        }
        // Bruits de pas : un tous les 2,3 m parcourus au sol, pour chaque joueur.
        let mut walkers: Vec<(u8, Vec3, Vec3, bool)> = self.remotes.values().filter(|r| r.snap.alive).map(|r| (r.snap.id, r.pos(), r.snap.vel, r.snap.grounded)).collect();
        if let Some(me) = self.me.filter(|m| m.alive) {
            walkers.push((me.id, self.body.pos, self.body.vel, self.body.grounded));
        }
        for (id, at, vel, grounded) in walkers {
            let speed = Vec3::new(vel.x, 0.0, vel.z).length();
            let stride = self.strides.entry(id).or_insert(0.0);
            if !grounded || speed < 1.0 {
                *stride = 1.6;
                continue;
            }
            *stride += speed * dt;
            if *stride >= 2.3 {
                *stride = 0.0;
                self.sound(Sfx::Step, Some(at));
            }
        }
        if UI_CLICK.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.sound(Sfx::Click, None);
        }
        let my_id = self.my_id;
        let remotes = &self.remotes;
        self.anims.retain(|id, _| Some(*id) == my_id || remotes.contains_key(id));
        self.fx.update(dt);

        let mut dynamic = Vec::new();
        let mut blend = Vec::new();
        // Personnages : on n'envoie que les matrices de leurs os, la carte graphique fait le reste.
        let mut bones: Vec<Mat4> = Vec::new();
        let mut skins: Vec<SkinDraw> = Vec::new();
        let mut models: Vec<ModelDraw> = Vec::new();
        let rigs = crate::models::rigs();
        let mut add_body = |bones: &mut Vec<Mat4>, pos: Vec3, yaw: f32, pitch: f32, id: u8, skin: usize, held: Held, anim: &Anim, aim: Vec3| {
            let tint = character::player_tint(id);
            if rigs.is_empty() {
                let base = character::pose_bones(bones, pos, yaw, pitch, held, anim);
                skins.push(SkinDraw { mesh: 0, base, tint });
                skins.push(SkinDraw { mesh: held.mesh(), base, tint });
                return;
            }
            // Chaque joueur a le personnage qu'il a choisi.
            let skin = skin % rigs.len();
            let posed = character::pose_rig(bones, &rigs[skin], pos, yaw, pitch, held, anim, aim);
            models.push(ModelDraw { mesh: crate::models::PROP_COUNT + skin, base: posed.base });
            if held == Held::Blueprint {
                let base = character::blueprint_bones(bones, posed.item, posed.item_l);
                skins.push(SkinDraw { mesh: held.mesh(), base, tint });
            } else {
                models.push(ModelDraw { mesh: held as usize, base: bones.len() as i32 });
                bones.push(posed.item);
            }
        };
        if let Some(me) = self.me.filter(|m| m.alive && !showcase) {
            // Caméra collée au joueur (dos au mur) : on masque son modèle.
            if cam.distance(pivot) > 1.2 - 0.6 * self.ads_t && !scoped && !me.bus {
                let held = match self.mode {
                    _ if self.edit.is_some() => Held::Blueprint,
                    Mode::Build(_) => Held::Blueprint,
                    Mode::Weapon(wp) => Held::from_weapon(wp),
                };
                let held = self.demo_held.map(Held::from_weapon).unwrap_or(held);
                let anim = self.anims.get(&me.id).copied().unwrap_or_default();
                // Point visé : là où le rayon du réticule touche le décor (ou loin devant).
                let look = look_dir(self.yaw, self.pitch);
                let cam0 = if self.cam_orbit == 0.0 { cam } else { pivot + right_h(self.yaw) * character::AIM_SIDE + Vec3::Y * character::AIM_UP - look * 3.35 };
                let start = cam0 + look * (cam0.distance(pivot) + 1.0);
                let mut d: f32 = 80.0;
                if let Some(h) = raycast_world(&self.world, start, look, d) {
                    d = d.min(h.t);
                }
                if let Some(g) = ray_ground(start, look) {
                    d = d.min(g);
                }
                let aim = start + look * d.max(3.0);
                let skin = self.demo_skin.map_or(self.settings.character as usize, |k| k as usize);
                add_body(&mut bones, pos, self.yaw, self.pitch, self.demo_skin.unwrap_or(me.id), skin, held, &anim, aim);
            }
        }
        for r in self.remotes.values().filter(|r| r.snap.alive && !r.snap.bus) {
            let anim = self.anims.get(&r.snap.id).copied().unwrap_or_default();
            let aim = r.pos() + Vec3::Y * EYE + right_h(r.snap.yaw) * character::AIM_SIDE + look_dir(r.snap.yaw, r.snap.pitch) * 40.0;
            let skin = self.characters.get(&r.snap.id).map_or(r.snap.id as usize, |k| *k as usize);
            add_body(&mut bones, r.pos(), r.snap.yaw, r.snap.pitch, r.snap.id, skin, Held::from_weapon(r.snap.weapon), &anim, aim);
        }
        // Onglet « Personnage » des paramètres : le personnage choisi tourne sur lui-même.
        if let Some(spot) = showcase_spot {
            let yaw = now * 0.6;
            let aim = spot + Vec3::Y * EYE + Vec3::new(yaw.sin(), 0.0, yaw.cos()) * 20.0;
            let id = self.me.map_or(0, |m| m.id);
            add_body(&mut bones, spot, yaw, 0.0, id, self.settings.character as usize, Held::from_weapon(PICKAXE), &Anim::default(), aim);
        }
        for (from, to, ttl) in &self.tracers {
            mesh::tracer_mesh(&mut blend, *from, *to, (ttl / 0.07).clamp(0.0, 1.0));
        }
        // Machines en mouvement proches : pales des éoliennes, balanciers des puits, vapeur des tours.
        if shared::terrain::is_island() {
            static MOVING: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
            use shared::props::PropKind as K;
            let all = shared::props::props();
            let moving = MOVING.get_or_init(|| all.iter().enumerate().filter(|(_, p)| matches!(p.kind, K::Turbine | K::Pumpjack | K::CoolingTower)).map(|(i, _)| i as u16).collect());
            for id in moving {
                let p = &all[*id as usize];
                let d = p.pos.distance(cam);
                if self.world.gone.contains(id) {
                    continue;
                }
                match p.kind {
                    K::CoolingTower if d < 450.0 => {
                        self.fx.steam(p.pos + Vec3::Y * 34.0, dt);
                        // De près, la vapeur se voit aussi monter à l'intérieur.
                        if d < 60.0 {
                            self.fx.steam(p.pos + Vec3::Y * (2.0 + (now * 3.0 + p.seed as f32).sin().abs() * 20.0), dt);
                        }
                    }
                    K::Turbine if d < 600.0 => crate::scenery::moving_mesh(&mut dynamic, p, now),
                    K::Pumpjack if d < 220.0 => crate::scenery::moving_mesh(&mut dynamic, p, now),
                    _ => {}
                }
            }
        }
        // Feux de camp allumés : flammes, braises, fumée, et lumière pour les quatre plus proches.
        let mut fires = [[0.0f32; 4]; 4];
        if !self.fires.is_empty() {
            let all = shared::props::props();
            let mut lit: Vec<(f32, u16)> = self.fires.iter().filter(|id| !self.world.gone.contains(id)).map(|id| (all[*id as usize].pos.distance(cam), *id)).filter(|f| f.0 < 160.0).collect();
            lit.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (k, (d, id)) in lit.iter().enumerate() {
                let p = all[*id as usize];
                crate::scenery::fire_mesh(&mut dynamic, &mut blend, p.pos, now, cam_right, p.seed);
                if *d < 70.0 {
                    self.fx.fire(p.pos, dt);
                }
                if k < 4 {
                    // La lumière vacille avec la flamme.
                    let flick = 0.85 + 0.10 * (now * 11.0 + p.seed as f32).sin() + 0.05 * (now * 23.0).sin();
                    fires[k] = [p.pos.x, p.pos.y + 0.7, p.pos.z, flick];
                }
            }
        }
        self.fx.mesh(&mut dynamic, &mut blend, cam_right, cam_up);
        // Objets au sol : ils flottent et tournent au-dessus d'un halo de couleur.
        for (id, (item, _, p)) in &self.loot {
            if p.distance(cam) > 90.0 {
                continue;
            }
            let phase = now * 1.6 + *id as f32;
            let c = held_tint(*item);
            // Les petits objets de soin sont grossis pour rester visibles de loin.
            let prop = (*item as usize).min(crate::models::PROP_COUNT - 1);
            let size = if *item >= shared::consts::FIRST_ITEM { 1.7 } else { 1.15 };
            let at = Mat4::from_translation(*p + Vec3::Y * (0.55 + 0.07 * phase.sin()))
                * Mat4::from_rotation_y(phase * 0.7)
                * Mat4::from_scale(Vec3::splat(size))
                * Mat4::from_translation(-crate::models::prop_center(prop));
            models.push(ModelDraw { mesh: prop, base: bones.len() as i32 });
            bones.push(at);
            mesh::push_ground_disc(&mut blend, *p + Vec3::Y * 0.03, 0.62, [c[0] * 0.6 + 0.4, c[1] * 0.6 + 0.4, c[2] * 0.6 + 0.4, 0.75]);
        }
        // Véhicule volant de la traversée, et planeurs des joueurs qui descendent.
        if shared::terrain::is_island() {
            if self.match_phase == 1 {
                let len = self.bus_from.distance(self.bus_to);
                let dir = (self.bus_to - self.bus_from).normalize_or(Vec3::X);
                let at = self.bus_from + dir * ((now - self.match_at).max(0.0) * BUS_SPEED).min(len);
                crate::scenery::airship_mesh(&mut dynamic, at, dir, now);
            }
            let mut gliders: Vec<(Vec3, f32, u8)> = self.remotes.values().filter(|r| r.snap.alive && r.snap.air == 2).map(|r| (r.pos(), r.snap.yaw, r.snap.id)).collect();
            if let Some(me) = self.me.filter(|m| m.alive && m.air == 2) {
                gliders.push((pos, self.yaw, me.id));
            }
            for (at, yaw, id) in gliders {
                crate::scenery::glider_mesh(&mut dynamic, at, yaw, mesh::PLAYER_COLORS[id as usize % 8], now);
            }
        }
        // Coffres et caisses de munitions : le modèle ouvert tant qu'ils sont vides.
        if !rigs.is_empty() {
            use crate::models::{MESH_AMMO_BOX, MESH_AMMO_BOX_OPEN, MESH_CHEST, MESH_CHEST_OPEN};
            for (i, (x, z, yaw, chest)) in containers().into_iter().enumerate() {
                let mesh = match (chest, self.opened[i]) {
                    (true, false) => MESH_CHEST,
                    (true, true) => MESH_CHEST_OPEN,
                    (false, false) => MESH_AMMO_BOX,
                    (false, true) => MESH_AMMO_BOX_OPEN,
                };
                models.push(ModelDraw { mesh, base: bones.len() as i32 });
                if Vec3::new(x, cam.y, z).distance(cam) > 220.0 {
                    models.pop();
                    continue;
                }
                bones.push(Mat4::from_translation(Vec3::new(x, shared::terrain::ground(x, z), z)) * Mat4::from_rotation_y(yaw));
            }
        }
        for (_, p, d) in &self.rockets {
            mesh::push_log(&mut dynamic, *p - *d * 0.45, *p + *d * 0.25, 0.07, [0.30, 0.38, 0.22, 1.0], mesh::MAT_TOON);
            mesh::push_log(&mut dynamic, *p + *d * 0.25, *p + *d * 0.42, 0.045, [0.86, 0.16, 0.14, 1.0], mesh::MAT_TOON);
        }

        let hover = self.edit_hover();
        if let Some(e) = &self.edit {
            if let Some(p) = self.world.pieces.get(&e.key) {
                // Comme dans le mode édition classique : la pièce devient une grille de tuiles
                // bleues. Mur et sol sont remplacés par leurs tuiles ; escalier et cône gardent
                // une silhouette translucide de la forme à venir, au-dessus d'une grille à plat.
                let boxy = e.key.is_box();
                let ramp = e.key.slot == Slot::Ramp;
                if !boxy {
                    let mut pending = *p;
                    pending.edit = e.mask;
                    pending.rot = e.rot;
                    let tint = if e.valid { [0.10, 0.36, 1.0, 0.30] } else { [1.0, 0.2, 0.2, 0.30] };
                    mesh::piece_mesh(&mut blend, &pending, e.mask, &PieceLook { tint: Some(tint), build: None, health: 1.0 });
                }
                let o = e.key.origin();
                for tile in 0..e.key.tile_count() {
                    let r = e.key.tile_rect(tile);
                    let (a, b) = if boxy { e.key.plane_box(r) } else { (o + Vec3::new(r[0], 0.02, r[2]), o + Vec3::new(r[1], 0.10, r[3])) };
                    let kind = if ramp {
                        if e.path.contains(&tile) { mesh::Tile::Path } else { mesh::Tile::Kept }
                    } else if e.mask & (1 << tile) != 0 {
                        mesh::Tile::Removed
                    } else {
                        mesh::Tile::Kept
                    };
                    mesh::edit_tile(&mut dynamic, &mut blend, a, b, kind, hover == Some(tile), e.valid);
                }
            }
        } else if let (Mode::Build(kind), true) = (self.mode, self.alive()) {
            let (key, rot) = self.build_target(kind);
            if !self.world.pieces.contains_key(&key) && key.in_bounds() {
                let ghost = Piece::new(key, Material::ALL[self.mat], rot);
                let tint = if self.can_build(key) { [0.25, 0.60, 1.0, 0.42] } else { [1.0, 0.2, 0.2, 0.32] };
                mesh::piece_mesh(&mut blend, &ghost, 0, &PieceLook { tint: Some(tint), build: None, health: 1.0 });
            }
        }

        let mut u = Ui::new(atlas);
        // Dans l'onglet « Personnage », l'interface de jeu ne cache pas le personnage présenté.
        if !showcase {
            self.build_hud(&mut u, w, h, ui, info, fps, view_proj, now);
        }
        if self.screen != Screen::Playing {
            self.menu(&mut u, w, h, ui);
        }
        self.mouse.clicked = false;
        let focus = if self.me.is_some() { pos } else { Vec3::new(40.0, 0.0, 40.0) };
        let _ = focus;
        let island = shared::terrain::is_island();
        // Seul ce qui est dans le champ de la caméra est dessiné ; les ombres ne viennent que
        // de ce qui entoure le joueur. Sur l'île, la mer est ajoutée par-dessus.
        self.slow = format!("maillage {ms_mesh:.1} ms, scène {:.1} ms", t_rest.elapsed().as_secs_f32() * 1000.0);
        let planes = frustum(view_proj);
        // BF_NOCULL (mesures) : tout est dessiné, comme avant l'optimisation.
        static NOCULL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let nocull = *NOCULL.get_or_init(|| std::env::var_os("BF_NOCULL").is_some());
        let seen = |c: Vec3, r: f32| nocull || planes.iter().all(|p| p.truncate().dot(c) + p.w > -r);
        let shadow_at = if island { self.body.pos } else { Vec3::new(40.0, 0.0, 40.0) };
        // Visible, par bandes de distance : le proche est dessiné d'abord et cache le reste.
        let mut visible: [Vec<(u32, u32)>; 4] = Default::default();
        let mut casters: Vec<(u32, u32)> = Vec::new();
        for (k, slot) in &self.world_buf.slots {
            // Centre et rayon de ce que contient la place : une pièce, une zone de décor ou de relief.
            let (c, r, limit) = if k.y == i16::MIN {
                let (x, z) = ((k.x as f32 + 0.5) * ZONE, (k.z as f32 + 0.5) * ZONE);
                (Vec3::new(x, shared::terrain::ground(x, z).max(0.0) + 5.0, z), 62.0, f32::MAX)
            } else if k.y == i16::MIN + 1 {
                let side = mesh::LAND_ZONE as f32 * shared::terrain::NODE;
                let (x, z) = ((k.x as f32 + 0.5) * side, (k.z as f32 + 0.5) * side);
                (Vec3::new(x, shared::terrain::ground(x, z), z), 125.0, f32::MAX)
            } else if k.y == i16::MIN + 2 {
                let b = &shared::world::island_buildings()[k.x as usize];
                ((b.spot(0, 0) + b.spot(b.w - 1, b.d - 1)) * 0.5 + Vec3::Y * 4.0, 16.0, f32::MAX)
            } else {
                (k.center(), 4.2, f32::MAX)
            };
            let d = c.distance(cam);
            if d < limit && seen(c, r) {
                let band = if nocull || r > 10.0 { 3 } else if d < 14.0 { 0 } else if d < 30.0 { 1 } else { 2 };
                visible[band].push(*slot);
            }
            if nocull || c.distance(shadow_at) < r + if island { 95.0 } else { 400.0 } {
                casters.push(*slot);
            }
        }
        let merge = |out: &mut Vec<(u32, u32)>, mut list: Vec<(u32, u32)>| {
            list.sort_unstable();
            let from = out.len();
            for (first, cap) in list {
                let grown = out.len() > from;
                match out.last_mut() {
                    Some(last) if grown && last.0 + last.1 == first => last.1 += cap,
                    _ => out.push((first, cap)),
                }
            }
        };
        // Repère posé sur la carte : une colonne de lumière jaune, visible de loin.
        if let Some((rx, rz)) = self.marker {
            let base = shared::terrain::ground(rx, rz).max(0.0);
            for (r, a) in [(0.9, 0.16), (0.3, 0.55)] {
                mesh::push_box(&mut blend, Vec3::new(rx - r, base, rz - r), Vec3::new(rx + r, base + 160.0, rz + r), [1.0, 0.86, 0.20, a], mesh::MAT_UNLIT);
            }
        }
        let mut world_ranges: Vec<(u32, u32)> = Vec::new();
        for band in visible {
            merge(&mut world_ranges, band);
        }
        // Le sol fixe de la carte en dernier : presque tout le recouvre.
        world_ranges.push((0, self.world_buf.fixed));
        let mut shadow_ranges: Vec<(u32, u32)> = vec![(0, self.world_buf.fixed)];
        merge(&mut shadow_ranges, casters);
        if island {
            let (a, b) = (-6000.0, shared::terrain::ISLAND_SIZE + 6000.0);
            mesh::push_quad(&mut blend, [Vec3::new(a, 0.0, a), Vec3::new(a, 0.0, b), Vec3::new(b, 0.0, b), Vec3::new(b, 0.0, a)], Vec3::Y, [0.10, 0.46, 0.68, 0.70], 7.0);
        }
        FrameData {
            view_proj,
            cam,
            world_ranges,
            shadow_ranges,
            shadow_center: island.then_some(pos),
            day: island,
            time: now,
            fires,
            world_updates: std::mem::take(&mut self.world_buf.updates),
            world_count: self.world_buf.high,
            dynamic,
            skins,
            models,
            bones,
            blend,
            hud: u.v,
        }
    }

    /// Nombre de sommets du décor (pour les mesures).
    /// État des portées de chargement (mesures) : zones de relief par finesse, bâtiments en détail.
    pub fn lod_note(&self) -> String {
        let n = |l: u8| self.land_lod.iter().filter(|x| **x == l).count();
        format!("relief {}/{}/{} zones (fin/moyen/grossier), {} bâtiments en détail sur {}, {} places", n(0), n(1), n(2), self.bld_near.iter().filter(|b| **b).count(), self.bld_near.len(), self.world_buf.slots.len())
    }

    /// Détail des étapes de la dernière image (mesures).
    pub fn slow_note(&self) -> String {
        self.slow.clone()
    }

    pub fn world_len(&self) -> u32 {
        self.world_buf.high
    }

    /// Carte de l'île dans un carré d'écran : la fenêtre du monde qui commence en (wx0, wz0)
    /// et mesure `span` mètres de côté. `big` : grande carte (noms des lieux, quadrillage).
    #[allow(clippy::too_many_arguments)]
    fn island_map(&self, u: &mut Ui, x: f32, y: f32, size: f32, wx0: f32, wz0: f32, span: f32, big: bool, s: f32, now: f32, me: &PlayerSnap) {
        use crate::models::{map_layer, MAP_INNER, MAP_TILES};
        const WHITE: Color = [1.0, 1.0, 1.0, 1.0];
        let island = shared::terrain::ISLAND_SIZE;
        let k = size / span;
        let at = |wx: f32, wz: f32| [x + (wx - wx0) * k, y + (wz - wz0) * k];
        let inside = |p: [f32; 2], m: f32| p[0] >= x + m && p[0] <= x + size - m && p[1] >= y + m && p[1] <= y + size - m;
        // Cadre, mer du large, puis les dalles de l'image qui tombent dans la fenêtre.
        let frame = if big { 5.0 } else { 3.0 } * s;
        u.rect(x - frame, y - frame, size + 2.0 * frame, size + 2.0 * frame, [0.02, 0.04, 0.09, 0.92]);
        u.rect(x, y, size, size, [0.10, 0.38, 0.70, 1.0]);
        let tile = island / MAP_TILES as f32;
        let tex = MAP_INNER as f32 + 2.0;
        for ty in 0..MAP_TILES {
            for tx in 0..MAP_TILES {
                let (ax, az) = (tx as f32 * tile, ty as f32 * tile);
                let (x0, x1) = (ax.max(wx0), (ax + tile).min(wx0 + span));
                let (z0, z1) = (az.max(wz0), (az + tile).min(wz0 + span));
                if x1 <= x0 || z1 <= z0 {
                    continue;
                }
                let uv = |w: f32, a: f32| (1.0 + (w - a) / tile * MAP_INNER as f32) / tex;
                let (p0, p1) = (at(x0, z0), at(x1, z1));
                u.icon_part(map_layer() + ty * MAP_TILES + tx, p0[0], p0[1], p1[0] - p0[0], p1[1] - p0[1], [uv(x0, ax), uv(z0, az), uv(x1, ax), uv(z1, az)], WHITE);
            }
        }
        if big {
            // Quadrillage 8 × 8 de l'île, repéré par une lettre et un chiffre ; il suit le zoom.
            let cell = island / 8.0;
            for i in 0..=8 {
                let q = at(i as f32 * cell, i as f32 * cell);
                if q[0] >= x - 0.5 && q[0] <= x + size + 0.5 {
                    u.rect(q[0] - 0.5 * s, y, s, size, [1.0, 1.0, 1.0, 0.16]);
                }
                if q[1] >= y - 0.5 && q[1] <= y + size + 0.5 {
                    u.rect(x, q[1] - 0.5 * s, size, s, [1.0, 1.0, 1.0, 0.16]);
                }
                if i < 8 {
                    let c = at((i as f32 + 0.5) * cell, (i as f32 + 0.5) * cell);
                    if c[0] > x + 8.0 * s && c[0] < x + size - 8.0 * s {
                        u.label_c(c[0], y - 20.0 * s, 14.0 * s, &((b'A' + i as u8) as char).to_string(), [1.0, 1.0, 1.0, 0.8]);
                    }
                    if c[1] > y + 8.0 * s && c[1] < y + size - 8.0 * s {
                        u.label_c(x - 16.0 * s, c[1] - 8.0 * s, 14.0 * s, &(i + 1).to_string(), [1.0, 1.0, 1.0, 0.8]);
                    }
                }
            }
        }
        // Trajet du dirigeable pendant la traversée, et sa position.
        if self.match_phase == 1 {
            let (a, b) = (at(self.bus_from.x, self.bus_from.z), at(self.bus_to.x, self.bus_to.z));
            let n = if big { 60 } else { 240 };
            for i in 0..n {
                if i % 2 == 0 {
                    let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
                    let (p, q) = ([a[0] + (b[0] - a[0]) * t0, a[1] + (b[1] - a[1]) * t0], [a[0] + (b[0] - a[0]) * t1, a[1] + (b[1] - a[1]) * t1]);
                    if inside(p, 0.0) && inside(q, 0.0) {
                        u.line(p, q, 2.5 * s, [1.0, 1.0, 1.0, 0.85]);
                    }
                }
            }
            let len = self.bus_from.distance(self.bus_to).max(1.0);
            let t = ((now - self.match_at).max(0.0) * BUS_SPEED / len).min(1.0);
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            if inside(p, 4.0 * s) {
                u.circle(p[0], p[1], 7.0 * s, [0.02, 0.04, 0.09, 1.0]);
                u.circle(p[0], p[1], 5.0 * s, [1.0, 0.86, 0.25, 1.0]);
            }
        }
        // Lieux : un point (et leur nom sur la grande carte).
        for p in shared::terrain::PLACES.iter() {
            let q = at(p.x, p.z);
            if big && !inside([q[0], q[1] - p.r * k * 0.5], 14.0 * s) {
                // Hors de la fenêtre : pas de nom qui déborde du cadre.
            } else if big {
                let size_t = (13.0 + 3.0 * (span_zoom(span) - 1.0).min(2.0)) * s;
                u.label_c(q[0] + 1.5 * s, q[1] - p.r * k * 0.5 - size_t + 1.5 * s, size_t, p.name, [0.0, 0.0, 0.0, 0.75]);
                u.label_c(q[0], q[1] - p.r * k * 0.5 - size_t, size_t, p.name, WHITE);
            } else if p.built() && inside(q, 3.0 * s) {
                u.circle(q[0], q[1], 2.6 * s, [1.0, 1.0, 1.0, 0.85]);
            }
        }
        if big {
            self.ui_map.set(Some(([x, y, size, size], wx0, wz0, span)));
        }
        // Repère posé sur la carte : un losange jaune ; sur la mini-carte il reste au bord
        // quand il est hors de vue, pour indiquer la direction.
        if let Some((rx, rz)) = self.marker {
            let mut q = at(rx, rz);
            let m = 9.0 * s;
            q = [q[0].clamp(x + m, x + size - m), q[1].clamp(y + m, y + size - m)];
            let r = if big { 9.0 } else { 6.5 } * s;
            for (k, col) in [(1.45, [0.02, 0.04, 0.09, 1.0]), (1.0, [1.0, 0.86, 0.20, 1.0])] {
                let r = r * k;
                u.quad([[q[0], q[1] - r], [q[0] + r, q[1]], [q[0], q[1] + r], [q[0] - r, q[1]]], col);
            }
        }
        // Les autres joueurs, puis soi-même : une flèche tournée dans le sens du regard.
        for r in self.remotes.values().filter(|r| r.snap.alive) {
            let q = at(r.pos().x, r.pos().z);
            if inside(q, 4.0 * s) {
                let c = mesh::PLAYER_COLORS[r.snap.id as usize % 8];
                u.circle(q[0], q[1], if big { 6.0 } else { 4.5 } * s, [0.02, 0.04, 0.09, 1.0]);
                u.circle(q[0], q[1], if big { 4.5 } else { 3.2 } * s, [c[0], c[1], c[2], 1.0]);
            }
        }
        let q = at(self.body.pos.x, self.body.pos.z);
        if inside(q, 2.0 * s) {
            let c = mesh::PLAYER_COLORS[me.id as usize % 8];
            map_arrow(u, q[0], q[1], self.yaw, if big { 12.0 } else { 9.0 } * s, [c[0], c[1], c[2], 1.0]);
        }
        if !big {
            u.label_c(x + size * 0.5, y + 2.0 * s, 12.0 * s, "N", [1.0, 0.82, 0.16, 1.0]);
            // Nom du lieu où l'on se trouve.
            if let Some(p) = shared::terrain::PLACES.iter().find(|p| Vec3::new(p.x, self.body.pos.y, p.z).distance(self.body.pos) < p.r + 30.0) {
                u.rect(x, y + size - 22.0 * s, size, 22.0 * s, [0.02, 0.04, 0.09, 0.72]);
                u.label_c(x + size * 0.5, y + size - 19.0 * s, 14.0 * s, p.name, [1.0, 1.0, 1.0, 0.95]);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_hud(&self, u: &mut Ui, w: f32, h: f32, s: f32, _info: &str, fps: f32, view_proj: Mat4, now: f32) {
        const WHITE: Color = [1.0, 1.0, 1.0, 1.0];
        const SOFT: Color = [1.0, 1.0, 1.0, 0.72];
        const ACCENT: Color = [1.0, 0.82, 0.16, 1.0];
        let (cx, cy) = (w * 0.5, h * 0.5);

        let Some(me) = self.me else {
            if self.screen == Screen::Playing {
                u.rect(0.0, 0.0, w, h, [0.03, 0.05, 0.12, 0.45]);
                u.label_c(cx, cy - 70.0 * s, 72.0 * s, "EPICUBE ROYAL", ACCENT);
                u.label_c(cx, cy + 20.0 * s, 24.0 * s, "Connexion au serveur…", WHITE);
                u.label_c(cx, cy + 58.0 * s, 15.0 * s, "Échap pour annuler", SOFT);
            }
            return;
        };
        if self.settings.show_fps {
            let scale = self.shown_scale.map_or(String::new(), |k| format!("   rendu {:.0} %", k * 100.0));
            u.label(14.0 * s, 10.0 * s, 13.0 * s, &format!("{fps:.0} FPS   {:.0} ms{scale}", self.ping), [1.0, 1.0, 1.0, 0.75]);
        }

        // Pseudos au-dessus des autres joueurs.
        for r in self.remotes.values().filter(|r| r.snap.alive) {
            let p = r.pos() + Vec3::Y * 2.15;
            let clip = view_proj * p.extend(1.0);
            if clip.w < 0.5 || clip.w > 70.0 {
                continue;
            }
            let (x, y) = ((clip.x / clip.w * 0.5 + 0.5) * w, (0.5 - clip.y / clip.w * 0.5) * h);
            let c = mesh::PLAYER_COLORS[r.snap.id as usize % 8];
            let size = (16.0 - clip.w * 0.08).max(11.0) * s;
            u.label_c(x, y - size, size, &self.name_of(r.snap.id), [c[0] * 0.5 + 0.5, c[1] * 0.5 + 0.5, c[2] * 0.5 + 0.5, 1.0]);
        }

        // Boussole : nord vers -z, est vers +x.
        {
            let heading = self.yaw.sin().atan2(-self.yaw.cos()).to_degrees().rem_euclid(360.0);
            let (half, span) = (230.0 * s, 75.0f32);
            let y0 = 18.0 * s;
            u.quad_c(
                [[cx - half, y0], [cx + half, y0], [cx + half, y0 + 30.0 * s], [cx - half, y0 + 30.0 * s]],
                [[0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0]],
            );
            let names = ["N", "NE", "E", "SE", "S", "SO", "O", "NO"];
            for i in 0..24 {
                let deg = i as f32 * 15.0;
                let d = (deg - heading + 540.0).rem_euclid(360.0) - 180.0;
                if d.abs() > span {
                    continue;
                }
                let x = cx + d / span * half;
                let a = (1.0 - (d.abs() / span).powi(3)).clamp(0.0, 1.0);
                if i % 3 == 0 {
                    let name = names[i / 3];
                    let big = i % 6 == 0;
                    let size = if big { 22.0 } else { 15.0 } * s;
                    let col = if i == 0 { [1.0, 0.82, 0.16, a] } else { [1.0, 1.0, 1.0, a] };
                    u.label_c(x, y0 + if big { 0.0 } else { 5.0 * s }, size, name, col);
                } else {
                    u.label_c(x, y0 + 8.0 * s, 11.0 * s, &format!("{deg:.0}"), [1.0, 1.0, 1.0, 0.6 * a]);
                }
                u.rect(x - s, y0 + 30.0 * s, 2.0 * s, if i % 3 == 0 { 8.0 } else { 5.0 } * s, [1.0, 1.0, 1.0, 0.8 * a]);
            }
            u.tri([[cx - 7.0 * s, y0 + 52.0 * s], [cx + 7.0 * s, y0 + 52.0 * s], [cx, y0 + 42.0 * s]], WHITE);
            u.label_c(cx, y0 + 54.0 * s, 15.0 * s, &format!("{heading:.0}"), WHITE);
        }

        // Minimap : la plateforme vue de dessus, nord en haut.
        let map = 190.0 * s;
        let (mx, my) = (w - 24.0 * s - map, 22.0 * s);
        if self.map_open || self.inv_open {
            // Carte ou inventaire ouvert : la mini-carte laisse la place.
        } else if shared::terrain::is_island() {
            // Mini-carte : les environs du joueur, nord en haut ; il reste au centre.
            let span = 440.0;
            self.island_map(u, mx, my, map, self.body.pos.x - span * 0.5, self.body.pos.z - span * 0.5, span, false, s, now, &me);
        } else {
            let arena = ARENA as f32 * CELL;
            let k = map / arena;
            u.rect(mx - 3.0 * s, my - 3.0 * s, map + 6.0 * s, map + 6.0 * s, [0.02, 0.04, 0.09, 0.85]);
            u.rect(mx, my, map, map, [0.20, 0.21, 0.24, 0.92]);
            for i in 1..5 {
                let o = map * i as f32 / 5.0;
                u.rect(mx + o, my, s, map, [0.45, 0.50, 0.60, 0.4]);
                u.rect(mx, my + o, map, s, [0.45, 0.50, 0.60, 0.4]);
            }
            for p in self.world.pieces.values() {
                let (a, b) = p.key.aabb();
                let c = if p.perm { [0.30, 0.85, 1.25] } else { mesh::material_color(p.mat) };
                let t = 1.6 * s;
                let (x0, z0) = (mx + a.x * k, my + a.z * k);
                let (pw, ph) = (((b.x - a.x) * k).max(t), ((b.z - a.z) * k).max(t));
                let alpha = if p.key.is_box() && p.key.slot != Slot::Floor { 1.0 } else { 0.6 };
                u.rect(x0 - if pw <= t { t * 0.5 } else { 0.0 }, z0 - if ph <= t { t * 0.5 } else { 0.0 }, pw, ph, [c[0] * 0.8, c[1] * 0.8, c[2] * 0.8, alpha]);
            }
            // Le joueur : une flèche tournée dans le sens du regard.
            let (px, pz) = (mx + self.body.pos.x * k, my + self.body.pos.z * k);
            let (fx, fz) = (self.yaw.sin(), self.yaw.cos());
            let (r1, r2) = (9.0 * s, 6.0 * s);
            let tip = [px + fx * r1, pz + fz * r1];
            let left = [px - fx * r2 - fz * r2, pz - fz * r2 + fx * r2];
            let right = [px - fx * r2 + fz * r2, pz - fz * r2 - fx * r2];
            let back = [px - fx * 2.0 * s, pz - fz * 2.0 * s];
            let dark: Color = [0.02, 0.04, 0.09, 1.0];
            let grow = |p: [f32; 2]| [px + (p[0] - px) * 1.35, pz + (p[1] - pz) * 1.35];
            u.quad([grow(tip), grow(left), grow(back), grow(right)], dark);
            let c = mesh::PLAYER_COLORS[me.id as usize % 8];
            u.quad([tip, left, back, right], [c[0], c[1], c[2], 1.0]);
            u.label_c(mx + map * 0.5, my + 2.0 * s, 12.0 * s, "N", [1.0, 0.82, 0.16, 1.0]);
        }

        // Énergie de sprint : une fine jauge, visible seulement quand elle est entamée.
        if me.alive && self.body.spent > 0.01 {
            let (bw, bh) = (150.0 * s, 5.0 * s);
            let (x, y) = (cx - bw * 0.5, h - 84.0 * s);
            let col = if self.body.tired { [1.0, 0.35, 0.25, 0.95] } else { [1.0, 0.86, 0.25, 0.95] };
            u.rect(x - 1.5 * s, y - 1.5 * s, bw + 3.0 * s, bh + 3.0 * s, [0.0, 0.0, 0.0, 0.5]);
            u.rect(x, y, bw * (1.0 - self.body.spent), bh, col);
        }

        // Vie de l'objet du décor que l'on vient de frapper.
        if let Some((id, hp, t)) = self.prop_hit.filter(|h| now - h.2 < 2.5) {
            if let Some(p) = shared::props::props().get(id as usize) {
                let (bw, bh) = (150.0 * s, 9.0 * s);
                let (x, y) = (cx - bw * 0.5, cy - 74.0 * s);
                let _ = t;
                u.rect(x - 2.0 * s, y - 2.0 * s, bw + 4.0 * s, bh + 4.0 * s, [0.0, 0.0, 0.0, 0.55]);
                u.rect(x, y, bw * (hp / p.max_hp()).clamp(0.0, 1.0), bh, [0.36, 0.86, 0.26, 1.0]);
                u.label_c(cx, y - 20.0 * s, 15.0 * s, &format!("{:.0} | {:.0}", hp.max(0.0), p.max_hp()), WHITE);
            }
        }

        // Vie de la pièce visée.
        if self.edit.is_none() && me.alive {
            let (o, d, _) = self.aim_ray();
            if let Some(p) = raycast_world(&self.world, o, d, 30.0).and_then(|hit| self.world.pieces.get(&hit.key)).filter(|p| !p.perm) {
                let (bw, bh) = (150.0 * s, 9.0 * s);
                let (x, y) = (cx - bw * 0.5, cy - 74.0 * s);
                let frac = (p.hp / p.mat.max_hp()).clamp(0.0, 1.0);
                u.rect(x - 2.0 * s, y - 2.0 * s, bw + 4.0 * s, bh + 4.0 * s, [0.0, 0.0, 0.0, 0.55]);
                u.rect(x, y, bw * frac, bh, [0.36, 0.86, 0.26, 1.0]);
                u.label_c(cx, y - 20.0 * s, 15.0 * s, &format!("{:.0} | {:.0}", p.hp.max(0.0), p.mat.max_hp()), WHITE);
            }
        }

        // Battle Royale : attente, traversée, descente.
        if shared::terrain::is_island() && me.alive {
            if self.match_phase == 0 {
                let left = (self.match_at - now).max(0.0).ceil();
                u.label_c(cx, h * 0.16, 30.0 * s, "EN ATTENTE DES JOUEURS", WHITE);
                u.label_c(cx, h * 0.16 + 38.0 * s, 22.0 * s, &format!("Départ dans {left:.0} s"), ACCENT);
            } else if me.bus {
                let key = self.key_label(Bind::Jump);
                hint(u, cx, h * 0.72, s, &[(key.as_str(), "SAUTER")]);
            } else if me.air == 1 {
                let above = (self.body.pos.y - shared::terrain::ground(self.body.pos.x, self.body.pos.z)).max(0.0);
                u.label_c(cx, h * 0.72, 18.0 * s, &format!("CHUTE LIBRE — {above:.0} m — planeur automatique à {GLIDE_AT:.0} m"), WHITE);
            } else if me.air == 2 {
                u.label_c(cx, h * 0.72, 18.0 * s, "PLANEUR", WHITE);
            }
        }

        // Bannière d'élimination.
        if let Some((name, ttl)) = self.banner.as_ref().filter(|b| b.1 > 0.0) {
            let a = ttl.min(0.5) * 2.0;
            u.label_c(cx, h * 0.26, 16.0 * s, "ÉLIMINATION", [1.0, 0.82, 0.16, a]);
            u.label_c(cx, h * 0.26 + 20.0 * s, 34.0 * s, name, [1.0, 1.0, 1.0, a]);
        }

        // Voile rouge quand on encaisse des dégâts.
        if self.hurt > 0.0 {
            let a = (self.hurt / 0.4).min(1.0) * 0.55;
            let (c0, c1): (Color, Color) = ([0.95, 0.08, 0.08, a], [0.95, 0.08, 0.08, 0.0]);
            let t = 110.0 * s;
            u.quad_c([[0.0, 0.0], [w, 0.0], [w, t], [0.0, t]], [c0, c0, c1, c1]);
            u.quad_c([[0.0, h], [w, h], [w, h - t], [0.0, h - t]], [c0, c0, c1, c1]);
            u.quad_c([[0.0, 0.0], [0.0, h], [t, h], [t, 0.0]], [c0, c0, c1, c1]);
            u.quad_c([[w, 0.0], [w, h], [w - t, h], [w - t, 0.0]], [c0, c0, c1, c1]);
        }

        // Chiffres de dégâts flottants.
        for (p, dmg, head, ttl, shield) in &self.dmg_nums {
            let clip = view_proj * p.extend(1.0);
            if clip.w <= 0.1 {
                continue;
            }
            let age = 0.9 - ttl;
            let x = (clip.x / clip.w * 0.5 + 0.5) * w + 26.0 * s;
            let y = (0.5 - clip.y / clip.w * 0.5) * h - (30.0 + 70.0 * age) * s;
            let pop = 1.0 + 0.5 * (1.0 - (age / 0.12).min(1.0));
            // Jaune : tête. Bleu : le bouclier encaisse. Blanc : la vie.
            let col = if *head { [1.0, 0.84, 0.12, (ttl / 0.3).min(1.0)] } else if *shield { [0.36, 0.78, 1.0, (ttl / 0.3).min(1.0)] } else { [1.0, 1.0, 1.0, (ttl / 0.3).min(1.0)] };
            u.label_c(x, y, (if *head { 34.0 } else { 28.0 }) * s * pop, &dmg.to_string(), col);
        }

        // Lunette du sniper : cache noir percé d'un cercle, avec un réticule fin.
        if self.scoped() {
            let r = h * 0.44;
            let far = w + h;
            let black: Color = [0.0, 0.0, 0.0, 1.0];
            for i in 0..48 {
                let (a0, a1) = (i as f32 / 48.0 * std::f32::consts::TAU, (i + 1) as f32 / 48.0 * std::f32::consts::TAU);
                let p = |a: f32, d: f32| [cx + a.cos() * d, cy + a.sin() * d];
                u.quad([p(a0, r), p(a1, r), p(a1, far), p(a0, far)], black);
                u.quad([p(a0, r - 5.0 * s), p(a1, r - 5.0 * s), p(a1, r), p(a0, r)], [0.0, 0.0, 0.0, 0.6]);
            }
            u.rect(cx - r, cy - s, r - 26.0 * s, 2.0 * s, black);
            u.rect(cx + 26.0 * s, cy - s, r - 26.0 * s, 2.0 * s, black);
            u.rect(cx - s, cy + 26.0 * s, 2.0 * s, r - 26.0 * s, black);
            u.rect(cx - s, cy - r, 2.0 * s, r - 26.0 * s, black);
            u.rect(cx - 12.0 * s, cy - 0.5 * s, 24.0 * s, s, [0.9, 0.1, 0.1, 1.0]);
            u.rect(cx - 0.5 * s, cy - 12.0 * s, s, 24.0 * s, [0.9, 0.1, 0.1, 1.0]);
        }

        // Réticule.
        let editing = self.edit.is_some();
        let ch: Color = if self.hit_flash > 0.0 { [1.0, 0.25, 0.2, 1.0] } else { WHITE };
        let dark: Color = [0.0, 0.0, 0.0, 0.55];
        match self.mode {
            Mode::Weapon(_) if self.scoped() => {}
            Mode::Weapon(wp) if !editing => {
                let base = if wp >= FIRST_ITEM { 5.0 } else { 4.0 + WEAPONS[wp as usize].spread * 170.0 };
                let gap = (base * if self.zoomed() { 0.55 } else { 1.0 } + self.kick * 7.0) * s;
                let (len, t) = (9.0 * s, 2.5 * s);
                for (dx, dy) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    let a = [cx + dx * gap, cy + dy * gap];
                    let b = [cx + dx * (gap + len), cy + dy * (gap + len)];
                    u.line(a, b, t + 2.0 * s, dark);
                    u.line(a, b, t, ch);
                }
                u.circle(cx, cy, 2.6 * s, dark);
                u.circle(cx, cy, 1.6 * s, ch);
            }
            _ => {
                let col: Color = if editing { [0.5, 0.82, 1.0, 1.0] } else { WHITE };
                let (r, l, t) = (20.0 * s, 9.0 * s, 2.2 * s);
                for (dx, dy) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                    let c = [cx + dx * r, cy + dy * r];
                    u.line(c, [c[0] - dx * l, c[1]], t, col);
                    u.line(c, [c[0], c[1] - dy * l], t, col);
                }
                u.circle(cx, cy, 2.2 * s, col);
            }
        }
        if self.hit_flash > 0.0 {
            let (a, b) = (8.0 * s, 18.0 * s);
            for (dx, dy) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                u.line([cx + dx * a, cy + dy * a], [cx + dx * b, cy + dy * b], 3.0 * s, [1.0, 1.0, 1.0, (self.hit_flash / 0.18).min(1.0)]);
            }
        }

        // Bouclier et vie : barres fines en bas, au centre.
        let bw = 330.0 * s;
        let bx = cx - bw * 0.5;
        let bars: [(i16, i16, Color, f32, f32); 2] = [
            (me.shield, MAX_SHIELD, [0.20, 0.62, 1.0, 1.0], h - 62.0 * s, 11.0 * s),
            (me.hp, MAX_HP, [0.36, 0.86, 0.26, 1.0], h - 46.0 * s, 16.0 * s),
        ];
        for (i, (val, max, col, y, bh)) in bars.iter().enumerate() {
            u.rect(bx - 2.0 * s, y - 2.0 * s, bw + 4.0 * s, bh + 4.0 * s, [0.0, 0.0, 0.0, 0.45]);
            u.rect(bx, *y, bw, *bh, [0.10, 0.12, 0.16, 0.65]);
            let frac = (*val as f32 / *max as f32).clamp(0.0, 1.0);
            u.rect(bx, *y, bw * frac, *bh, *col);
            u.rect(bx, *y, bw * frac, bh * 0.35, [1.0, 1.0, 1.0, 0.22]);
            // Pictogramme : bouclier ou croix.
            let (ix, iy) = (bx - 20.0 * s, y + bh * 0.5);
            if i == 0 {
                u.quad([[ix - 6.0 * s, iy - 6.0 * s], [ix + 6.0 * s, iy - 6.0 * s], [ix + 6.0 * s, iy + 1.0 * s], [ix - 6.0 * s, iy + 1.0 * s]], WHITE);
                u.tri([[ix - 6.0 * s, iy + 1.0 * s], [ix + 6.0 * s, iy + 1.0 * s], [ix, iy + 8.0 * s]], WHITE);
            } else {
                u.rect(ix - 2.0 * s, iy - 7.0 * s, 4.0 * s, 14.0 * s, WHITE);
                u.rect(ix - 7.0 * s, iy - 2.0 * s, 14.0 * s, 4.0 * s, WHITE);
            }
            u.label_r(bx - 34.0 * s, y + bh * 0.5 - 11.0 * s, 20.0 * s, &val.to_string(), WHITE);
        }
        // Munitions au-dessus des barres.
        if let (Mode::Weapon(wp @ RIFLE..=LAST_GUN), false) = (self.mode, editing) {
            let stats = &WEAPONS[wp as usize];
            if stats.mag > 0 {
                let ammo = me.ammo[wp as usize - 1];
                let col = if ammo == 0 { [1.0, 0.35, 0.3, 1.0] } else { WHITE };
                u.label_r(cx - 6.0 * s, h - 104.0 * s, 32.0 * s, &ammo.to_string(), col);
                // Chargeur | réserve du type de munitions de l'arme.
                let reserve = me.reserve[ammo_type(wp)];
                u.label(cx + 6.0 * s, h - 96.0 * s, 20.0 * s, &format!("| {reserve}"), if reserve == 0 { [1.0, 0.45, 0.4, 1.0] } else { SOFT });
                if crate::models::kit().is_some() {
                    // Type de munition de l'arme tenue.
                    use crate::models::*;
                    let kind = match wp {
                        RIFLE => ICON_AMMO_RIFLE,
                        SHOTGUN => ICON_AMMO_SHELL,
                        SNIPER => ICON_AMMO_HEAVY,
                        ROCKET => ICON_AMMO_ROCKET,
                        _ => ICON_AMMO_LIGHT,
                    };
                    u.icon(kind, cx + 62.0 * s, h - 112.0 * s, 36.0 * s, WHITE);
                }
            } else {
                // Minigun : jauge de mise en rotation.
                let (rw, rh) = (150.0 * s, 8.0 * s);
                u.rect(cx - rw * 0.5 - 2.0 * s, h - 92.0 * s - 2.0 * s, rw + 4.0 * s, rh + 4.0 * s, [0.0, 0.0, 0.0, 0.5]);
                u.rect(cx - rw * 0.5, h - 92.0 * s, rw * self.spin, rh, if self.spin >= 1.0 { [1.0, 0.45, 0.15, 1.0] } else { ACCENT });
            }
        }

        // Barre d'inventaire en bas à droite : la pioche puis cinq cases à remplir au sol.
        let (slot, gap) = (62.0 * s, 7.0 * s);
        let inv_x = w - 24.0 * s - 6.0 * slot - 5.0 * gap;
        let inv_y = h - 50.0 * s - slot;
        for i in 0..6 {
            let item = self.slot_item(i);
            let sel = item.is_some_and(|id| self.mode == Mode::Weapon(id)) && !editing;
            let grow = if sel { 5.0 * s } else { 0.0 };
            let x = inv_x + i as f32 * (slot + gap) - grow;
            let y = inv_y - grow * 2.0;
            let size = slot + 2.0 * grow;
            let b = if sel { 3.0 * s } else { 1.5 * s };
            u.rect(x - b, y - b, size + 2.0 * b, size + 2.0 * b, if sel { WHITE } else { [1.0, 1.0, 1.0, 0.35] });
            match item {
                Some(id) => {
                    let (count, empty) = held_count(&me, id);
                    let c = held_tint(id);
                    u.quad_c(
                        [[x, y], [x + size, y], [x + size, y + size], [x, y + size]],
                        [[c[0], c[1], c[2], 0.95], [c[0], c[1], c[2], 0.95], [c[0] * 0.45, c[1] * 0.45, c[2] * 0.45, 0.95], [c[0] * 0.45, c[1] * 0.45, c[2] * 0.45, 0.95]],
                    );
                    if crate::models::rigs().is_empty() {
                        icon_held(u, id, x + size * 0.5, y + size * 0.5, size * 0.34);
                    } else {
                        // Image du vrai modèle, avec une ombre portée.
                        let pad = size * 0.04;
                        u.icon(id as usize, x + pad + 2.0 * s, y + pad + 3.0 * s, size - 2.0 * pad, [0.0, 0.0, 0.0, 0.45]);
                        u.icon(id as usize, x + pad, y + pad, size - 2.0 * pad, WHITE);
                    }
                    if let Some(n) = count {
                        u.label_r(x + size - 4.0 * s, y + size - 21.0 * s, 17.0 * s, &n.to_string(), if empty { [1.0, 0.4, 0.35, 1.0] } else { WHITE });
                    }
                    if sel {
                        u.label_r(w - 24.0 * s, y - 28.0 * s, 19.0 * s, held_name(id), WHITE);
                    }
                }
                None => u.rect(x, y, size, size, [0.05, 0.07, 0.12, 0.55]),
            }
            let kx = inv_x + i as f32 * (slot + gap) + slot * 0.5;
            u.rect(kx - 10.0 * s, inv_y + slot + 11.0 * s, 20.0 * s, 18.0 * s, [0.0, 0.0, 0.0, 0.5]);
            let key = self.key_label(SLOT_BINDS[i]);
            u.label_c(kx, inv_y + slot + 12.0 * s, 15.0 * s, &key, WHITE);
        }

        // Objet à portée : invitation à le ramasser.
        if let (Some((_, open)), true, false) = (self.near_door(), me.alive, editing) {
            let key = self.key_label(Bind::Pickup);
            hint(u, cx, cy + 96.0 * s, s, &[(key.as_str(), if open { "Fermer la PORTE" } else { "Ouvrir la PORTE" })]);
        } else if let (Some((_, item)), true, false) = (self.nearest_loot(), me.alive, editing || self.scoped()) {
            let key = self.key_label(Bind::Pickup);
            let full = me.inv.iter().all(|x| *x != 0) && !me.inv.contains(&item);
            let verb = if full { "Échanger contre" } else { "Ramasser" };
            hint(u, cx, cy + 96.0 * s, s, &[(key.as_str(), &format!("{verb} {}", held_name(item)))]);
        } else if let (Some(id), true, false) = (self.near_container(), me.alive, editing) {
            let key = self.key_label(Bind::Pickup);
            let what = if containers()[id as usize].3 { "Ouvrir le COFFRE" } else { "Ouvrir la CAISSE DE MUNITIONS" };
            hint(u, cx, cy + 96.0 * s, s, &[(key.as_str(), what)]);
        } else if let (Some((_, open)), true, false) = (self.near_door(), me.alive, editing) {
            let key = self.key_label(Bind::Pickup);
            hint(u, cx, cy + 96.0 * s, s, &[(key.as_str(), if open { "Fermer la PORTE" } else { "Ouvrir la PORTE" })]);
        } else if let (Some(id), true, false) = (self.near_fire(), me.alive, editing) {
            let key = self.key_label(Bind::Pickup);
            let what = if self.fires_spent.contains(&id) { format!("Rallumer le FEU DE CAMP ({FIRE_WOOD} bois)") } else { "Allumer le FEU DE CAMP".to_string() };
            hint(u, cx, cy + 96.0 * s, s, &[(key.as_str(), what.as_str())]);
        } else if self.near_reset() && me.alive && !editing {
            let key = self.key_label(Bind::Pickup);
            hint(u, cx, cy + 96.0 * s, s, &[(key.as_str(), "Effacer toutes les constructions")]);
        }

        // Pièces de construction : cases bleutées au-dessus des armes.
        let bs = 52.0 * s;
        let build_x = w - 26.0 * s - 4.0 * bs - 3.0 * gap;
        let build_y = inv_y - bs - 44.0 * s;
        let pieces = [Bind::Wall, Bind::Floor, Bind::Ramp, Bind::Cone].map(|b| self.key_label(b));
        for (i, key) in pieces.iter().enumerate() {
            let sel = self.mode == Mode::Build(i as u8) && !editing;
            let x = build_x + i as f32 * (bs + gap);
            let b = if sel { 3.0 * s } else { 1.5 * s };
            u.rect(x - b, build_y - b, bs + 2.0 * b, bs + 2.0 * b, if sel { WHITE } else { [0.65, 0.85, 1.0, 0.45] });
            let real = crate::models::kit().is_some();
            // Fond plus sombre sous les vraies pièces, pour qu'elles ressortent.
            u.rect(x, build_y, bs, bs, match (sel, real) {
                (true, false) => [0.16, 0.50, 0.92, 0.92],
                (false, false) => [0.10, 0.28, 0.52, 0.72],
                (true, true) => [0.08, 0.26, 0.55, 0.95],
                (false, true) => [0.04, 0.10, 0.22, 0.82],
            });
            if crate::models::kit().is_some() {
                // La vraie pièce, dans le matériau choisi.
                let pad = bs * 0.02;
                u.icon(crate::models::ICON_BUILD + self.mat * 4 + i, x + pad, build_y + pad, bs - 2.0 * pad, WHITE);
            } else {
                icon_piece(u, i, x + bs * 0.5, build_y + bs * 0.5, bs * 0.30, [0.74, 0.90, 1.0, if sel { 1.0 } else { 0.85 }]);
            }
            u.label_c(x + bs * 0.5, build_y - 22.0 * s, 15.0 * s, key, WHITE);
        }

        // Matériaux : pictogramme et quantité, au-dessus des pièces.
        let real = crate::models::kit().is_some();
        let ms = if real { 46.0 * s } else { 40.0 * s };
        let mat_x = w - 26.0 * s - 3.0 * ms - 2.0 * 16.0 * s;
        let mat_y = build_y - ms - 66.0 * s;
        for i in 0..3 {
            let sel = i == self.mat;
            let x = mat_x + i as f32 * (ms + 16.0 * s);
            let c = mesh::material_color(Material::ALL[i]);
            if real {
                // Le vrai matériau : rondins, brique, poutrelle.
                if sel {
                    u.rrect(x - 5.0 * s, mat_y - 5.0 * s, ms + 10.0 * s, ms + 10.0 * s, 8.0 * s, [1.0, 1.0, 1.0, 0.30]);
                }
                u.icon(crate::models::ICON_MATERIAL + i, x + 2.0 * s, mat_y + 3.0 * s, ms, [0.0, 0.0, 0.0, 0.45]);
                u.icon(crate::models::ICON_MATERIAL + i, x, mat_y, ms, [1.0, 1.0, 1.0, if sel { 1.0 } else { 0.82 }]);
                u.label_c(x + ms * 0.5, mat_y + ms + 4.0 * s, 17.0 * s, &me.mats[i].to_string(), if sel { WHITE } else { SOFT });
                continue;
            }
            if sel {
                u.rect(x - 4.0 * s, mat_y - 4.0 * s, ms + 8.0 * s, ms + 8.0 * s, WHITE);
            }
            u.rect(x - 1.5 * s, mat_y - 1.5 * s, ms + 3.0 * s, ms + 3.0 * s, [0.0, 0.0, 0.0, 0.55]);
            u.rect(x, mat_y, ms, ms, [c[0], c[1], c[2], 1.0]);
            match i {
                0 => {
                    for k in 1..4 {
                        u.rect(x + ms * 0.25 * k as f32 - s, mat_y, 2.0 * s, ms, [0.0, 0.0, 0.0, 0.28]);
                    }
                }
                1 => {
                    for k in 1..3 {
                        u.rect(x, mat_y + ms * k as f32 / 3.0 - s, ms, 2.0 * s, [1.0, 1.0, 1.0, 0.45]);
                    }
                    u.rect(x + ms * 0.5 - s, mat_y, 2.0 * s, ms / 3.0, [1.0, 1.0, 1.0, 0.45]);
                    u.rect(x + ms * 0.25 - s, mat_y + ms / 3.0, 2.0 * s, ms / 3.0, [1.0, 1.0, 1.0, 0.45]);
                    u.rect(x + ms * 0.75 - s, mat_y + ms / 3.0, 2.0 * s, ms / 3.0, [1.0, 1.0, 1.0, 0.45]);
                    u.rect(x + ms * 0.5 - s, mat_y + ms * 2.0 / 3.0, 2.0 * s, ms / 3.0, [1.0, 1.0, 1.0, 0.45]);
                }
                _ => {
                    u.quad([[x, mat_y + ms * 0.55], [x + ms * 0.55, mat_y], [x + ms * 0.8, mat_y], [x, mat_y + ms * 0.8]], [1.0, 1.0, 1.0, 0.28]);
                    for (dx, dy) in [(0.14, 0.14), (0.86, 0.14), (0.14, 0.86), (0.86, 0.86)] {
                        u.circle(x + ms * dx, mat_y + ms * dy, 2.2 * s, [0.9, 0.94, 1.0, 0.9]);
                    }
                }
            }
            u.label_c(x + ms * 0.5, mat_y + ms + 4.0 * s, 17.0 * s, &me.mats[i].to_string(), if sel { WHITE } else { SOFT });
        }

        // Éliminations (sous la minimap) et journal.
        let kills = me.kills.to_string();
        u.label_r(w - 24.0 * s, my + map + 12.0 * s, 28.0 * s, &kills, WHITE);
        let kw2 = u.text_w(&kills, 28.0 * s);
        u.label_r(w - 34.0 * s - kw2, my + map + 20.0 * s, 15.0 * s, "ÉLIMINATIONS", SOFT);
        for (i, (line, ttl)) in self.feed.iter().rev().take(5).enumerate() {
            let a = ttl.min(1.0);
            u.label(26.0 * s, h * 0.62 + i as f32 * 24.0 * s, 16.0 * s, line, [1.0, 1.0, 1.0, a]);
        }

        // Écran carte (touche Carte) : les scores dans un bandeau à gauche, la carte en grand à droite.
        if self.map_open && self.screen == Screen::Playing {
            // Fond opaque : on ne voit plus le jeu derrière la carte.
            u.rect(0.0, 0.0, w, h, [0.03, 0.06, 0.12, 1.0]);
            let band = (w * 0.30).max(330.0 * s);
            u.rect(0.0, 0.0, band, h, [0.02, 0.04, 0.09, 1.0]);
            u.rect(band, 0.0, 2.0 * s, h, [1.0, 0.82, 0.16, 0.85]);
            let (x, pw) = (22.0 * s, band - 44.0 * s);
            let mut rows: Vec<PlayerSnap> = self.remotes.values().map(|r| r.snap).chain([me]).collect();
            rows.sort_by(|a, b| b.kills.cmp(&a.kills).then(a.deaths.cmp(&b.deaths)).then(a.id.cmp(&b.id)));
            u.label(x, 34.0 * s, 30.0 * s, "SCORES", ACCENT);
            u.label(x, 72.0 * s, 15.0 * s, &format!("{} joueur(s)   ping {:.0} ms", rows.len(), self.ping), SOFT);
            if shared::terrain::is_island() {
                let phase = match self.match_phase {
                    0 => format!("En attente : départ dans {:.0} s", (self.match_at - now).max(0.0).ceil()),
                    1 => "Traversée en dirigeable".to_string(),
                    _ => format!("{} joueur(s) en vie", rows.iter().filter(|r| r.alive).count()),
                };
                u.label(x, 94.0 * s, 15.0 * s, &phase, SOFT);
            }
            let row_h = 40.0 * s;
            let cols = [x + pw - 118.0 * s, x + pw - 62.0 * s, x + pw - 8.0 * s];
            let head_y = 132.0 * s;
            u.label(x + 34.0 * s, head_y, 13.0 * s, "JOUEUR", SOFT);
            for (c, t) in cols.iter().zip(["ÉLIM.", "MORTS", "RATIO"]) {
                u.label_r(*c, head_y, 13.0 * s, t, SOFT);
            }
            for (i, r) in rows.iter().enumerate() {
                let ry = head_y + 24.0 * s + i as f32 * row_h;
                let mine = r.id == me.id;
                u.rrect(x - 8.0 * s, ry, pw + 16.0 * s, row_h - 6.0 * s, 7.0 * s, if mine { [1.0, 0.82, 0.16, 0.22] } else { [1.0, 1.0, 1.0, 0.07] });
                let c = mesh::PLAYER_COLORS[r.id as usize % 8];
                u.circle(x + 12.0 * s, ry + (row_h - 6.0 * s) * 0.5, 8.0 * s, [c[0], c[1], c[2], 1.0]);
                let name = self.name_of(r.id);
                u.label(x + 34.0 * s, ry + 7.0 * s, 18.0 * s, &name, if r.alive { WHITE } else { SOFT });
                let ratio = r.kills as f32 / (r.deaths.max(1)) as f32;
                for (c, t) in cols.iter().zip([r.kills.to_string(), r.deaths.to_string(), format!("{ratio:.1}")]) {
                    u.label_r(*c, ry + 7.0 * s, 18.0 * s, &t, WHITE);
                }
            }
            // La carte occupe le reste de l'écran.
            let area = w - band;
            let big = (h * 0.84).min(area * 0.90);
            let (bx, by) = (band + (area - big) * 0.5, (h - big) * 0.5 + 10.0 * s);
            if shared::terrain::is_island() {
                let (wx0, wz0, span) = self.map_window();
                self.island_map(u, bx, by, big, wx0, wz0, span, true, s, now, &me);
                if self.map_zoom > 1.01 {
                    u.label_r(bx + big, by + big + 8.0 * s, 14.0 * s, &format!("× {:.1}", self.map_zoom), SOFT);
                }
            } else {
                // Arène : la plateforme et les constructions vues de dessus.
                let k = big / (ARENA as f32 * CELL);
                u.rect(bx - 4.0 * s, by - 4.0 * s, big + 8.0 * s, big + 8.0 * s, [0.02, 0.04, 0.09, 0.95]);
                u.rect(bx, by, big, big, [0.20, 0.21, 0.24, 1.0]);
                for i in 1..10 {
                    let o = big * i as f32 / 10.0;
                    u.rect(bx + o, by, s, big, [0.45, 0.50, 0.60, 0.35]);
                    u.rect(bx, by + o, big, s, [0.45, 0.50, 0.60, 0.35]);
                }
                for p in self.world.pieces.values() {
                    let (a, b) = p.key.aabb();
                    let c = if p.perm { [0.30, 0.85, 1.25] } else { mesh::material_color(p.mat) };
                    let t = 2.4 * s;
                    let (qw, qh) = (((b.x - a.x) * k).max(t), ((b.z - a.z) * k).max(t));
                    let alpha = if p.key.is_box() && p.key.slot != Slot::Floor { 1.0 } else { 0.6 };
                    u.rect(bx + a.x * k - if qw <= t { t * 0.5 } else { 0.0 }, by + a.z * k - if qh <= t { t * 0.5 } else { 0.0 }, qw, qh, [c[0] * 0.8, c[1] * 0.8, c[2] * 0.8, alpha]);
                }
                for r in self.remotes.values().filter(|r| r.snap.alive) {
                    let c = mesh::PLAYER_COLORS[r.snap.id as usize % 8];
                    u.circle(bx + r.pos().x * k, by + r.pos().z * k, 6.0 * s, [c[0], c[1], c[2], 1.0]);
                }
                let c = mesh::PLAYER_COLORS[me.id as usize % 8];
                map_arrow(u, bx + self.body.pos.x * k, by + self.body.pos.z * k, self.yaw, 13.0 * s, [c[0], c[1], c[2], 1.0]);
            }
            let key = self.key_label(Bind::Map);
            hint(u, x + pw * 0.5, h - 124.0 * s, s, &[("Molette", "ZOOM"), ("Glisser", "DÉPLACER")]);
            hint(u, x + pw * 0.5, h - 84.0 * s, s, &[("Clic", "REPÈRE"), ("Clic droit", "EFFACER")]);
            hint(u, x + pw * 0.5, h - 44.0 * s, s, &[(key.as_str(), "FERMER")]);
        }

        // Inventaire (touche Inventaire) : un panneau à droite, comme dans Fortnite.
        if self.inv_open && self.screen == Screen::Playing {
            use crate::models::*;
            let pw = (w * 0.36).max(420.0 * s);
            let (px, py, ph) = (w - pw - 24.0 * s, h * 0.07, h * 0.86);
            u.rect(px - 3.0 * s, py - 3.0 * s, pw + 6.0 * s, ph + 6.0 * s, [1.0, 1.0, 1.0, 0.16]);
            u.rect(px, py, pw, ph, [0.03, 0.05, 0.11, 0.975]);
            let pad = 22.0 * s;
            let (x, iw) = (px + pad, pw - 2.0 * pad);
            u.label(x, py + 16.0 * s, 28.0 * s, "INVENTAIRE", ACCENT);
            let real = kit().is_some();
            // Ressources : les trois matériaux.
            let mut y = py + 64.0 * s;
            u.label(x, y, 13.0 * s, "RESSOURCES", SOFT);
            y += 22.0 * s;
            let cell = 62.0 * s;
            for (i, name) in ["BOIS", "BRIQUE", "MÉTAL"].iter().enumerate() {
                let cx0 = x + i as f32 * (cell + 10.0 * s);
                u.rect(cx0, y, cell, cell, [1.0, 1.0, 1.0, 0.08]);
                if real {
                    u.icon(ICON_MATERIAL + i, cx0 + 5.0 * s, y + 2.0 * s, cell - 10.0 * s, WHITE);
                } else {
                    let c = mesh::material_color(Material::ALL[i]);
                    u.rect(cx0 + 14.0 * s, y + 12.0 * s, cell - 28.0 * s, cell - 28.0 * s, [c[0], c[1], c[2], 1.0]);
                }
                u.label_c(cx0 + cell * 0.5, y + cell + 3.0 * s, 17.0 * s, &me.mats[i].to_string(), WHITE);
                u.label_c(cx0 + cell * 0.5, y + cell + 23.0 * s, 11.0 * s, name, SOFT);
            }
            // Munitions : la réserve de chaque type.
            y += cell + 52.0 * s;
            u.label(x, y, 13.0 * s, "MUNITIONS", SOFT);
            y += 22.0 * s;
            let ammo = [(ICON_AMMO_LIGHT, "LÉGÈRES"), (ICON_AMMO_RIFLE, "MOYENNES"), (ICON_AMMO_HEAVY, "LOURDES"), (ICON_AMMO_SHELL, "CARTOUCHES"), (ICON_AMMO_ROCKET, "ROQUETTES")];
            let acell = ((iw - 4.0 * 8.0 * s) / 5.0).min(cell);
            for (i, (icon, name)) in ammo.iter().enumerate() {
                let cx0 = x + i as f32 * (acell + 8.0 * s);
                u.rect(cx0, y, acell, acell, [1.0, 1.0, 1.0, 0.08]);
                if real {
                    u.icon(*icon, cx0 + 4.0 * s, y + 2.0 * s, acell - 8.0 * s, WHITE);
                }
                let n = me.reserve[i];
                u.label_c(cx0 + acell * 0.5, y + acell + 3.0 * s, 17.0 * s, &n.to_string(), if n == 0 { SOFT } else { WHITE });
                u.label_c(cx0 + acell * 0.5, y + acell + 23.0 * s, 10.0 * s, name, SOFT);
            }
            // Objet tenu : bandeau à sa couleur, puis ses caractéristiques.
            y += acell + 54.0 * s;
            if let Mode::Weapon(id) = self.mode {
                let c = held_tint(id);
                u.rect(px, y, pw, 62.0 * s, [c[0], c[1], c[2], 0.95]);
                if !rigs().is_empty() {
                    u.icon(id as usize, x - 4.0 * s, y + 3.0 * s, 56.0 * s, WHITE);
                }
                u.label(x + 62.0 * s, y + 8.0 * s, 22.0 * s, held_name(id), WHITE);
                let kind = if id >= FIRST_ITEM {
                    "Soin"
                } else if id == PICKAXE {
                    "Outil"
                } else {
                    "Arme"
                };
                u.label(x + 62.0 * s, y + 36.0 * s, 14.0 * s, kind, [1.0, 1.0, 1.0, 0.85]);
                y += 74.0 * s;
                let lines: Vec<String> = if id >= FIRST_ITEM {
                    let st = &ITEMS[(id - FIRST_ITEM) as usize];
                    vec![
                        if st.hp > 0 { format!("Rend {} points de vie (jusqu'à {})", st.hp, st.cap) } else { format!("Rend {} points de bouclier (jusqu'à {})", st.shield, st.cap) },
                        format!("Temps d'utilisation : {:.1} s", st.time),
                    ]
                } else if id == PICKAXE {
                    vec!["Casse le décor et les constructions.".into(), "Récolte bois, brique et métal.".into()]
                } else {
                    let st = &WEAPONS[id as usize];
                    let mut l = vec![format!("Dégâts : {:.0}{}", st.dmg, if st.pellets > 1 { format!(" × {} plombs", st.pellets) } else { String::new() }), format!("Cadence : {:.1} tirs/s", 1.0 / st.interval.max(0.01))];
                    if st.mag > 0 {
                        l.push(format!("Chargeur : {} / {}   réserve : {}", me.ammo[id as usize - 1], st.mag, me.reserve[ammo_type(id)]));
                        l.push(format!("Rechargement : {:.1} s", st.reload));
                    }
                    l
                };
                for line in &lines {
                    u.label(x, y, 15.0 * s, line, [1.0, 1.0, 1.0, 0.9]);
                    y += 22.0 * s;
                }
            }
            // Les six cases, en bas du panneau.
            let gap = 8.0 * s;
            let slot = (iw - 5.0 * gap) / 6.0;
            let sy = py + ph - slot - 62.0 * s;
            self.ui_slots.borrow_mut().clear();
            for i in 0..6 {
                let item = self.slot_item(i);
                let sel = item.is_some_and(|id| self.mode == Mode::Weapon(id));
                let sx = x + i as f32 * (slot + gap);
                self.ui_slots.borrow_mut().push(([sx, sy, slot, slot], i));
                // Case survolée par le curseur : encadrée en jaune.
                let over = self.mouse.x >= sx && self.mouse.x <= sx + slot && self.mouse.y >= sy && self.mouse.y <= sy + slot;
                let b = if sel || over { 3.0 * s } else { 1.5 * s };
                u.rect(sx - b, sy - b, slot + 2.0 * b, slot + 2.0 * b, if over { ACCENT } else if sel { WHITE } else { [1.0, 1.0, 1.0, 0.35] });
                match item {
                    Some(id) => {
                        let c = held_tint(id);
                        u.quad_c(
                            [[sx, sy], [sx + slot, sy], [sx + slot, sy + slot], [sx, sy + slot]],
                            [[c[0], c[1], c[2], 0.95], [c[0], c[1], c[2], 0.95], [c[0] * 0.45, c[1] * 0.45, c[2] * 0.45, 0.95], [c[0] * 0.45, c[1] * 0.45, c[2] * 0.45, 0.95]],
                        );
                        if rigs().is_empty() {
                            icon_held(u, id, sx + slot * 0.5, sy + slot * 0.5, slot * 0.34);
                        } else {
                            u.icon(id as usize, sx + slot * 0.04, sy + slot * 0.04, slot * 0.92, WHITE);
                        }
                        let (count, empty) = held_count(&me, id);
                        if let Some(n) = count {
                            u.label_r(sx + slot - 4.0 * s, sy + slot - 20.0 * s, 16.0 * s, &n.to_string(), if empty { [1.0, 0.4, 0.35, 1.0] } else { WHITE });
                        }
                    }
                    None => u.rect(sx, sy, slot, slot, [0.05, 0.07, 0.12, 0.6]),
                }
                let key = self.key_label(SLOT_BINDS[i]);
                u.label_c(sx + slot * 0.5, sy + slot + 5.0 * s, 14.0 * s, &key, SOFT);
            }
            let (drop, close) = (self.key_label(Bind::Drop), self.key_label(Bind::Scores));
            let _ = drop;
            hint(u, px + pw * 0.5, py + ph - 30.0 * s, s, &[("Clic", "PRENDRE"), ("Clic droit", "LÂCHER"), (close.as_str(), "FERMER")]);
        }

        // Messages contextuels.
        if !me.alive {
            u.rect(0.0, 0.0, w, h, [0.25, 0.02, 0.04, 0.35]);
            u.label_c(cx, cy - 90.0 * s, 78.0 * s, "ÉLIMINÉ", [1.0, 0.30, 0.24, 1.0]);
            let left = (RESPAWN_TIME - (now - self.died_at.unwrap_or(now))).max(0.0);
            u.label_c(cx, cy + 4.0 * s, 22.0 * s, &format!("Réapparition dans {:.0} s", left.ceil()), WHITE);
        } else if editing {
            let e = self.edit.as_ref().unwrap();
            let how = match e.key.slot {
                Slot::Ramp => "Tracer la montée",
                Slot::Cone => "Relever des coins",
                _ => "Choisir les cases",
            };
            let g = self.key_label(Bind::Edit);
            // Sous le réticule : confirmer et réinitialiser ; en bas : le geste d'édition.
            hint(u, cx, cy + 86.0 * s, s, &[(g.as_str(), "CONFIRMER"), ("Clic droit", "RÉINITIALISER")]);
            hint(u, cx, h - 160.0 * s, s, &[("Clic", how)]);
            if e.valid {
                u.label_c(cx, cy + 46.0 * s, 20.0 * s, "ÉDITION", [0.45, 0.80, 1.0, 1.0]);
            } else {
                u.label_c(cx, cy + 46.0 * s, 20.0 * s, "FORME IMPOSSIBLE", [1.0, 0.32, 0.26, 1.0]);
            }
        } else if let (true, Some(t0)) = (me.reloading, self.reload_at) {
            let dur = WEAPONS[(me.weapon as usize).clamp(1, LAST_GUN as usize)].reload;
            let frac = ((now - t0) / dur).clamp(0.0, 1.0);
            let (rw, rh) = (190.0 * s, 9.0 * s);
            u.rrect(cx - rw * 0.5 - 3.0 * s, cy + 50.0 * s - 3.0 * s, rw + 6.0 * s, rh + 6.0 * s, 7.0 * s, [0.03, 0.04, 0.09, 0.8]);
            u.rrect(cx - rw * 0.5, cy + 50.0 * s, (rw * frac).max(rh), rh, 4.5 * s, ACCENT);
            u.label_c(cx, cy + 66.0 * s, 15.0 * s, "Rechargement", WHITE);
        } else if let (true, Some(t0), Mode::Weapon(wp @ FIRST_ITEM..)) = (me.using, self.use_at, self.mode) {
            // Soin en cours : barre de progression.
            let st = &ITEMS[(wp - FIRST_ITEM) as usize];
            let frac = ((now - t0) / st.time).clamp(0.0, 1.0);
            let (rw, rh) = (240.0 * s, 12.0 * s);
            u.rrect(cx - rw * 0.5 - 3.0 * s, cy + 50.0 * s - 3.0 * s, rw + 6.0 * s, rh + 6.0 * s, 8.0 * s, [0.03, 0.04, 0.09, 0.8]);
            let col: Color = if st.hp > 0 { [0.36, 0.86, 0.26, 1.0] } else { [0.20, 0.62, 1.0, 1.0] };
            u.rrect(cx - rw * 0.5, cy + 50.0 * s, (rw * frac).max(rh), rh, 6.0 * s, col);
            u.label_c(cx, cy + 70.0 * s, 16.0 * s, &format!("{}   {:.1} s", st.name, (st.time * (1.0 - frac)).max(0.0)), WHITE);
        } else if let Mode::Weapon(wp @ FIRST_ITEM..) = self.mode {
            let i = (wp - FIRST_ITEM) as usize;
            let st = &ITEMS[i];
            let useful = (st.hp > 0 && me.hp < st.cap) || (st.shield > 0 && me.shield < st.cap);
            if me.items[i] == 0 {
                u.label_c(cx, cy + 52.0 * s, 16.0 * s, "Plus aucun en réserve", [1.0, 0.45, 0.38, 1.0]);
            } else if !useful {
                let what = if st.hp > 0 { "Vie" } else { "Bouclier" };
                u.label_c(cx, cy + 52.0 * s, 16.0 * s, &format!("{what} déjà à {} ou plus", st.cap), SOFT);
            } else {
                hint(u, cx, cy + 52.0 * s, s, &[("Clic maintenu", "Utiliser")]);
            }
        } else if let Mode::Weapon(wp @ RIFLE..=LAST_GUN) = self.mode {
            if WEAPONS[wp as usize].mag > 0 && me.ammo[wp as usize - 1] == 0 {
                if me.reserve[ammo_type(wp)] == 0 {
                    u.label_c(cx, cy + 52.0 * s, 18.0 * s, &format!("Plus de munitions {} : ouvre une caisse", AMMO_NAMES[ammo_type(wp)]), [1.0, 0.45, 0.4, 1.0]);
                } else {
                    let r = self.key_label(Bind::Reload);
                    hint(u, cx, cy + 52.0 * s, s, &[(r.as_str(), "Recharger")]);
                }
            }
        } else if let Mode::Build(_) = self.mode {
            let g = self.key_label(Bind::Edit);
            hint(u, cx, h - 160.0 * s, s, &[("Clic", "Poser"), ("Clic droit", "Matériau"), (g.as_str(), "Éditer")]);
        }
        }

    // ------------------------------------------------------------------ menus

    fn menu(&mut self, u: &mut Ui, w: f32, h: f32, s: f32) {
        const WHITE: Color = [1.0, 1.0, 1.0, 1.0];
        const SOFT: Color = [1.0, 1.0, 1.0, 0.72];
        const ACCENT: Color = [1.0, 0.82, 0.16, 1.0];
        let m = self.mouse;
        let (cx, cy) = (w * 0.5, h * 0.5);
        let showcase = self.screen == Screen::Settings && self.settings_tab == 2;
        let veil = if self.screen == Screen::Main { 0.38 } else if showcase { 0.12 } else { 0.62 };
        u.rect(0.0, 0.0, w, h, [0.02, 0.04, 0.10, veil]);
        match self.screen {
            Screen::Main => {
                let bw = 400.0 * s;
                let x = cx - bw * 0.5;
                u.label_c(cx, cy - 285.0 * s, 104.0 * s, "EPICUBE ROYAL", ACCENT);
                u.label_c(cx, cy - 172.0 * s, 20.0 * s, "BUILD FIGHT", WHITE);
                if field(u, &m, x, cy - 118.0 * s, bw, s, "PSEUDO", &self.settings.name, self.focus == Some(0)) {
                    self.focus = Some(0);
                } else if field(u, &m, x, cy - 38.0 * s, bw, s, "SERVEUR", &self.settings.server, self.focus == Some(1)) {
                    self.focus = Some(1);
                } else if m.clicked {
                    self.focus = None;
                }
                // Deux modes de jeu, chacun sur son serveur.
                let half = (bw - 12.0 * s) * 0.5;
                if button(u, &m, x, cy + 50.0 * s, half, 64.0 * s, s, "BUILD FIGHT", true) {
                    self.want_br = false;
                    self.connect();
                }
                if button(u, &m, x + half + 12.0 * s, cy + 50.0 * s, half, 64.0 * s, s, "BATTLE ROYALE", true) {
                    self.want_br = true;
                    self.connect();
                }
                if button(u, &m, x, cy + 126.0 * s, bw, 50.0 * s, s, "PARAMÈTRES", false) {
                    self.settings_back = Screen::Main;
                    self.open(Screen::Settings);
                }
                if button(u, &m, x, cy + 186.0 * s, bw, 50.0 * s, s, "QUITTER", false) {
                    self.settings.save();
                    self.requests.push(UiRequest::Quit);
                }
                if !self.menu_msg.is_empty() {
                    u.label_c(cx, cy + 252.0 * s, 17.0 * s, &self.menu_msg, [1.0, 0.45, 0.38, 1.0]);
                }
                u.label(18.0 * s, h - 30.0 * s, 13.0 * s, "Entrée pour jouer   -   Adresse 127.0.0.1 : le jeu lance lui-même son serveur", SOFT);
            }
            Screen::Pause => {
                let (bw, ph) = (360.0 * s, 372.0 * s);
                let (x, y) = (cx - bw * 0.5, cy - ph * 0.5);
                u.rrect(x - 34.0 * s, y - 24.0 * s, bw + 68.0 * s, ph + 40.0 * s, 16.0 * s, [0.03, 0.05, 0.11, 0.90]);
                u.label_c(cx, y - 4.0 * s, 44.0 * s, "PAUSE", ACCENT);
                if button(u, &m, x, y + 68.0 * s, bw, 60.0 * s, s, "REPRENDRE", true) {
                    self.open(Screen::Playing);
                }
                if button(u, &m, x, y + 140.0 * s, bw, 50.0 * s, s, "PARAMÈTRES", false) {
                    self.settings_back = Screen::Pause;
                    self.open(Screen::Settings);
                }
                if button(u, &m, x, y + 200.0 * s, bw, 50.0 * s, s, "MENU PRINCIPAL", false) {
                    self.disconnect("");
                    return;
                }
                if button(u, &m, x, y + 260.0 * s, bw, 50.0 * s, s, "QUITTER LE JEU", false) {
                    self.settings.save();
                    self.send(&ClientMsg::Bye);
                    self.requests.push(UiRequest::Quit);
                }
                u.label_c(cx, y + 326.0 * s, 13.0 * s, "La partie continue pendant la pause", SOFT);
            }
            Screen::Settings => {
                let (pw, ph) = ((w - 60.0 * s).min(980.0 * s), (h - 40.0 * s).min(640.0 * s));
                let (x, y) = (cx - pw * 0.5, cy - ph * 0.5);
                // Onglet « Personnage » : le panneau ne couvre que la gauche, le personnage choisi
                // est visible à droite, dans le décor.
                let picking = self.settings_tab == 2;
                u.rrect(x, y, if picking { pw * 0.40 } else { pw }, ph, 16.0 * s, [0.03, 0.05, 0.11, 0.93]);
                u.label(x + 30.0 * s, y + 18.0 * s, 38.0 * s, "PARAMÈTRES", ACCENT);
                // Colonne de gauche : réglages de jeu.
                let (lx, lw) = (x + 30.0 * s, pw * 0.32);
                let mut ly = y + 74.0 * s;
                // Trois onglets pour la colonne de gauche.
                let tabw = pw * 0.40 - 60.0 * s;
                let widths = [tabw * 0.24, tabw * 0.38, tabw * 0.38];
                let mut tx = lx;
                for (i, (name, tw)) in ["JEU", "BUILD ET SON", "PERSONNAGE"].iter().zip(widths).enumerate() {
                    if button(u, &m, tx, ly - 8.0 * s, tw - 8.0 * s, 32.0 * s, s, name, self.settings_tab == i as u8) {
                        self.settings_tab = i as u8;
                    }
                    tx += tw;
                }
                ly += 40.0 * s;
                if self.settings_tab == 2 {
                    u.label(lx, ly, 15.0 * s, "Choisis ton personnage.", WHITE);
                    u.label(lx, ly + 22.0 * s, 13.0 * s, "Les autres joueurs le voient aussi.", SOFT);
                    ly += 60.0 * s;
                    let bw = pw * 0.40 - 60.0 * s;
                    let mut picked = None;
                    for (k, name) in crate::models::CHARACTERS.iter().enumerate() {
                        if button(u, &m, lx, ly, bw, 46.0 * s, s, name, self.settings.character as usize == k) {
                            picked = Some(k as u8);
                        }
                        ly += 56.0 * s;
                    }
                    if let Some(k) = picked.filter(|k| *k != self.settings.character) {
                        self.settings.character = k;
                        self.settings.save();
                        // En partie, le changement est annoncé tout de suite aux autres joueurs.
                        if self.me.is_some() {
                            self.act(Action::Character(k));
                        }
                    }
                    let name = crate::models::CHARACTERS[self.settings.character as usize % crate::models::CHARACTERS.len()];
                    u.label_c(x + pw * 0.72, y + ph - 64.0 * s, 34.0 * s, name, ACCENT);
                }
                let st = &mut self.settings;
                if self.settings_tab == 1 {
                    // Réglages de construction et d'édition, repris de ceux de Fortnite.
                    let rows: [(&str, &str, &mut bool); 4] = [
                        ("Confirmer l'édition au relâchement", "Relâcher le clic valide l'édition", &mut st.edit_on_release),
                        ("Construction turbo", "Clic maintenu : pièces posées à la chaîne", &mut st.turbo_build),
                        ("Changement de matériau automatique", "Passe au matériau suivant quand il est épuisé", &mut st.auto_material),
                        ("Édition simple", "La touche d'édition retire la case visée", &mut st.simple_edit),
                    ];
                    for (name, help, value) in rows {
                        if toggle(u, &m, lx, ly, lw, s, name, *value) {
                            *value = !*value;
                        }
                        u.label(lx, ly + 24.0 * s, 12.0 * s, help, SOFT);
                        ly += 58.0 * s;
                    }
                    ly += 10.0 * s;
                    if let Some(v) = slider(u, &m, lx, ly, lw, s, "Volume des sons", st.volume, 0.0, 1.0, &format!("{:.0} %", st.volume * 100.0)) {
                        st.volume = (v * 20.0).round() / 20.0;
                    }
                }
                if self.settings_tab == 0 {
                let st = &mut self.settings;
                if let Some(v) = slider(u, &m, lx, ly, lw, s, "Sensibilité de la souris", st.sens, 0.2, 3.0, &format!("{:.2}", st.sens)) {
                    st.sens = (v * 20.0).round() / 20.0;
                }
                ly += 54.0 * s;
                if let Some(v) = slider(u, &m, lx, ly, lw, s, "Champ de vision", st.fov, 40.0, 80.0, &format!("{:.0}°", st.fov)) {
                    st.fov = v.round();
                }
                ly += 54.0 * s;
                // Limite d'images : de 30 à 360, le dernier cran étant « illimité ».
                let shown = if st.vsync { "écran".to_string() } else if st.fps_limit == 0 { "illimité".to_string() } else { st.fps_limit.to_string() };
                let cur = if st.fps_limit == 0 { 390.0 } else { st.fps_limit as f32 };
                if let Some(v) = slider(u, &m, lx, ly, lw, s, "Limite d'images par seconde", cur, 30.0, 390.0, &shown) {
                    let v = (v / 30.0).round() as u32 * 30;
                    st.fps_limit = if v > 360 { 0 } else { v };
                }
                ly += 54.0 * s;
                if let Some(v) = slider(u, &m, lx, ly, lw, s, "Échelle de rendu", st.render_scale, 0.5, 1.0, &format!("{:.0} %", st.render_scale * 100.0)) {
                    st.render_scale = (v * 20.0).round() / 20.0;
                }
                ly += 56.0 * s;
                if toggle(u, &m, lx, ly, lw, s, "Synchro verticale", st.vsync) {
                    st.vsync = !st.vsync;
                    self.requests.push(UiRequest::Vsync(st.vsync));
                }
                ly += 34.0 * s;
                if toggle(u, &m, lx, ly, lw, s, "Échelle automatique", st.auto_scale) {
                    st.auto_scale = !st.auto_scale;
                }
                ly += 34.0 * s;
                if toggle(u, &m, lx, ly, lw, s, "Ombres", st.shadows) {
                    st.shadows = !st.shadows;
                }
                ly += 34.0 * s;
                if toggle(u, &m, lx, ly, lw, s, "Occlusion ambiante", st.ao) {
                    st.ao = !st.ao;
                }
                ly += 34.0 * s;
                if toggle(u, &m, lx, ly, lw, s, "Halo et lissage de l'image", st.post) {
                    st.post = !st.post;
                }
                ly += 34.0 * s;
                if toggle(u, &m, lx, ly, lw, s, "Plein écran", st.fullscreen) {
                    st.fullscreen = !st.fullscreen;
                    self.requests.push(UiRequest::Fullscreen(st.fullscreen));
                }
                ly += 34.0 * s;
                if toggle(u, &m, lx, ly, lw, s, "Inverser l'axe vertical", st.invert_y) {
                    st.invert_y = !st.invert_y;
                }
                ly += 34.0 * s;
                if toggle(u, &m, lx, ly, lw, s, "Afficher les FPS et le ping", st.show_fps) {
                    st.show_fps = !st.show_fps;
                }
                }
                // Colonne de droite : touches, sur deux sous-colonnes (pas dans l'onglet Personnage).
                if !picking {
                let kx = x + pw * 0.40;
                let kw = (x + pw - 30.0 * s - kx - 32.0 * s) / 3.0;
                u.label(kx, y + 84.0 * s, 17.0 * s, "TOUCHES", SOFT);
                u.label_r(x + pw - 30.0 * s, y + 87.0 * s, 13.0 * s, "Clique une action, puis appuie sur la nouvelle touche", SOFT);
                let row_h = ((ph - 210.0 * s) / 8.0).min(46.0 * s);
                for (i, b) in BINDS.iter().enumerate() {
                    let (col, row) = (i / 8, i % 8);
                    let (bx, by) = (kx + col as f32 * (kw + 16.0 * s), y + 118.0 * s + row as f32 * row_h);
                    u.label(bx, by + row_h * 0.5 - 9.0 * s, 14.0 * s, b.2, WHITE);
                    let waiting = self.rebinding == Some(i);
                    let label = if waiting { "…".to_string() } else { self.settings.label(self.settings.keys[i]) };
                    let (kbw, kbh) = (62.0 * s, row_h - 8.0 * s);
                    if key_button(u, &m, bx + kw - kbw, by + 4.0 * s, kbw, kbh, s, &label, waiting) {
                        self.rebinding = Some(i);
                    }
                }
                }
                let by = y + ph - 68.0 * s;
                let back_x = if picking { x + 30.0 * s } else { x + pw - 230.0 * s };
                if button(u, &m, back_x, by, 200.0 * s, 48.0 * s, s, "RETOUR", true) {
                    self.close_submenu();
                }
                if picking {
                    return;
                }
                if button(u, &m, x + 30.0 * s, by, 240.0 * s, 48.0 * s, s, "TOUCHES PAR DÉFAUT", false) {
                    self.settings.keys = BINDS.map(|b| b.3);
                    self.settings.save();
                }
                if self.rebinding.is_some() {
                    u.label_c(cx, by + 14.0 * s, 15.0 * s, "Appuie sur une touche (Échap pour annuler)", ACCENT);
                } else {
                    u.label_c(cx, by + 8.0 * s, 12.0 * s, "En fenêtre, macOS plafonne à environ 2 fois la fréquence de l'écran.", SOFT);
                    u.label_c(cx, by + 26.0 * s, 12.0 * s, "Pour aller au-delà : plein écran. Pour gagner des images : baisse l'échelle de rendu.", SOFT);
                }
            }
            Screen::Playing => {}
        }
    }

    /// Ouvre un écran directement (captures de démonstration).
    /// Position et orientation de l'auditeur (le joueur).
    pub fn listener(&self) -> (Vec3, f32) {
        (self.body.pos + Vec3::Y * EYE, self.yaw)
    }

    pub fn demo_tab(&mut self, tab: u8) {
        self.settings_tab = tab;
    }

    pub fn demo_open(&mut self, id: u8) {
        self.act(Action::Open(id));
    }

    /// Démonstration : tient une arme sans l'avoir ramassée (affichage seul).
    pub fn demo_weapon(&mut self, w: u8) {
        self.mode = Mode::Weapon(w);
        self.demo_held = Some(w);
        if w == 0 {
            self.ads = false;
        }
    }

    pub fn demo_screen(&mut self, screen: Screen) {
        self.settings_back = if self.connected() { Screen::Pause } else { Screen::Main };
        self.open(screen);
    }

    /// Ramasse les objets voulus, dans l'ordre (captures de démonstration).
    pub fn demo_grab(&mut self, items: &[u8]) {
        let pos = self.body.pos;
        if std::env::var_os("BF_TRACE").is_some() {
            let near: Vec<_> = self.loot.values().filter(|l| l.2.distance(pos) < 4.5).map(|l| (l.0, (l.2.distance(pos) * 10.0).round() / 10.0)).collect();
            eprintln!("grab pos=({:.1},{:.1},{:.1}) inv={:?} proches={:?}", pos.x, pos.y, pos.z, self.me.map(|m| m.inv), near);
        }
        for item in items {
            let found = self.loot.iter().filter(|(_, l)| l.0 == *item).min_by(|a, b| a.1 .2.distance(pos).total_cmp(&b.1 .2.distance(pos))).map(|(id, _)| *id);
            if let Some(id) = found {
                self.act(Action::Pickup(id));
            }
        }
    }

    pub fn demo_hold_scores(&mut self, on: bool) {
        self.map_open = on;
    }

    /// Pose localement une rangée de pièces éditées devant le joueur, pour les
    /// captures de démonstration (le serveur ne les connaît pas).
    pub fn demo_showcase(&mut self) {
        let mats = Material::ALL;
        let mut put = |slot: Slot, x: i32, z: i32, rot: u8, edit: u16, i: usize| {
            let key = PieceKey::new(slot, x, if slot == Slot::Floor { 1 } else { 0 }, z);
            let mut p = Piece::new(key, mats[i % 3], rot);
            p.edit = edit;
            p.building = false;
            p.hp = p.mat.max_hp();
            self.world.pieces.insert(key, p);
        };
        let ramps = [RAMP_HALF_L, RAMP_TURN_L, RAMP_UTURN_L, RAMP_UTURN_R, RAMP_TURN_R];
        for (i, shape) in ramps.iter().enumerate() {
            put(Slot::Ramp, 7, 8 + i as i32, 0, *shape, i);
        }
        let cones = [0b1010u16, 0b1001, 0b0010, 0b1110, 0];
        for (i, edit) in cones.iter().enumerate() {
            put(Slot::Cone, 6 + i as i32, 13, 0, *edit, i);
        }
        let walls = [0b110_100_000u16, 0b011_001_000, 0b000_010_111, 0b111_000_000, 0b111_111_000, 0b000_100_110, 0b011_011_011];
        for (i, edit) in walls.iter().enumerate() {
            put(Slot::WallX, 0, 7 + i as i32, 0, *edit, i);
        }
        let floors = [0b0001u16, 0b0011, 0b1001, 0b0111];
        for (i, edit) in floors.iter().enumerate() {
            put(Slot::Floor, 3 + i as i32, 12, 0, *edit, i);
        }
        self.world_dirty = true;
    }

    /// Vitrine des trois matériaux : murs en face, escaliers et sols d'un côté, cônes de l'autre.
    pub fn demo_kit(&mut self) {
        let mats = Material::ALL;
        let mut put = |slot: Slot, x: i32, y: i32, z: i32, rot: u8, i: usize| {
            let key = PieceKey::new(slot, x, y, z);
            let mut p = Piece::new(key, mats[i % 3], rot);
            p.building = false;
            p.hp = p.mat.max_hp();
            self.world.pieces.insert(key, p);
        };
        for i in 0..3 {
            put(Slot::WallX, 5, 0, 9 + i as i32, 0, i);
            put(Slot::Ramp, 2 + i as i32, 0, 13, 0, i);
            put(Slot::Floor, 2 + i as i32, 1, 14, 0, i);
            put(Slot::WallZ, 2 + i as i32, 0, 14, 0, i);
            put(Slot::Cone, 2 + i as i32, 0, 7, 0, i);
        }
        self.world_dirty = true;
    }

    /// Remplit la carte d'environ 350 pièces dans les trois matériaux (banc d'essai).
    pub fn demo_bench_scene(&mut self) {
        let mats = Material::ALL;
        let mut n = 0usize;
        for x in (2..18).step_by(2) {
            for z in (2..18).step_by(2) {
                for (slot, y) in [(Slot::WallX, 0), (Slot::WallZ, 0), (Slot::Floor, 1), (Slot::Ramp, 0), (Slot::WallX, 1), (Slot::Cone, 1)] {
                    let key = PieceKey::new(slot, x, y, z);
                    if self.world.pieces.contains_key(&key) {
                        continue;
                    }
                    let mut p = Piece::new(key, mats[n % 3], (n % 4) as u8);
                    p.building = false;
                    p.hp = p.mat.max_hp();
                    self.world.pieces.insert(key, p);
                    n += 1;
                }
            }
        }
        self.world_dirty = true;
    }

    /// Vrai une fois connecté et en vie (pour le scénario de démonstration).
    pub fn demo_state(&self) -> String {
        format!("écran {:?}, réseau {}, identifiant {:?}, moi {:?}, plein {}", self.screen as u8, self.net.is_some(), self.my_id, self.me.map(|m| m.alive), self.full)
    }

    pub fn demo_ready(&self) -> bool {
        self.connected() && self.alive()
    }
}

fn inside(m: &Mouse, x: f32, y: f32, w: f32, h: f32) -> bool {
    m.x >= x && m.x <= x + w && m.y >= y && m.y <= y + h
}

#[allow(clippy::too_many_arguments)]
/// Levé quand un bouton de l'interface vient d'être cliqué (pour le son).
static UI_CLICK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn clicked(hit: bool) -> bool {
    if hit {
        UI_CLICK.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    hit
}

fn place_sound(mat: Material) -> Sfx {
    match mat {
        Material::Wood => Sfx::PlaceWood,
        Material::Brick => Sfx::PlaceBrick,
        Material::Metal => Sfx::PlaceMetal,
    }
}

fn button(u: &mut Ui, m: &Mouse, x: f32, y: f32, w: f32, h: f32, s: f32, label: &str, primary: bool) -> bool {
    let hover = inside(m, x, y, w, h);
    let fill: Color = match (primary, hover) {
        (true, false) => [1.0, 0.80, 0.14, 1.0],
        (true, true) => [1.0, 0.90, 0.40, 1.0],
        (false, false) => [0.10, 0.20, 0.42, 0.92],
        (false, true) => [0.18, 0.34, 0.66, 0.98],
    };
    let grow = if hover { 3.0 * s } else { 0.0 };
    u.rrect(x - grow - 2.0 * s, y - grow - 2.0 * s, w + 2.0 * grow + 4.0 * s, h + 2.0 * grow + 4.0 * s, 12.0 * s, [0.0, 0.0, 0.0, 0.45]);
    u.rrect(x - grow, y - grow, w + 2.0 * grow, h + 2.0 * grow, 10.0 * s, fill);
    u.rrect(x - grow + 3.0 * s, y - grow + 3.0 * s, w + 2.0 * grow - 6.0 * s, h * 0.42, 8.0 * s, [1.0, 1.0, 1.0, 0.14]);
    let size = (h * 0.44).min(30.0 * s);
    if primary {
        let tw = u.text_w(label, size);
        u.text(x + (w - tw) * 0.5, y + (h - size) * 0.5 - size * 0.08, size, label, [0.08, 0.07, 0.02, 1.0]);
    } else {
        u.label_c(x + w * 0.5, y + (h - size) * 0.5 - size * 0.08, size, label, [1.0, 1.0, 1.0, 1.0]);
    }
    clicked(hover && m.clicked)
}

#[allow(clippy::too_many_arguments)]
fn key_button(u: &mut Ui, m: &Mouse, x: f32, y: f32, w: f32, h: f32, s: f32, label: &str, active: bool) -> bool {
    let hover = inside(m, x, y, w, h);
    let fill: Color = if active { [1.0, 0.82, 0.16, 1.0] } else if hover { [1.0, 1.0, 1.0, 1.0] } else { [0.88, 0.91, 0.96, 0.95] };
    u.rrect(x, y, w, h, 7.0 * s, fill);
    let size = (h * 0.52).min(18.0 * s);
    let tw = u.text_w(label, size);
    u.text(x + (w - tw) * 0.5, y + (h - size) * 0.5 - size * 0.08, size, label, [0.05, 0.08, 0.16, 1.0]);
    clicked(hover && m.clicked)
}

/// Champ de texte ; renvoie vrai si on vient de cliquer dedans.
#[allow(clippy::too_many_arguments)]
fn field(u: &mut Ui, m: &Mouse, x: f32, y: f32, w: f32, s: f32, label: &str, text: &str, focused: bool) -> bool {
    let h = 46.0 * s;
    u.label(x, y, 13.0 * s, label, [1.0, 1.0, 1.0, 0.8]);
    let fy = y + 20.0 * s;
    let hover = inside(m, x, fy, w, h);
    u.rrect(x - 2.0 * s, fy - 2.0 * s, w + 4.0 * s, h + 4.0 * s, 10.0 * s, if focused { [1.0, 0.82, 0.16, 1.0] } else { [1.0, 1.0, 1.0, if hover { 0.5 } else { 0.25 }] });
    u.rrect(x, fy, w, h, 8.0 * s, [0.03, 0.05, 0.11, 0.92]);
    let shown = if focused { format!("{text}|") } else { text.to_string() };
    u.text(x + 14.0 * s, fy + 11.0 * s, 22.0 * s, &shown, [1.0, 1.0, 1.0, 1.0]);
    clicked(hover && m.clicked)
}

/// Curseur ; renvoie la nouvelle valeur pendant qu'on le fait glisser.
#[allow(clippy::too_many_arguments)]
fn slider(u: &mut Ui, m: &Mouse, x: f32, y: f32, w: f32, s: f32, label: &str, value: f32, min: f32, max: f32, shown: &str) -> Option<f32> {
    u.label(x, y, 16.0 * s, label, [1.0, 1.0, 1.0, 1.0]);
    u.label_r(x + w, y, 16.0 * s, shown, [1.0, 0.82, 0.16, 1.0]);
    let (ty, th) = (y + 32.0 * s, 8.0 * s);
    let frac = ((value - min) / (max - min)).clamp(0.0, 1.0);
    u.rrect(x, ty, w, th, 4.0 * s, [1.0, 1.0, 1.0, 0.22]);
    u.rrect(x, ty, (w * frac).max(th), th, 4.0 * s, [1.0, 0.82, 0.16, 1.0]);
    u.circle(x + w * frac, ty + th * 0.5, 10.0 * s, [0.02, 0.04, 0.09, 1.0]);
    u.circle(x + w * frac, ty + th * 0.5, 7.5 * s, [1.0, 1.0, 1.0, 1.0]);
    if m.down && inside(m, x - 12.0 * s, ty - 14.0 * s, w + 24.0 * s, th + 28.0 * s) {
        return Some(min + ((m.x - x) / w).clamp(0.0, 1.0) * (max - min));
    }
    None
}

fn toggle(u: &mut Ui, m: &Mouse, x: f32, y: f32, w: f32, s: f32, label: &str, on: bool) -> bool {
    let h = 34.0 * s;
    let hover = inside(m, x, y, w, h);
    u.label(x, y + 7.0 * s, 16.0 * s, label, [1.0, 1.0, 1.0, if hover { 1.0 } else { 0.9 }]);
    let (tw, tx) = (58.0 * s, x + w - 58.0 * s);
    u.rrect(tx, y + 3.0 * s, tw, 28.0 * s, 14.0 * s, if on { [0.30, 0.82, 0.34, 1.0] } else { [1.0, 1.0, 1.0, 0.25] });
    let kx = if on { tx + tw - 14.0 * s } else { tx + 14.0 * s };
    u.circle(kx, y + 17.0 * s, 11.0 * s, [1.0, 1.0, 1.0, 1.0]);
    clicked(hover && m.clicked)
}

/// Rangée d'astuces « touche + action », centrée sur `cx`.
fn hint(u: &mut Ui, cx: f32, y: f32, s: f32, items: &[(&str, &str)]) {
    let size = 15.0 * s;
    let widths: Vec<(f32, f32)> = items.iter().map(|(k, t)| (u.text_w(k, size) + 16.0 * s, u.text_w(t, size))).collect();
    let total: f32 = widths.iter().map(|(a, b)| a + b + 8.0 * s).sum::<f32>() + (items.len() as f32 - 1.0) * 22.0 * s;
    let mut x = cx - total * 0.5;
    u.rrect(x - 14.0 * s, y - 8.0 * s, total + 28.0 * s, 40.0 * s, 13.0 * s, [0.04, 0.06, 0.13, 0.62]);
    for ((key, text), (kw, tw)) in items.iter().zip(&widths) {
        u.rrect(x, y, *kw, 24.0 * s, 7.0 * s, [1.0, 1.0, 1.0, 0.95]);
        u.text(x + 8.0 * s, y + 4.0 * s, size, key, [0.05, 0.08, 0.16, 1.0]);
        u.label(x + kw + 8.0 * s, y + 4.0 * s, size, text, [1.0, 1.0, 1.0, 1.0]);
        x += kw + tw + 8.0 * s + 22.0 * s;
    }
}

/// Nom d'un objet tenu (0 = pioche, 1 à 6 = armes, 7 à 10 = soins).
fn held_name(id: u8) -> &'static str {
    if id >= FIRST_ITEM {
        ITEMS[(id - FIRST_ITEM) as usize].name
    } else {
        WEAPONS[id as usize].name
    }
}

fn held_tint(id: u8) -> [f32; 3] {
    match id {
        PICKAXE | PISTOL => [0.46, 0.48, 0.52],
        RIFLE | SMG => [0.20, 0.52, 0.92],
        SHOTGUN => [0.30, 0.66, 0.30],
        MINIGUN => [0.62, 0.34, 0.86],
        ROCKET => [0.92, 0.62, 0.16],
        SNIPER => [0.92, 0.62, 0.16],
        8 | 9 => [0.26, 0.62, 0.32],
        _ => [0.16, 0.44, 0.86],
    }
}

/// Nombre affiché sur une case (balles ou quantité) et s'il est à zéro.
fn held_count(me: &PlayerSnap, id: u8) -> (Option<u8>, bool) {
    if id >= FIRST_ITEM {
        let n = me.items[(id - FIRST_ITEM) as usize];
        (Some(n), n == 0)
    } else if id > 0 && WEAPONS[id as usize].mag > 0 {
        let n = me.ammo[id as usize - 1];
        (Some(n), n == 0)
    } else {
        (None, false)
    }
}

fn icon_held(u: &mut Ui, id: u8, cx: f32, cy: f32, r: f32) {
    if id >= FIRST_ITEM {
        icon_item(u, (id - FIRST_ITEM) as usize, cx, cy, r);
    } else {
        icon_weapon(u, id as usize, cx, cy, r);
    }
}

fn icon_weapon(u: &mut Ui, i: usize, cx: f32, cy: f32, r: f32) {
    let p = |x: f32, y: f32| [cx + x * r, cy + y * r];
    let dark: Color = [0.07, 0.08, 0.12, 1.0];
    let grey: Color = [0.22, 0.24, 0.30, 1.0];
    let steel: Color = [0.80, 0.85, 0.92, 1.0];
    let wood: Color = [0.74, 0.48, 0.22, 1.0];
    let orange: Color = [0.98, 0.52, 0.12, 1.0];
    let yellow: Color = [0.98, 0.80, 0.18, 1.0];
    match i {
        0 => {
            u.line(p(-0.75, 0.85), p(0.35, -0.45), 0.26 * r, dark);
            u.line(p(-0.75, 0.85), p(0.35, -0.45), 0.15 * r, wood);
            u.line(p(-0.45, -0.75), p(0.95, 0.15), 0.38 * r, dark);
            u.line(p(-0.40, -0.72), p(0.90, 0.12), 0.24 * r, steel);
        }
        1 => {
            u.line(p(-0.95, 0.0), p(0.55, 0.0), 0.50 * r, dark);
            u.line(p(0.5, -0.06), p(1.05, -0.06), 0.24 * r, dark);
            u.line(p(0.05, 0.1), p(-0.1, 0.75), 0.36 * r, dark);
            u.line(p(-0.9, 0.0), p(0.5, 0.0), 0.34 * r, grey);
            u.line(p(0.5, -0.06), p(1.0, -0.06), 0.12 * r, steel);
            u.line(p(0.04, 0.12), p(-0.08, 0.68), 0.22 * r, orange);
            u.line(p(-0.9, 0.02), p(-0.45, 0.02), 0.34 * r, orange);
        }
        2 => {
            u.line(p(-1.0, 0.08), p(1.05, -0.12), 0.44 * r, dark);
            u.line(p(-0.95, 0.08), p(-0.35, 0.02), 0.30 * r, wood);
            u.line(p(-0.35, 0.02), p(1.0, -0.12), 0.20 * r, steel);
            u.line(p(0.1, 0.14), p(0.6, 0.09), 0.22 * r, [0.30, 0.74, 0.36, 1.0]);
        }
        3 => {
            // PM : compact, long chargeur droit.
            u.line(p(-0.6, -0.1), p(0.65, -0.1), 0.50 * r, dark);
            u.line(p(0.1, 0.0), p(0.1, 0.95), 0.36 * r, dark);
            u.line(p(-0.55, -0.1), p(0.6, -0.1), 0.34 * r, grey);
            u.line(p(0.6, -0.14), p(0.95, -0.14), 0.14 * r, steel);
            u.line(p(0.1, 0.05), p(0.1, 0.88), 0.22 * r, yellow);
            u.line(p(-0.55, 0.0), p(-0.7, 0.5), 0.2 * r, grey);
        }
        4 => {
            // Minigun : gros corps, faisceau de canons.
            u.line(p(-0.95, 0.0), p(0.0, 0.0), 0.86 * r, dark);
            u.line(p(-0.9, 0.0), p(-0.05, 0.0), 0.68 * r, grey);
            for dy in [-0.2f32, 0.0, 0.2] {
                u.line(p(-0.05, dy), p(1.0, dy), 0.20 * r, dark);
                u.line(p(-0.05, dy), p(0.98, dy), 0.10 * r, steel);
            }
            u.line(p(0.55, -0.34), p(0.55, 0.34), 0.14 * r, dark);
            u.line(p(-0.7, 0.45), p(-0.25, 0.45), 0.34 * r, yellow);
        }
        5 => {
            // Lance-roquettes : tube et ogive rouge.
            u.line(p(-1.0, -0.1), p(0.75, -0.1), 0.62 * r, dark);
            u.line(p(-0.95, -0.1), p(0.7, -0.1), 0.44 * r, [0.36, 0.46, 0.26, 1.0]);
            u.tri([p(0.7, -0.38), p(0.7, 0.18), p(1.15, -0.1)], dark);
            u.tri([p(0.74, -0.28), p(0.74, 0.08), p(1.04, -0.1)], [0.90, 0.20, 0.16, 1.0]);
            u.line(p(-0.2, 0.15), p(-0.3, 0.7), 0.26 * r, dark);
            u.line(p(0.25, 0.15), p(0.2, 0.55), 0.22 * r, dark);
        }
        7 => {
            // Sniper : long canon et lunette.
            u.line(p(-1.0, 0.1), p(1.1, 0.1), 0.34 * r, dark);
            u.line(p(-0.95, 0.12), p(-0.3, 0.12), 0.26 * r, wood);
            u.line(p(-0.3, 0.1), p(1.05, 0.1), 0.14 * r, steel);
            u.line(p(-0.45, -0.3), p(0.4, -0.3), 0.30 * r, dark);
            u.line(p(-0.40, -0.3), p(0.35, -0.3), 0.14 * r, [0.45, 0.80, 1.0, 1.0]);
            u.line(p(-0.2, 0.2), p(-0.3, 0.7), 0.22 * r, dark);
        }
        _ => {
            // Pistolet.
            u.line(p(-0.55, -0.25), p(0.7, -0.25), 0.50 * r, dark);
            u.line(p(-0.35, -0.1), p(-0.5, 0.75), 0.46 * r, dark);
            u.line(p(-0.5, -0.25), p(0.65, -0.25), 0.34 * r, steel);
            u.line(p(-0.36, -0.05), p(-0.48, 0.68), 0.30 * r, grey);
        }
    }
}

fn icon_item(u: &mut Ui, i: usize, cx: f32, cy: f32, r: f32) {
    let p = |x: f32, y: f32| [cx + x * r, cy + y * r];
    let dark: Color = [0.07, 0.08, 0.12, 1.0];
    let white: Color = [0.96, 0.96, 0.94, 1.0];
    let red: Color = [0.90, 0.18, 0.16, 1.0];
    let blue: Color = [0.45, 0.80, 1.0, 1.0];
    match i {
        0 => {
            // Bandage : rouleau.
            u.circle(cx, cy, 0.88 * r, dark);
            u.circle(cx, cy, 0.74 * r, white);
            u.circle(cx, cy, 0.30 * r, [0.80, 0.78, 0.74, 1.0]);
            u.line(p(0.2, 0.6), p(1.0, 0.9), 0.36 * r, dark);
            u.line(p(0.2, 0.6), p(0.95, 0.88), 0.22 * r, white);
        }
        1 => {
            // Kit de soin : mallette à croix rouge.
            u.rrect(cx - 1.0 * r, cy - 0.7 * r, 2.0 * r, 1.5 * r, 0.2 * r, dark);
            u.rrect(cx - 0.86 * r, cy - 0.56 * r, 1.72 * r, 1.22 * r, 0.14 * r, white);
            u.rect(cx - 0.14 * r, cy - 0.40 * r, 0.28 * r, 0.9 * r, red);
            u.rect(cx - 0.45 * r, cy - 0.09 * r, 0.9 * r, 0.28 * r, red);
            u.line(p(-0.3, -0.85), p(0.3, -0.85), 0.2 * r, dark);
        }
        _ => {
            // Potion : fiole (petite ou grosse).
            let k = if i == 2 { 0.66 } else { 1.0 };
            u.circle(cx, cy + 0.25 * r, 0.80 * r * k, dark);
            u.circle(cx, cy + 0.25 * r, 0.66 * r * k, blue);
            u.circle(cx - 0.2 * r * k, cy + 0.05 * r, 0.18 * r * k, [0.85, 0.95, 1.0, 1.0]);
            let top = cy + 0.25 * r - 0.74 * r * k;
            u.rect(cx - 0.26 * r * k, top - 0.42 * r * k, 0.52 * r * k, 0.5 * r * k, dark);
            u.rect(cx - 0.15 * r * k, top - 0.32 * r * k, 0.30 * r * k, 0.4 * r * k, blue);
            u.rect(cx - 0.32 * r * k, top - 0.58 * r * k, 0.64 * r * k, 0.2 * r * k, [0.74, 0.48, 0.22, 1.0]);
        }
    }
}

fn icon_piece(u: &mut Ui, i: usize, cx: f32, cy: f32, r: f32, col: Color) {
    let p = |x: f32, y: f32| [cx + x * r, cy + y * r];
    let dark: Color = [col[0] * 0.55, col[1] * 0.55, col[2] * 0.55, 1.0];
    let line: Color = [0.05, 0.07, 0.12, 1.0];
    match i {
        0 => {
            u.rect(cx - r * 1.04, cy - r * 1.04, r * 2.08, r * 2.08, line);
            u.rect(cx - r * 0.9, cy - r * 0.9, r * 1.8, r * 1.8, col);
            for k in [-0.3f32, 0.3] {
                u.line(p(k, -0.9), p(k, 0.9), 0.1 * r, dark);
            }
        }
        1 => {
            u.quad([p(-0.45, -0.5), p(1.2, -0.5), p(0.45, 0.5), p(-1.2, 0.5)], line);
            u.quad([p(-0.38, -0.38), p(0.92, -0.38), p(0.38, 0.38), p(-0.92, 0.38)], col);
        }
        2 => {
            u.tri([p(-1.15, 1.0), p(1.1, 1.0), p(1.1, -1.15)], line);
            u.tri([p(-0.7, 0.86), p(0.96, 0.86), p(0.96, -0.74)], col);
        }
        _ => {
            u.tri([p(-1.2, 0.95), p(1.2, 0.95), p(0.0, -1.1)], line);
            u.tri([p(-0.92, 0.8), p(0.0, 0.8), p(0.0, -0.78)], col);
            u.tri([p(0.0, 0.8), p(0.92, 0.8), p(0.0, -0.78)], dark);
        }
    }
}

pub struct FrameData {
    pub view_proj: Mat4,
    pub cam: Vec3,
    pub world_ranges: Vec<(u32, u32)>,
    pub shadow_ranges: Vec<(u32, u32)>,
    pub shadow_center: Option<Vec3>,
    pub day: bool,
    pub time: f32,
    pub fires: [[f32; 4]; 4],
    pub world_updates: Vec<(u32, Vec<Vertex>)>,
    pub world_count: u32,
    pub dynamic: Vec<Vertex>,
    pub skins: Vec<SkinDraw>,
    pub models: Vec<ModelDraw>,
    pub bones: Vec<Mat4>,
    pub blend: Vec<Vertex>,
    pub hud: Vec<Vertex>,
}

/// Portées de chargement (mètres), à la manière d'une grille de partition du monde :
/// au-delà, un bâtiment est remplacé par sa version lointaine d'un seul bloc ; une pièce
/// posée par un joueur n'est plus dessinée ; le relief passe à un point sur 2, puis sur 4.
const BUILD_RANGE: f32 = 230.0;
const PIECE_RANGE: f32 = 380.0;
const LAND_FINE: f32 = 380.0;
const LAND_MID: f32 = 800.0;

/// Grossissement maximal de la grande carte.
const MAP_ZOOM_MAX: f32 = 8.0;

/// Grossissement correspondant à une fenêtre de `span` mètres.
fn span_zoom(span: f32) -> f32 {
    shared::terrain::ISLAND_SIZE / span.max(1.0)
}

/// Flèche du joueur sur une carte : pointe dans le sens du regard, cernée de sombre.
fn map_arrow(u: &mut Ui, px: f32, pz: f32, yaw: f32, r: f32, col: Color) {
    let (fx, fz) = (yaw.sin(), yaw.cos());
    let (r1, r2) = (r, r * 0.67);
    let tip = [px + fx * r1, pz + fz * r1];
    let left = [px - fx * r2 - fz * r2, pz - fz * r2 + fx * r2];
    let right = [px - fx * r2 + fz * r2, pz - fz * r2 - fx * r2];
    let back = [px - fx * r * 0.22, pz - fz * r * 0.22];
    let grow = |p: [f32; 2]| [px + (p[0] - px) * 1.38, pz + (p[1] - pz) * 1.38];
    u.quad([grow(tip), grow(left), grow(back), grow(right)], [0.02, 0.04, 0.09, 1.0]);
    u.quad([tip, left, back, right], col);
}

/// Zones de relief par côté de l'île.
const LAND_ZONES: usize = (shared::terrain::NODES - 1).div_ceil(mesh::LAND_ZONE);

/// Les six plans du champ de la caméra (normales vers l'intérieur, normalisées).
fn frustum(vp: Mat4) -> [glam::Vec4; 6] {
    let (r0, r1, r2, r3) = (vp.row(0), vp.row(1), vp.row(2), vp.row(3));
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2].map(|p| p / p.truncate().length().max(1e-6))
}

/// Côté d'une zone de décor, et nombre de zones par côté de l'île.
const ZONE: f32 = 64.0;
const ZONES: usize = (shared::terrain::ISLAND_SIZE / ZONE) as usize;

fn zone_of(pos: Vec3) -> usize {
    let c = |v: f32| ((v / ZONE) as usize).min(ZONES - 1);
    c(pos.z) * ZONES + c(pos.x)
}

/// Répartition des pièces dans le tampon du décor : chacune a sa place, que l'on
/// réécrit seule quand elle change, au lieu de renvoyer tout le décor.
#[derive(Default)]
struct WorldBuf {
    /// Fin du décor fixe (carte), toujours dessiné.
    fixed: u32,
    /// Place de chaque pièce : (premier sommet, capacité).
    slots: HashMap<PieceKey, (u32, u32)>,
    free: Vec<(u32, u32)>,
    /// Fin de la zone utilisée.
    high: u32,
    /// Écritures en attente d'envoi à la carte graphique.
    updates: Vec<(u32, Vec<Vertex>)>,
}

impl WorldBuf {
    fn push_fixed(&mut self, verts: Vec<Vertex>) {
        let first = self.high;
        self.high += verts.len() as u32;
        self.updates.push((first, verts));
    }

    fn put(&mut self, key: PieceKey, mut verts: Vec<Vertex>) {
        let len = verts.len() as u32;
        // Capacité multiple de 3 : chaque place doit commencer sur un triangle entier.
        let need = len.div_ceil(384).max(1) * 384;
        let (first, cap) = match self.slots.get(&key) {
            // La place actuelle convient, sans être démesurée pour ce contenu.
            Some(slot) if len <= slot.1 && slot.1 <= need * 2 => *slot,
            _ => {
                self.release(key);
                let slot = self.alloc(need);
                self.slots.insert(key, slot);
                slot
            }
        };
        // Le reste de la place est rempli de sommets nuls, qui ne dessinent rien.
        verts.resize(cap as usize, bytemuck::Zeroable::zeroed());
        self.updates.push((first, verts));
    }

    /// Réserve `cap` sommets : le plus petit trou libre qui suffit (le surplus reste libre),
    /// sinon la fin du tampon. Sans cela, le tampon grossissait sans fin à force de
    /// redessiner le décor en se déplaçant.
    fn alloc(&mut self, cap: u32) -> (u32, u32) {
        let best = self.free.iter().enumerate().filter(|(_, f)| f.1 >= cap).min_by_key(|(_, f)| f.1).map(|(i, _)| i);
        match best {
            Some(i) => {
                let (first, size) = self.free.swap_remove(i);
                if size > cap {
                    self.free.push((first + cap, size - cap));
                }
                (first, cap)
            }
            None => {
                let first = self.high;
                self.high += cap;
                (first, cap)
            }
        }
    }

    fn release(&mut self, key: PieceKey) {
        if let Some((first, cap)) = self.slots.remove(&key) {
            self.updates.push((first, vec![bytemuck::Zeroable::zeroed(); cap as usize]));
            self.free.push((first, cap));
            // Les trous voisins fusionnent, et un trou en fin de tampon le raccourcit.
            self.free.sort_unstable();
            let mut merged: Vec<(u32, u32)> = Vec::with_capacity(self.free.len());
            for f in self.free.drain(..) {
                match merged.last_mut() {
                    Some(last) if last.0 + last.1 == f.0 => last.1 += f.1,
                    _ => merged.push(f),
                }
            }
            if merged.last().is_some_and(|l| l.0 + l.1 == self.high && l.0 >= self.fixed) {
                self.high = merged.pop().unwrap().0;
            }
            self.free = merged;
        }
    }
}
