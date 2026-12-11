//! Messages échangés entre client et serveur (bincode sur UDP).

use crate::world::{Material, Piece, PieceKey};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct InputCmd {
    pub seq: u32,
    /// Déplacement latéral (-1 gauche, +1 droite) et avant/arrière.
    pub mx: i8,
    pub mz: i8,
    pub jump: bool,
    pub sprint: bool,
    /// En visée : on se déplace plus lentement.
    pub ads: bool,
    /// Accroupi (ou glissade si l'on sprintait).
    pub crouch: bool,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Action {
    Place { key: PieceKey, mat: Material, rot: u8 },
    /// `rot` ne sert qu'aux rampes, dont l'édition peut changer le sens de montée.
    Edit { key: PieceKey, edit: u16, rot: u8 },
    /// `ads` : en visée (tir plus précis).
    /// `lift` : hauteur de la ligne de visée au-dessus des yeux (caméra relevée de certaines armes en visée).
    Fire { dir: Vec3, weapon: u8, ads: bool, lift: f32 },
    /// Arme ou objet tenu en main (0 à 10).
    Weapon(u8),
    Reload,
    /// Commence à utiliser un objet de soin (0 à 3).
    Use(u8),
    StopUse,
    /// Ramasse un objet au sol, par son identifiant.
    Pickup(u32),
    /// Lâche le contenu d'une case d'inventaire (0 à 4).
    Drop(u8),
    /// Efface toutes les constructions (depuis une borne de la carte).
    ResetBuilds,
    /// Ouvre un coffre ou une caisse de munitions de la carte.
    Open(u8),
    /// Allume (ou rallume) un feu de camp, par son rang dans le décor.
    Light(u16),
    /// Ouvre ou ferme la porte d'un mur.
    Door(PieceKey),
    /// Change de personnage en cours de partie.
    Character(u8),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ClientMsg {
    /// `character` : personnage choisi par le joueur (rang dans la liste du jeu).
    Hello { name: String, character: u8 },
    Tick {
        /// Dernières entrées (redondance contre la perte de paquets).
        inputs: Vec<InputCmd>,
        /// Actions fiables non encore acquittées.
        actions: Vec<(u32, Action)>,
        /// Dernier événement fiable reçu dans l'ordre.
        ack_event: u32,
    },
    Bye,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct PlayerSnap {
    pub id: u8,
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub grounded: bool,
    /// Descente : 0 = non, 1 = chute libre, 2 = planeur.
    pub air: u8,
    /// À bord du véhicule volant (Battle Royale).
    pub bus: bool,
    /// Accroupi, glissade (secondes restantes), escalade (secondes restantes, point d'arrivée).
    pub crouch: bool,
    pub slide: f32,
    pub climb: f32,
    pub climb_to: Vec3,
    /// Énergie de sprint dépensée (0 à 1) et verrou de recharge.
    pub spent: f32,
    pub tired: bool,
    pub hp: i16,
    pub shield: i16,
    pub alive: bool,
    pub weapon: u8,
    pub kills: u16,
    pub deaths: u16,
    /// Balles dans le chargeur de chaque arme à feu (indice arme - 1).
    pub ammo: [u8; 7],
    /// Réserve de munitions par type (voir `ammo_type`).
    pub reserve: [u16; 5],
    /// Quantité de chaque objet de soin.
    pub items: [u8; 4],
    /// Cases d'inventaire : 0 = vide, sinon identifiant de l'objet (1 à 10).
    pub inv: [u8; 5],
    pub mats: [u16; 3],
    pub reloading: bool,
    pub using: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Event {
    PiecePlaced(Piece),
    PieceEdited { key: PieceKey, edit: u16, rot: u8 },
    PieceHp { key: PieceKey, hp: f32 },
    PieceRemoved { key: PieceKey },
    /// Décor de l'île : un objet a été abîmé, détruit, ou toute une liste l'était déjà.
    PropHp { id: u16, hp: f32 },
    PropGone { id: u16 },
    PropsGone(Vec<u16>),
    /// Feu de camp allumé, ou éteint après avoir brûlé (le rallumer coûte du bois).
    Fire { id: u16, lit: bool },
    /// Porte ouverte ou fermée.
    Door { key: PieceKey, open: bool },
    Shot { shooter: u8, to: Vec3, weapon: u8 },
    RocketFired { id: u32, shooter: u8, from: Vec3, dir: Vec3 },
    Explosion { id: u32, pos: Vec3 },
    LootSpawn { id: u32, item: u8, count: u8, pos: Vec3 },
    LootGone { id: u32 },
    /// Toutes les constructions des joueurs viennent d'être effacées.
    WorldReset { by: u8 },
    /// Un coffre ou une caisse vient de s'ouvrir, ou de se refermer une fois regarni.
    Container { id: u8, open: bool },
    /// `shield` : le coup a entamé le bouclier de la cible.
    HitMarker { dmg: i16, head: bool, shield: bool },
    Killed { victim: u8, killer: u8 },
    /// Phase de la partie de Battle Royale : 0 = attente sur l'îlot (`secs` avant le départ),
    /// 1 = traversée en véhicule volant de `from` à `to` (commencée il y a `secs`), 2 = jeu.
    Match { phase: u8, secs: f32, from: Vec3, to: Vec3 },
    /// Carte de la partie, envoyée en premier : l'île du Battle Royale, ou l'arène.
    Map { island: bool },
    /// Liste complète des joueurs connectés : (identifiant, pseudo, personnage).
    Roster(Vec<(u8, String, u8)>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ServerMsg {
    State {
        your_id: u8,
        ack_input: u32,
        ack_action: u32,
        players: Vec<PlayerSnap>,
        events: Vec<(u32, Event)>,
    },
    Full,
}

pub fn encode<T: Serialize>(msg: &T) -> Vec<u8> {
    bincode::serialize(msg).expect("sérialisation")
}

pub fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Option<T> {
    bincode::deserialize(bytes).ok()
}

/// Direction du regard. yaw = 0 regarde vers +z.
pub fn look_dir(yaw: f32, pitch: f32) -> Vec3 {
    Vec3::new(pitch.cos() * yaw.sin(), pitch.sin(), pitch.cos() * yaw.cos())
}

/// Départ d'un tir, comme dans le jeu de tir d'exemple d'Epic : le point de la ligne de
/// visée de la caméra le plus proche du personnage. Le tir part de là dans la direction
/// exacte de la caméra, donc rien de ce qui est entre la caméra et le joueur n'est touché.
pub fn aim_origin(pos: Vec3, yaw: f32, dir: Vec3) -> Vec3 {
    aim_origin_lift(pos, yaw, dir, 0.0)
}

/// Même chose quand la caméra est relevée de `lift` mètres (visée par-dessus l'épaule).
pub fn aim_origin_lift(pos: Vec3, yaw: f32, dir: Vec3, lift: f32) -> Vec3 {
    use crate::consts::{AIM_SIDE, AIM_UP, EYE};
    let eye = pos + Vec3::Y * EYE;
    let through = eye + Vec3::Y * (AIM_UP + lift) + right_h(yaw) * AIM_SIDE;
    through + dir * (eye - through).dot(dir)
}

pub fn forward_h(yaw: f32) -> Vec3 {
    Vec3::new(yaw.sin(), 0.0, yaw.cos())
}

pub fn right_h(yaw: f32) -> Vec3 {
    Vec3::new(-yaw.cos(), 0.0, yaw.sin())
}
