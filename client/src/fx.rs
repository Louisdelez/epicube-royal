//! Effets visuels : débris, étincelles, fumée, éclairs de tir.

use crate::mesh::{push_billboard, push_obox, Vertex, MAT_TOON};
use glam::{vec3, Vec3};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Petit cube soumis à la gravité.
    Chunk,
    /// Point lumineux qui rétrécit.
    Spark,
    /// Nuage qui grossit et s'efface.
    Puff,
    /// Braise qui monte en zigzaguant au-dessus d'un feu.
    Ember,
    /// Fumée d'un feu : monte lentement, s'élargit, s'efface.
    Smoke,
}

struct Particle {
    kind: Kind,
    pos: Vec3,
    vel: Vec3,
    life: f32,
    max: f32,
    size: f32,
    col: [f32; 3],
    spin: f32,
}

#[derive(Default)]
pub struct Fx {
    parts: Vec<Particle>,
    seed: u32,
}

impl Fx {
    fn rand(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    fn rand_dir(&mut self) -> Vec3 {
        vec3(self.rand() * 2.0 - 1.0, self.rand() * 2.0 - 1.0, self.rand() * 2.0 - 1.0)
    }

    /// Pièce détruite ou joueur éliminé : éclats de couleur.
    pub fn burst(&mut self, center: Vec3, spread: Vec3, col: [f32; 3], count: usize) {
        for _ in 0..count {
            let d = self.rand_dir();
            let k = 0.75 + 0.5 * self.rand();
            let life = 0.6 + 0.6 * self.rand();
            let (size, spin) = (0.07 + 0.11 * self.rand(), self.rand() * 6.0);
            let lift = 2.5 + 3.0 * self.rand();
            self.parts.push(Particle {
                kind: Kind::Chunk,
                pos: center + d * spread,
                vel: d * 3.5 + Vec3::Y * lift,
                life,
                max: life,
                size,
                col: [col[0] * k, col[1] * k, col[2] * k],
                spin,
            });
        }
        self.puff(center, 1.2, [1.0, 1.0, 1.0]);
    }

    pub fn puff(&mut self, pos: Vec3, size: f32, col: [f32; 3]) {
        for _ in 0..4 {
            let d = self.rand_dir();
            self.parts.push(Particle { kind: Kind::Puff, pos: pos + d * size * 0.3, vel: d * 0.8 + Vec3::Y * 0.6, life: 0.45, max: 0.45, size: size * 0.35, col, spin: 0.0 });
        }
    }

    /// Impact de balle : étincelles et petit nuage.
    pub fn impact(&mut self, pos: Vec3) {
        for _ in 0..5 {
            let d = self.rand_dir();
            let life = 0.18 + 0.15 * self.rand();
            self.parts.push(Particle { kind: Kind::Spark, pos, vel: d * 5.0 + Vec3::Y * 2.0, life, max: life, size: 0.05, col: [1.0, 0.85, 0.4], spin: 0.0 });
        }
        self.parts.push(Particle { kind: Kind::Puff, pos, vel: Vec3::Y * 0.5, life: 0.3, max: 0.3, size: 0.16, col: [0.95, 0.93, 0.88], spin: 0.0 });
    }

    /// Explosion de roquette : boule de feu, étincelles, fumée et éclats.
    pub fn explosion(&mut self, pos: Vec3) {
        for (size, col) in [(1.6, [1.0, 0.95, 0.7]), (1.2, [1.0, 0.65, 0.2]), (0.9, [1.0, 0.4, 0.1])] {
            self.parts.push(Particle { kind: Kind::Spark, pos, vel: Vec3::ZERO, life: 0.16, max: 0.16, size, col, spin: 0.0 });
        }
        for _ in 0..26 {
            let d = self.rand_dir();
            let life = 0.3 + 0.4 * self.rand();
            self.parts.push(Particle { kind: Kind::Spark, pos, vel: d * 14.0 + Vec3::Y * 4.0, life, max: life, size: 0.10, col: [1.0, 0.7, 0.25], spin: 0.0 });
        }
        for _ in 0..12 {
            let d = self.rand_dir();
            self.parts.push(Particle { kind: Kind::Puff, pos: pos + d * 1.2, vel: d * 3.0 + Vec3::Y * 1.5, life: 0.9, max: 0.9, size: 0.9, col: [0.35, 0.34, 0.36], spin: 0.0 });
        }
        self.burst(pos, Vec3::splat(0.6), [0.25, 0.24, 0.26], 14);
    }

    /// Traînée de fumée derrière une roquette.
    pub fn smoke(&mut self, pos: Vec3) {
        self.parts.push(Particle { kind: Kind::Puff, pos, vel: Vec3::Y * 0.4, life: 0.5, max: 0.5, size: 0.14, col: [0.85, 0.85, 0.88], spin: 0.0 });
        self.parts.push(Particle { kind: Kind::Spark, pos, vel: Vec3::ZERO, life: 0.06, max: 0.06, size: 0.16, col: [1.0, 0.7, 0.25], spin: 0.0 });
    }

    /// Flamme à la bouche du canon : large halo orangé, cœur clair.
    pub fn muzzle_flash(&mut self, pos: Vec3) {
        self.parts.push(Particle { kind: Kind::Spark, pos, vel: Vec3::ZERO, life: 0.07, max: 0.07, size: 0.46, col: [1.0, 0.55, 0.14], spin: 0.0 });
        self.parts.push(Particle { kind: Kind::Spark, pos, vel: Vec3::ZERO, life: 0.06, max: 0.06, size: 0.26, col: [1.0, 0.82, 0.40], spin: 0.0 });
        self.parts.push(Particle { kind: Kind::Spark, pos, vel: Vec3::ZERO, life: 0.05, max: 0.05, size: 0.12, col: [1.0, 1.0, 0.92], spin: 0.0 });
    }

    /// Feu de camp allumé : braises qui s'envolent et fumée, au rythme du temps écoulé.
    pub fn fire(&mut self, pos: Vec3, dt: f32) {
        if self.rand() < 16.0 * dt {
            let d = self.rand_dir();
            let r: [f32; 5] = std::array::from_fn(|_| self.rand());
            let life = 0.9 + 1.2 * r[0];
            let col = if r[1] < 0.5 { [1.9, 0.95, 0.25] } else { [1.8, 0.55, 0.12] };
            self.parts.push(Particle { kind: Kind::Ember, pos: pos + vec3(d.x * 0.22, 0.25 + 0.3 * r[2], d.z * 0.22), vel: vec3(d.x * 0.5, 1.5 + 1.4 * r[3], d.z * 0.5), life, max: life, size: 0.022 + 0.022 * r[4], col, spin: r[1] * 6.3 });
        }
        if self.rand() < 5.0 * dt {
            let d = self.rand_dir();
            let r: [f32; 4] = std::array::from_fn(|_| self.rand());
            let life = 2.2 + 1.2 * r[0];
            let g = 0.20 + 0.14 * r[1];
            self.parts.push(Particle { kind: Kind::Smoke, pos: pos + vec3(d.x * 0.15, 1.0, d.z * 0.15), vel: vec3(0.25 + d.x * 0.2, 1.1 + 0.4 * r[2], d.z * 0.2), life, max: life, size: 0.20 + 0.10 * r[3], col: [g, g, g * 1.05], spin: 0.0 });
        }
    }

    /// Panache de vapeur d'une tour de refroidissement.
    pub fn steam(&mut self, pos: Vec3, dt: f32) {
        if self.rand() < 4.0 * dt {
            let d = self.rand_dir();
            let r: [f32; 3] = std::array::from_fn(|_| self.rand());
            let life = 5.0 + 3.0 * r[0];
            self.parts.push(Particle { kind: Kind::Smoke, pos: pos + vec3(d.x * 3.5, 0.0, d.z * 3.5), vel: vec3(1.2 + d.x * 0.4, 2.6 + 1.0 * r[1], d.z * 0.4), life, max: life, size: 2.6 + 1.4 * r[2], col: [0.96, 0.96, 0.97], spin: 0.0 });
        }
    }

    /// Douille éjectée sur le côté, qui retombe et rebondit.
    pub fn casing(&mut self, pos: Vec3, side: Vec3) {
        let k = 0.8 + 0.5 * self.rand();
        let vel = side * 2.2 * k + Vec3::Y * (2.4 + self.rand()) + self.rand_dir() * 0.4;
        self.parts.push(Particle { kind: Kind::Chunk, pos, vel, life: 0.9, max: 0.9, size: 0.028, col: [0.86, 0.68, 0.24], spin: 0.0 });
    }

    pub fn update(&mut self, dt: f32) {
        for p in &mut self.parts {
            p.life -= dt;
            p.pos += p.vel * dt;
            match p.kind {
                Kind::Chunk => {
                    p.vel.y -= 16.0 * dt;
                    if p.pos.y < p.size {
                        p.pos.y = p.size;
                        p.vel = vec3(p.vel.x * 0.5, -p.vel.y * 0.35, p.vel.z * 0.5);
                    }
                }
                Kind::Spark => p.vel.y -= 9.0 * dt,
                Kind::Puff => p.vel *= (-3.0 * dt).exp(),
                Kind::Ember => {
                    // Portée par l'air chaud, ballottée de côté.
                    let a = p.spin + p.life * 9.0;
                    p.vel += vec3(a.cos(), 0.0, a.sin()) * 2.2 * dt;
                    p.vel.y *= (-0.5 * dt).exp();
                }
                Kind::Smoke => {
                    p.vel.x *= (-0.4 * dt).exp();
                    p.vel.z *= (-0.4 * dt).exp();
                }
            }
        }
        self.parts.retain(|p| p.life > 0.0);
    }

    /// `solid` reçoit les débris (éclairés), `blend` les effets transparents.
    pub fn mesh(&self, solid: &mut Vec<Vertex>, blend: &mut Vec<Vertex>, cam_right: Vec3, cam_up: Vec3) {
        for p in &self.parts {
            let k = (p.life / p.max).clamp(0.0, 1.0);
            match p.kind {
                Kind::Chunk => {
                    let a = p.spin + p.life * 7.0;
                    let (s, c) = a.sin_cos();
                    let axes = [vec3(c, 0.0, s), Vec3::Y, vec3(-s, 0.0, c)];
                    let size = p.size * k.sqrt();
                    push_obox(solid, p.pos, Vec3::splat(size), axes, [p.col[0], p.col[1], p.col[2], 1.0], MAT_TOON);
                }
                Kind::Spark => push_billboard(blend, p.pos, cam_right, cam_up, p.size * (0.4 + 0.6 * k), [p.col[0], p.col[1], p.col[2], 1.0]),
                Kind::Puff => push_billboard(blend, p.pos, cam_right, cam_up, p.size * (2.0 - k), [p.col[0], p.col[1], p.col[2], 0.55 * k]),
                Kind::Ember => push_billboard(blend, p.pos, cam_right, cam_up, p.size * (0.3 + 0.7 * k), [p.col[0], p.col[1], p.col[2], k.sqrt()]),
                Kind::Smoke => push_billboard(blend, p.pos, cam_right, cam_up, p.size * (1.0 + 2.6 * (1.0 - k)), [p.col[0], p.col[1], p.col[2], 0.34 * k * (1.0 - k) * 4.0 * 0.6]),
            }
        }
    }
}
