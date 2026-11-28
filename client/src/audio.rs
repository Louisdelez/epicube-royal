//! Sons du jeu : de vrais enregistrements libres de droits (CC0), intégrés au programme.
//! Armes : The Free Firearm Sound Library. Rechargements : SpringySpringo (OpenGameArt).
//! Impacts, pas, interface : packs Kenney. Un son sans enregistrement (départ de roquette)
//! est synthétisé. Chaque son joué est placé en stéréo et atténué selon sa distance.

use glam::Vec3;
use rodio::buffer::SamplesBuffer;
use rodio::{OutputStream, OutputStreamHandle};
use std::f32::consts::TAU;

const RATE: u32 = 44_100;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfx {
    Rifle,
    Shotgun,
    Smg,
    Minigun,
    Launcher,
    Pistol,
    Sniper,
    Swing,
    PickHit,
    Explosion,
    PlaceWood,
    PlaceBrick,
    PlaceMetal,
    Break,
    EditTile,
    EditConfirm,
    Step,
    Jump,
    Land,
    Pickup,
    Chest,
    AmmoBox,
    Reload,
    Empty,
    Hit,
    Headshot,
    Kill,
    Hurt,
    Heal,
    Click,
    Swap,
    ReloadPistol,
    ReloadShotgun,
}
const COUNT: usize = Sfx::ReloadShotgun as usize + 1;

include!("sfx_files.rs");

/// Son à jouer : où il se produit (None = dans l'interface, sans position).
pub type Cue = (Sfx, Option<Vec3>);

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

fn samples(seconds: f32) -> usize {
    (seconds * RATE as f32) as usize
}

/// Bruit filtré (passe-bas à `cutoff` Hz) qui s'éteint en `decay` secondes.
fn burst(out: &mut [f32], start: f32, gain: f32, cutoff: f32, decay: f32, seed: u32) {
    let mut noise = Noise(seed | 1);
    let k = 1.0 - (-TAU * cutoff / RATE as f32).exp();
    let mut low = 0.0;
    let first = samples(start);
    for (i, s) in out.iter_mut().enumerate().skip(first) {
        let t = (i - first) as f32 / RATE as f32;
        low += (noise.next() - low) * k;
        *s += low * gain * (-t / decay).exp();
    }
}

/// Note qui glisse de `f0` à `f1` Hz et s'éteint en `decay` secondes.
fn tone(out: &mut [f32], start: f32, gain: f32, f0: f32, f1: f32, decay: f32) {
    let first = samples(start);
    let mut phase = 0.0f32;
    let len = (out.len() - first.min(out.len())).max(1) as f32;
    for (i, s) in out.iter_mut().enumerate().skip(first) {
        let n = (i - first) as f32;
        let t = n / RATE as f32;
        let f = f0 + (f1 - f0) * (n / len).min(1.0);
        phase += TAU * f / RATE as f32;
        *s += phase.sin() * gain * (-t / decay).exp();
    }
}

/// Niveau de chaque son selon son rôle.
fn level(sfx: Sfx) -> f32 {
    use Sfx::*;
    match sfx {
        Explosion | Sniper | Shotgun => 0.95,
        Rifle | Pistol | Smg | Minigun | Launcher => 0.85,
        PlaceWood | PlaceBrick | PlaceMetal | Break | PickHit | Chest | Kill => 0.70,
        Land | Reload | ReloadPistol | ReloadShotgun | AmmoBox | Hurt | Headshot => 0.60,
        Step | Jump | Swing | Swap | Empty => 0.40,
        _ => 0.50,
    }
}

/// Décode un enregistrement intégré (PCM brut, ou Ogg Vorbis) en mono à 44,1 kHz,
/// coupe le silence du début, limite la durée et règle le niveau.
fn decode(sfx: Sfx, bytes: &[u8]) -> Option<Vec<f32>> {
    let mut mono: Vec<f32> = if bytes.starts_with(b"OggS") {
        use rodio::Source;
        let dec = rodio::Decoder::new(std::io::Cursor::new(bytes.to_vec())).ok()?;
        let (ch, rate) = (dec.channels().max(1) as usize, dec.sample_rate().max(1));
        let all: Vec<f32> = dec.map(|v: i16| v as f32 / 32768.0).collect();
        let m: Vec<f32> = all.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect();
        if rate == RATE {
            m
        } else {
            // Rééchantillonnage linéaire vers 44,1 kHz.
            let step = rate as f32 / RATE as f32;
            (0..(m.len() as f32 / step) as usize)
                .map(|i| {
                    let x = i as f32 * step;
                    let a = x as usize;
                    let b = (a + 1).min(m.len() - 1);
                    m[a] + (m[b] - m[a]) * (x - a as f32)
                })
                .collect()
        }
    } else {
        bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
    };
    let peak = mono.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak < 1e-4 || mono.len() < 200 {
        return None;
    }
    let start = mono.iter().position(|v| v.abs() > peak * 0.03).unwrap_or(0).saturating_sub(64);
    mono.drain(..start);
    mono.truncate(samples(2.5));
    let (n, gain) = (mono.len(), level(sfx) / peak);
    for (i, v) in mono.iter_mut().enumerate() {
        *v *= gain * ((n - i) as f32 / 900.0).min(1.0);
    }
    Some(mono)
}

fn make(sfx: Sfx) -> Vec<f32> {
    use Sfx::*;
    let len = match sfx {
        Explosion => 1.4,
        Sniper | Shotgun | Launcher => 0.7,
        Chest | Kill => 0.6,
        Rifle | Pistol | Reload | ReloadPistol | ReloadShotgun | Break | PlaceMetal | Heal => 0.4,
        _ => 0.25,
    };
    let mut o = vec![0.0f32; samples(len)];
    match sfx {
        Rifle => {
            burst(&mut o, 0.0, 1.0, 5200.0, 0.045, 11);
            burst(&mut o, 0.0, 0.5, 900.0, 0.12, 12);
            tone(&mut o, 0.0, 0.7, 190.0, 60.0, 0.05);
        }
        Smg => {
            burst(&mut o, 0.0, 0.9, 7000.0, 0.028, 21);
            tone(&mut o, 0.0, 0.5, 260.0, 90.0, 0.03);
        }
        Minigun => {
            burst(&mut o, 0.0, 0.8, 4200.0, 0.03, 31);
            tone(&mut o, 0.0, 0.6, 150.0, 70.0, 0.035);
        }
        Pistol => {
            burst(&mut o, 0.0, 1.0, 6000.0, 0.035, 41);
            burst(&mut o, 0.0, 0.35, 1200.0, 0.09, 42);
            tone(&mut o, 0.0, 0.6, 240.0, 80.0, 0.04);
        }
        Shotgun => {
            burst(&mut o, 0.0, 1.2, 3200.0, 0.09, 51);
            burst(&mut o, 0.0, 0.8, 600.0, 0.22, 52);
            tone(&mut o, 0.0, 1.0, 130.0, 40.0, 0.09);
        }
        Sniper => {
            burst(&mut o, 0.0, 1.3, 6500.0, 0.05, 61);
            burst(&mut o, 0.0, 0.9, 700.0, 0.28, 62);
            tone(&mut o, 0.0, 1.0, 110.0, 35.0, 0.12);
        }
        Launcher => {
            burst(&mut o, 0.0, 0.9, 1400.0, 0.20, 71);
            tone(&mut o, 0.0, 0.7, 90.0, 240.0, 0.25);
        }
        Explosion => {
            burst(&mut o, 0.0, 1.4, 900.0, 0.45, 81);
            burst(&mut o, 0.0, 0.8, 4500.0, 0.08, 82);
            tone(&mut o, 0.0, 1.3, 70.0, 28.0, 0.35);
        }
        Swing => burst(&mut o, 0.0, 0.5, 1800.0, 0.06, 91),
        PickHit => {
            burst(&mut o, 0.0, 0.8, 2600.0, 0.03, 101);
            tone(&mut o, 0.0, 0.8, 210.0, 120.0, 0.06);
        }
        PlaceWood => {
            tone(&mut o, 0.0, 0.8, 330.0, 240.0, 0.035);
            burst(&mut o, 0.0, 0.5, 2400.0, 0.02, 111);
            tone(&mut o, 0.07, 0.6, 400.0, 280.0, 0.03);
            burst(&mut o, 0.07, 0.4, 2400.0, 0.02, 112);
        }
        PlaceBrick => {
            burst(&mut o, 0.0, 0.9, 1100.0, 0.05, 121);
            tone(&mut o, 0.0, 0.7, 150.0, 90.0, 0.05);
            burst(&mut o, 0.08, 0.5, 1500.0, 0.03, 122);
        }
        PlaceMetal => {
            for (f, g) in [(520.0, 0.5), (1340.0, 0.35), (2150.0, 0.25), (3170.0, 0.15)] {
                tone(&mut o, 0.0, g, f, f * 0.995, 0.12);
            }
            burst(&mut o, 0.0, 0.5, 5000.0, 0.015, 131);
        }
        Break => {
            burst(&mut o, 0.0, 0.9, 2200.0, 0.10, 141);
            burst(&mut o, 0.06, 0.6, 1200.0, 0.12, 142);
            tone(&mut o, 0.0, 0.5, 140.0, 60.0, 0.08);
        }
        EditTile => tone(&mut o, 0.0, 0.5, 1250.0, 1500.0, 0.03),
        EditConfirm => {
            tone(&mut o, 0.0, 0.45, 880.0, 880.0, 0.05);
            tone(&mut o, 0.06, 0.45, 1320.0, 1320.0, 0.07);
        }
        Step => {
            burst(&mut o, 0.0, 0.6, 700.0, 0.035, 151);
            tone(&mut o, 0.0, 0.3, 110.0, 70.0, 0.03);
        }
        Jump => burst(&mut o, 0.0, 0.4, 1500.0, 0.07, 161),
        Land => {
            burst(&mut o, 0.0, 0.8, 600.0, 0.06, 171);
            tone(&mut o, 0.0, 0.6, 95.0, 55.0, 0.06);
        }
        Pickup => {
            tone(&mut o, 0.0, 0.4, 660.0, 990.0, 0.08);
            tone(&mut o, 0.05, 0.3, 1320.0, 1320.0, 0.06);
        }
        Chest => {
            for (i, f) in [523.0, 659.0, 784.0, 1047.0].iter().enumerate() {
                tone(&mut o, i as f32 * 0.07, 0.4, *f, *f, 0.18);
            }
            burst(&mut o, 0.0, 0.4, 900.0, 0.05, 181);
        }
        AmmoBox => {
            burst(&mut o, 0.0, 0.8, 3000.0, 0.02, 191);
            tone(&mut o, 0.0, 0.5, 420.0, 300.0, 0.04);
            burst(&mut o, 0.09, 0.6, 5000.0, 0.02, 192);
        }
        Reload | ReloadPistol | ReloadShotgun => {
            burst(&mut o, 0.0, 0.7, 4500.0, 0.015, 201);
            tone(&mut o, 0.0, 0.3, 700.0, 500.0, 0.02);
            burst(&mut o, 0.22, 0.9, 3500.0, 0.02, 202);
            tone(&mut o, 0.22, 0.4, 420.0, 300.0, 0.03);
        }
        Empty => burst(&mut o, 0.0, 0.6, 6000.0, 0.012, 211),
        Hit => tone(&mut o, 0.0, 0.5, 1700.0, 1500.0, 0.035),
        Headshot => {
            tone(&mut o, 0.0, 0.5, 2300.0, 2300.0, 0.06);
            tone(&mut o, 0.0, 0.3, 3450.0, 3450.0, 0.05);
        }
        Kill => {
            for (i, f) in [784.0, 988.0, 1175.0].iter().enumerate() {
                tone(&mut o, i as f32 * 0.05, 0.4, *f, *f, 0.20);
            }
        }
        Hurt => {
            burst(&mut o, 0.0, 0.7, 500.0, 0.06, 221);
            tone(&mut o, 0.0, 0.6, 160.0, 90.0, 0.08);
        }
        Heal => {
            tone(&mut o, 0.0, 0.35, 523.0, 523.0, 0.15);
            tone(&mut o, 0.08, 0.35, 784.0, 784.0, 0.18);
        }
        Click => tone(&mut o, 0.0, 0.4, 900.0, 700.0, 0.02),
        Swap => {
            burst(&mut o, 0.0, 0.5, 3800.0, 0.02, 231);
            tone(&mut o, 0.0, 0.25, 500.0, 380.0, 0.03);
        }
    }
    // Ramené à une crête fixe, puis dosé selon son rôle.
    let level = level(sfx);
    let peak = o.iter().fold(1e-6f32, |m, v| m.max(v.abs()));
    let n = o.len();
    for (i, s) in o.iter_mut().enumerate() {
        // Fondu de sortie et écrêtage doux.
        let fade = ((n - i) as f32 / 600.0).min(1.0);
        *s = (*s / peak * 1.3).tanh() * level * fade;
    }
    o
}

const ALL: [Sfx; COUNT] = [
    Sfx::Rifle, Sfx::Shotgun, Sfx::Smg, Sfx::Minigun, Sfx::Launcher, Sfx::Pistol, Sfx::Sniper, Sfx::Swing, Sfx::PickHit, Sfx::Explosion, Sfx::PlaceWood,
    Sfx::PlaceBrick, Sfx::PlaceMetal, Sfx::Break, Sfx::EditTile, Sfx::EditConfirm, Sfx::Step, Sfx::Jump, Sfx::Land, Sfx::Pickup, Sfx::Chest, Sfx::AmmoBox,
    Sfx::Reload, Sfx::Empty, Sfx::Hit, Sfx::Headshot, Sfx::Kill, Sfx::Hurt, Sfx::Heal, Sfx::Click, Sfx::Swap, Sfx::ReloadPistol, Sfx::ReloadShotgun,
];

/// Tous les sons : les enregistrements quand il y en a, sinon la version synthétisée.
fn load_bank() -> Vec<Vec<Vec<f32>>> {
    let mut bank: Vec<Vec<Vec<f32>>> = vec![Vec::new(); COUNT];
    for (sfx, bytes) in FILES {
        if let Some(s) = decode(*sfx, bytes) {
            bank[*sfx as usize].push(s);
        }
    }
    for sfx in ALL {
        if bank[sfx as usize].is_empty() {
            bank[sfx as usize].push(make(sfx));
        }
    }
    bank
}

pub struct Audio {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    /// Pour chaque son, ses variantes (plusieurs enregistrements tirés au hasard).
    bank: Vec<Vec<Vec<f32>>>,
    pick: std::cell::Cell<u32>,
}

impl Audio {
    /// Ouvre la sortie audio par défaut ; None s'il n'y en a pas.
    pub fn new() -> Option<Audio> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        Some(Audio { _stream: stream, handle, bank: load_bank(), pick: std::cell::Cell::new(12345) })
    }

    /// Joue les sons demandés par le jeu, entendus depuis `ear` qui regarde vers `yaw`.
    pub fn play(&self, cues: &[Cue], ear: Vec3, yaw: f32, volume: f32) {
        if volume <= 0.001 {
            return;
        }
        // Au plus quelques sons identiques par image : une rafale lointaine ne sature pas.
        let mut played = [0u8; COUNT];
        for &(sfx, at) in cues {
            if played[sfx as usize] >= 3 {
                continue;
            }
            let (mut left, mut right) = (1.0f32, 1.0f32);
            let mut gain = volume;
            if let Some(p) = at {
                let to = p - ear;
                let d = to.length();
                // Portée : les coups de feu et les explosions s'entendent de loin.
                let reach = match sfx {
                    Sfx::Explosion | Sfx::Sniper | Sfx::Shotgun | Sfx::Rifle | Sfx::Launcher => 90.0,
                    Sfx::Smg | Sfx::Minigun | Sfx::Pistol => 70.0,
                    Sfx::Step | Sfx::Jump | Sfx::Land | Sfx::Swap => 16.0,
                    Sfx::Reload | Sfx::ReloadPistol | Sfx::ReloadShotgun => 14.0,
                    _ => 35.0,
                };
                if d > reach {
                    continue;
                }
                gain *= (1.0 / (1.0 + d * 0.12)).max(0.0) * (1.0 - d / reach).sqrt();
                if d > 0.5 {
                    // Côté d'où vient le son, par rapport au regard.
                    let side = (to.x * -yaw.cos() + to.z * yaw.sin()) / d;
                    left = (1.0 - side * 0.6).clamp(0.25, 1.0);
                    right = (1.0 + side * 0.6).clamp(0.25, 1.0);
                }
            }
            if gain < 0.004 {
                continue;
            }
            played[sfx as usize] += 1;
            // Variante tirée au hasard : deux pas de suite ne sonnent pas pareil.
            let variants = &self.bank[sfx as usize];
            let mut r = self.pick.get();
            r ^= r << 13;
            r ^= r >> 17;
            r ^= r << 5;
            self.pick.set(r);
            let mono = &variants[r as usize % variants.len()];
            let mut stereo = Vec::with_capacity(mono.len() * 2);
            for s in mono {
                stereo.push(s * gain * left);
                stereo.push(s * gain * right);
            }
            let _ = self.handle.play_raw(SamplesBuffer::new(2, RATE, stereo));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque son (enregistré ou synthétisé) est audible, borné, et se termine en silence.
    #[test]
    fn every_sound_is_sane() {
        let bank = load_bank();
        for (i, sfx) in ALL.into_iter().enumerate() {
            assert_eq!(sfx as usize, i, "ordre de la liste des sons");
            for s in &bank[i] {
                assert!(s.len() > 1000, "{sfx:?} trop court ({})", s.len());
                assert!(s.iter().all(|v| v.is_finite() && v.abs() <= 1.0), "{sfx:?} hors bornes");
                let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(peak > 0.15, "{sfx:?} presque muet (crête {peak})");
                assert!(s[s.len() - 1].abs() < 0.01, "{sfx:?} ne finit pas en silence");
            }
        }
    }

    /// Tous les enregistrements intégrés se décodent, et seul le départ de roquette est synthétisé.
    #[test]
    fn recordings_decode() {
        for (sfx, bytes) in FILES {
            assert!(decode(*sfx, bytes).is_some(), "{sfx:?} illisible");
        }
        let covered: Vec<Sfx> = ALL.into_iter().filter(|s| FILES.iter().any(|f| f.0 == *s)).collect();
        let missing: Vec<Sfx> = ALL.into_iter().filter(|s| !covered.contains(s)).collect();
        assert_eq!(missing, vec![Sfx::Launcher]);
    }
}
