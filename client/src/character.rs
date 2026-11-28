//! Personnage articulé fait de volumes arrondis, animé par programme :
//! course, saut, visée, tir, coup de pioche, mode construction.

use crate::gfx::{SkinMeshes, SkinVertex};
use crate::mesh::PLAYER_COLORS;
use glam::{vec3, Mat3, Mat4, Quat, Vec3};
use shared::model::ModelFile;
use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq)]
pub enum Held {
    Pickaxe,
    Rifle,
    Shotgun,
    Smg,
    Minigun,
    Rocket,
    Pistol,
    Sniper,
    Bandage,
    Medkit,
    MiniPotion,
    BigPotion,
    Blueprint,
}

impl Held {
    /// Maillage de l'objet dans les modèles animés (le 0 est le corps).
    pub fn mesh(self) -> usize {
        1 + self as usize
    }

    /// Objet tenu, d'après l'identifiant envoyé par le serveur (0 à 10).
    pub fn from_weapon(w: u8) -> Held {
        use Held::*;
        [Pickaxe, Rifle, Shotgun, Smg, Minigun, Rocket, Pistol, Sniper, Bandage, Medkit, MiniPotion, BigPotion][(w as usize).min(11)]
    }

}

/// État d'animation d'un joueur, mis à jour à chaque image.
#[derive(Clone, Copy, Default)]
pub struct Anim {
    phase: f32,
    speed: f32,
    back: f32,
    air: f32,
    recoil: f32,
    /// Coup de pioche en cours : de 1 (début) à 0 (fin).
    swing: f32,
    t: f32,
    /// Arme levée à hauteur d'œil (tir récent ou visée) : de 0 à 1.
    aim: f32,
    hold: f32,
    /// Visée (clic droit), lissée : de 0 à 1.
    shoulder: f32,
    /// Poids des postures (0 à 1) : accroupi, glissade, nage, chute libre, planeur, escalade.
    crouch: f32,
    slide: f32,
    swim: f32,
    dive: f32,
    glide: f32,
    climb: f32,
    /// Avancement de l'escalade, de 0 à 1.
    climb_t: f32,
    /// Vitesse verticale lissée, et amorti de la réception au sol.
    vy: f32,
    land: f32,
    /// Angle du déplacement par rapport au regard (positif vers la droite) : pas de côté.
    strafe: f32,
    was_air: bool,
    /// L'objet tenu traîne un peu derrière le regard quand on tourne (lacet, tangage).
    lag: (f32, f32),
    last_look: (f32, f32),
    seen: bool,
    /// Visée maintenue (clic droit).
    pub ads: bool,
}

/// Ce que fait le joueur, d'après la simulation : choisit la posture animée.
#[derive(Clone, Copy, Default)]
pub struct Moves {
    pub crouch: bool,
    pub slide: bool,
    pub swim: bool,
    /// Escalade en cours : avancement de 0 à 1.
    pub climb: Option<f32>,
    /// 0 = non, 1 = chute libre, 2 = planeur.
    pub air: u8,
}

impl Moves {
    pub fn of(b: &shared::physics::Body) -> Moves {
        Moves { crouch: b.crouch && b.slide <= 0.0, slide: b.slide > 0.0, swim: b.swimming(), climb: (b.climb > 0.0).then(|| 1.0 - b.climb / shared::consts::CLIMB_TIME), air: b.air }
    }
}

impl Anim {
    /// Fait avancer les postures vers ce que fait le joueur.
    pub fn moves(&mut self, dt: f32, m: Moves, vel: Vec3, yaw: f32, grounded: bool) {
        let k = 1.0 - (-11.0 * dt).exp();
        let to = |v: &mut f32, on: bool| *v += (if on { 1.0 } else { 0.0 } - *v) * k;
        to(&mut self.crouch, m.crouch);
        to(&mut self.slide, m.slide);
        to(&mut self.swim, m.swim);
        to(&mut self.dive, m.air == 1);
        to(&mut self.glide, m.air == 2);
        to(&mut self.climb, m.climb.is_some());
        if let Some(t) = m.climb {
            self.climb_t = t;
        }
        self.vy += (vel.y - self.vy) * (1.0 - (-14.0 * dt).exp());
        // Réception : un bref fléchissement en touchant le sol.
        let in_air = !grounded && m.climb.is_none();
        if self.was_air && !in_air && !m.swim {
            self.land = 1.0;
        }
        self.was_air = in_air;
        self.land *= (-7.0 * dt).exp();
        // Pas de côté : le bassin se tourne vers là où l'on va.
        let hv = vec3(vel.x, 0.0, vel.z);
        let (f, r) = (hv.dot(vec3(yaw.sin(), 0.0, yaw.cos())), hv.dot(vec3(-yaw.cos(), 0.0, yaw.sin())));
        let want = if hv.length() > 0.8 && grounded && !m.slide {
            let back = if f < -0.5 * hv.length() { -1.0 } else { 1.0 };
            (r * back).atan2(f.abs().max(0.01)).clamp(-1.05, 1.05)
        } else {
            0.0
        };
        self.strafe += (want - self.strafe) * (1.0 - (-9.0 * dt).exp());
    }

    /// Inertie de l'objet tenu : il suit le regard avec un léger retard.
    pub fn look(&mut self, dt: f32, yaw: f32, pitch: f32) {
        if self.seen && dt > 0.0 {
            let dy = (yaw - self.last_look.0 + PI).rem_euclid(2.0 * PI) - PI;
            let dp = pitch - self.last_look.1;
            let k = 1.0 - (-10.0 * dt).exp();
            self.lag.0 += ((-dy / dt * 0.022).clamp(-0.16, 0.16) - self.lag.0) * k;
            self.lag.1 += ((-dp / dt * 0.022).clamp(-0.12, 0.12) - self.lag.1) * k;
        }
        self.last_look = (yaw, pitch);
        self.seen = true;
    }

    pub fn update(&mut self, dt: f32, vel: Vec3, yaw: f32, grounded: bool) {
        let hv = vec3(vel.x, 0.0, vel.z);
        let speed = hv.length();
        let k = 1.0 - (-12.0 * dt).exp();
        self.speed += (speed - self.speed) * k;
        self.phase = (self.phase + dt * self.speed * 1.55) % (2.0 * PI);
        let fwd = vec3(yaw.sin(), 0.0, yaw.cos());
        let target_back = if speed > 0.5 && hv.dot(fwd) < -0.5 * speed { -1.0 } else { 1.0 };
        self.back += (target_back - self.back) * k;
        let target_air = if grounded { 0.0 } else { 1.0 };
        self.air += (target_air - self.air) * (1.0 - (-14.0 * dt).exp());
        self.recoil *= (-14.0 * dt).exp();
        self.swing = (self.swing - dt / 0.36).max(0.0);
        self.t += dt;
        self.hold = (self.hold - dt).max(0.0);
        // L'arme reste levée vers le réticule ; elle ne s'abaisse qu'en plein sprint.
        let raised = if self.ads || self.hold > 0.0 || speed < 7.2 { 1.0 } else { 0.0 };
        self.aim += (raised - self.aim) * (1.0 - (-16.0 * dt).exp());
        let up = if self.ads { 1.0 } else { 0.0 };
        self.shoulder += (up - self.shoulder) * (1.0 - (-14.0 * dt).exp());
    }

    pub fn shoot(&mut self, weapon: u8) {
        if weapon == 0 {
            self.swing = 1.0;
        } else {
            self.hold = 1.0;
            self.recoil = match weapon {
                2 | 5 | 7 => 1.7,
                3 | 4 => 0.6,
                _ => 1.0,
            };
        }
    }
}

#[derive(Clone, Copy)]
enum Bone {
    Hips,
    Chest,
    Head,
    ArmLU,
    ArmLL,
    ArmRU,
    ArmRL,
    LegLU,
    LegLL,
    LegRU,
    LegRL,
    /// Objet tenu dans la main droite.
    Item,
    /// Objet tenu dans la main gauche.
    ItemL,
}
const BONES: usize = 13;

#[derive(Clone, Copy)]
enum Tone {
    Main,
    MainDark,
    Fixed([f32; 3]),
}

struct Part {
    bone: Bone,
    tone: Tone,
    /// Triangles : (position, normale lisse), dans le repère de l'os.
    verts: Vec<(Vec3, Vec3)>,
}

/// Boîte aux arêtes arrondies centrée sur `c`, triangles orientés vers l'extérieur.
fn rbox(c: Vec3, half: Vec3, r: f32) -> Vec<(Vec3, Vec3)> {
    let r = r.min(half.min_element());
    let inner = half - Vec3::splat(r);
    let mut out = Vec::new();
    for a in 0..3 {
        let (b, cc) = ((a + 1) % 3, (a + 2) % 3);
        for s in [-1.0f32, 1.0] {
            // Points intermédiaires à 22,5° et 45° de l'arc pour des arrondis lisses.
            let grid = |h: f32, i: f32| [-h, -(i + r * 0.414), -i, i, i + r * 0.414, h];
            let (gb, gc) = (grid(half[b], inner[b]), grid(half[cc], inner[cc]));
            let point = |ib: usize, ic: usize| {
                let mut q = Vec3::ZERO;
                q[a] = s * half[a];
                q[b] = gb[ib];
                q[cc] = gc[ic];
                let clamped = q.clamp(-inner, inner);
                let mut dir = (q - clamped).normalize_or_zero();
                if dir == Vec3::ZERO {
                    dir[a] = s;
                }
                (clamped + dir * r, dir)
            };
            for ib in 0..5 {
                for ic in 0..5 {
                    let quad = [point(ib, ic), point(ib + 1, ic), point(ib + 1, ic + 1), point(ib, ic + 1)];
                    for tri in [[0, 1, 2], [0, 2, 3]] {
                        let [mut p0, p1, mut p2] = [quad[tri[0]], quad[tri[1]], quad[tri[2]]];
                        let n = (p1.0 - p0.0).cross(p2.0 - p0.0);
                        if n.length_squared() < 1e-12 {
                            continue;
                        }
                        if n.dot(p0.0 + p1.0 + p2.0) < 0.0 {
                            std::mem::swap(&mut p0, &mut p2);
                        }
                        for (p, d) in [p0, p1, p2] {
                            out.push((p + c, d));
                        }
                    }
                }
            }
        }
    }
    out
}

struct Model {
    body: Vec<Part>,
    rifle: Vec<Part>,
    shotgun: Vec<Part>,
    pickaxe: Vec<Part>,
    blueprint: Vec<Part>,
    smg: Vec<Part>,
    minigun: Vec<Part>,
    rocket: Vec<Part>,
    pistol: Vec<Part>,
    sniper: Vec<Part>,
    bandage: Vec<Part>,
    medkit: Vec<Part>,
    mini: Vec<Part>,
    big: Vec<Part>,
}

const SKIN: Tone = Tone::Fixed([0.90, 0.66, 0.50]);
const SKIN_DARK: Tone = Tone::Fixed([0.78, 0.54, 0.40]);
const HAIR: Tone = Tone::Fixed([0.20, 0.13, 0.09]);
const PANTS: Tone = Tone::Fixed([0.30, 0.30, 0.26]);
const BOOTS: Tone = Tone::Fixed([0.24, 0.17, 0.12]);
const GLOVE: Tone = Tone::Fixed([0.13, 0.13, 0.14]);
const GEAR: Tone = Tone::Fixed([0.34, 0.30, 0.22]);
const DARK: Tone = Tone::Fixed([0.11, 0.11, 0.13]);
const STEEL: Tone = Tone::Fixed([0.58, 0.62, 0.68]);
const WOOD: Tone = Tone::Fixed([0.52, 0.34, 0.18]);

// Squelette, en mètres. Le personnage mesure environ 1,80 m.
const HIP_Y: f32 = 0.94;
const HIP_X: f32 = 0.112;
const THIGH: f32 = 0.45;
const SPINE: f32 = 0.12;
const NECK: f32 = 0.47;
const SHOULDER_X: f32 = 0.285;
const SHOULDER_Y: f32 = 0.36;
const UPPER_ARM: f32 = 0.29;
const HAND: f32 = 0.30;

fn model() -> &'static Model {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(|| {
        let p = |bone: Bone, tone: Tone, c: [f32; 3], h: [f32; 3], r: f32| Part { bone, tone, verts: rbox(Vec3::from(c), Vec3::from(h), r) };
        use Bone::*;
        let mut body = vec![
            // Bassin et ceinture.
            p(Hips, PANTS, [0.0, 0.0, 0.0], [0.165, 0.10, 0.108], 0.09),
            p(Hips, DARK, [0.0, 0.085, 0.0], [0.168, 0.028, 0.112], 0.025),
            p(Hips, STEEL, [0.0, 0.085, 0.108], [0.03, 0.024, 0.012], 0.01),
            p(Hips, GEAR, [0.17, 0.02, 0.02], [0.035, 0.06, 0.06], 0.025),
            // Torse : taille fine, cage thoracique large, gilet de la couleur du joueur.
            p(Chest, Tone::MainDark, [0.0, 0.07, 0.0], [0.148, 0.10, 0.095], 0.08),
            p(Chest, Tone::Main, [0.0, 0.25, 0.005], [0.195, 0.135, 0.118], 0.10),
            p(Chest, Tone::Main, [0.0, 0.365, -0.005], [0.225, 0.045, 0.098], 0.045),
            p(Chest, GEAR, [0.085, 0.13, 0.115], [0.05, 0.05, 0.028], 0.02),
            p(Chest, GEAR, [-0.085, 0.13, 0.115], [0.05, 0.05, 0.028], 0.02),
            p(Chest, DARK, [0.0, 0.29, 0.122], [0.11, 0.022, 0.012], 0.01),
            p(Chest, GEAR, [0.0, 0.23, -0.155], [0.125, 0.14, 0.055], 0.05),
            p(Chest, DARK, [0.0, 0.33, -0.205], [0.08, 0.03, 0.02], 0.015),
            p(Chest, SKIN, [0.0, 0.435, 0.0], [0.052, 0.055, 0.055], 0.05),
            // Tête.
            p(Head, SKIN, [0.0, 0.135, 0.005], [0.102, 0.128, 0.112], 0.095),
            p(Head, HAIR, [0.0, 0.215, -0.012], [0.108, 0.062, 0.118], 0.06),
            p(Head, HAIR, [0.0, 0.13, -0.078], [0.104, 0.105, 0.048], 0.045),
            p(Head, HAIR, [0.0, 0.262, 0.03], [0.07, 0.03, 0.085], 0.03),
            p(Head, SKIN_DARK, [0.106, 0.125, 0.0], [0.012, 0.03, 0.02], 0.01),
            p(Head, SKIN_DARK, [-0.106, 0.125, 0.0], [0.012, 0.03, 0.02], 0.01),
            p(Head, DARK, [0.042, 0.15, 0.108], [0.02, 0.012, 0.012], 0.008),
            p(Head, DARK, [-0.042, 0.15, 0.108], [0.02, 0.012, 0.012], 0.008),
            p(Head, HAIR, [0.042, 0.178, 0.108], [0.026, 0.007, 0.012], 0.005),
            p(Head, HAIR, [-0.042, 0.178, 0.108], [0.026, 0.007, 0.012], 0.005),
            p(Head, SKIN_DARK, [0.0, 0.112, 0.12], [0.015, 0.026, 0.014], 0.012),
            p(Head, Tone::Fixed([0.62, 0.36, 0.30]), [0.0, 0.058, 0.108], [0.032, 0.008, 0.01], 0.006),
        ];
        for (up, low) in [(ArmLU, ArmLL), (ArmRU, ArmRL)] {
            body.push(p(up, Tone::Main, [0.0, -0.04, 0.0], [0.068, 0.085, 0.072], 0.06));
            body.push(p(up, SKIN, [0.0, -0.17, 0.0], [0.054, 0.13, 0.058], 0.05));
            body.push(p(low, SKIN, [0.0, -0.11, 0.0], [0.047, 0.13, 0.05], 0.044));
            body.push(p(low, GEAR, [0.0, -0.20, 0.0], [0.052, 0.03, 0.055], 0.02));
            body.push(p(low, GLOVE, [0.0, -0.285, 0.005], [0.047, 0.058, 0.052], 0.04));
        }
        for (up, low) in [(LegLU, LegLL), (LegRU, LegRL)] {
            body.push(p(up, PANTS, [0.0, -0.22, 0.0], [0.084, 0.245, 0.094], 0.078));
            body.push(p(low, PANTS, [0.0, -0.19, 0.0], [0.068, 0.21, 0.074], 0.062));
            body.push(p(low, GEAR, [0.0, -0.01, 0.055], [0.055, 0.05, 0.028], 0.025));
            body.push(p(low, BOOTS, [0.0, -0.33, 0.0], [0.074, 0.07, 0.08], 0.05));
            body.push(p(low, BOOTS, [0.0, -0.425, 0.045], [0.074, 0.06, 0.128], 0.045));
            body.push(p(low, DARK, [0.0, -0.475, 0.045], [0.077, 0.014, 0.132], 0.012));
        }
        let rifle = vec![
            p(Item, DARK, [0.0, 0.02, 0.16], [0.03, 0.05, 0.20], 0.016),
            p(Item, STEEL, [0.0, 0.035, 0.50], [0.016, 0.016, 0.16], 0.01),
            p(Item, DARK, [0.0, 0.035, 0.42], [0.026, 0.026, 0.09], 0.012),
            p(Item, DARK, [0.0, 0.035, 0.665], [0.022, 0.022, 0.025], 0.01),
            p(Item, GEAR, [0.0, 0.0, -0.13], [0.026, 0.045, 0.10], 0.016),
            p(Item, DARK, [0.0, -0.10, 0.20], [0.022, 0.075, 0.035], 0.012),
            p(Item, DARK, [0.0, -0.07, 0.02], [0.022, 0.05, 0.026], 0.012),
            p(Item, DARK, [0.0, 0.085, 0.14], [0.012, 0.016, 0.07], 0.006),
        ];
        let shotgun = vec![
            p(Item, DARK, [0.0, 0.04, 0.42], [0.024, 0.024, 0.32], 0.014),
            p(Item, DARK, [0.0, -0.005, 0.40], [0.022, 0.02, 0.28], 0.012),
            p(Item, WOOD, [0.0, -0.01, 0.40], [0.034, 0.03, 0.10], 0.016),
            p(Item, STEEL, [0.0, 0.02, 0.08], [0.032, 0.05, 0.13], 0.016),
            p(Item, WOOD, [0.0, -0.02, -0.15], [0.028, 0.046, 0.13], 0.018),
        ];
        let pickaxe = vec![
            p(Item, WOOD, [0.0, 0.0, 0.30], [0.022, 0.022, 0.37], 0.012),
            p(Item, DARK, [0.0, 0.0, 0.04], [0.027, 0.027, 0.07], 0.012),
            p(Item, STEEL, [0.0, 0.0, 0.65], [0.034, 0.10, 0.05], 0.018),
            p(Item, STEEL, [0.0, 0.17, 0.635], [0.026, 0.09, 0.035], 0.018),
            p(Item, STEEL, [0.0, -0.17, 0.635], [0.026, 0.09, 0.035], 0.018),
            p(Item, STEEL, [0.0, 0.28, 0.61], [0.016, 0.05, 0.022], 0.01),
            p(Item, STEEL, [0.0, -0.28, 0.61], [0.016, 0.05, 0.022], 0.01),
        ];
        let blueprint = vec![
            p(ItemL, Tone::Fixed([0.93, 0.95, 0.98]), [0.0, 0.0, 0.10], [0.17, 0.010, 0.125], 0.008),
            p(ItemL, Tone::Fixed([0.30, 0.62, 1.0]), [0.0, 0.012, 0.10], [0.15, 0.004, 0.105], 0.003),
            p(Item, Tone::Fixed([0.95, 0.78, 0.25]), [0.0, 0.0, 0.10], [0.012, 0.012, 0.11], 0.006),
            p(Item, DARK, [0.0, 0.0, 0.225], [0.008, 0.008, 0.018], 0.004),
        ];
        let yellow = Tone::Fixed([0.95, 0.74, 0.16]);
        let olive = Tone::Fixed([0.34, 0.42, 0.24]);
        let white = Tone::Fixed([0.95, 0.95, 0.93]);
        let red = Tone::Fixed([0.86, 0.16, 0.14]);
        let potion = Tone::Fixed([0.22, 0.58, 1.0]);
        let glass = Tone::Fixed([0.70, 0.88, 1.0]);
        let smg = vec![
            p(Item, DARK, [0.0, 0.02, 0.10], [0.028, 0.052, 0.15], 0.016),
            p(Item, STEEL, [0.0, 0.035, 0.30], [0.015, 0.015, 0.07], 0.008),
            p(Item, yellow, [0.0, -0.13, 0.12], [0.018, 0.10, 0.028], 0.01),
            p(Item, DARK, [0.0, -0.06, -0.02], [0.02, 0.05, 0.024], 0.01),
            p(Item, STEEL, [0.0, 0.03, -0.14], [0.012, 0.012, 0.10], 0.006),
            p(Item, DARK, [0.0, 0.0, -0.25], [0.014, 0.05, 0.014], 0.006),
        ];
        let mut minigun = vec![
            p(Item, DARK, [0.0, 0.0, 0.14], [0.075, 0.075, 0.17], 0.03),
            p(Item, yellow, [0.0, -0.13, 0.12], [0.07, 0.06, 0.10], 0.02),
            p(Item, STEEL, [0.0, 0.0, 0.78], [0.065, 0.065, 0.02], 0.015),
            p(Item, STEEL, [0.0, 0.0, 0.50], [0.065, 0.065, 0.02], 0.015),
            p(Item, DARK, [0.0, 0.11, 0.10], [0.015, 0.03, 0.09], 0.01),
        ];
        for (bx, by) in [(0.03, 0.03), (-0.03, 0.03), (0.03, -0.03), (-0.03, -0.03), (0.0, 0.045), (0.0, -0.045)] {
            minigun.push(p(Item, STEEL, [bx, by, 0.56], [0.012, 0.012, 0.26], 0.006));
        }
        let rocket = vec![
            p(Item, olive, [0.0, 0.07, 0.08], [0.062, 0.062, 0.46], 0.03),
            p(Item, DARK, [0.0, 0.07, 0.56], [0.078, 0.078, 0.04], 0.02),
            p(Item, DARK, [0.0, 0.07, -0.40], [0.074, 0.074, 0.035], 0.02),
            p(Item, red, [0.0, 0.07, 0.62], [0.04, 0.04, 0.05], 0.03),
            p(Item, DARK, [0.0, -0.04, 0.12], [0.022, 0.06, 0.028], 0.012),
            p(Item, DARK, [0.0, -0.03, 0.34], [0.02, 0.045, 0.024], 0.012),
            p(Item, STEEL, [0.045, 0.15, 0.16], [0.012, 0.03, 0.05], 0.008),
        ];
        let pistol = vec![
            p(Item, STEEL, [0.0, 0.035, 0.10], [0.02, 0.03, 0.105], 0.012),
            p(Item, DARK, [0.0, -0.05, 0.03], [0.02, 0.065, 0.03], 0.012),
            p(Item, DARK, [0.0, 0.0, 0.10], [0.016, 0.012, 0.05], 0.006),
        ];
        let sniper = vec![
            p(Item, DARK, [0.0, 0.02, 0.14], [0.03, 0.045, 0.20], 0.016),
            p(Item, STEEL, [0.0, 0.03, 0.62], [0.014, 0.014, 0.30], 0.008),
            p(Item, DARK, [0.0, 0.03, 0.93], [0.022, 0.022, 0.035], 0.01),
            p(Item, WOOD, [0.0, -0.01, -0.17], [0.03, 0.05, 0.15], 0.018),
            p(Item, DARK, [0.0, 0.105, 0.16], [0.026, 0.026, 0.13], 0.02),
            p(Item, glass, [0.0, 0.105, 0.295], [0.02, 0.02, 0.008], 0.006),
            p(Item, DARK, [0.0, 0.065, 0.10], [0.01, 0.02, 0.012], 0.006),
            p(Item, DARK, [0.0, 0.065, 0.22], [0.01, 0.02, 0.012], 0.006),
            p(Item, DARK, [0.0, -0.07, 0.05], [0.02, 0.05, 0.024], 0.012),
        ];
        let bandage = vec![
            p(Item, white, [0.0, 0.0, 0.09], [0.05, 0.05, 0.045], 0.03),
            p(Item, red, [0.0, 0.0, 0.09], [0.052, 0.052, 0.012], 0.01),
            p(Item, white, [0.0, 0.05, 0.16], [0.03, 0.005, 0.05], 0.004),
        ];
        let medkit = vec![
            p(Item, white, [0.0, 0.0, 0.11], [0.12, 0.085, 0.055], 0.02),
            p(Item, red, [0.0, 0.0, 0.168], [0.075, 0.022, 0.006], 0.005),
            p(Item, red, [0.0, 0.0, 0.168], [0.022, 0.075, 0.006], 0.005),
            p(Item, DARK, [0.0, 0.10, 0.11], [0.05, 0.015, 0.015], 0.008),
        ];
        let mini = vec![
            p(Item, potion, [0.0, 0.0, 0.07], [0.038, 0.038, 0.055], 0.03),
            p(Item, glass, [0.0, 0.0, 0.14], [0.02, 0.02, 0.02], 0.012),
            p(Item, WOOD, [0.0, 0.0, 0.17], [0.022, 0.022, 0.012], 0.008),
        ];
        let big = vec![
            p(Item, potion, [0.0, 0.0, 0.10], [0.075, 0.075, 0.09], 0.05),
            p(Item, glass, [0.0, 0.0, 0.215], [0.035, 0.035, 0.03], 0.016),
            p(Item, WOOD, [0.0, 0.0, 0.26], [0.04, 0.04, 0.016], 0.01),
            p(Item, glass, [0.05, 0.03, 0.12], [0.012, 0.012, 0.045], 0.008),
        ];
        // Silhouette trapue de héros : membres et torse épaissis, tête un peu plus grosse.
        for part in &mut body {
            let k = match part.bone {
                Head => vec3(1.10, 1.06, 1.10),
                Chest | Hips => vec3(1.20, 1.0, 1.25),
                ArmLU | ArmLL | ArmRU | ArmRL => vec3(1.42, 1.0, 1.42),
                _ => vec3(1.36, 1.0, 1.36),
            };
            for (p, _) in &mut part.verts {
                *p *= k;
            }
        }
        Model { body, rifle, shotgun, pickaxe, blueprint, smg, minigun, rocket, pistol, sniper, bandage, medkit, mini, big }
    })
}

/// Rotation d'un membre pendant vers l'avant (angle positif = vers l'avant).
fn fwd(a: f32) -> Mat4 {
    Mat4::from_rotation_x(-a)
}

fn tr(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::from_translation(vec3(x, y, z))
}

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Calcule la pose : une matrice monde par os. Le modèle a +Z vers l'avant et +X à gauche.
fn pose(pos: Vec3, yaw: f32, pitch: f32, held: Held, a: &Anim) -> [Mat4; BONES] {
    let ground = 1.0 - a.air;
    let amp = (a.speed / 6.0).min(1.4) * ground;
    let (s, c) = a.phase.sin_cos();
    let breath = (a.t * 2.2).sin() * 0.008;
    let bob = s.abs() * 0.05 * amp;

    let root = Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw);
    let hips = root
        * tr(0.0, HIP_Y - 0.03 * amp + bob, 0.0)
        * Mat4::from_rotation_x(0.10 * amp * a.back + 0.12 * a.air)
        * Mat4::from_rotation_y(0.10 * s * amp);
    let chest = hips * tr(0.0, SPINE + breath, 0.0) * Mat4::from_rotation_y(-0.2 * s * amp) * Mat4::from_rotation_x(-pitch * 0.3);
    let head = chest * tr(0.0, NECK, 0.0) * Mat4::from_rotation_x(-pitch * 0.4);

    // Jambes : balancement, genou plié pendant le retour de la jambe, repli en l'air.
    let leg = |side: f32, s: f32, c: f32| {
        let thigh = amp * 0.8 * s * a.back + a.air * if side > 0.0 { 0.75 } else { -0.2 };
        let knee = 0.08 + amp * 1.1 * c.max(0.0) + a.air * if side > 0.0 { 1.1 } else { 0.5 };
        let upper = hips * tr(HIP_X * side, 0.0, 0.0) * fwd(thigh);
        let lower = upper * tr(0.0, -THIGH, 0.0) * Mat4::from_rotation_x(knee);
        (upper, lower)
    };
    let (leg_lu, leg_ll) = leg(1.0, s, c);
    let (leg_ru, leg_rl) = leg(-1.0, -s, -c);

    let shoulder_l = chest * tr(SHOULDER_X, SHOULDER_Y, 0.0);
    let shoulder_r = chest * tr(-SHOULDER_X, SHOULDER_Y, 0.0);
    let aim = pitch * 0.6;
    let swing_arm = |sh: Mat4, s: f32| {
        let upper = sh * fwd(-amp * 0.7 * s + a.air * 0.5) * Mat4::from_rotation_z(0.0);
        let lower = upper * tr(0.0, -UPPER_ARM, 0.0) * fwd(0.3 + 0.35 * amp + a.air * 0.5);
        (upper, lower)
    };
    let (arm_lu, arm_ll, arm_ru, arm_rl, item, item_l);
    match held {
        Held::Rifle | Held::Shotgun | Held::Smg | Held::Minigun | Held::Rocket | Held::Pistol | Held::Sniper => {
            // Le lance-roquettes se porte plus haut, le minigun plus bas.
            let lift = match held {
                Held::Rocket => 0.18,
                Held::Minigun => -0.22,
                _ => 0.0,
            };
            let aim = aim + lift;
            arm_ru = shoulder_r * Mat4::from_rotation_y(0.25) * fwd(1.05 + aim - a.recoil * 0.12);
            arm_rl = arm_ru * tr(0.0, -UPPER_ARM, 0.0) * fwd(0.45);
            arm_lu = shoulder_l * Mat4::from_rotation_y(-0.62) * fwd(1.22 + aim - a.recoil * 0.08);
            arm_ll = arm_lu * tr(0.0, -UPPER_ARM, 0.0) * fwd(0.25);
            item = arm_rl * tr(0.0, -HAND, 0.03) * Mat4::from_rotation_x(FRAC_PI_2) * tr(0.0, 0.0, -0.07 * a.recoil);
            item_l = arm_ll;
        }
        Held::Pickaxe => {
            // Coup de pioche : on arme au-dessus de l'épaule, puis on frappe.
            let q = 1.0 - a.swing;
            let rest = 0.55 - amp * 0.4 * s;
            let angle = if a.swing <= 0.0 {
                rest
            } else if q < 0.3 {
                rest + (2.7 - rest) * ease(q / 0.3)
            } else {
                2.7 + (0.25 - 2.7) * ease((q - 0.3) / 0.35) + (rest - 0.25) * ease((q - 0.65) / 0.35)
            };
            arm_ru = shoulder_r * Mat4::from_rotation_y(0.15) * fwd(angle + aim * 0.5);
            arm_rl = arm_ru * tr(0.0, -UPPER_ARM, 0.0) * fwd(0.55);
            (arm_lu, arm_ll) = swing_arm(shoulder_l, s);
            item = arm_rl * tr(0.0, -HAND, 0.0);
            item_l = arm_ll;
        }
        Held::Bandage | Held::Medkit | Held::MiniPotion | Held::BigPotion => {
            // Objet de soin : tenu d'une main devant soi.
            arm_ru = shoulder_r * Mat4::from_rotation_y(0.35) * fwd(0.85 + aim * 0.5);
            arm_rl = arm_ru * tr(0.0, -UPPER_ARM, 0.0) * fwd(0.75);
            (arm_lu, arm_ll) = swing_arm(shoulder_l, s);
            item = arm_rl * tr(0.0, -HAND, 0.03);
            item_l = arm_ll;
        }
        Held::Blueprint => {
            arm_ru = shoulder_r * Mat4::from_rotation_y(0.2) * fwd(0.75 + aim * 0.6);
            arm_rl = arm_ru * tr(0.0, -UPPER_ARM, 0.0) * fwd(0.85);
            arm_lu = shoulder_l * Mat4::from_rotation_y(-0.3) * fwd(0.65 + aim * 0.6);
            arm_ll = arm_lu * tr(0.0, -UPPER_ARM, 0.0) * fwd(0.85);
            item = arm_rl * tr(0.0, -HAND, 0.02) * Mat4::from_rotation_x(FRAC_PI_2 * 0.6);
            item_l = arm_ll * tr(0.0, -HAND - 0.02, 0.04) * Mat4::from_rotation_x(FRAC_PI_2 * 0.75);
        }
    }
    [hips, chest, head, arm_lu, arm_ll, arm_ru, arm_rl, leg_lu, leg_ll, leg_ru, leg_rl, item, item_l]
}

fn is_gun(held: Held) -> bool {
    matches!(held, Held::Rifle | Held::Shotgun | Held::Smg | Held::Minigun | Held::Rocket | Held::Pistol | Held::Sniper)
}

/// Repère de visée : épaule droite, direction vers le point visé, gauche et haut.
fn aim_basis(pos: Vec3, yaw: f32, aim: Vec3) -> (Vec3, Vec3, Vec3, Vec3) {
    let shoulder = pos + Mat4::from_rotation_y(yaw).transform_vector3(vec3(-0.17, 1.42, 0.0));
    let to = aim - shoulder;
    let d = if to.length() > 1.0 { to.normalize() } else { vec3(yaw.sin(), 0.0, yaw.cos()) };
    let side = Vec3::Y.cross(d).normalize_or(Vec3::X);
    (shoulder, d, side, d.cross(side))
}

pub use shared::consts::{AIM_SIDE, AIM_UP};

/// Façon de viser d'une arme (clic droit), d'après les deux vidéos de référence.
pub struct AdsStyle {
    /// Distance de la caméra derrière le joueur.
    pub back: f32,
    /// Hauteur de la caméra au-dessus des yeux.
    pub lift: f32,
    /// Vrai : les viseurs de l'arme montent à la hauteur du réticule (Fortnite récent).
    /// Faux : caméra par-dessus l'épaule, l'arme reste dessous et pointe vers le
    /// réticule (Fortnite du Chapitre 1).
    #[allow(dead_code)]
    pub sights: bool,
}

pub fn ads_style(weapon: u8) -> AdsStyle {
    use shared::consts::{MINIGUN, ROCKET, SHOTGUN};
    match weapon {
        // Fusil à pompe, minigun, lance-roquettes : par-dessus l'épaule.
        SHOTGUN | MINIGUN | ROCKET => AdsStyle { back: 1.70, lift: 0.28, sights: false },
        // Fusil d'assaut, mitraillette, pistolet (et sniper hors lunette) : aux viseurs.
        _ => AdsStyle { back: 0.95, lift: 0.0, sights: true },
    }
}

/// Repère de l'arme à feu : crosse à l'épaule droite, et ligne de visée de l'arme tournée
/// vers le point que vise le réticule (le haut du corps suit la visée, comme une pose
/// d'« aim offset »). L'arme ne s'abaisse qu'en plein sprint.
/// `view_yaw` : direction du regard (la caméra), qui peut différer de celle du buste.
fn gun_frame(pos: Vec3, yaw: f32, view_yaw: f32, held: Held, a: &Anim, aim: Vec3) -> Mat4 {
    let (shoulder, d, side, up) = aim_basis(pos, yaw, aim);
    // Place de la poignée par rapport à l'épaule (gauche, haut, avant) : abaissée, puis levée.
    let (rest, raised) = match held {
        Held::Pistol => (vec3(0.0, -0.22, 0.34), vec3(0.0, 0.06, 0.46)),
        Held::Minigun => (vec3(-0.06, -0.42, 0.12), vec3(-0.05, -0.40, 0.14)),
        Held::Rocket => (vec3(-0.02, 0.05, 0.02), vec3(0.0, 0.07, 0.02)),
        _ => (vec3(-0.04, -0.24, 0.22), vec3(-0.05, -0.02, 0.24)),
    };
    let amp = (a.speed / 6.0).min(1.2) * (1.0 - a.air);
    let bob = (a.phase * 2.0).sin() * 0.012 * amp;
    let at = |o: Vec3| shoulder + side * o.x + up * (o.y + bob) + d * (o.z - 0.06 * a.recoil);
    // Hors visée : comme avant. En visée : bras tendus, l'arme part vers l'avant, un peu
    // sous la ligne du regard, entre la tête et le réticule (mesuré sur Fortnite).
    let ads = match held {
        Held::Pistol => vec3(0.0, -0.06, 0.52),
        Held::Minigun | Held::Rocket => raised,
        _ => vec3(-0.03, -0.15, 0.31),
    };
    let _ = ads;
    let mut grip = at(rest.lerp(raised, ease(a.aim)));
    // La ligne de visée (au-dessus de la poignée) passe par le point visé.
    let sight = grip + up * sight_height(held);
    let to = aim - sight;
    let mut z = if to.length() > 1.5 { to.normalize() } else { d };
    // En visée (mesuré image par image sur Fortnite) : le haut des viseurs de l'arme est
    // exactement à la hauteur du réticule, à gauche de celui-ci, et la ligne de mire est
    // tournée vers lui : elle croise l'axe du réticule à un peu plus d'un mètre devant le
    // joueur. On construit donc la ligne de mire dans le plan horizontal du regard.
    let k = ease(a.shoulder);
    if k > 0.0 && matches!(held, Held::Rifle | Held::Smg | Held::Pistol | Held::Sniper) {
        let right = vec3(-view_yaw.cos(), 0.0, view_yaw.sin());
        let through = pos + Vec3::Y * shared::consts::EYE + right * AIM_SIDE;
        let look = (aim - through).normalize_or(d);
        let cross = through + look * 1.30;
        let rear = through - right * 0.26 + look * 0.05;
        let z2 = (cross - rear).normalize_or(look);
        let y2 = z2.cross(Vec3::Y.cross(z2).normalize_or(side));
        let reach = if held == Held::Pistol { 0.32 } else { 0.10 };
        let grip2 = rear - y2 * sight_height(held) + z2 * (reach - 0.06 * a.recoil);
        grip = grip.lerp(grip2, k);
        z = z.lerp(z2, k).normalize_or(z2);
    }
    let x = Vec3::Y.cross(z).normalize_or(side);
    let y = z.cross(x);
    Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), grip.extend(1.0)) * Mat4::from_rotation_x(-0.05 * a.recoil)
}

/// Repère de la pioche : le coup part au-dessus de l'épaule et s'abat sur le point visé.
fn pick_frame(pos: Vec3, yaw: f32, a: &Anim, aim: Vec3) -> Mat4 {
    let (shoulder, d, side, up) = aim_basis(pos, yaw, aim);
    // (angle du manche au-dessus de la ligne de visée, main vers l'avant, main vers le haut)
    let rest = vec3(1.15, 0.28, -0.30);
    let wind = vec3(2.35, 0.10, 0.06);
    let hit = vec3(-0.12, 0.48, -0.14);
    let q = 1.0 - a.swing;
    let mut cur = if a.swing <= 0.0 {
        rest
    } else if q < 0.3 {
        rest.lerp(wind, ease(q / 0.3))
    } else if q < 0.62 {
        wind.lerp(hit, ease((q - 0.3) / 0.32))
    } else {
        hit.lerp(rest, ease((q - 0.62) / 0.38))
    };
    let amp = (a.speed / 6.0).min(1.2) * (1.0 - a.air);
    cur.x += 0.10 * a.phase.sin() * amp;
    let (s, c) = cur.x.sin_cos();
    let handle = d * c + up * s;
    let lead = up * c - d * s;
    let hand = shoulder + d * cur.y + up * cur.z;
    // Demi-tour autour du manche : le tranchant de la hache passe devant, la pointe derrière.
    Mat4::from_cols((-side).extend(0.0), (-lead).extend(0.0), handle.extend(0.0), hand.extend(1.0))
}

/// Bouche du canon dans le repère de l'arme.
fn muzzle_offset(held: Held) -> Vec3 {
    match held {
        Held::Rifle => vec3(0.0, 0.147, 0.64),
        Held::Shotgun => vec3(0.0, 0.087, 0.73),
        Held::Smg => vec3(0.0, 0.141, 0.47),
        Held::Minigun => vec3(0.0, -0.064, 1.03),
        Held::Rocket => vec3(0.0, 0.143, 0.77),
        Held::Pistol => vec3(0.0, 0.102, 0.29),
        Held::Sniper => vec3(0.0, 0.11, 1.04),
        _ => vec3(0.0, 0.0, 0.3),
    }
}

/// Hauteur, au-dessus de la poignée, de la ligne de visée de chaque arme (sommet du guidon).
fn sight_height(held: Held) -> f32 {
    match held {
        Held::Rifle => 0.247,
        Held::Shotgun => 0.129,
        Held::Smg => 0.239,
        Held::Minigun => 0.133,
        Held::Rocket => 0.36,
        Held::Pistol => 0.153,
        Held::Sniper => 0.20,
        _ => 0.15,
    }
}

/// Position réelle de la bouche du canon d'un joueur qui vise `aim`.
pub fn muzzle(pos: Vec3, yaw: f32, held: Held, a: &Anim, aim: Vec3) -> Vec3 {
    gun_frame(pos, yaw, yaw, held, a, aim).transform_point3(muzzle_offset(held))
}

/// Tous les modèles animés, dans l'ordre : le corps, puis chaque objet tenu.
pub fn skin_meshes() -> SkinMeshes {
    let m = model();
    let lists: [&Vec<Part>; 14] = [
        &m.body, &m.pickaxe, &m.rifle, &m.shotgun, &m.smg, &m.minigun, &m.rocket, &m.pistol, &m.sniper, &m.bandage, &m.medkit, &m.mini, &m.big, &m.blueprint,
    ];
    let mut verts = Vec::new();
    let mut ranges = Vec::new();
    for parts in lists {
        let first = verts.len() as u32;
        for part in parts {
            let (col, tone) = match part.tone {
                Tone::Fixed(c) => (c, 0.0),
                Tone::Main => ([0.0; 3], 1.0),
                Tone::MainDark => ([0.0; 3], 2.0),
            };
            for (p, n) in &part.verts {
                verts.push(SkinVertex { pos: p.to_array(), nrm: n.to_array(), col, bone: part.bone as usize as f32, tone });
            }
        }
        ranges.push((first, verts.len() as u32 - first));
    }
    SkinMeshes { verts, ranges }
}

/// Ajoute les matrices d'un personnage et renvoie l'indice de la première.
pub fn pose_bones(out: &mut Vec<Mat4>, pos: Vec3, yaw: f32, pitch: f32, held: Held, anim: &Anim) -> i32 {
    let base = out.len() as i32;
    out.extend_from_slice(&pose(pos, yaw, pitch, held, anim));
    base
}

/// Matrices du plan et du crayon (mode construction), pour les anciens maillages.
pub fn blueprint_bones(out: &mut Vec<Mat4>, item: Mat4, item_l: Mat4) -> i32 {
    let base = out.len() as i32 - Bone::Item as i32;
    out.push(item);
    out.push(item_l);
    base
}

// ------------------------------------------------------------ personnages texturés

/// Squelette d'un personnage texturé, avec ses animations de marche et de course.
pub struct Rig {
    parent: Vec<i32>,
    pre: Vec<Mat4>,
    rest: Vec<(Vec3, Quat, Vec3)>,
    /// Rotation au repos, doigts repliés pour tenir un objet.
    held_r: Vec<Quat>,
    inv_bind: Vec<Mat4>,
    /// Marche, course : une pose par image (boucle).
    clips: [Vec<Vec<(Vec3, Quat)>>; 2],
    /// Os des bras : posés par le programme, pas par les animations.
    arm_chain: Vec<bool>,
    /// [gauche, droite] × [bras, avant-bras, main].
    arms: [[usize; 3]; 2],
    under_hand: [Vec<usize>; 2],
    hand_rest: [Mat3; 2],
    /// [gauche, droite] × [cuisse, tibia, pied], et les os sous chaque pied.
    legs: [[usize; 3]; 2],
    under_foot: [Vec<usize>; 2],
    /// Épaule droite au repos, dans l'espace du modèle : repère du mouvement de l'objet tenu.
    shoulder_rest: Vec3,
    spine: Vec<usize>,
    head: usize,
    scale: f32,
}

fn rot_of(m: Mat4) -> Mat3 {
    let r = Mat3::from_mat4(m);
    Mat3::from_cols(r.x_axis.normalize_or_zero(), r.y_axis.normalize_or_zero(), r.z_axis.normalize_or_zero())
}

impl Rig {
    pub fn new(m: &ModelFile, height: f32) -> Rig {
        let n = m.joints.len();
        let find = |name: &str| m.joints.iter().position(|j| j.name == name);
        let parent: Vec<i32> = m.joints.iter().map(|j| j.parent).collect();
        let pre: Vec<Mat4> = m.joints.iter().map(|j| Mat4::from_cols_array(&j.pre)).collect();
        let rest: Vec<(Vec3, Quat, Vec3)> = m.joints.iter().map(|j| (Vec3::from(j.t), Quat::from_array(j.r).normalize(), Vec3::from(j.s))).collect();
        let mut global = vec![Mat4::IDENTITY; n];
        for j in 0..n {
            let local = pre[j] * Mat4::from_scale_rotation_translation(rest[j].2, rest[j].1, rest[j].0);
            global[j] = if parent[j] >= 0 { global[parent[j] as usize] * local } else { local };
        }
        let under = |j: usize, root: usize| {
            let mut cur = j as i32;
            while cur >= 0 {
                if cur as usize == root {
                    return true;
                }
                cur = parent[cur as usize];
            }
            false
        };
        let mut arm_chain = vec![false; n];
        let mut arms = [[0usize; 3]; 2];
        let mut under_hand = [Vec::new(), Vec::new()];
        let mut hand_rest = [Mat3::IDENTITY; 2];
        for (side, suffix) in ["L", "R"].iter().enumerate() {
            let get = |name: &str| find(&format!("{name}.{suffix}")).unwrap_or(0);
            arms[side] = [get("upper_arm"), get("forearm"), get("hand")];
            let shoulder = find(&format!("shoulder.{suffix}")).unwrap_or(arms[side][0]);
            for j in 0..n {
                if under(j, shoulder) {
                    arm_chain[j] = true;
                }
                if j != arms[side][2] && under(j, arms[side][2]) {
                    under_hand[side].push(j);
                }
            }
            hand_rest[side] = rot_of(global[arms[side][2]]);
        }
        let mut legs = [[0usize; 3]; 2];
        let mut under_foot = [Vec::new(), Vec::new()];
        for (side, suffix) in ["L", "R"].iter().enumerate() {
            let get = |name: &str| find(&format!("{name}.{suffix}")).unwrap_or(0);
            legs[side] = [get("thigh"), get("shin"), get("foot")];
            under_foot[side] = (0..n).filter(|j| *j != legs[side][2] && under(*j, legs[side][2])).collect();
        }
        // Doigts repliés autour de l'objet tenu : rotation vers la paume.
        let mut held_r: Vec<Quat> = rest.iter().map(|r| r.1).collect();
        for (j, joint) in m.joints.iter().enumerate() {
            let name = joint.name.as_str();
            let thumb = name.starts_with("thumb");
            if !(name.starts_with("f_") || thumb) || name.ends_with("_end") {
                continue;
            }
            let axis = if name.contains(".L") { Vec3::NEG_Z } else { Vec3::Z };
            let angle = if thumb {
                0.25
            } else if name.contains(".01") {
                0.9
            } else if name.contains(".02") {
                1.1
            } else {
                0.7
            };
            let g = Quat::from_mat3(&rot_of(global[j]));
            held_r[j] = (rest[j].1 * (g.inverse() * Quat::from_axis_angle(axis, angle) * g)).normalize();
        }
        let clip = |name: &str| {
            m.clips
                .iter()
                .find(|c| c.name == name)
                .map(|c| {
                    let mut frames: Vec<Vec<(Vec3, Quat)>> = c.frames.iter().map(|f| f.iter().map(|k| (Vec3::from(k.t), Quat::from_array(k.r).normalize())).collect()).collect();
                    // La dernière pose répète la première.
                    if frames.len() > 2 {
                        frames.pop();
                    }
                    frames
                })
                .unwrap_or_default()
        };
        let spine = ["spine.001", "spine.002", "spine.003"].iter().filter_map(|s| find(s)).collect();
        Rig {
            parent,
            pre,
            rest,
            held_r,
            inv_bind: m.joints.iter().map(|j| Mat4::from_cols_array(&j.inv_bind)).collect(),
            clips: [clip("Walking"), clip("Running")],
            arm_chain,
            arms,
            under_hand,
            hand_rest,
            legs,
            under_foot,
            shoulder_rest: global[arms[1][0]].w_axis.truncate(),
            spine,
            head: find("spine.005").or(find("spine.004")).unwrap_or(0),
            scale: 1.80 / height.max(0.1),
        }
    }

    fn sample(&self, clip: usize, j: usize, u: f32) -> (Vec3, Quat) {
        let frames = &self.clips[clip];
        if frames.is_empty() {
            return (self.rest[j].0, self.rest[j].1);
        }
        let f = u.rem_euclid(1.0) * frames.len() as f32;
        let i0 = (f as usize).min(frames.len() - 1);
        let i1 = (i0 + 1) % frames.len();
        let k = f - i0 as f32;
        let (a, b) = (frames[i0][j], frames[i1][j]);
        (a.0.lerp(b.0, k), nlerp(a.1, b.1, k))
    }
}

/// Cinématique inverse à deux os (cuisse-tibia-pied) : l'extrémité va sur la cible, le
/// genou plie du côté de `pole`.
fn solve_limb(g: &mut [Mat4], local: &[Mat4], chain: [usize; 3], target: Vec3, pole: Vec3) {
    let [up, fore, end] = chain;
    let a0 = g[up].w_axis.truncate();
    let b0 = g[fore].w_axis.truncate();
    let c0 = g[end].w_axis.truncate();
    let (l1, l2) = ((b0 - a0).length(), (c0 - b0).length());
    let to = target - a0;
    let d = to.length().clamp((l1 - l2).abs() + 0.01, l1 + l2 - 0.003);
    let nrm = to.normalize_or(Vec3::NEG_Y);
    let x = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d);
    let h = (l1 * l1 - x * x).max(0.0).sqrt();
    let pole = (pole - nrm * pole.dot(nrm)).normalize_or_zero();
    let knee = a0 + nrm * x + pole * h;
    let tip = a0 + nrm * d;
    let aim = |m: Mat4, from: Vec3, to: Vec3, at: Vec3| {
        let q = Quat::from_rotation_arc(from.normalize_or(Vec3::Y), to.normalize_or(Vec3::Y));
        Mat4::from_translation(at) * Mat4::from_quat(q) * Mat4::from_mat3(Mat3::from_mat4(m))
    };
    g[up] = aim(g[up], b0 - a0, knee - a0, a0);
    let f1 = g[up] * local[fore];
    let c1 = (f1 * local[end]).w_axis.truncate();
    g[fore] = aim(f1, c1 - f1.w_axis.truncate(), tip - knee, knee);
    g[end] = g[fore] * local[end];
}

fn nlerp(a: Quat, b: Quat, k: f32) -> Quat {
    let b = if a.dot(b) < 0.0 { -b } else { b };
    (a * (1.0 - k) + b * k).normalize()
}

/// Résultat de la pose : premier os du personnage, et repères des objets tenus.
pub struct Posed {
    pub base: i32,
    pub item: Mat4,
    pub item_l: Mat4,
}

/// Point d'appui de la main gauche sur une arme à deux mains, dans le repère de l'arme.
fn foregrip(held: Held) -> Option<Vec3> {
    Some(match held {
        Held::Rifle => vec3(0.0, 0.045, 0.355),
        Held::Shotgun => vec3(0.0, -0.01, 0.43),
        Held::Smg => vec3(0.0, 0.07, 0.28),
        Held::Minigun => vec3(0.0, -0.20, 0.52),
        Held::Rocket => vec3(0.0, -0.02, 0.40),
        Held::Sniper => vec3(0.0, 0.03, 0.50),
        Held::Pistol => vec3(0.035, -0.03, -0.01),
        _ => return None,
    })
}

/// Pose un personnage texturé : jambes et buste suivent les animations de marche et de
/// course, les bras vont chercher l'objet tenu (dont la place est celle de l'ancien pantin).
pub fn pose_rig(out: &mut Vec<Mat4>, rig: &Rig, pos: Vec3, yaw: f32, pitch: f32, held: Held, a: &Anim, aim: Vec3) -> Posed {
    let view_yaw = yaw;
    let old = pose(pos, yaw, pitch, held, a);
    let (mut item, item_l) = (old[Bone::Item as usize], old[Bone::ItemL as usize]);
    let gun = is_gun(held);
    // Posture de tir à la troisième personne : le personnage se tourne vers le point que
    // vise le réticule, épaule gauche en avant (bassin un peu, buste davantage), et la tête
    // revient regarder ce point. L'arme, épaulée, pointe alors vers le réticule.
    let to = aim - pos;
    let mut off = if to.x.hypot(to.z) > 0.8 { to.x.atan2(to.z) - yaw } else { 0.0 };
    off = (off + PI).rem_euclid(2.0 * PI) - PI;
    // Seulement en visée : hors visée, le personnage reste de dos comme avant.
    let k_ads = ease(a.shoulder);
    let aim_yaw = yaw + off.clamp(-0.40, 0.40) * k_ads;
    let stance = if gun { 0.42 * k_ads } else { 0.0 };
    // Pas de côté : le bassin part vers la direction de marche, le buste revient vers la visée.
    let side_step = a.strafe * (a.speed / 1.5).clamp(0.0, 1.0) * (1.0 - a.air) * (1.0 - a.swim);
    let hip_turn = stance * 0.45 + side_step;
    let chest_turn = stance - hip_turn;
    // Tourner à droite, c'est diminuer le lacet.
    let body_yaw = aim_yaw - hip_turn;
    let chest_yaw = body_yaw - chest_turn;
    let yaw = body_yaw;
    // Postures basses : l'objet tenu descend avec le corps.
    let free = a.swim.max(a.dive).max(a.glide).max(a.climb);
    let low = 0.36 * a.crouch + 0.58 * a.slide + 0.16 * a.land * (1.0 - a.crouch);
    let held_pos = pos;
    if gun {
        item = gun_frame(held_pos, chest_yaw, view_yaw, held, a, aim);
    } else if held == Held::Pickaxe {
        item = pick_frame(held_pos, chest_yaw, a, aim);
    } else if matches!(held, Held::Bandage | Held::Medkit | Held::MiniPotion | Held::BigPotion) {
        // Objet de soin : tenu droit, face au joueur.
        let at = item.w_axis.truncate();
        item = Mat4::from_translation(at + Vec3::Y * 0.03) * Mat4::from_rotation_y(yaw + 0.5);
    }
    let n = rig.parent.len();
    let root = Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw) * Mat4::from_scale(Vec3::splat(rig.scale));
    let inv_root = root.inverse();

    let ground = 1.0 - a.air;
    let moving = (a.speed / 1.2).clamp(0.0, 1.0) * ground;
    let run = ease((a.speed - 2.0) / 2.5);
    let mut u = a.phase / (2.0 * PI);
    if a.back < 0.0 {
        u = 1.0 - u;
    }
    let mut local = vec![Mat4::IDENTITY; n];
    for j in 0..n {
        let (rt, rr, rs) = rig.rest[j];
        let (t, r) = if rig.arm_chain[j] {
            (rt, rig.held_r[j])
        } else {
            let (wt, wr) = rig.sample(0, j, u);
            let (ct, cr) = rig.sample(1, j, u);
            let (mt, mr) = (wt.lerp(ct, run), nlerp(wr, cr, run));
            let (t, r) = (rt.lerp(mt, moving), nlerp(rr, mr, moving));
            if a.air > 0.01 {
                // En l'air : une foulée de course figée.
                let (at, ar) = rig.sample(1, j, 0.30);
                (t.lerp(at, a.air), nlerp(r, ar, a.air))
            } else {
                (t, r)
            }
        };
        local[j] = rig.pre[j] * Mat4::from_scale_rotation_translation(rs, r, t);
    }
    // Repères dans l'espace du modèle ; le buste et la tête suivent la visée.
    let mut g = vec![Mat4::IDENTITY; n];
    for j in 0..n {
        g[j] = if rig.parent[j] >= 0 { g[rig.parent[j] as usize] * local[j] } else { local[j] };
        let bend = if rig.spine.contains(&j) {
            -pitch * 0.3 / rig.spine.len().max(1) as f32
        } else if j == rig.head {
            -pitch * 0.4
        } else {
            0.0
        };
        // Torsion du buste vers la droite, répartie sur la colonne ; la tête la compense.
        let twist = if rig.spine.contains(&j) {
            -chest_turn / rig.spine.len().max(1) as f32
        } else if j == rig.head {
            stance * 0.9
        } else {
            0.0
        };
        if bend != 0.0 || twist != 0.0 {
            let p = g[j].w_axis.truncate();
            g[j] = Mat4::from_translation(p) * Mat4::from_rotation_y(twist) * Mat4::from_rotation_x(bend) * Mat4::from_translation(-p) * g[j];
        }
    }

    // Postures : tout le corps bascule et descend autour du bassin, puis les jambes sont
    // replacées par cinématique inverse (mètres → unités du modèle : `mu`).
    let mu = 1.0 / rig.scale;
    let hips = (g[rig.legs[0][0]].w_axis.truncate() + g[rig.legs[1][0]].w_axis.truncate()) * 0.5;
    let feet0 = [g[rig.legs[0][2]].w_axis.truncate(), g[rig.legs[1][2]].w_axis.truncate()];
    let shoulders0 = [g[rig.arms[0][0]].w_axis.truncate(), g[rig.arms[1][0]].w_axis.truncate()];
    let jump = a.air * (1.0 - a.dive) * (1.0 - a.glide) * (1.0 - a.swim) * (1.0 - a.climb);
    let rising = (a.vy / 7.0 * 0.5 + 0.5).clamp(0.0, 1.0);
    let sprint = ease((a.speed - 6.5) / 2.0) * (1.0 - a.air) * (1.0 - a.crouch);
    let lean = 0.30 * a.crouch - 0.78 * a.slide + 1.28 * a.swim + 1.22 * a.dive + 0.16 * a.glide + 0.17 * sprint
        + jump * (0.10 * rising - 0.06 * (1.0 - rising))
        + a.climb * (0.55 * (a.climb_t * PI).sin());
    let roll = a.swim * 0.14 * a.t.mul_add(3.2, 0.0).sin() + a.dive * 0.05 * (a.t * 1.7).sin();
    let lift = -low + 0.10 * a.swim;
    let body = Mat4::from_translation(vec3(0.0, lift * mu, 0.0)) * Mat4::from_translation(hips) * Mat4::from_rotation_x(lean) * Mat4::from_rotation_z(roll) * Mat4::from_translation(-hips);
    let posture = a.crouch + a.slide + a.swim + a.dive + a.glide + a.climb + jump + a.land + sprint;
    if posture > 0.005 {
        for m in g.iter_mut() {
            *m = body * *m;
        }
        // La tête se redresse quand le corps est à plat ventre.
        let up = 0.95 * a.swim + 0.85 * a.dive - 0.45 * a.slide;
        if up.abs() > 0.01 {
            let p = g[rig.head].w_axis.truncate();
            let axis = body.transform_vector3(Vec3::X).normalize_or(Vec3::X);
            let fix = Mat4::from_translation(p) * Mat4::from_axis_angle(axis, -up) * Mat4::from_translation(-p);
            for j in 0..n {
                let mut cur = j as i32;
                while cur >= 0 && cur as usize != rig.head {
                    cur = rig.parent[cur as usize];
                }
                if cur >= 0 {
                    g[j] = fix * g[j];
                }
            }
        }
        // Pieds : au sol pour les postures basses, relatifs au bassin pour les postures en l'air.
        let swing = (a.t * 6.5).sin();
        let kick = (a.t * 9.0).sin();
        for side in 0..2 {
            let sx = if side == 0 { 1.0 } else { -1.0 };
            let lead = side == 0;
            let hang = |x: f32, y: f32, z: f32| body.transform_point3(hips + vec3(sx * x, y, z) * mu);
            let mut t = g[rig.legs[side][2]].w_axis.truncate();
            // Accroupi et réception : les pieds restent où la marche les pose.
            t = t.lerp(feet0[side], (a.crouch + a.land * (1.0 - a.crouch)).min(1.0));
            // Glissade : une jambe tendue devant, l'autre repliée.
            let slide = if lead { vec3(0.10, 0.10, 0.92) } else { vec3(-0.15, 0.07, 0.38) };
            t = t.lerp(slide * mu, a.slide);
            // Saut : un genou monte à l'impulsion, les jambes se détendent en retombant.
            let up = if lead { hang(0.11, -0.52, 0.26) } else { hang(0.11, -0.74, -0.14) };
            let down = if lead { hang(0.13, -0.80, 0.14) } else { hang(0.13, -0.82, -0.06) };
            t = t.lerp(down.lerp(up, rising), jump);
            // Chute libre : jambes écartées et repliées. Planeur : jambes pendantes.
            t = t.lerp(hang(0.30, -0.58, -0.34 + 0.03 * swing), a.dive);
            t = t.lerp(hang(0.12, -0.82, if lead { 0.16 } else { 0.04 } + 0.03 * swing), a.glide);
            // Nage : battements alternés.
            t = t.lerp(hang(0.12, -0.84, 0.20 * kick * sx), a.swim);
            // Escalade : jambes pendantes, puis un genou passe le rebord.
            let over = ease((a.climb_t - 0.45) / 0.35);
            let knee = if lead { hang(0.13, -0.42, 0.34) } else { hang(0.12, -0.84, -0.04) };
            t = t.lerp(hang(0.12, -0.86, 0.06).lerp(knee, over), a.climb);
            solve_limb(&mut g, &local, rig.legs[side], t, vec3(sx * 0.12, 0.0, 1.0));
            for &j in &rig.under_foot[side] {
                g[j] = g[rig.parent[j] as usize] * local[j];
            }
        }
    }
    // L'objet tenu vit avec le corps : il suit le déplacement de l'épaule animée (foulée,
    // respiration, accroupi, réception…), se balance au rythme des pas, respire à l'arrêt
    // et traîne un peu derrière le regard quand on tourne. En visée, tout est atténuée
    // pour que la ligne de mire reste sur le réticule.
    if gun || held == Held::Pickaxe {
        // En visée, l'arme ne flotte plus du tout : la ligne de mire reste sur le réticule.
        let steady = 1.0 - ease(a.shoulder);
        let moved = root.transform_vector3(g[rig.arms[1][0]].w_axis.truncate() - rig.shoulder_rest);
        let stride = (a.speed / 6.0).min(1.3) * (1.0 - a.air) * (1.0 - a.slide);
        let (sp, cp) = a.phase.sin_cos();
        let breath = (a.t * 1.7).sin();
        let idle = 1.0 - (a.speed / 1.5).min(1.0);
        let fwd_w = vec3(chest_yaw.sin(), 0.0, chest_yaw.cos());
        let side_w = Vec3::Y.cross(fwd_w);
        // Déplacement : l'épaule, plus le balancier des bras à la course.
        let pump = if gun { 0.030 } else { 0.085 };
        let shift = moved * steady
            + Vec3::Y * ((2.0 * a.phase).sin() * 0.022 * stride + breath * 0.006 * idle) * steady
            + fwd_w * (sp * pump * stride) * steady
            + side_w * (cp * 0.018 * stride) * steady;
        // Rotation : roulis et lacet au rythme des pas, retard sur le regard, souffle.
        let roll = cp * if gun { 0.05 } else { 0.10 } * stride + a.lag.0 * 0.35;
        let yaw_r = sp * if gun { 0.035 } else { 0.07 } * stride + a.lag.0;
        let pitch_r = (2.0 * a.phase).cos() * if gun { 0.025 } else { 0.07 } * stride + a.lag.1 + breath * 0.012 * idle - 0.10 * a.land;
        let at = item.w_axis.truncate();
        let turn = Mat4::from_axis_angle(Vec3::Y, yaw_r * steady) * Mat4::from_axis_angle(side_w, -pitch_r * steady) * Mat4::from_axis_angle(fwd_w, roll * steady);
        item = Mat4::from_translation(at + shift) * turn * Mat4::from_translation(-at) * item;
    }
    // En plein sprint, l'arme à feu est rangée et les bras balancent.
    let stow = if gun { (1.0 - ease(a.aim)) * (1.0 - a.air) } else { 0.0 };
    // Sans objet en main : nage, chute libre, planeur, escalade, sprint.
    if free > 0.5 || stow > 0.5 {
        item = Mat4::from_translation(pos) * Mat4::from_scale(Vec3::ZERO);
    }

    // Cibles des mains, dans l'espace du modèle.
    let to_model = |m: Mat4| inv_root * m;
    let dir = |m: Mat4, v: Vec3| m.transform_vector3(v).normalize_or_zero();
    let item_m = to_model(item);
    let (ix, iy, iz) = (dir(item_m, Vec3::X), dir(item_m, Vec3::Y), dir(item_m, Vec3::Z));
    let fore_r = to_model(old[Bone::ArmRL as usize]);
    let fore_l = to_model(old[Bone::ArmLL as usize]);
    // (poignet, direction des doigts, normale de la paume) ; sans orientation : la main suit l'avant-bras.
    let mut targets: [(Vec3, Option<(Vec3, Vec3)>); 2] = [(fore_l.transform_point3(vec3(0.0, -HAND + 0.06, 0.0)), None), (Vec3::ZERO, None)];
    let grip = item_m.w_axis.truncate();
    if gun {
        targets[1] = (grip - iz * 0.07 - ix * 0.015, Some((iz, ix)));
        if let Some(f) = foregrip(held) {
            let p = item_m.transform_point3(f);
            targets[0] = if held == Held::Pistol {
                (p - iz * 0.07, Some((iz, -ix)))
            } else if held == Held::Minigun {
                (p + ix * 0.07, Some(((-ix).normalize(), -iz)))
            } else {
                let f = (-ix + iz * 0.35).normalize();
                (p - f * 0.07 - iy * 0.03, Some((f, iy)))
            };
        }
    } else {
        // Les doigts prolongent le bras, de l'épaule vers l'objet.
        let f = (grip - g[rig.arms[1][0]].w_axis.truncate()).normalize_or(dir(fore_r, Vec3::NEG_Y));
        let palm = match held {
            Held::Pickaxe => iz.cross(f).normalize_or_zero(),
            // Paume vers le haut et l'avant, sous l'objet.
            _ => (dir(fore_r, Vec3::Z) + Vec3::Y * 0.8).normalize_or_zero(),
        };
        targets[1] = (grip - f * 0.07, Some((f, palm)));
    }

    if free > 0.5 || stow > 0.5 {
        let stroke = a.t * 5.0;
        for side in 0..2 {
            let sx = if side == 0 { 1.0 } else { -1.0 };
            let ph = stroke + if side == 0 { 0.0 } else { PI };
            let reach = |x: f32, y: f32, z: f32| body.transform_point3(shoulders0[side] + vec3(sx * x, y, z) * mu);
            // Nage : grands moulinets alternés. Chute libre : bras écartés. Planeur : mains
            // sur la barre. Escalade : mains sur le rebord, puis on pousse dessus.
            let swim = reach(0.10, 0.30 + 0.30 * ph.cos(), 0.12 + 0.26 * ph.sin());
            let dive = reach(0.55, 0.08, 0.22);
            let glide = reach(0.26, 0.56, 0.10);
            let push = ease((a.climb_t - 0.45) / 0.35);
            let climb = reach(0.10, 0.52, 0.34).lerp(reach(0.16, -0.30, 0.26), push);
            // Sprint : coudes pliés, les bras balancent à l'opposé des jambes.
            let beat = 0.5 + 0.5 * (a.phase + if side == 0 { PI } else { 0.0 }).sin();
            let pump = reach(0.10, -0.42, -0.20).lerp(reach(0.02, -0.16, 0.34), beat);
            let weights = [(a.swim, swim), (a.dive, dive), (a.glide, glide), (a.climb, climb), (stow, pump)];
            let total: f32 = weights.iter().map(|w| w.0).sum::<f32>().max(1e-3);
            let t = weights.iter().fold(Vec3::ZERO, |acc, (w, p)| acc + *p * (*w / total));
            targets[side] = (t, None);
        }
    }
    for side in 0..2 {
        let [up, fore, hand] = rig.arms[side];
        let (target, orient) = targets[side];
        let a0 = g[up].w_axis.truncate();
        let b0 = g[fore].w_axis.truncate();
        let c0 = g[hand].w_axis.truncate();
        let (l1, l2) = ((b0 - a0).length(), (c0 - b0).length());
        let to = target - a0;
        let d = to.length().clamp((l1 - l2).abs() + 0.01, l1 + l2 - 0.005);
        let nrm = to.normalize_or_zero();
        let x = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d);
        let h = (l1 * l1 - x * x).max(0.0).sqrt();
        // Le coude part vers le bas, l'extérieur et l'arrière.
        let pole = vec3(if side == 0 { 0.55 } else { -0.55 }, -1.0, -0.35);
        let pole = (pole - nrm * pole.dot(nrm)).normalize_or_zero();
        let elbow = a0 + nrm * x + pole * h;
        let wrist = a0 + nrm * d;
        let aim = |m: Mat4, from: Vec3, to: Vec3, at: Vec3| {
            let q = Quat::from_rotation_arc(from.normalize_or_zero(), to.normalize_or_zero());
            Mat4::from_translation(at) * Mat4::from_quat(q) * Mat4::from_mat3(Mat3::from_mat4(m))
        };
        g[up] = aim(g[up], b0 - a0, elbow - a0, a0);
        let f1 = g[up] * local[fore];
        let c1 = (f1 * local[hand]).w_axis.truncate();
        g[fore] = aim(f1, c1 - f1.w_axis.truncate(), wrist - elbow, elbow);
        g[hand] = g[fore] * local[hand];
        if let Some((f, p)) = orient {
            // Base de la main au repos (bras tendus sur les côtés) et base voulue.
            let p = (p - f * p.dot(f)).normalize_or_zero();
            let (rest_f, sign) = if side == 0 { (Vec3::X, -1.0) } else { (Vec3::NEG_X, 1.0) };
            let rest_b = Mat3::from_cols(rest_f, Vec3::NEG_Y, Vec3::Z);
            let want_b = Mat3::from_cols(f, p, f.cross(p) * sign);
            let r = want_b * rest_b.transpose() * rig.hand_rest[side];
            g[hand] = Mat4::from_translation(g[hand].w_axis.truncate()) * Mat4::from_mat3(r);
        }
        for &j in &rig.under_hand[side] {
            g[j] = g[rig.parent[j] as usize] * local[j];
        }
    }

    let base = out.len() as i32;
    out.extend((0..n).map(|j| root * g[j] * rig.inv_bind[j]));
    Posed { base, item, item_l }
}

pub fn player_tint(id: u8) -> [f32; 3] {
    PLAYER_COLORS[id as usize % 8]
}
