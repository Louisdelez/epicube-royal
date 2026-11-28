//! Décor de l'île du Battle Royale : arbres, rochers, véhicules, mobilier, et les
//! bâtiments (murs à fenêtres, planchers, toits à deux pentes), tous cassables.
//! Les matières (herbe, brique, tuiles, écorce…) sont dessinées par le shader.

use crate::mesh::{push_box, push_log, push_obox, vtx, Vertex, MAT_TOON, MAT_UNLIT};
use glam::{vec3, Vec3};
use shared::consts::{CELL, LEVEL, WALL_T};
use shared::props::{Prop, PropKind};
use shared::world::{plane_rects, wall_triangle, Piece, Slot, ROOF};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub const MAT_TERRAIN: f32 = 14.0;
pub const MAT_SIDING: f32 = 15.0;
pub const MAT_BRICKS: f32 = 16.0;
pub const MAT_TILES: f32 = 17.0;
pub const MAT_TIN: f32 = 18.0;
pub const MAT_PLASTER: f32 = 19.0;
pub const MAT_BARK: f32 = 20.0;
pub const MAT_LEAVES: f32 = 21.0;
pub const MAT_STONE: f32 = 22.0;
pub const MAT_BOARDS: f32 = 23.0;
pub const MAT_LOGS: f32 = 24.0;

/// Nombre pseudo-aléatoire entre 0 et 1, fixe pour une graine et un rang donnés.
fn rnd(seed: u32, k: u32) -> f32 {
    let mut h = seed ^ k.wrapping_mul(0x9E37_79B9);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) & 0xffff) as f32 / 65535.0
}

fn rgba(c: [f32; 3], k: f32) -> [f32; 4] {
    [c[0] * k, c[1] * k, c[2] * k, 1.0]
}

/// Triangle dont la face visible est du côté de ses normales, quel que soit l'ordre donné.
fn tri(v: &mut Vec<Vertex>, p: [Vec3; 3], n: [Vec3; 3], col: [f32; 4], mat: f32) {
    let flip = (p[1] - p[0]).cross(p[2] - p[0]).dot(n[0] + n[1] + n[2]) < 0.0;
    for i in if flip { [0, 2, 1] } else { [0, 1, 2] } {
        v.push(vtx(p[i], n[i], col, mat));
    }
}

fn quad(v: &mut Vec<Vertex>, p: [Vec3; 4], n: Vec3, col: [f32; 4], mat: f32) {
    tri(v, [p[0], p[1], p[2]], [n; 3], col, mat);
    tri(v, [p[0], p[2], p[3]], [n; 3], col, mat);
}

/// Sommet de végétation : `sway` (souplesse au vent) et `phase` passent par `extra`.
fn leafy(p: Vec3, n: Vec3, col: [f32; 4], mat: f32, sway: f32, phase: f32) -> Vertex {
    Vertex { extra: [sway, phase], ..vtx(p, n, col, mat) }
}

/// Triangle de végétation, face visible du côté des normales.
fn tri_sway(v: &mut Vec<Vertex>, p: [Vec3; 3], n: [Vec3; 3], col: [[f32; 4]; 3], mat: f32, sway: [f32; 3], phase: f32) {
    let flip = (p[1] - p[0]).cross(p[2] - p[0]).dot(n[0] + n[1] + n[2]) < 0.0;
    for i in if flip { [0, 2, 1] } else { [0, 1, 2] } {
        v.push(leafy(p[i], n[i], col[i], mat, sway[i], phase));
    }
}

/// Masse arrondie et irrégulière (feuillage, rocher) : une sphère grossière déformée.
/// Le feuillage est plus clair en haut qu'en bas et ondule au vent ; la pierre est taillée
/// à facettes nettes.
fn blob(v: &mut Vec<Vertex>, c: Vec3, r: Vec3, col: [f32; 4], mat: f32, seed: u32, segs: usize, rings: usize, rough: f32) {
    let leaves = mat == MAT_LEAVES;
    let stone = mat == MAT_STONE;
    let phase = rnd(seed, 977) * TAU;
    let point = |i: usize, j: usize| -> (Vec3, Vec3, [f32; 4], f32) {
        let (phi, th) = (j as f32 / rings as f32 * PI, (i % segs) as f32 / segs as f32 * TAU);
        let d = vec3(phi.sin() * th.cos(), phi.cos(), phi.sin() * th.sin());
        let pole = j == 0 || j == rings;
        let k = 1.0 + (rnd(seed, if pole { j as u32 * 131 } else { (i % segs) as u32 + j as u32 * 31 }) - 0.5) * rough;
        // Dégradé : dessus éclairé, dessous dans l'ombre de la masse.
        let up = d.y * 0.5 + 0.5;
        let g = if leaves { 0.62 + 0.52 * up } else { 0.80 + 0.26 * up };
        (c + d * r * k, (d / r).normalize_or(Vec3::Y), [col[0] * g, col[1] * g, col[2] * g, if leaves { 2.0 } else { 1.0 }], if leaves { 0.45 + 0.55 * up } else { 0.0 })
    };
    let face = |v: &mut Vec<Vertex>, a: (Vec3, Vec3, [f32; 4], f32), b: (Vec3, Vec3, [f32; 4], f32), d: (Vec3, Vec3, [f32; 4], f32)| {
        if stone {
            // Facette plate : une seule normale, tournée vers l'extérieur.
            let mut n = (b.0 - a.0).cross(d.0 - a.0).normalize_or(a.1);
            if n.dot(a.1 + b.1 + d.1) < 0.0 {
                n = -n;
            }
            tri_sway(v, [a.0, b.0, d.0], [n; 3], [a.2, b.2, d.2], mat, [0.0; 3], 0.0);
        } else {
            tri_sway(v, [a.0, b.0, d.0], [a.1, b.1, d.1], [a.2, b.2, d.2], mat, [a.3, b.3, d.3], phase);
        }
    };
    for j in 0..rings {
        for i in 0..segs {
            let (a, b, c2, d) = (point(i, j), point(i + 1, j), point(i + 1, j + 1), point(i, j + 1));
            if j > 0 {
                face(v, a, b, c2);
            }
            if j + 1 < rings {
                face(v, a, c2, d);
            }
        }
    }
}

/// Étage de sapin : un cône au bord dentelé (une pointe sur deux retombe), sombre à la base
/// et clair vers la pointe, qui ondule au vent.
fn cone(v: &mut Vec<Vertex>, base: Vec3, r: f32, h: f32, col: [f32; 4], mat: f32, sides: usize, turn: f32) {
    let tip = base + Vec3::Y * h;
    let leaves = mat == MAT_LEAVES;
    let phase = turn * 3.0;
    let ring = |i: usize| {
        let t = turn + i as f32 / sides as f32 * TAU;
        let jag = if leaves && i % 2 == 1 { (0.74, -0.22 * h) } else { (1.0, 0.0) };
        base + vec3(t.cos(), 0.0, t.sin()) * r * jag.0 + Vec3::Y * jag.1
    };
    let al = if leaves { 2.0 } else { 1.0 };
    let (dark, light) = ([col[0] * 0.72, col[1] * 0.72, col[2] * 0.72, al], [col[0] * 1.16, col[1] * 1.16, col[2] * 1.16, al]);
    // Les pointes qui retombent sont dans l'ombre, les autres accrochent la lumière.
    let edge = |i: usize| if leaves && i % 2 == 1 { [col[0] * 0.58, col[1] * 0.58, col[2] * 0.58, al] } else { [col[0] * 0.92, col[1] * 0.92, col[2] * 0.92, al] };
    let sway = if leaves { [0.55, 0.55, 0.9] } else { [0.0; 3] };
    for i in 0..sides {
        let (p0, p1) = (ring(i), ring(i + 1));
        let (d0, d1) = ((p0 - base).normalize_or(Vec3::X), (p1 - base).normalize_or(Vec3::X));
        let (n0, n1) = ((d0 * h + Vec3::Y * r).normalize(), (d1 * h + Vec3::Y * r).normalize());
        tri_sway(v, [p0, p1, tip], [n0, n1, (n0 + n1).normalize()], if leaves { [edge(i), edge(i + 1), light] } else { [dark, dark, light] }, mat, sway, phase);
    }
    // Dessous, visible quand on passe sous l'arbre.
    let under = [col[0] * 0.50, col[1] * 0.50, col[2] * 0.50, al];
    for i in 0..sides {
        tri_sway(v, [ring(i), ring(i + 1), base + Vec3::Y * h * 0.25], [Vec3::NEG_Y; 3], [under; 3], mat, [sway[0], sway[0], 0.3 * sway[0]], phase);
    }
}

/// Branche ou tronc : cylindre à sept pans dont le rayon passe de `ra` à `rb`.
fn limb(v: &mut Vec<Vertex>, a: Vec3, b: Vec3, ra: f32, rb: f32, col: [f32; 4], mat: f32) {
    let axis = (b - a).normalize_or_zero();
    if axis == Vec3::ZERO {
        return;
    }
    // Les deux bouts dépassent un peu : deux tronçons qui se suivent ne laissent pas de jour.
    let (a, b) = (a - axis * ra * 0.2, b + axis * rb * 0.4);
    let helper = if axis.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let p1 = axis.cross(helper).normalize();
    let p2 = axis.cross(p1);
    let dir = |i: usize| {
        let t = i as f32 / 7.0 * TAU;
        p1 * t.cos() + p2 * t.sin()
    };
    for i in 0..7 {
        let (d0, d1) = (dir(i), dir(i + 1));
        tri(v, [a + d0 * ra, a + d1 * ra, b + d1 * rb], [d0, d1, d1], col, mat);
        tri(v, [a + d0 * ra, b + d1 * rb, b + d0 * rb], [d0, d1, d0], col, mat);
    }
}

/// Rameaux qui dépassent d'une masse de feuillage : deux feuilles en V, visibles des deux
/// côtés, pour que la silhouette de l'arbre soit découpée et non lisse.
fn sprigs(v: &mut Vec<Vertex>, c: Vec3, r: Vec3, col: [f32; 4], seed: u32, n: u32, size: f32) {
    let phase = rnd(seed, 977) * TAU;
    let (dark, light) = ([col[0] * 0.78, col[1] * 0.78, col[2] * 0.78, 2.0], [col[0] * 1.28, col[1] * 1.28, col[2] * 1.12, 2.0]);
    for k in 0..n {
        let (a, e) = (rnd(seed, 500 + k) * TAU, rnd(seed, 520 + k) * 1.5 - 0.35);
        let d = vec3(e.cos() * a.cos(), e.sin(), e.cos() * a.sin());
        let root = c + d * r * 0.84;
        let out = (d - Vec3::Y * 0.25).normalize_or(d);
        let side = out.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = side.cross(out);
        let l = size * (0.8 + 0.5 * rnd(seed, 540 + k));
        for sgn in [-1.0f32, 1.0] {
            let w = (side * sgn * 0.6 + up * 0.35).normalize();
            let pts = [root, root + out * l * 0.5 + w * l * 0.42, root + out * l * 1.15 + w * l * 0.12, root + out * l * 0.5 - w * l * 0.10];
            let cols = [dark, col, light, col];
            let sway = [0.6, 0.85, 1.0, 0.85];
            for order in [[0usize, 1, 2], [0, 2, 3], [0, 2, 1], [0, 3, 2]] {
                for i in order {
                    v.push(leafy(pts[i], d, [cols[i][0], cols[i][1], cols[i][2], 2.0], MAT_LEAVES, sway[i], phase));
                }
            }
        }
    }
}

/// Bloc de pierre taillé : une boule à facettes rendue anguleuse, bosselée, puis rabotée par
/// des plans, ce qui donne de grandes faces plates et des arêtes franches. `level` : finesse
/// (0 = caillou de 20 faces, 2 = gros bloc de 320 faces). Chaque sommet porte sa distance
/// aux arêtes vives (extra et alpha, décalée de 1) : le shader y dessine l'usure claire.
fn chunk(v: &mut Vec<Vertex>, c: Vec3, r: Vec3, col: [f32; 3], seed: u32, level: u8, ground: f32) {
    let t = 1.618_034f32;
    let mut pts: Vec<Vec3> = [(-1.0, t, 0.0), (1.0, t, 0.0), (-1.0, -t, 0.0), (1.0, -t, 0.0), (0.0, -1.0, t), (0.0, 1.0, t), (0.0, -1.0, -t), (0.0, 1.0, -t), (t, 0.0, -1.0), (t, 0.0, 1.0), (-t, 0.0, -1.0), (-t, 0.0, 1.0)]
        .iter()
        .map(|p| vec3(p.0, p.1, p.2).normalize())
        .collect();
    let mut faces: Vec<[usize; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    for _ in 0..level {
        let mut mids: std::collections::HashMap<(usize, usize), usize> = std::collections::HashMap::new();
        let mut next = Vec::with_capacity(faces.len() * 4);
        for f in &faces {
            let mut m = [0usize; 3];
            for i in 0..3 {
                let (a, b) = (f[i].min(f[(i + 1) % 3]), f[i].max(f[(i + 1) % 3]));
                m[i] = *mids.entry((a, b)).or_insert_with(|| {
                    pts.push((pts[a] + pts[b]).normalize());
                    pts.len() - 1
                });
            }
            next.extend([[f[0], m[0], m[2]], [f[1], m[1], m[0]], [f[2], m[2], m[1]], [m[0], m[1], m[2]]]);
        }
        faces = next;
    }
    // Plans de coupe : six autour, trois en biais vers le haut, un dessus et deux au hasard.
    // Ils se recoupent tous : le bloc n'a plus que de grandes faces plates.
    let cuts: Vec<(Vec3, f32)> = (0..if level == 0 { 7u32 } else { 12 })
        .map(|k| {
            let j = rnd(seed, 600 + k);
            let (a, y, lim) = match k {
                0 => (j * TAU, 3.0, 0.80 + 0.14 * rnd(seed, 620)),
                1..=6 => ((k as f32 + 0.7 * j) * 1.047, rnd(seed, 610 + k) * 0.55 - 0.12, 0.66 + 0.22 * rnd(seed, 620 + k)),
                7..=9 => ((k as f32 + j) * 2.094, 0.75 + 0.6 * rnd(seed, 610 + k), 0.70 + 0.16 * rnd(seed, 620 + k)),
                _ => (j * TAU, rnd(seed, 610 + k) * 1.4 - 0.3, 0.72 + 0.14 * rnd(seed, 620 + k)),
            };
            (vec3(a.cos(), y, a.sin()).normalize(), lim)
        })
        .collect();
    for p in pts.iter_mut() {
        let d = *p;
        let boxy = d / (d.x.powi(4) + d.y.powi(4) + d.z.powi(4)).powf(0.25);
        let mut q = d.lerp(boxy, 0.6) * 1.12;
        // Deux passes : un sommet ramené sur un plan peut en dépasser un autre.
        for _ in 0..2 {
            for (n, lim) in &cuts {
                let e = q.dot(*n) - lim;
                if e > 0.0 {
                    q -= *n * e;
                }
            }
        }
        let mut w = c + q * r * 1.15;
        w.y = w.y.max(ground - 0.3);
        *p = w;
    }
    let normal = |f: &[usize; 3]| (pts[f[1]] - pts[f[0]]).cross(pts[f[2]] - pts[f[0]]);
    let norms: Vec<Vec3> = faces.iter().map(|f| normal(f).normalize_or(Vec3::Y)).collect();
    let mut edges: std::collections::HashMap<(usize, usize), (usize, usize)> = std::collections::HashMap::new();
    for (k, f) in faces.iter().enumerate() {
        for i in 0..3 {
            let key = (f[i].min(f[(i + 1) % 3]), f[i].max(f[(i + 1) % 3]));
            edges.entry(key).and_modify(|e| e.1 = k).or_insert((k, usize::MAX));
        }
    }
    for (k, f) in faces.iter().enumerate() {
        let area2 = normal(f).length();
        if area2 < 1e-6 {
            continue;
        }
        let n = norms[k];
        // Distance de chaque sommet à l'arête d'en face, si elle est vive.
        let mut dist = [[9.0f32; 3]; 3];
        for i in 0..3 {
            let (a, b) = (f[(i + 1) % 3], f[(i + 2) % 3]);
            let e = edges[&(a.min(b), a.max(b))];
            let other = if e.0 == k { e.1 } else { e.0 };
            if other == usize::MAX || norms[other].dot(n) < 0.95 {
                let h = area2 / (pts[a] - pts[b]).length().max(1e-4);
                for (j, row) in dist.iter_mut().enumerate() {
                    row[i] = if j == i { h } else { 0.0 };
                }
            }
        }
        let top = n.y * 0.5 + 0.5;
        let k1 = (0.80 + 0.30 * top) * (0.96 + 0.08 * rnd(seed, 700u32.wrapping_add((n.x * 7.0 + n.z * 13.0 + n.y * 3.0) as i32 as u32)));
        let warm = [0.95 + 0.08 * top, 0.97 + 0.03 * top, 1.04 - 0.09 * top];
        for j in 0..3 {
            let p = pts[f[j]];
            // Pied du rocher assombri, comme enfoncé dans le sol.
            let low = ((p.y - ground) / (r.y * 0.6).max(0.05)).clamp(0.0, 1.0);
            let k2 = k1 * (0.76 + 0.24 * low * low * (3.0 - 2.0 * low));
            v.push(Vertex { extra: [1.0 + dist[j][0], 1.0 + dist[j][1]], ..vtx(p, n, [col[0] * warm[0] * k2, col[1] * warm[1] * k2, col[2] * warm[2] * k2, 1.0 + dist[j][2]], MAT_STONE) });
        }
    }
}

/// Disque fermant un cylindre.
fn cap(v: &mut Vec<Vertex>, c: Vec3, n: Vec3, r: f32, col: [f32; 4], mat: f32) {
    let helper = if n.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let (p1, p2) = (n.cross(helper).normalize(), n.cross(n.cross(helper).normalize()));
    for i in 0..6 {
        let (t0, t1) = (i as f32 / 6.0 * TAU, (i + 1) as f32 / 6.0 * TAU);
        tri(v, [c, c + (p1 * t0.cos() + p2 * t0.sin()) * r, c + (p1 * t1.cos() + p2 * t1.sin()) * r], [n; 3], col, mat);
    }
}

const CAR_PAINTS: [[f32; 3]; 6] = [[0.78, 0.16, 0.14], [0.16, 0.36, 0.72], [0.90, 0.88, 0.84], [0.95, 0.72, 0.12], [0.20, 0.52, 0.34], [0.24, 0.25, 0.28]];
const BOX_PAINTS: [[f32; 3]; 5] = [[0.70, 0.22, 0.16], [0.18, 0.42, 0.66], [0.22, 0.50, 0.36], [0.86, 0.60, 0.14], [0.52, 0.54, 0.58]];

/// Maillage d'un objet du décor. `far` : version très simplifiée pour le lointain
/// (les petits objets ne sont alors pas dessinés du tout). `fine` : version de près, avec
/// les rameaux de feuilles et le sous-bois.
pub fn prop_mesh(v: &mut Vec<Vertex>, p: &Prop, far: bool, fine: bool) {
    use PropKind::*;
    let (s, seed, o) = (p.size, p.seed, p.pos);
    // Repère de l'objet : `fwd` est sa longueur.
    let fwd = [Vec3::Z, Vec3::X, Vec3::NEG_Z, Vec3::NEG_X][p.turn as usize % 4];
    let side = if p.turn % 2 == 1 { Vec3::Z } else { Vec3::X } * if p.turn % 4 >= 2 { -1.0 } else { 1.0 };
    let axes = [side, Vec3::Y, fwd];
    let at = |x: f32, y: f32, z: f32| o + side * x + Vec3::Y * y + fwd * z;
    let tone = 0.88 + 0.24 * rnd(seed, 1);
    match p.kind {
        Pine => {
            let leaf = rgba([0.09 + 0.06 * rnd(seed, 2), 0.29 + 0.10 * rnd(seed, 3), 0.15], tone);
            if far {
                cone(v, o + Vec3::Y * 1.3 * s, 2.3 * s, 3.4 * s, leaf, MAT_LEAVES, 6, 0.0);
                cone(v, o + Vec3::Y * 3.6 * s, 1.5 * s, 3.8 * s, leaf, MAT_LEAVES, 6, 0.6);
                return;
            }
            let bark = rgba([0.36, 0.25, 0.15], tone);
            limb(v, o - Vec3::Y * 0.4, o + Vec3::Y * 0.9 * s, 0.52 * s, 0.30 * s, bark, MAT_BARK);
            limb(v, o + Vec3::Y * 0.9 * s, o + Vec3::Y * 6.4 * s, 0.30 * s, 0.08 * s, bark, MAT_BARK);
            // Moignons de branches mortes sous la ramure.
            for k in 0..4u32 {
                let a = rnd(seed, 60 + k) * TAU;
                let y = (0.6 + 0.30 * k as f32) * s;
                limb(v, o + Vec3::Y * y, o + vec3(a.cos() * 0.85 * s, y + 0.10 * s, a.sin() * 0.85 * s), 0.06 * s, 0.02 * s, bark, MAT_BARK);
            }
            if fine {
                undergrowth(v, o, seed, s);
            }
            // Sept étages de branches tombantes, serrés et de plus en plus clairs vers la cime.
            let sides = if fine { 12 } else { 6 };
            for k in 0..7u32 {
                let t = k as f32 / 6.0;
                let off = vec3(rnd(seed, 80 + k) - 0.5, 0.0, rnd(seed, 90 + k) - 0.5) * 0.22 * s * (1.0 - t);
                let r = (0.50 + 2.05 * (1.0 - t).powf(0.85)) * (0.92 + 0.16 * rnd(seed, 100 + k));
                let c = rgba([leaf[0], leaf[1], leaf[2]], 0.80 + 0.07 * k as f32);
                cone(v, o + off + Vec3::Y * (1.15 + 4.85 * t) * s, r * s, (2.25 - 0.55 * t) * s, c, MAT_LEAVES, sides, rnd(seed, 10 + k) * TAU);
            }
        }
        Oak => {
            let leaf = rgba([0.20 + 0.14 * rnd(seed, 2), 0.44 + 0.10 * rnd(seed, 3), 0.14], tone);
            if far {
                blob(v, o + Vec3::Y * 4.8 * s, vec3(3.0, 1.9, 3.0) * s, leaf, MAT_LEAVES, seed, 6, 3, 0.25);
                blob(v, o + Vec3::Y * 6.2 * s, vec3(1.8, 1.3, 1.8) * s, rgba([leaf[0], leaf[1], leaf[2]], 1.1), MAT_LEAVES, seed + 9, 5, 3, 0.25);
                return;
            }
            let bark = rgba([0.34, 0.24, 0.15], tone);
            let spin = rnd(seed, 5) * TAU;
            // Tronc évasé au pied, qui penche et s'affine en deux tronçons.
            let lean = vec3(spin.cos(), 0.0, spin.sin()) * 0.30 * s;
            let (p0, p1, p2) = (o + Vec3::Y * 0.8 * s, o + Vec3::Y * 2.2 * s + lean * 0.35, o + Vec3::Y * 4.4 * s + lean);
            limb(v, o - Vec3::Y * 0.4, p0, 0.66 * s, 0.42 * s, bark, MAT_BARK);
            limb(v, p0, p1, 0.42 * s, 0.36 * s, bark, MAT_BARK);
            limb(v, p1, p2, 0.36 * s, 0.20 * s, bark, MAT_BARK);
            // Racines qui s'étalent au pied du tronc.
            for k in 0..if fine { 5u32 } else { 0 } {
                let a = spin + k as f32 * 1.257 + 0.3 * rnd(seed, 70 + k);
                limb(v, o + Vec3::Y * 0.6 * s, o + vec3(a.cos() * 1.15 * s, -0.25, a.sin() * 1.15 * s), 0.16 * s, 0.06 * s, bark, MAT_BARK);
            }
            if fine {
                undergrowth(v, o, seed, s);
                // Nœud du tronc.
                let a = spin + 2.0;
                blob(v, o + vec3(a.cos() * 0.36, 1.5, a.sin() * 0.36) * s, Vec3::splat(0.14 * s), bark, MAT_BARK, seed, 5, 3, 0.1);
            }
            // Ramure : une couronne basse de six masses, quatre au-dessus, une cime.
            let mut clumps: Vec<(Vec3, f32, f32)> = Vec::new();
            for k in 0..6u32 {
                let a = spin + k as f32 * 1.047 + 0.4 * rnd(seed, 20 + k);
                clumps.push((o + lean * 0.6 + vec3(a.cos() * 1.95, 4.1 + 0.7 * rnd(seed, 26 + k), a.sin() * 1.95) * s, (1.30 + 0.35 * rnd(seed, 30 + k)) * s, 0.80 + 0.14 * rnd(seed, 40 + k)));
            }
            for k in 0..4u32 {
                let a = spin + 0.5 + k as f32 * 1.571;
                clumps.push((o + lean + vec3(a.cos() * 1.0, 5.5 + 0.4 * rnd(seed, 46 + k), a.sin() * 1.0) * s, (1.40 + 0.3 * rnd(seed, 50 + k)) * s, 0.98 + 0.10 * rnd(seed, 54 + k)));
            }
            clumps.push((o + lean + Vec3::Y * 6.55 * s, 1.25 * s, 1.16));
            for (k, (c, r, shade)) in clumps.into_iter().enumerate() {
                let k = k as u32;
                // À distance moyenne : une masse sur deux, grossie pour garder le volume.
                if !fine && k % 2 == 1 {
                    continue;
                }
                let r = if fine { r } else { r * 1.28 };
                if k < 6 && (fine || k % 2 == 0) {
                    // Une branche porte chaque masse basse.
                    limb(v, p1.lerp(p2, 0.25 + 0.12 * k as f32), c - Vec3::Y * 0.45 * r, 0.15 * s, 0.06 * s, bark, MAT_BARK);
                }
                let (col, rad) = (rgba([leaf[0], leaf[1], leaf[2]], shade), vec3(r, r * 0.78, r));
                blob(v, c, rad, col, MAT_LEAVES, seed + k * 3, if fine { 8 } else { 5 }, if fine { 5 } else { 3 }, 0.36);
                if fine {
                    sprigs(v, c, rad, col, seed + k * 7, 6, 0.44 * s);
                }
            }
        }
        Birch => {
            let leaf = rgba([0.50 + 0.20 * rnd(seed, 2), 0.66, 0.20], tone);
            if far {
                blob(v, o + Vec3::Y * 5.0 * s, vec3(1.5, 1.9, 1.5) * s, leaf, MAT_LEAVES, seed, 5, 3, 0.2);
                return;
            }
            let white = [0.90, 0.89, 0.84, 1.0];
            let spin = rnd(seed, 5) * TAU;
            let lean = vec3(spin.cos(), 0.0, spin.sin()) * 0.22 * s;
            let top = o + Vec3::Y * 5.2 * s + lean;
            limb(v, o - Vec3::Y * 0.4, top, 0.20 * s, 0.07 * s, white, MAT_TOON);
            // Marques sombres de l'écorce.
            for k in 0..7u32 {
                let t = 0.06 + k as f32 * 0.11 + 0.04 * rnd(seed, 50 + k);
                let c = (o - Vec3::Y * 0.4).lerp(top, t);
                let rr = (0.20 - 0.13 * t) * s + 0.006;
                limb(v, c, c + Vec3::Y * 0.07, rr, rr, [0.16, 0.15, 0.15, 1.0], MAT_TOON);
            }
            // Feuillage léger, en grappes étagées autour du haut du tronc.
            for k in 0..5u32 {
                let a = spin + k as f32 * 2.4;
                let y = 3.6 + k as f32 * 0.52;
                let c = o + lean * (y / 5.2) + vec3(a.cos() * 0.75, y, a.sin() * 0.75) * s * (1.0 - 0.10 * k as f32) + Vec3::Y * 0.0;
                let r = (1.05 - 0.09 * k as f32) * s;
                let (col, rad) = (rgba([leaf[0], leaf[1], leaf[2]], 0.84 + 0.07 * k as f32 + 0.1 * rnd(seed, 40 + k)), vec3(r, r * 0.9, r));
                limb(v, (o - Vec3::Y * 0.4).lerp(top, 0.55 + 0.08 * k as f32), c, 0.05 * s, 0.02 * s, white, MAT_TOON);
                blob(v, c, rad, col, MAT_LEAVES, seed + k, if fine { 7 } else { 6 }, 4, 0.36);
                if fine {
                    sprigs(v, c, rad, col, seed + k * 7, 6, 0.36 * s);
                }
            }
        }
        Bush => {
            if far {
                return;
            }
            let leaf = rgba([0.16 + 0.12 * rnd(seed, 2), 0.42 + 0.12 * rnd(seed, 3), 0.15], tone);
            let spin = rnd(seed, 5) * TAU;
            if !fine {
                blob(v, o + Vec3::Y * 0.6 * s, vec3(1.05, 0.8, 1.05) * s, leaf, MAT_LEAVES, seed, 6, 4, 0.38);
                return;
            }
            // Un cœur et quatre masses autour, de tailles inégales.
            for k in 0..5u32 {
                let a = spin + k as f32 * 1.571;
                let (d, r) = if k == 4 { (0.0, 0.78 * s) } else { (0.55 * s, (0.45 + 0.25 * rnd(seed, 30 + k)) * s) };
                let c = o + vec3(a.cos() * d, r * 0.72 + if k == 4 { 0.18 * s } else { 0.0 }, a.sin() * d);
                let (col, rad) = (rgba([leaf[0], leaf[1], leaf[2]], 0.84 + 0.24 * rnd(seed, 40 + k)), vec3(r, r * 0.85, r));
                blob(v, c, rad, col, MAT_LEAVES, seed + k, 7, if fine { 5 } else { 4 }, 0.38);
                if fine {
                    sprigs(v, c, rad, col, seed + k * 7, 5, 0.26 * s);
                }
            }
            if fine {
                // Quelques tiges nues qui dépassent.
                for k in 0..3u32 {
                    let a = rnd(seed, 140 + k) * TAU;
                    limb(v, o, o + vec3(a.cos() * 0.75, 1.25 + 0.3 * rnd(seed, 150 + k), a.sin() * 0.75) * s, 0.03 * s, 0.01 * s, [0.30, 0.22, 0.14, 1.0], MAT_BARK);
                }
            }
            // Un buisson sur trois porte des baies ou des fleurs.
            if rnd(seed, 6) < 0.34 {
                let berry = [[0.86, 0.14, 0.16, 1.0], [0.98, 0.84, 0.25, 1.0], [0.96, 0.96, 0.98, 1.0], [0.62, 0.30, 0.78, 1.0]][(rnd(seed, 7) * 4.0) as usize % 4];
                for k in 0..12u32 {
                    let (a, e) = (rnd(seed, 120 + k) * TAU, 0.3 + 0.9 * rnd(seed, 130 + k));
                    let c = o + vec3(a.cos() * e.cos() * 0.95, 0.5 + e.sin() * 0.62, a.sin() * e.cos() * 0.95) * s;
                    push_box(v, c - Vec3::splat(0.045), c + Vec3::splat(0.045), berry, MAT_TOON);
                }
            }
        }
        Rock | Boulder => {
            let g = 0.58 + 0.10 * rnd(seed, 2);
            let col = [g * 1.06, g, g * 0.92];
            let big = p.kind == Boulder;
            if far && !big {
                return;
            }
            let gy = o.y;
            let (hx, hy, hz) = if big { (1.9, 1.5, 1.7) } else { (0.95, 0.72, 0.85) };
            let (hx, hz) = if p.turn % 2 == 1 { (hz, hx) } else { (hx, hz) };
            let level = if far { 0 } else if fine { 2 } else { 1 };
            chunk(v, o + Vec3::Y * hy * 0.55 * s, vec3(hx, hy, hz) * s, col, seed, level, gy);
            if far {
                return;
            }
            let a = rnd(seed, 5) * TAU;
            let tint = |k: f32| [col[0] * k, col[1] * k, col[2] * k];
            if big {
                // Une dalle appuyée contre le bloc, et un bloc posé dessus.
                chunk(v, o + vec3(a.cos() * 1.55, 0.35, a.sin() * 1.55) * s, vec3(1.15, 0.85, 0.95) * s, tint(0.94), seed + 7, fine as u8, gy);
                chunk(v, o + vec3(-a.sin() * 0.45, 1.72, a.cos() * 0.4) * s, vec3(1.0, 0.62, 0.88) * s, tint(1.06), seed + 11, fine as u8, gy);
                chunk(v, o + vec3(-a.cos() * 1.5, 0.25, -a.sin() * 1.3) * s, vec3(0.7, 0.55, 0.8) * s, tint(0.98), seed + 13, fine as u8, gy);
            } else {
                chunk(v, o + vec3(a.cos() * 0.8, 0.2, a.sin() * 0.8) * s, vec3(0.55, 0.42, 0.5) * s, tint(0.95), seed + 7, fine as u8, gy);
            }
            if !fine {
                return;
            }
            // Éboulis : quelques cailloux anguleux éparpillés au pied.
            let reach = if big { 2.7 } else { 1.5 } * s;
            for k in 0..if big { 7u32 } else { 4 } {
                let a = rnd(seed, 80 + k) * TAU;
                let d = reach * (0.75 + 0.5 * rnd(seed, 90 + k));
                let r = (0.13 + 0.17 * rnd(seed, 100 + k)) * s;
                chunk(v, o + vec3(a.cos() * d, r * 0.35, a.sin() * d), vec3(r * 1.25, r * 0.8, r), tint(0.9 + 0.25 * rnd(seed, 110 + k)), seed + 20 + k, 0, gy);
            }
            if fine && big {
                // Touffes d'herbe et fougères au pied du rocher.
                undergrowth(v, o + vec3(a.sin(), 0.0, -a.cos()) * 1.6 * s, seed + 3, s);
            }
        }
        Car => {
            let paint = CAR_PAINTS[(rnd(seed, 2) * 6.0) as usize % 6];
            if far {
                push_obox(v, at(0.0, 0.75, 0.0), vec3(0.92, 0.55, 2.1), axes, rgba(paint, 1.0), MAT_TOON);
                return;
            }
            push_obox(v, at(0.0, 0.64, 0.0), vec3(0.92, 0.34, 2.10), axes, rgba(paint, 1.0), MAT_TOON);
            push_obox(v, at(0.0, 1.20, -0.25), vec3(0.80, 0.25, 1.05), axes, rgba(paint, 0.92), MAT_TOON);
            let glass = [0.10, 0.15, 0.21, 1.0];
            push_obox(v, at(0.0, 1.19, -0.25), vec3(0.82, 0.17, 0.93), axes, glass, MAT_TOON);
            push_obox(v, at(0.0, 1.19, -0.25), vec3(0.70, 0.17, 1.07), axes, glass, MAT_TOON);
            for (x, z) in [(-1.0f32, -1.35f32), (1.0, -1.35), (-1.0, 1.35), (1.0, 1.35)] {
                let (a, b) = (at(0.62 * x, 0.36, z), at(0.97 * x, 0.36, z));
                push_log(v, a, b, 0.36, [0.07, 0.07, 0.08, 1.0], MAT_TOON);
                cap(v, b, side * x, 0.36, [0.07, 0.07, 0.08, 1.0], MAT_TOON);
                cap(v, b + side * x * 0.01, side * x, 0.18, [0.62, 0.64, 0.68, 1.0], MAT_TOON);
            }
            for z in [-1.0f32, 1.0] {
                push_obox(v, at(0.0, 0.44, 2.13 * z), vec3(0.95, 0.10, 0.06), axes, [0.55, 0.57, 0.60, 1.0], MAT_TOON);
                for x in [-0.62f32, 0.62] {
                    let lamp = if z > 0.0 { [1.0, 0.95, 0.70, 1.0] } else { [0.85, 0.10, 0.08, 1.0] };
                    push_obox(v, at(x, 0.74, 2.105 * z), vec3(0.17, 0.08, 0.02), axes, lamp, MAT_UNLIT);
                }
            }
        }
        Container => {
            let paint = BOX_PAINTS[(rnd(seed, 2) * 5.0) as usize % 5];
            push_obox(v, at(0.0, 1.30, 0.0), vec3(1.20, 1.28, 2.96), axes, rgba(paint, 1.0), MAT_TIN);
            if far {
                return;
            }
            let frame = rgba(paint, 0.62);
            for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                push_obox(v, at(1.19 * x, 1.30, 2.95 * z), vec3(0.07, 1.30, 0.07), axes, frame, MAT_TOON);
            }
            for y in [0.05f32, 2.56] {
                push_obox(v, at(0.0, y, 0.0), vec3(1.25, 0.06, 3.0), axes, frame, MAT_TOON);
            }
            // Barres de fermeture des portes.
            for x in [-0.45f32, 0.45] {
                push_obox(v, at(x, 1.30, 3.0), vec3(0.03, 1.10, 0.03), axes, [0.75, 0.76, 0.78, 1.0], MAT_TOON);
            }
        }
        Barrel => {
            if far {
                return;
            }
            let paint = BOX_PAINTS[(rnd(seed, 2) * 5.0) as usize % 5];
            push_log(v, o, o + Vec3::Y * 1.10, 0.38, rgba(paint, 1.0), MAT_TOON);
            cap(v, o + Vec3::Y * 1.10, Vec3::Y, 0.38, rgba(paint, 0.8), MAT_TOON);
            for y in [0.28f32, 0.80] {
                push_log(v, o + Vec3::Y * y, o + Vec3::Y * (y + 0.07), 0.405, rgba(paint, 0.55), MAT_TOON);
            }
        }
        Crate => {
            if far {
                return;
            }
            let wood = [0.74, 0.56, 0.33];
            push_obox(v, at(0.0, 0.60, 0.0), vec3(0.56, 0.58, 0.56), axes, rgba(wood, tone), MAT_BOARDS);
            let frame = rgba(wood, 0.62);
            for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                push_obox(v, at(0.55 * x, 0.60, 0.55 * z), vec3(0.06, 0.60, 0.06), axes, frame, MAT_TOON);
            }
            for y in [0.05f32, 1.15] {
                push_obox(v, at(0.0, y, 0.0), vec3(0.60, 0.05, 0.60), axes, frame, MAT_TOON);
            }
        }
        Hay => {
            if far {
                return;
            }
            let straw = rgba([0.86, 0.72, 0.34], tone);
            let (a, b) = (at(-0.72, 0.72, 0.0), at(0.72, 0.72, 0.0));
            push_log(v, a, b, 0.72, straw, MAT_BARK);
            cap(v, a, -side, 0.72, rgba([0.78, 0.64, 0.30], tone), MAT_TOON);
            cap(v, b, side, 0.72, rgba([0.78, 0.64, 0.30], tone), MAT_TOON);
        }
        Fence => {
            if far {
                return;
            }
            let wood = rgba([0.62, 0.47, 0.30], tone);
            for x in [-1.9f32, 0.0, 1.9] {
                push_obox(v, at(x, 0.55, 0.0), vec3(0.07, 0.62, 0.07), axes, wood, MAT_BOARDS);
            }
            for y in [0.45f32, 0.95] {
                push_obox(v, at(0.0, y, 0.0), vec3(2.0, 0.06, 0.035), axes, wood, MAT_BOARDS);
            }
        }
        Palm => {
            let frond = rgba([0.22 + 0.08 * rnd(seed, 2), 0.56, 0.20], tone);
            let lean = rnd(seed, 5) * TAU;
            let bend = vec3(lean.cos(), 0.0, lean.sin());
            // Tronc courbe, en quatre tronçons annelés.
            let at_h = |t: f32| o + Vec3::Y * (5.4 * s * t) + bend * (1.1 * s * t * t);
            let top = at_h(1.0);
            if far {
                blob(v, top, vec3(1.9, 0.9, 1.9) * s, frond, MAT_LEAVES, seed, 5, 3, 0.2);
                return;
            }
            let bark = rgba([0.60, 0.48, 0.32], tone);
            for k in 0..5 {
                let (a, b) = (at_h(k as f32 / 5.0 - 0.06), at_h((k + 1) as f32 / 5.0));
                push_log(v, a, b, (0.22 - 0.02 * k as f32) * s, rgba([0.60, 0.48, 0.32], tone * (0.9 + 0.1 * (k % 2) as f32)), MAT_BARK);
            }
            let _ = bark;
            // Huit palmes qui retombent, et des noix de coco sous la couronne.
            for k in 0..8u32 {
                let a = k as f32 / 8.0 * TAU + rnd(seed, 30 + k) * 0.5;
                let (dir, side) = (vec3(a.cos(), 0.0, a.sin()), vec3(-a.sin(), 0.0, a.cos()));
                let reach = (2.0 + 0.5 * rnd(seed, 40 + k)) * s;
                let pts: Vec<Vec3> = (0..=4).map(|i| {
                    let t = i as f32 / 4.0;
                    top + dir * reach * t + Vec3::Y * (0.55 * s * (t * PI * 0.9).sin() - 1.1 * s * t * t)
                }).collect();
                let phase = a * 2.0;
                for i in 0..4 {
                    let w0 = 0.34 * s * (1.0 - i as f32 / 4.0 * 0.75);
                    let w1 = 0.34 * s * (1.0 - (i + 1) as f32 / 4.0 * 0.75);
                    let quad_pts = [pts[i] - side * w0, pts[i] + side * w0, pts[i + 1] + side * w1, pts[i + 1] - side * w1];
                    let sw = [0.3 + 0.35 * i as f32, 0.3 + 0.35 * i as f32, 0.65 + 0.35 * i as f32, 0.65 + 0.35 * i as f32];
                    let shade = [0.82 + 0.1 * i as f32, 0.82 + 0.1 * i as f32, 0.92 + 0.1 * i as f32, 0.92 + 0.1 * i as f32];
                    for order in [[0usize, 1, 2], [0, 2, 3], [0, 2, 1], [0, 3, 2]] {
                        for q in order {
                            v.push(leafy(quad_pts[q], Vec3::Y, [frond[0] * shade[q], frond[1] * shade[q], frond[2] * shade[q], 1.0], MAT_LEAVES, sw[q], phase));
                        }
                    }
                }
            }
            for k in 0..3u32 {
                let a = rnd(seed, 50 + k) * TAU;
                blob(v, top + vec3(a.cos() * 0.22, -0.28, a.sin() * 0.22) * s, Vec3::splat(0.14 * s), [0.36, 0.24, 0.14, 1.0], MAT_TOON, seed + k, 5, 3, 0.1);
            }
        }
        DeadTree => {
            let wood = rgba([0.46, 0.43, 0.40], tone);
            push_log(v, o - Vec3::Y * 0.4, o + Vec3::Y * 4.2 * s, 0.24 * s, wood, MAT_BARK);
            if far {
                return;
            }
            cone(v, o - Vec3::Y * 0.3, 0.5 * s, 1.0 * s, wood, MAT_BARK, 6, rnd(seed, 4) * TAU);
            // Branches nues, fourchues.
            for k in 0..5u32 {
                let a = rnd(seed, 60 + k) * TAU;
                let y = (1.8 + 0.5 * k as f32) * s;
                let tip = o + vec3(a.cos() * 1.3, y / s + 1.0 + 0.5 * rnd(seed, 70 + k), a.sin() * 1.3) * s;
                push_log(v, o + Vec3::Y * y, tip, 0.09 * s, wood, MAT_BARK);
                push_log(v, tip, tip + vec3((a + 0.9).cos() * 0.6, 0.5, (a + 0.9).sin() * 0.6) * s, 0.05 * s, wood, MAT_BARK);
            }
        }
        Stump => {
            if far {
                return;
            }
            let bark = rgba([0.36, 0.26, 0.16], tone);
            push_log(v, o - Vec3::Y * 0.3, o + Vec3::Y * 0.6 * s, 0.42 * s, bark, MAT_BARK);
            cone(v, o - Vec3::Y * 0.3, 0.62 * s, 0.7 * s, bark, MAT_BARK, 6, rnd(seed, 4) * TAU);
            cap(v, o + Vec3::Y * 0.6 * s, Vec3::Y, 0.42 * s, [0.80, 0.64, 0.40, 1.0], MAT_BOARDS);
            cap(v, o + Vec3::Y * (0.6 * s + 0.004), Vec3::Y, 0.20 * s, [0.66, 0.50, 0.30, 1.0], MAT_BOARDS);
            undergrowth(v, o, seed, s);
        }
        Log => {
            if far {
                return;
            }
            let bark = rgba([0.38, 0.27, 0.17], tone);
            let (a, b) = (at(0.0, 0.36 * s, -1.5 * s), at(0.0, 0.36 * s, 1.5 * s));
            push_log(v, a, b, 0.36 * s, bark, MAT_BARK);
            cap(v, a, -fwd, 0.36 * s, [0.80, 0.64, 0.40, 1.0], MAT_BOARDS);
            cap(v, b, fwd, 0.36 * s, [0.80, 0.64, 0.40, 1.0], MAT_BOARDS);
            // Moignon de branche et coussin de mousse.
            push_log(v, at(0.0, 0.5 * s, 0.5 * s), at(0.45 * s, 0.95 * s, 0.7 * s), 0.08 * s, bark, MAT_BARK);
            blob(v, at(0.0, 0.66 * s, -0.5 * s), vec3(0.34, 0.12, 0.5) * s, [0.26, 0.48, 0.18, 1.0], MAT_LEAVES, seed, 6, 3, 0.3);
            undergrowth(v, o + fwd * 1.2 * s, seed, s * 0.8);
        }
        Spire => {
            // Aiguille rocheuse : blocs taillés empilés, de plus en plus étroits.
            let g = 0.54 + 0.10 * rnd(seed, 2);
            let col = |k: f32| [g * 1.05 * k, g * k, g * 0.93 * k];
            let lean = rnd(seed, 5) * TAU;
            let tilt = vec3(lean.cos(), 0.0, lean.sin()) * 0.35 * s;
            let level = if far { 0 } else { 1 };
            for (k, (y, rx, ry)) in [(1.2, 1.7, 1.9), (3.2, 1.25, 1.7), (5.0, 0.85, 1.5), (6.3, 0.5, 0.9)].into_iter().enumerate() {
                chunk(v, o + Vec3::Y * y * s + tilt * k as f32, vec3(rx, ry, rx * 0.9) * s, col(0.92 + 0.06 * k as f32), seed + k as u32 * 5, if k == 0 && fine { 2 } else { level }, o.y);
            }
            if !far {
                for k in 0..6u32 {
                    let a = rnd(seed, 80 + k) * TAU;
                    let r = (0.25 + 0.35 * rnd(seed, 100 + k)) * s;
                    chunk(v, o + vec3(a.cos() * 2.3 * s, r * 0.35, a.sin() * 2.3 * s), vec3(r * 1.2, r * 0.85, r), col(1.0), seed + 20 + k, if k < 2 { 1 } else { 0 }, o.y);
                }
            }
        }
        Tent => {
            let paint = [[0.80, 0.36, 0.20], [0.24, 0.46, 0.38], [0.86, 0.70, 0.30], [0.30, 0.42, 0.62], [0.62, 0.30, 0.34]][(rnd(seed, 2) * 5.0) as usize % 5];
            let (h, w, l) = (1.55, 1.25, 1.6);
            for sx in [-1.0f32, 1.0] {
                let n = (side * sx * h + Vec3::Y * w).normalize();
                quad(v, [at(sx * w, 0.0, -l), at(sx * w, 0.0, l), at(0.0, h, l), at(0.0, h, -l)], n, rgba(paint, tone), MAT_TOON);
                if far {
                    continue;
                }
                // Intérieur sombre, bande claire au bas de la toile, pan d'entrée entrouvert.
                quad(v, [at(sx * w * 0.98, 0.0, -l), at(sx * w * 0.98, 0.0, l), at(0.0, h * 0.98, l), at(0.0, h * 0.98, -l)], -n, rgba(paint, 0.38), MAT_TOON);
                quad(v, [at(sx * w * 1.01, 0.0, -l), at(sx * w * 1.01, 0.0, l), at(sx * w * 0.86, h * 0.15, l), at(sx * w * 0.86, h * 0.15, -l)], n, [0.92, 0.90, 0.84, 1.0], MAT_TOON);

                // Haubans et piquets.
                for z in [-l, l] {
                    push_log(v, at(sx * w * 0.5, h * 0.5, z), at(sx * (w + 0.7), 0.0, z * 1.15), 0.012, [0.86, 0.84, 0.78, 1.0], MAT_TOON);
                    push_log(v, at(sx * (w + 0.7), -0.1, z * 1.15), at(sx * (w + 0.75), 0.18, z * 1.15), 0.03, [0.40, 0.30, 0.20, 1.0], MAT_TOON);
                }
            }
            tri(v, [at(-w, 0.0, -l), at(w, 0.0, -l), at(0.0, h, -l)], [-fwd; 3], rgba(paint, 0.8 * tone), MAT_TOON);
            if !far {
                // Pan avant fermé, avec sa glissière : la tente n'a pas de fausse entrée.
                tri(v, [at(-w, 0.0, l), at(w, 0.0, l), at(0.0, h, l)], [fwd; 3], rgba(paint, 0.86 * tone), MAT_TOON);
                push_obox(v, at(0.0, h * 0.42, l + 0.01), vec3(0.02, h * 0.40, 0.005), axes, [0.92, 0.90, 0.84, 1.0], MAT_TOON);
                for z in [-l, l] {
                    push_log(v, at(0.0, -0.1, z), at(0.0, h + 0.14, z), 0.035, [0.50, 0.38, 0.24, 1.0], MAT_BARK);
                }
            }
        }
        Campfire => {
            if far {
                return;
            }
            // Cercle de pierres, bûches en étoile, braises et flammes.
            for k in 0..9u32 {
                let a = k as f32 * 0.698 + rnd(seed, 3) * 0.6;
                let r = 0.13 + 0.07 * rnd(seed, 10 + k);
                chunk(v, o + vec3(a.cos() * 0.52, r * 0.5, a.sin() * 0.52), vec3(r * 1.2, r, r), [0.50, 0.48, 0.45], seed + k, 0, o.y);
            }
            for k in 0..4u32 {
                let a = k as f32 * 0.785 + rnd(seed, 4);
                let d = vec3(a.cos(), 0.0, a.sin());
                push_log(v, o + d * 0.42 + Vec3::Y * 0.05, o - d * 0.30 + Vec3::Y * 0.22, 0.065, [0.20, 0.14, 0.10, 1.0], MAT_BARK);
            }
            // Lit de cendres ; les braises, les flammes et la lumière sont dessinées à part,
            // seulement quand le feu est allumé (`fire_mesh`).
            cap(v, o + Vec3::Y * 0.035, Vec3::Y, 0.40, [0.13, 0.12, 0.12, 1.0], MAT_TOON);
        }
        Signpost => {
            if far {
                return;
            }
            let wood = rgba([0.52, 0.38, 0.24], tone);
            push_log(v, o - Vec3::Y * 0.3, o + Vec3::Y * 2.3, 0.07, wood, MAT_BARK);
            // Deux planches taillées en flèche, tournées dans des directions différentes.
            for (k, y) in [2.0f32, 1.62].into_iter().enumerate() {
                let (d, w) = if k == 0 { (side, fwd) } else { ((side * 0.5 + fwd * 0.86).normalize(), (fwd * 0.5 - side * 0.86).normalize()) };
                let c = o + Vec3::Y * y + d * 0.42 * if k == 0 { 1.0 } else { -1.0 } + w * 0.08;
                push_obox(v, c, vec3(0.62, 0.13, 0.025), [d, Vec3::Y, w], rgba([0.80, 0.66, 0.44], tone), MAT_BOARDS);
                let tip = c + d * 0.62 * if k == 0 { 1.0 } else { -1.0 };
                let out = d * 0.22 * if k == 0 { 1.0 } else { -1.0 };
                for n in [w, -w] {
                    tri(v, [tip + Vec3::Y * 0.13 + n * 0.025, tip - Vec3::Y * 0.13 + n * 0.025, tip + out + n * 0.025], [n; 3], rgba([0.80, 0.66, 0.44], tone), MAT_BOARDS);
                }
            }
        }
        Pole => {
            let wood = rgba([0.36, 0.27, 0.19], tone);
            limb(v, o - Vec3::Y * 0.4, o + Vec3::Y * 6.6, 0.15, 0.10, wood, MAT_BARK);
            if far {
                return;
            }
            // Traverse, jambe de force, isolateurs et lanterne.
            push_obox(v, at(0.0, 6.0, 0.0), vec3(0.95, 0.06, 0.06), axes, wood, MAT_BARK);
            push_obox(v, at(0.0, 5.45, 0.0), vec3(0.60, 0.05, 0.05), axes, wood, MAT_BARK);
            push_log(v, at(0.0, 5.3, 0.0), at(0.6, 5.98, 0.0), 0.035, wood, MAT_BARK);
            for x in [-0.82f32, -0.4, 0.4, 0.82] {
                push_log(v, at(x, 6.05, 0.0), at(x, 6.26, 0.0), 0.045, [0.80, 0.86, 0.88, 1.0], MAT_TOON);
            }
            push_obox(v, at(0.0, 3.2, 0.12), vec3(0.16, 0.22, 0.03), axes, [0.90, 0.80, 0.20, 1.0], MAT_TOON);
        }
        Scarecrow => {
            if far {
                return;
            }
            let wood = rgba([0.46, 0.34, 0.22], tone);
            let straw = [0.88, 0.74, 0.34, 1.0];
            let shirt = FABRICS[(rnd(seed, 2) * 5.0) as usize % 5];
            push_log(v, o - Vec3::Y * 0.3, o + Vec3::Y * 1.75, 0.05, wood, MAT_BARK);
            push_log(v, at(-0.8, 1.45, 0.0), at(0.8, 1.45, 0.0), 0.04, wood, MAT_BARK);
            // Chemise en loques, mains et tête de paille, chapeau.
            push_obox(v, at(0.0, 1.18, 0.0), vec3(0.24, 0.36, 0.11), axes, rgba(shirt, 1.0), MAT_TOON);
            push_obox(v, at(0.0, 1.47, 0.0), vec3(0.62, 0.09, 0.09), axes, rgba(shirt, 0.92), MAT_TOON);
            for x in [-1.0f32, 1.0] {
                cone(v, at(0.86 * x, 1.33, 0.0), 0.10, 0.22, straw, MAT_TOON, 5, 0.0);
                cone(v, at(0.12 * x, 0.56, 0.0), 0.11, 0.28, straw, MAT_TOON, 5, 0.0);
            }
            blob(v, at(0.0, 1.86, 0.0), Vec3::splat(0.19), [0.90, 0.80, 0.56, 1.0], MAT_TOON, seed, 6, 4, 0.08);
            push_log(v, at(0.0, 2.0, 0.0), at(0.0, 2.03, 0.0), 0.34, [0.30, 0.22, 0.16, 1.0], MAT_TOON);
            cone(v, at(0.0, 2.02, 0.0), 0.19, 0.30, [0.30, 0.22, 0.16, 1.0], MAT_TOON, 6, 0.0);
            for x in [-0.07f32, 0.07] {
                push_obox(v, at(x, 1.89, 0.18), vec3(0.025, 0.025, 0.01), axes, [0.08, 0.07, 0.07, 1.0], MAT_TOON);
            }
        }
        Wall => {
            // Muret de pierres sèches : deux assises de blocs taillés, de tailles inégales.
            let g = 0.54 + 0.08 * rnd(seed, 2);
            let level = if far { 0 } else { 1 };
            let turned = p.turn % 2 == 1;
            let mut x = -1.6f32;
            let mut k = 0u32;
            while x < 1.55 {
                let w = (0.36 + 0.26 * rnd(seed, 10 + k)).min((1.62 - x) * 0.5);
                let r = if turned { vec3(0.30, 0.30, w * 1.08) } else { vec3(w * 1.08, 0.30, 0.30) };
                let shade = 0.92 + 0.16 * rnd(seed, 30 + k);
                chunk(v, at(x + w, 0.16, 0.0), r, [g * 1.05 * shade, g * shade, g * 0.93 * shade], seed + k, level, o.y);
                x += w * 2.0;
                k += 1;
            }
            if far {
                return;
            }
            let mut x = -1.45f32;
            while x < 1.4 {
                let w = (0.30 + 0.24 * rnd(seed, 50 + k)).min((1.47 - x) * 0.5);
                let r = if turned { vec3(0.25, 0.24, w * 1.08) } else { vec3(w * 1.08, 0.24, 0.25) };
                let shade = 0.96 + 0.16 * rnd(seed, 70 + k);
                chunk(v, at(x + w, 0.62, 0.02 * (k % 3) as f32 - 0.02), r, [g * 1.05 * shade, g * shade, g * 0.93 * shade], seed + k, 1, o.y);
                x += w * 2.0;
                k += 1;
            }
        }
        Boat => {
            let paint = BOX_PAINTS[(rnd(seed, 2) * 5.0) as usize % 5];
            let (outer, inner) = (rgba(paint, tone), rgba([0.62, 0.48, 0.32], tone));
            // Coque : quatre couples de la poupe à l'étrave, bordés évasés.
            let stations = [(-1.9f32, 0.72f32, 0.0f32), (-0.8, 1.0, 0.0), (0.7, 0.92, 0.04), (1.9, 0.06, 0.22)];
            for pair in stations.windows(2) {
                let ((z0, w0, y0), (z1, w1, y1)) = (pair[0], pair[1]);
                for sx in [-1.0f32, 1.0] {
                    let pts = [at(sx * 0.36 * w0, 0.06 + y0, z0), at(sx * 0.36 * w1, 0.06 + y1, z1), at(sx * 0.75 * w1, 0.62 + y1 * 0.5, z1), at(sx * 0.75 * w0, 0.62 + y0 * 0.5, z0)];
                    let mut n = (pts[1] - pts[0]).cross(pts[3] - pts[0]).normalize_or(side * sx);
                    if n.dot(side * sx) < 0.0 {
                        n = -n;
                    }
                    quad(v, pts, n, outer, MAT_TOON);
                    if !far {
                        quad(v, pts.map(|q| q - n * 0.04), -n, inner, MAT_BOARDS);
                        // Liston clair en haut du bordé.
                        quad(v, [pts[3] + n * 0.02, pts[2] + n * 0.02, pts[2] + n * 0.02 - Vec3::Y * 0.09, pts[3] + n * 0.02 - Vec3::Y * 0.09], n, [0.94, 0.92, 0.86, 1.0], MAT_TOON);
                    }
                }
                quad(v, [at(-0.36 * w0, 0.10 + y0, z0), at(0.36 * w0, 0.10 + y0, z0), at(0.36 * w1, 0.10 + y1, z1), at(-0.36 * w1, 0.10 + y1, z1)], Vec3::Y, inner, MAT_BOARDS);
            }
            quad(v, [at(-0.26, 0.06, -1.9), at(0.26, 0.06, -1.9), at(0.54, 0.62, -1.9), at(-0.54, 0.62, -1.9)], -fwd, outer, MAT_TOON);
            if !far {
                quad(v, [at(-0.26, 0.06, -1.86), at(0.26, 0.06, -1.86), at(0.54, 0.62, -1.86), at(-0.54, 0.62, -1.86)], fwd, inner, MAT_BOARDS);
                // Bancs de nage et rames posées en travers.
                for z in [-0.9f32, 0.3] {
                    push_obox(v, at(0.0, 0.42, z), vec3(0.66, 0.025, 0.13), axes, rgba([0.70, 0.56, 0.38], tone), MAT_BOARDS);
                }
                for sx in [-1.0f32, 1.0] {
                    push_log(v, at(sx * 0.25, 0.47, -1.2), at(sx * 0.45, 0.50, 1.0), 0.028, [0.70, 0.58, 0.40, 1.0], MAT_BARK);
                    push_obox(v, at(sx * 0.47, 0.50, 1.2), vec3(0.09, 0.012, 0.24), axes, [0.70, 0.58, 0.40, 1.0], MAT_BOARDS);
                }
            }
        }
        Bench => {
            if far {
                return;
            }
            let wood = rgba([0.62, 0.44, 0.26], tone);
            let iron = [0.16, 0.17, 0.20, 1.0];
            for z in [-0.14f32, 0.0, 0.14] {
                push_obox(v, at(0.0, 0.46, z), vec3(0.9, 0.025, 0.06), axes, wood, MAT_BOARDS);
            }
            for y in [0.68f32, 0.86] {
                push_obox(v, at(0.0, y, -0.25), vec3(0.9, 0.07, 0.022), axes, wood, MAT_BOARDS);
            }
            for x in [-0.72f32, 0.72] {
                push_obox(v, at(x, 0.22, 0.0), vec3(0.03, 0.22, 0.24), axes, iron, MAT_TOON);
                push_obox(v, at(x, 0.70, -0.25), vec3(0.03, 0.27, 0.03), axes, iron, MAT_TOON);
                push_obox(v, at(x, 0.60, 0.02), vec3(0.03, 0.02, 0.24), axes, iron, MAT_TOON);
            }
        }
        Well => {
            let g = 0.56;
            // Margelle : deux rangs de pierres en rond.
            for row in 0..if far { 1u32 } else { 2 } {
                for k in 0..8u32 {
                    let a = k as f32 * 0.785 + row as f32 * 0.39;
                    let shade = 0.9 + 0.2 * rnd(seed, 10 + k + row * 8);
                    let r = if far { vec3(0.42, 0.5, 0.42) } else { vec3(0.36, 0.27, 0.36) };
                    chunk(v, o + vec3(a.cos() * 0.72, if far { 0.45 } else { 0.22 + 0.46 * row as f32 }, a.sin() * 0.72), r, [g * 1.05 * shade, g * shade, g * 0.93 * shade], seed + k + row * 8, if far { 0 } else { 1 }, o.y);
                }
            }
            let wood = rgba([0.46, 0.33, 0.21], tone);
            for x in [-0.86f32, 0.86] {
                push_log(v, at(x, 0.0, 0.0), at(x, 2.25, 0.0), 0.07, wood, MAT_BARK);
            }
            // Petit toit à deux pans.
            for sz in [-1.0f32, 1.0] {
                let n = (fwd * sz * 0.55 + Vec3::Y * 0.8).normalize();
                quad(v, [at(-1.15, 2.15, sz * 0.80), at(1.15, 2.15, sz * 0.80), at(1.15, 2.70, 0.0), at(-1.15, 2.70, 0.0)], n, [0.66, 0.26, 0.20, 1.0], MAT_TILES);
                quad(v, [at(-1.15, 2.13, sz * 0.80), at(1.15, 2.13, sz * 0.80), at(1.15, 2.68, 0.0), at(-1.15, 2.68, 0.0)], -n, [0.36, 0.26, 0.18, 1.0], MAT_BOARDS);
            }
            if far {
                return;
            }
            cap(v, o + Vec3::Y * 0.42, Vec3::Y, 0.62, [0.10, 0.22, 0.34, 1.0], MAT_TOON);
            // Treuil, corde et seau.
            push_log(v, at(-0.86, 1.75, 0.0), at(0.86, 1.75, 0.0), 0.06, wood, MAT_BARK);
            push_log(v, at(0.86, 1.75, 0.0), at(1.08, 1.60, 0.0), 0.025, [0.2, 0.2, 0.22, 1.0], MAT_TOON);
            push_log(v, at(0.15, 1.75, 0.0), at(0.15, 1.12, 0.0), 0.012, [0.80, 0.72, 0.52, 1.0], MAT_TOON);
            push_log(v, at(0.15, 0.86, 0.0), at(0.15, 1.12, 0.0), 0.13, [0.52, 0.38, 0.24, 1.0], MAT_BOARDS);
        }
        Thicket => {
            // Gros buisson creux : un dôme de masses feuillues fermé vu du dehors, invisible du
            // dedans (on voit dehors sans être vu), hérissé de rameaux.
            let first = v.len();
            let leaf = rgba([0.17 + 0.08 * rnd(seed, 2), 0.44 + 0.10 * rnd(seed, 3), 0.13], tone);
            if far {
                blob(v, o + Vec3::Y * 0.9 * s, vec3(1.9, 1.35, 1.9) * s, leaf, MAT_LEAVES, seed, 6, 3, 0.25);
                return;
            }
            let spin = rnd(seed, 5) * TAU;
            let mut masses: Vec<(Vec3, Vec3, f32)> = vec![(o + Vec3::Y * 0.95 * s, vec3(1.5, 1.25, 1.5) * s, 0.92)];
            for k in 0..6u32 {
                let a = spin + k as f32 * 1.047 + 0.3 * rnd(seed, 20 + k);
                let r = (0.85 + 0.25 * rnd(seed, 30 + k)) * s;
                masses.push((o + vec3(a.cos() * 1.12 * s, r * 0.72, a.sin() * 1.12 * s), vec3(r, r * 0.9, r), 0.80 + 0.16 * rnd(seed, 40 + k)));
            }
            for k in 0..3u32 {
                let a = spin + 0.5 + k as f32 * 2.094;
                let r = (0.72 + 0.2 * rnd(seed, 50 + k)) * s;
                masses.push((o + vec3(a.cos() * 0.62, 1.62, a.sin() * 0.62) * s, vec3(r, r * 0.85, r), 1.04 + 0.12 * rnd(seed, 60 + k)));
            }
            for (k, (c, rad, shade)) in masses.into_iter().enumerate() {
                let k = k as u32;
                if !fine && k > 0 && k % 2 == 0 {
                    continue;
                }
                let col = rgba([leaf[0], leaf[1], leaf[2]], shade);
                blob(v, c, rad, col, MAT_LEAVES, seed + k * 3, if fine { 9 } else { 6 }, if fine { 6 } else { 4 }, 0.34);
                if fine {
                    sprigs(v, c, rad, col, seed + k * 7, if k == 0 { 16 } else { 11 }, 0.50 * s);
                }
            }
            if fine {
                // Longues tiges feuillues qui s'échappent du dessus.
                let twig = [0.26, 0.22, 0.12, 1.0];
                for k in 0..7u32 {
                    let a = rnd(seed, 140 + k) * TAU;
                    let d = vec3(a.cos(), 0.0, a.sin());
                    let (p0, p1) = (o + d * 0.7 * s + Vec3::Y * 1.5 * s, o + d * (1.3 + 0.5 * rnd(seed, 150 + k)) * s + Vec3::Y * (2.15 + 0.35 * rnd(seed, 160 + k)) * s);
                    // Matière « feuillage » : les tiges se rabattent avec le reste du buisson.
                    limb(v, p0, p1, 0.022 * s, 0.008 * s, twig, MAT_LEAVES);
                    for j in 1..4u32 {
                        let c = p0.lerp(p1, j as f32 / 3.0);
                        sprigs(v, c, Vec3::splat(0.05), rgba([leaf[0], leaf[1], leaf[2]], 1.12), seed + k * 11 + j, 2, 0.34 * s);
                    }
                }
            }
            // Chaque sommet porte le centre du buisson (alpha et extra.y) : le shader rabat le
            // feuillage à hauteur de taille quand la caméra est dedans ou tout contre, pour que
            // le joueur caché voie autour de lui. Les autres joueurs voient le buisson entier.
            for q in &mut v[first..] {
                if q.mat == MAT_LEAVES {
                    q.col[3] = 3.0 + o.x / 4096.0;
                    q.extra[1] = o.z;
                }
            }
        }
        Dock => {
            // Ponton : `o` est au niveau de l'eau, le plancher à 0,55 m, la terre du côté -fwd.
            let wood = rgba([0.60, 0.46, 0.30], tone);
            let dark = rgba([0.36, 0.27, 0.18], tone);
            let top = shared::props::DOCK_TOP;
            if far {
                push_obox(v, at(0.0, top - 0.08, 0.0), vec3(1.1, 0.08, 4.0), axes, wood, MAT_BOARDS);
                return;
            }
            // Planches en travers, de teintes et de longueurs un peu inégales.
            for k in 0..17u32 {
                let z = -3.76 + k as f32 * 0.47;
                let w = 1.06 + 0.07 * rnd(seed, 10 + k);
                push_obox(v, at((rnd(seed, 30 + k) - 0.5) * 0.06, top - 0.04, z), vec3(w, 0.04, 0.215), axes, rgba([0.60, 0.46, 0.30], tone * (0.86 + 0.26 * rnd(seed, 50 + k))), MAT_BOARDS);
            }
            // Longerons, pieux plantés dans le fond, traverses.
            for x in [-0.85f32, 0.85] {
                push_obox(v, at(x, top - 0.17, 0.0), vec3(0.07, 0.09, 3.98), axes, dark, MAT_BOARDS);
                for (k, z) in [-3.6f32, -1.2, 1.2, 3.6].into_iter().enumerate() {
                    let high = k == 3 || (k == 1 && x > 0.0);
                    let head = at(x * 1.22, if high { top + 0.62 } else { top + 0.10 }, z);
                    push_log(v, at(x * 1.22, -3.2, z), head, 0.11, dark, MAT_BARK);
                    cap(v, head, Vec3::Y, 0.11, rgba([0.70, 0.56, 0.38], tone), MAT_BOARDS);
                    if high {
                        // Cordage enroulé autour des pieux d'amarrage.
                        push_log(v, head - Vec3::Y * 0.30, head - Vec3::Y * 0.16, 0.135, [0.80, 0.72, 0.52, 1.0], MAT_TOON);
                    }
                }
            }
            for z in [-1.2f32, 1.2, 3.6] {
                push_log(v, at(-1.04, top - 0.34, z), at(1.04, top - 0.34, z), 0.05, dark, MAT_BARK);
            }
            // Au bout : une canne à pêche calée contre un pieu, son fil, un seau et une caisse.
            let (butt, tip) = (at(0.75, top, 3.2), at(0.35, top + 2.3, 5.0));
            limb(v, butt, tip, 0.022, 0.008, [0.50, 0.34, 0.18, 1.0], MAT_TOON);
            push_log(v, tip, at(0.33, 0.05, 5.25), 0.004, [0.92, 0.92, 0.94, 1.0], MAT_TOON);
            push_obox(v, at(0.33, 0.06, 5.25), vec3(0.04, 0.05, 0.04), axes, [0.90, 0.18, 0.14, 1.0], MAT_TOON);
            push_log(v, at(-0.6, top, 3.3), at(-0.6, top + 0.30, 3.3), 0.15, [0.42, 0.52, 0.60, 1.0], MAT_TOON);
            push_obox(v, at(-0.55, top + 0.20, 2.5), vec3(0.28, 0.20, 0.22), axes, rgba([0.66, 0.52, 0.34], tone), MAT_BOARDS);
        }
        FishRack => {
            if far {
                return;
            }
            // Séchoir : deux chevalets, deux perches, des poissons pendus par la queue.
            let wood = rgba([0.46, 0.34, 0.22], tone);
            for x in [-0.95f32, 0.95] {
                push_log(v, at(x, -0.2, -0.28), at(x, 1.72, 0.0), 0.04, wood, MAT_BARK);
                push_log(v, at(x, -0.2, 0.28), at(x, 1.72, 0.0), 0.04, wood, MAT_BARK);
            }
            for y in [1.68f32, 1.18] {
                push_log(v, at(-1.08, y, 0.0), at(1.08, y, 0.0), 0.03, wood, MAT_BARK);
            }
            for k in 0..9u32 {
                let (row, i) = (k / 5, k % 5);
                let x = -0.72 + i as f32 * 0.36 + if row == 1 { 0.18 } else { 0.0 };
                let y = if row == 0 { 1.64 } else { 1.14 };
                let len = 0.26 + 0.12 * rnd(seed, 10 + k);
                let silver = [[0.62, 0.68, 0.74, 1.0], [0.72, 0.62, 0.50, 1.0], [0.52, 0.62, 0.66, 1.0]][(rnd(seed, 20 + k) * 3.0) as usize % 3];
                push_log(v, at(x, y, 0.0), at(x, y - 0.07, 0.0), 0.006, [0.85, 0.80, 0.65, 1.0], MAT_TOON);
                blob(v, at(x, y - 0.07 - len * 0.55, 0.0), vec3(0.055, len * 0.55, 0.028), silver, MAT_TOON, seed + k, 5, 4, 0.05);
                tri(v, [at(x, y - 0.10, 0.0), at(x - 0.06, y - 0.02, 0.0), at(x + 0.06, y - 0.02, 0.0)], [fwd; 3], silver, MAT_TOON);
                tri(v, [at(x, y - 0.10, 0.0), at(x - 0.06, y - 0.02, 0.0), at(x + 0.06, y - 0.02, 0.0)], [-fwd; 3], silver, MAT_TOON);
            }
        }
        Sailboat => {
            // Petit voilier : coque blanche à liseré de couleur, pont, rouf, mât et deux voiles.
            let paint = BOX_PAINTS[(rnd(seed, 2) * 5.0) as usize % 5];
            let hull = [0.93, 0.92, 0.88, 1.0];
            let stations = [(-2.7f32, 0.62f32, 0.10f32), (-1.2, 1.0, 0.0), (0.9, 0.95, 0.04), (2.7, 0.05, 0.32)];
            for pair in stations.windows(2) {
                let ((z0, w0, y0), (z1, w1, y1)) = (pair[0], pair[1]);
                for sx in [-1.0f32, 1.0] {
                    let pts = [at(sx * 0.30 * w0, -0.45 + y0, z0), at(sx * 0.30 * w1, -0.45 + y1, z1), at(sx * 0.95 * w1, 0.62 + y1 * 0.6, z1), at(sx * 0.95 * w0, 0.62 + y0 * 0.6, z0)];
                    let mut n = (pts[1] - pts[0]).cross(pts[3] - pts[0]).normalize_or(side * sx);
                    if n.dot(side * sx) < 0.0 {
                        n = -n;
                    }
                    quad(v, pts, n, hull, MAT_TOON);
                    if !far {
                        quad(v, [pts[3] + n * 0.015, pts[2] + n * 0.015, pts[2] + n * 0.015 - Vec3::Y * 0.16, pts[3] + n * 0.015 - Vec3::Y * 0.16], n, rgba(paint, 1.0), MAT_TOON);
                    }
                }
                // Pont.
                quad(v, [at(-0.95 * w0, 0.62 + y0 * 0.6, z0), at(0.95 * w0, 0.62 + y0 * 0.6, z0), at(0.95 * w1, 0.62 + y1 * 0.6, z1), at(-0.95 * w1, 0.62 + y1 * 0.6, z1)], Vec3::Y, rgba([0.72, 0.56, 0.36], tone), MAT_BOARDS);
            }
            quad(v, [at(-0.19, -0.35, -2.7), at(0.19, -0.35, -2.7), at(0.59, 0.68, -2.7), at(-0.59, 0.68, -2.7)], -fwd, hull, MAT_TOON);
            let mast = at(0.0, 5.9, 0.5);
            push_log(v, at(0.0, 0.6, 0.5), mast, 0.055, rgba([0.62, 0.48, 0.30], tone), MAT_BARK);
            // Grand-voile et foc, légèrement gonflés, visibles des deux côtés.
            let canvas = [0.97, 0.95, 0.88, 1.0];
            let belly = side * 0.22;
            let (m0, m1, boom, mid) = (at(0.0, 1.35, 0.42), at(0.0, 5.7, 0.42), at(0.0, 1.35, -2.3), at(0.0, 3.0, -0.9) + belly);
            let (j0, j1, j2, jm) = (at(0.0, 0.95, 2.55), at(0.0, 5.2, 0.6), at(0.0, 1.2, 0.62), at(0.0, 2.6, 1.3) + belly * 0.8);
            for (a, b, c2, m) in [(m0, m1, boom, mid), (j0, j1, j2, jm)] {
                for (p0, p1) in [(a, b), (b, c2), (c2, a)] {
                    let n = (p1 - p0).cross(m - p0).normalize_or(side);
                    tri(v, [p0, p1, m], [n; 3], canvas, MAT_TOON);
                    tri(v, [p0, p1, m], [-n; 3], [0.90, 0.88, 0.80, 1.0], MAT_TOON);
                }
            }
            if far {
                return;
            }
            push_log(v, m0, boom, 0.04, rgba([0.62, 0.48, 0.30], tone), MAT_BARK);
            // Rouf, hublots, barre, fanion.
            push_obox(v, at(0.0, 0.86, -0.3), vec3(0.50, 0.22, 0.85), axes, hull, MAT_TOON);
            push_obox(v, at(0.0, 1.10, -0.3), vec3(0.54, 0.03, 0.90), axes, rgba(paint, 1.0), MAT_TOON);
            for z in [-0.75f32, -0.3, 0.15] {
                for sx in [-1.0f32, 1.0] {
                    push_obox(v, at(sx * 0.505, 0.90, z), vec3(0.01, 0.07, 0.11), axes, [0.10, 0.16, 0.24, 1.0], MAT_TOON);
                }
            }
            push_log(v, at(0.0, 0.70, -2.5), at(0.0, 1.05, -1.9), 0.025, rgba([0.62, 0.48, 0.30], tone), MAT_BARK);
            tri(v, [mast, mast - Vec3::Y * 0.28, mast - Vec3::Y * 0.14 - fwd * 0.5], [side; 3], rgba(paint, 1.0), MAT_TOON);
            tri(v, [mast, mast - Vec3::Y * 0.28, mast - Vec3::Y * 0.14 - fwd * 0.5], [-side; 3], rgba(paint, 1.0), MAT_TOON);
        }
        Bridge => {
            bridge_mesh(v, p, far, fine);
        }
        Pool => {
            // Piscine hors sol à margelle : bassin, eau, échelle.
            let rim = [0.92, 0.91, 0.88, 1.0];
            let (hx, hz) = (3.2, 2.2);
            push_obox(v, at(0.0, 0.20, 0.0), vec3(hx, 0.22, hz), axes, [0.80, 0.80, 0.78, 1.0], MAT_PLASTER);
            push_obox(v, at(0.0, 0.40, 0.0), vec3(hx - 0.45, 0.012, hz - 0.45), axes, [0.20, 0.72, 0.92, 1.0], MAT_TOON);
            if far {
                return;
            }
            for (x, z, w, d) in [(0.0, hz - 0.22, hx, 0.22), (0.0, -hz + 0.22, hx, 0.22), (hx - 0.22, 0.0, 0.22, hz), (-hx + 0.22, 0.0, 0.22, hz)] {
                push_obox(v, at(x, 0.44, z), vec3(w, 0.03, d), axes, rim, MAT_PLASTER);
            }
            // Carrelage clair visible sous l'eau, échelle chromée, bouée.
            push_obox(v, at(0.0, 0.385, 0.0), vec3(hx - 0.5, 0.004, hz - 0.5), axes, [0.36, 0.84, 0.96, 1.0], MAT_UNLIT);
            for x in [-0.25f32, 0.25] {
                push_log(v, at(hx - 0.5 + 0.0, 0.2, x), at(hx - 0.5, 1.15, x), 0.03, [0.80, 0.82, 0.86, 1.0], MAT_TOON);
            }
            blob(v, at(-1.2, 0.47, 0.5), vec3(0.42, 0.10, 0.42), [0.96, 0.36, 0.30, 1.0], MAT_TOON, seed, 8, 3, 0.02);
        }
        Hedge => {
            if far {
                return;
            }
            // Haie taillée : un boudin de feuillage dense.
            let leaf = rgba([0.14, 0.40, 0.14], tone);
            for k in 0..4 {
                let x = -1.5 + k as f32 * 1.0;
                blob(v, at(x, 0.55, 0.0), vec3(0.72, 0.62, 0.40), leaf, MAT_LEAVES, seed + k as u32, 6, 4, 0.18);
            }
        }
        Terrace => {
            if far {
                return;
            }
            // Table ronde, deux chaises, parasol rayé.
            let cloth = [[0.86, 0.22, 0.20], [0.20, 0.52, 0.78], [0.96, 0.78, 0.22], [0.26, 0.62, 0.40]][(rnd(seed, 2) * 4.0) as usize % 4];
            push_log(v, o, o + Vec3::Y * 0.74, 0.05, [0.30, 0.30, 0.32, 1.0], MAT_TOON);
            push_log(v, o + Vec3::Y * 0.74, o + Vec3::Y * 0.78, 0.55, [0.92, 0.90, 0.86, 1.0], MAT_TOON);
            cap(v, o + Vec3::Y * 0.78, Vec3::Y, 0.55, [0.95, 0.94, 0.90, 1.0], MAT_TOON);
            push_log(v, o + Vec3::Y * 0.78, o + Vec3::Y * 2.35, 0.025, [0.86, 0.86, 0.88, 1.0], MAT_TOON);
            for k in 0..8 {
                let (a0, a1) = (k as f32 * 0.785, (k + 1) as f32 * 0.785);
                let col = if k % 2 == 0 { rgba(cloth, 1.0) } else { [0.96, 0.95, 0.92, 1.0] };
                let (p0, p1, top) = (o + vec3(a0.cos() * 1.35, 2.05, a0.sin() * 1.35), o + vec3(a1.cos() * 1.35, 2.05, a1.sin() * 1.35), o + Vec3::Y * 2.42);
                tri(v, [p0, p1, top], [Vec3::Y; 3], col, MAT_TOON);
                tri(v, [p0, p1, top], [Vec3::NEG_Y; 3], [col[0] * 0.7, col[1] * 0.7, col[2] * 0.7, 1.0], MAT_TOON);
            }
            for sx in [-1.0f32, 1.0] {
                push_obox(v, at(sx * 0.95, 0.45, 0.0), vec3(0.20, 0.03, 0.20), axes, rgba(cloth, 0.9), MAT_TOON);
                push_obox(v, at(sx * 1.14, 0.72, 0.0), vec3(0.02, 0.28, 0.20), axes, rgba(cloth, 0.9), MAT_TOON);
                push_obox(v, at(sx * 0.95, 0.22, 0.0), vec3(0.03, 0.22, 0.03), axes, [0.30, 0.30, 0.32, 1.0], MAT_TOON);
            }
        }
        GasStation => {
            // Station-service : îlot de deux pompes sous un grand auvent à bandeau rouge.
            let (red, white) = ([0.84, 0.16, 0.14, 1.0], [0.96, 0.96, 0.94, 1.0]);
            push_obox(v, at(0.0, 4.75, 0.0), vec3(4.6, 0.35, 6.6), axes, white, MAT_TOON);
            push_obox(v, at(0.0, 4.75, 0.0), vec3(4.66, 0.16, 6.66), axes, red, MAT_TOON);
            for (x, z) in [(-3.6f32, -5.4f32), (3.6, -5.4), (-3.6, 5.4), (3.6, 5.4)] {
                push_obox(v, at(x, 2.2, z), vec3(0.16, 2.2, 0.16), axes, white, MAT_TOON);
            }
            if far {
                return;
            }
            push_obox(v, at(0.0, 0.08, 0.0), vec3(0.75, 0.08, 3.6), axes, [0.70, 0.70, 0.68, 1.0], MAT_PLASTER);
            for z in [-1.8f32, 1.8] {
                push_obox(v, at(0.0, 0.92, z), vec3(0.34, 0.76, 0.46), axes, red, MAT_TOON);
                push_obox(v, at(0.0, 1.76, z), vec3(0.38, 0.10, 0.50), axes, white, MAT_TOON);
                for sx in [-1.0f32, 1.0] {
                    push_obox(v, at(sx * 0.345, 1.22, z), vec3(0.01, 0.22, 0.30), axes, [0.10, 0.14, 0.18, 1.0], MAT_TOON);
                    push_log(v, at(sx * 0.36, 1.0, z + 0.3), at(sx * 0.62, 0.55, z + 0.1), 0.025, [0.08, 0.08, 0.09, 1.0], MAT_TOON);
                }
            }
            // Néons sous l'auvent, poubelle et bidons.
            for z in [-3.6f32, 0.0, 3.6] {
                push_obox(v, at(0.0, 4.39, z), vec3(1.6, 0.02, 0.25), axes, [1.0, 0.98, 0.90, 1.0], MAT_UNLIT);
            }
            push_log(v, at(0.0, 0.16, 0.0), at(0.0, 0.95, 0.0), 0.22, [0.20, 0.36, 0.28, 1.0], MAT_TOON);
        }
        Kiosk => {
            // Boutique de station : petit bâtiment à vitrine, bandeau de couleur, marquise.
            let wall = [0.94, 0.93, 0.88, 1.0];
            push_obox(v, at(0.0, 1.5, 0.0), vec3(2.6, 1.5, 2.0), axes, wall, MAT_PLASTER);
            push_obox(v, at(0.0, 3.08, 0.0), vec3(2.8, 0.10, 2.2), axes, [0.36, 0.36, 0.38, 1.0], MAT_TOON);
            push_obox(v, at(0.0, 2.72, 0.0), vec3(2.64, 0.22, 2.04), axes, [0.84, 0.16, 0.14, 1.0], MAT_TOON);
            if far {
                return;
            }
            for sx in [-1.0f32, 1.0] {
                push_obox(v, at(sx * 2.61, 1.45, 0.0), vec3(0.01, 0.85, 1.5), axes, [0.16, 0.24, 0.32, 1.0], MAT_TOON);
            }
            push_obox(v, at(0.0, 1.05, 2.01), vec3(0.5, 1.05, 0.01), axes, [0.20, 0.28, 0.36, 1.0], MAT_TOON);
            push_obox(v, at(0.0, 2.38, 2.5), vec3(1.4, 0.04, 0.5), axes, [0.84, 0.16, 0.14, 1.0], MAT_TOON);
            // Glacière et présentoir devant.
            push_obox(v, at(1.7, 0.6, 2.4), vec3(0.6, 0.6, 0.35), axes, [0.90, 0.94, 0.98, 1.0], MAT_TOON);
            push_obox(v, at(-1.7, 0.5, 2.3), vec3(0.4, 0.5, 0.25), axes, [0.96, 0.78, 0.22, 1.0], MAT_TOON);
        }
        BusStop => {
            // Abribus : fond et côtés vitrés, toit débordant, banc, poteau d'arrêt.
            let frame = [0.20, 0.34, 0.50, 1.0];
            push_obox(v, at(0.0, 2.45, 0.25), vec3(1.9, 0.06, 0.95), axes, frame, MAT_TOON);
            push_obox(v, at(0.0, 1.25, -0.45), vec3(1.7, 1.15, 0.03), axes, [0.62, 0.78, 0.86, 1.0], MAT_TOON);
            if far {
                return;
            }
            for x in [-1.7f32, 1.7] {
                push_obox(v, at(x, 1.22, -0.45), vec3(0.05, 1.22, 0.05), axes, frame, MAT_TOON);
                push_obox(v, at(x, 1.22, 0.85), vec3(0.05, 1.22, 0.05), axes, frame, MAT_TOON);
                push_obox(v, at(x, 1.35, 0.2), vec3(0.02, 0.85, 0.62), axes, [0.62, 0.78, 0.86, 1.0], MAT_TOON);
            }
            push_obox(v, at(0.0, 0.48, -0.1), vec3(1.3, 0.035, 0.22), axes, [0.62, 0.44, 0.26, 1.0], MAT_BOARDS);
            for x in [-1.1f32, 1.1] {
                push_obox(v, at(x, 0.24, -0.1), vec3(0.04, 0.24, 0.18), axes, frame, MAT_TOON);
            }
            // Poteau d'arrêt avec son disque, affiche au fond.
            push_log(v, at(2.5, 0.0, 0.9), at(2.5, 2.7, 0.9), 0.04, [0.80, 0.80, 0.82, 1.0], MAT_TOON);
            push_obox(v, at(2.5, 2.5, 0.9), vec3(0.30, 0.30, 0.03), axes, [0.96, 0.78, 0.16, 1.0], MAT_TOON);
            push_obox(v, at(0.4, 1.4, -0.41), vec3(0.6, 0.7, 0.01), axes, [0.94, 0.90, 0.80, 1.0], MAT_TOON);
        }
        Billboard => {
            // Grande enseigne sur mât : panneau de couleur à bandes claires, éclairé.
            let paint = [[0.86, 0.20, 0.18], [0.16, 0.42, 0.74], [0.96, 0.72, 0.14], [0.20, 0.60, 0.44], [0.78, 0.30, 0.62]][(rnd(seed, 2) * 5.0) as usize % 5];
            push_log(v, o, o + Vec3::Y * 7.4, 0.14, [0.70, 0.71, 0.74, 1.0], MAT_TOON);
            push_obox(v, at(0.0, 6.2, 0.0), vec3(1.7, 1.15, 0.14), axes, rgba(paint, 1.0), MAT_TOON);
            if far {
                return;
            }
            for sz in [-1.0f32, 1.0] {
                push_obox(v, at(0.0, 6.55, sz * 0.15), vec3(1.4, 0.22, 0.01), axes, [0.98, 0.97, 0.92, 1.0], MAT_UNLIT);
                push_obox(v, at(-0.5, 5.75, sz * 0.15), vec3(0.8, 0.12, 0.01), axes, [0.98, 0.97, 0.92, 1.0], MAT_TOON);
                push_obox(v, at(0.9, 5.75, sz * 0.15), vec3(0.3, 0.12, 0.01), axes, [0.98, 0.90, 0.30, 1.0], MAT_UNLIT);
            }
            push_obox(v, at(0.0, 4.6, 0.0), vec3(1.1, 0.35, 0.10), axes, [0.95, 0.95, 0.92, 1.0], MAT_TOON);
        }
        Turbine => {
            // Éolienne : mât effilé et nacelle ; les pales tournent, dessinées à part (`rotor_mesh`).
            let white = [0.95, 0.95, 0.94, 1.0];
            limb(v, o - Vec3::Y * 0.5, o + Vec3::Y * 28.0 * s, 1.0 * s, 0.45 * s, white, MAT_TOON);
            push_obox(v, at(0.0, 28.4 * s, 0.3), vec3(0.7, 0.7, 1.9) * s, axes, white, MAT_TOON);
            if !far {
                push_log(v, o, o + Vec3::Y * 0.5, 1.5 * s, [0.60, 0.60, 0.58, 1.0], MAT_PLASTER);
                push_obox(v, at(0.0, 1.1, 1.0 * s), vec3(0.4, 0.9, 0.03), axes, [0.30, 0.34, 0.40, 1.0], MAT_TOON);
            }
        }
        Pumpjack => {
            // Puits de pétrole : socle, chevalet et moteur ; le balancier bouge, dessiné à part.
            let (steel, dark) = ([0.20, 0.34, 0.26, 1.0], [0.14, 0.14, 0.16, 1.0]);
            push_obox(v, at(0.0, 0.12, 0.0), vec3(1.0, 0.12, 2.9), axes, [0.56, 0.55, 0.52, 1.0], MAT_PLASTER);
            for sx in [-1.0f32, 1.0] {
                push_log(v, at(sx * 0.75, 0.2, -0.6), at(sx * 0.12, 3.3, 0.2), 0.09, steel, MAT_TOON);
                push_log(v, at(sx * 0.75, 0.2, 1.0), at(sx * 0.12, 3.3, 0.2), 0.09, steel, MAT_TOON);
            }
            if far {
                return;
            }
            push_obox(v, at(0.0, 0.7, -2.0), vec3(0.6, 0.5, 0.6), axes, [0.80, 0.56, 0.14, 1.0], MAT_TOON);
            push_log(v, at(0.0, 0.24, 2.55), at(0.0, 1.0, 2.55), 0.16, dark, MAT_TOON);
            push_log(v, at(0.0, 1.0, 2.55), at(0.0, 1.2, 2.55), 0.26, [0.70, 0.16, 0.14, 1.0], MAT_TOON);
            push_log(v, at(-0.9, 0.5, 2.55), at(0.0, 0.5, 2.55), 0.07, dark, MAT_TOON);
        }
        Solar => {
            // Panneaux solaires : une table inclinée vers le sud, cellules bleu nuit quadrillées.
            let tilt = (Vec3::Y * 0.86 + Vec3::Z * 0.5).normalize();
            let up = (Vec3::Y * 0.5 - Vec3::Z * 0.86).normalize();
            let c = o + Vec3::Y * 1.0;
            push_obox(v, c, vec3(2.0, 0.04, 1.35), [Vec3::X, tilt, up], [0.82, 0.83, 0.85, 1.0], MAT_TOON);
            push_obox(v, c + tilt * 0.045, vec3(1.92, 0.006, 1.27), [Vec3::X, tilt, up], [0.07, 0.13, 0.30, 1.0], MAT_TOON);
            if far {
                return;
            }
            for k in 1..6 {
                push_obox(v, c + tilt * 0.052 + Vec3::X * (-1.92 + k as f32 * 0.64), vec3(0.012, 0.002, 1.27), [Vec3::X, tilt, up], [0.60, 0.66, 0.78, 1.0], MAT_TOON);
            }
            for k in 1..3 {
                push_obox(v, c + tilt * 0.052 + up * (-1.27 + k as f32 * 0.85), vec3(1.92, 0.002, 0.012), [Vec3::X, tilt, up], [0.60, 0.66, 0.78, 1.0], MAT_TOON);
            }
            for x in [-1.5f32, 1.5] {
                push_log(v, o + vec3(x, -0.2, 0.9), o + vec3(x, 0.45, 0.9), 0.05, [0.60, 0.62, 0.66, 1.0], MAT_TOON);
                push_log(v, o + vec3(x, -0.2, -0.9), o + vec3(x, 1.55, -0.9), 0.05, [0.60, 0.62, 0.66, 1.0], MAT_TOON);
            }
        }
        CoolingTower => {
            // Tour de refroidissement creuse : coque de béton resserrée à mi-hauteur, bandeau
            // rouge en tête, arche d'entrée au pied (côté +z). On y entre et le courant d'air
            // chaud emporte vers le sommet.
            use shared::props::{tower_radius, TOWER_DOOR, TOWER_DOOR_TOP, TOWER_HEIGHT};
            let rings = if far { 6 } else { 14 };
            let segs = if far { 12 } else { 24 };
            for j in 0..rings {
                let (y0, y1) = (j as f32 / rings as f32 * TOWER_HEIGHT, (j + 1) as f32 / rings as f32 * TOWER_HEIGHT);
                let (r0, r1) = (tower_radius(y0), tower_radius(y1));
                let col = if j + 1 == rings { [0.80, 0.22, 0.18, 1.0] } else { let k = 0.86 + 0.10 * ((j % 2) as f32); [0.84 * k, 0.83 * k, 0.80 * k, 1.0] };
                for i in 0..segs {
                    let (a0, a1) = (i as f32 / segs as f32 * TAU, (i + 1) as f32 / segs as f32 * TAU);
                    let (d0, d1) = (vec3(a0.sin(), 0.0, a0.cos()), vec3(a1.sin(), 0.0, a1.cos()));
                    // Arche : les panneaux du bas, face à +z, sont laissés ouverts.
                    let mid = (d0 + d1) * 0.5 * r0;
                    if !far && y0 < TOWER_DOOR_TOP - 0.5 && mid.z > 0.0 && mid.x.abs() < TOWER_DOOR {
                        continue;
                    }
                    let (q0, q1, q2, q3) = (o + d0 * r0 + Vec3::Y * y0, o + d1 * r0 + Vec3::Y * y0, o + d1 * r1 + Vec3::Y * y1, o + d0 * r1 + Vec3::Y * y1);
                    tri(v, [q0, q1, q2], [d0, d1, d1], col, MAT_PLASTER);
                    tri(v, [q0, q2, q3], [d0, d1, d0], col, MAT_PLASTER);
                    if !far || j + 2 >= rings {
                        // Intérieur : béton sombre, visible par l'arche et par le haut.
                        let dark = [0.30, 0.30, 0.31, 1.0];
                        tri(v, [q0, q1, q2], [-d0, -d1, -d1], dark, MAT_PLASTER);
                        tri(v, [q0, q2, q3], [-d0, -d1, -d0], dark, MAT_PLASTER);
                    }
                }
            }
            if !far {
                // Encadrement de l'arche et bassin au fond, d'où monte la vapeur.
                let r = tower_radius(0.0);
                for x in [-TOWER_DOOR, TOWER_DOOR] {
                    push_obox(v, o + vec3(x, TOWER_DOOR_TOP * 0.5, (r * r - x * x).sqrt()), vec3(0.3, TOWER_DOOR_TOP * 0.5, 0.5), [Vec3::X, Vec3::Y, Vec3::Z], [0.96, 0.78, 0.16, 1.0], MAT_TOON);
                }
                push_obox(v, o + vec3(0.0, TOWER_DOOR_TOP, r - 0.2), vec3(TOWER_DOOR + 0.3, 0.3, 0.5), [Vec3::X, Vec3::Y, Vec3::Z], [0.96, 0.78, 0.16, 1.0], MAT_TOON);
                cap(v, o + Vec3::Y * 0.06, Vec3::Y, r - 1.2, [0.62, 0.86, 0.92, 1.0], MAT_UNLIT);
            }
        }
        Dome => {
            // Enceinte de réacteur : cylindre de béton coiffé d'une coupole.
            let wall = [0.86, 0.86, 0.84, 1.0];
            push_log(v, o - Vec3::Y * 0.5, o + Vec3::Y * 5.0, 6.5, wall, MAT_PLASTER);
            blob(v, o + Vec3::Y * 5.0, vec3(6.5, 4.4, 6.5), wall, MAT_PLASTER, 0, if far { 8 } else { 14 }, if far { 4 } else { 8 }, 0.0);
            if !far {
                push_log(v, o + Vec3::Y * 4.7, o + Vec3::Y * 5.1, 6.7, [0.80, 0.22, 0.18, 1.0], MAT_TOON);
                push_log(v, o + Vec3::Y * 9.0, o + Vec3::Y * 10.4, 0.5, [0.60, 0.62, 0.66, 1.0], MAT_TOON);
            }
        }
        Barrier => {
            // Clôture grillagée : poteaux, lisses, et un voile gris pour le grillage.
            let steel = [0.62, 0.64, 0.68, 1.0];
            push_obox(v, at(0.0, 1.15, 0.0), vec3(2.0, 1.05, 0.012), axes, [0.50, 0.53, 0.56, 1.0], MAT_TOON);
            if far {
                return;
            }
            for x in [-2.0f32, 0.0, 2.0] {
                push_obox(v, at(x, 1.2, 0.0), vec3(0.05, 1.2, 0.05), axes, steel, MAT_TOON);
            }
            for y in [0.12f32, 2.22] {
                push_obox(v, at(0.0, y, 0.0), vec3(2.0, 0.035, 0.035), axes, steel, MAT_TOON);
            }
            // Barbelés inclinés en tête.
            push_obox(v, at(0.0, 2.42, 0.12), vec3(2.0, 0.015, 0.015), axes, [0.36, 0.36, 0.38, 1.0], MAT_TOON);
        }
        Pylon => {
            // Pylône à haute tension : quatre montants qui se rejoignent, deux consoles, isolateurs.
            let steel = [0.66, 0.68, 0.72, 1.0];
            let top = o + Vec3::Y * 24.0;
            for (dx, dz) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                push_log(v, o + vec3(dx * 2.6, -0.3, dz * 2.6), o + vec3(dx * 0.4, 17.0, dz * 0.4), 0.09, steel, MAT_TOON);
            }
            push_log(v, o + Vec3::Y * 17.0, top, 0.14, steel, MAT_TOON);
            for y in [17.5f32, 21.0] {
                push_obox(v, at(0.0, y, 0.0), vec3(5.0 - (y - 17.5) * 0.4, 0.10, 0.10), axes, steel, MAT_TOON);
            }
            if far {
                return;
            }
            // Croisillons, isolateurs et amorces de câbles.
            for k in 0..5 {
                let (y0, y1) = (k as f32 * 3.4, (k + 1) as f32 * 3.4);
                let (w0, w1) = (2.6 - 2.2 * y0 / 17.0, 2.6 - 2.2 * y1 / 17.0);
                for sgn in [-1.0f32, 1.0] {
                    push_log(v, at(-w0, y0, sgn * w0), at(w1, y1, sgn * w1), 0.04, steel, MAT_TOON);
                    push_log(v, at(sgn * w0, y0, -w0), at(sgn * w1, y1, w1), 0.04, steel, MAT_TOON);
                }
            }
            for (x, y) in [(-4.8f32, 17.5f32), (4.8, 17.5), (-3.4, 21.0), (3.4, 21.0)] {
                push_log(v, at(x, y - 1.1, 0.0), at(x, y, 0.0), 0.08, [0.30, 0.44, 0.40, 1.0], MAT_TOON);
                push_log(v, at(x, y - 1.1, -6.0), at(x, y - 1.1, 6.0), 0.02, [0.12, 0.12, 0.13, 1.0], MAT_TOON);
            }
        }
        Swing => {
            if far {
                return;
            }
            // Portique à deux balançoires.
            let paint = [0.86, 0.26, 0.20, 1.0];
            push_log(v, at(-1.5, 2.2, 0.0), at(1.5, 2.2, 0.0), 0.05, paint, MAT_TOON);
            for sx in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    push_log(v, at(sx * 1.5, 2.2, 0.0), at(sx * 1.7, 0.0, sz * 0.9), 0.045, paint, MAT_TOON);
                }
                push_log(v, at(sx * 0.9, 2.2, 0.0), at(sx * 0.9, 0.55, 0.12), 0.012, [0.6, 0.6, 0.62, 1.0], MAT_TOON);
                push_log(v, at(sx * 0.5, 2.2, 0.0), at(sx * 0.5, 0.55, 0.12), 0.012, [0.6, 0.6, 0.62, 1.0], MAT_TOON);
                push_obox(v, at(sx * 0.7, 0.53, 0.12), vec3(0.24, 0.02, 0.10), axes, [0.20, 0.42, 0.72, 1.0], MAT_TOON);
            }
        }
        Steeple => {
            // Clocher : tour carrée de pierre, abat-sons, horloge, flèche d'ardoise et croix.
            let wall = [0.90, 0.88, 0.82, 1.0];
            push_obox(v, at(0.0, 5.5, 0.0), vec3(1.8, 5.5, 1.8), axes, wall, MAT_BRICKS);
            push_obox(v, at(0.0, 11.1, 0.0), vec3(1.95, 0.12, 1.95), axes, [0.80, 0.78, 0.72, 1.0], MAT_PLASTER);
            cone(v, o + Vec3::Y * 11.2, 2.2, 5.6, [0.24, 0.26, 0.32, 1.0], MAT_TILES, 4, 0.785);
            if far {
                return;
            }
            for (dx, dz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let (n, t) = (side * dx + fwd * dz, side * dz + fwd * dx);
                let c = o + n * 1.81;
                // Baie du haut à lames sombres, cadran clair au-dessous.
                push_obox(v, c + Vec3::Y * 9.3, vec3(0.55, 0.85, 0.02), [t, Vec3::Y, n], [0.14, 0.13, 0.13, 1.0], MAT_TOON);
                for k in 0..4 {
                    push_obox(v, c + Vec3::Y * (8.7 + k as f32 * 0.4) + n * 0.03, vec3(0.55, 0.05, 0.03), [t, Vec3::Y, n], [0.50, 0.44, 0.36, 1.0], MAT_TOON);
                }
                cap(v, c + Vec3::Y * 7.2 + n * 0.02, n, 0.55, [0.96, 0.95, 0.90, 1.0], MAT_TOON);
                push_obox(v, c + Vec3::Y * 7.38 + n * 0.04, vec3(0.03, 0.2, 0.01), [t, Vec3::Y, n], [0.1, 0.1, 0.1, 1.0], MAT_TOON);
                push_obox(v, c + Vec3::Y * 7.2 + t * 0.14 + n * 0.04, vec3(0.16, 0.03, 0.01), [t, Vec3::Y, n], [0.1, 0.1, 0.1, 1.0], MAT_TOON);
            }
            // Croix au sommet. (Pas de porte : le clocher n'est pas un bâtiment où l'on entre.)
            push_obox(v, at(0.0, 17.4, 0.0), vec3(0.06, 0.7, 0.06), axes, [0.86, 0.72, 0.30, 1.0], MAT_TOON);
            push_obox(v, at(0.0, 17.65, 0.0), vec3(0.06, 0.06, 0.38), axes, [0.86, 0.72, 0.30, 1.0], MAT_TOON);
        }
        Truck | Pickup | Camper | Bus | Taxi => {
            // Véhicules : une caisse, des vitres sombres, des roues, des feux.
            let glass = [0.10, 0.15, 0.21, 1.0];
            let black = [0.07, 0.07, 0.08, 1.0];
            let wheels = |v: &mut Vec<Vertex>, half: f32, zs: &[f32], r: f32| {
                for z in zs {
                    for x in [-1.0f32, 1.0] {
                        let (a, b) = (at((half - 0.32) * x, r, *z), at(half * x, r, *z));
                        push_log(v, a, b, r, black, MAT_TOON);
                        if !far {
                            cap(v, b, side * x, r, black, MAT_TOON);
                            cap(v, b + side * x * 0.01, side * x, r * 0.5, [0.62, 0.64, 0.68, 1.0], MAT_TOON);
                        }
                    }
                }
            };
            let lamps = |v: &mut Vec<Vertex>, half: f32, len: f32, y: f32| {
                for z in [-1.0f32, 1.0] {
                    for x in [-0.7f32, 0.7] {
                        let lamp = if z > 0.0 { [1.0, 0.95, 0.70, 1.0] } else { [0.85, 0.10, 0.08, 1.0] };
                        push_obox(v, at(x * half, y, (len + 0.01) * z), vec3(0.16, 0.08, 0.02), axes, lamp, MAT_UNLIT);
                    }
                }
            };
            match p.kind {
                Taxi => {
                    let yellow = [0.98, 0.78, 0.10, 1.0];
                    push_obox(v, at(0.0, 0.64, 0.0), vec3(0.92, 0.34, 2.10), axes, yellow, MAT_TOON);
                    push_obox(v, at(0.0, 1.20, -0.25), vec3(0.80, 0.25, 1.05), axes, yellow, MAT_TOON);
                    if far {
                        return;
                    }
                    push_obox(v, at(0.0, 1.19, -0.25), vec3(0.82, 0.17, 0.93), axes, glass, MAT_TOON);
                    push_obox(v, at(0.0, 1.19, -0.25), vec3(0.70, 0.17, 1.07), axes, glass, MAT_TOON);
                    // Damier noir sur les flancs, lumineux sur le toit.
                    for k in 0..8 {
                        let z = -1.75 + k as f32 * 0.5;
                        push_obox(v, at(0.0, 0.70 + if k % 2 == 0 { 0.05 } else { -0.05 }, z), vec3(0.93, 0.05, 0.125), axes, black, MAT_TOON);
                    }
                    push_obox(v, at(0.0, 1.52, -0.25), vec3(0.30, 0.08, 0.12), axes, [1.0, 0.95, 0.60, 1.0], MAT_UNLIT);
                    wheels(v, 0.97, &[-1.35, 1.35], 0.36);
                    lamps(v, 0.92, 2.10, 0.74);
                }
                Pickup => {
                    let paint = rgba(CAR_PAINTS[(rnd(seed, 2) * 6.0) as usize % 6], 1.0);
                    push_obox(v, at(0.0, 0.78, 0.0), vec3(0.98, 0.34, 2.55), axes, paint, MAT_TOON);
                    push_obox(v, at(0.0, 1.40, 0.75), vec3(0.92, 0.30, 0.85), axes, paint, MAT_TOON);
                    if far {
                        return;
                    }
                    push_obox(v, at(0.0, 1.40, 0.75), vec3(0.94, 0.20, 0.72), axes, glass, MAT_TOON);
                    push_obox(v, at(0.0, 1.40, 0.75), vec3(0.80, 0.20, 0.87), axes, glass, MAT_TOON);
                    // Benne ouverte : ridelles et fond sombre.
                    for x in [-0.93f32, 0.93] {
                        push_obox(v, at(x, 1.30, -1.25), vec3(0.05, 0.20, 1.25), axes, paint, MAT_TOON);
                    }
                    push_obox(v, at(0.0, 1.30, -2.50), vec3(0.98, 0.20, 0.05), axes, paint, MAT_TOON);
                    push_obox(v, at(0.0, 1.13, -1.25), vec3(0.88, 0.01, 1.22), axes, [0.16, 0.16, 0.17, 1.0], MAT_TOON);
                    push_obox(v, at(0.0, 0.50, 2.58), vec3(1.0, 0.12, 0.06), axes, [0.55, 0.57, 0.60, 1.0], MAT_TOON);
                    wheels(v, 1.03, &[-1.6, 1.6], 0.42);
                    lamps(v, 0.98, 2.55, 0.86);
                }
                Truck => {
                    let paint = rgba(BOX_PAINTS[(rnd(seed, 2) * 5.0) as usize % 5], 1.0);
                    // Cabine, puis caisse blanche à bande de couleur.
                    push_obox(v, at(0.0, 1.55, 3.35), vec3(1.15, 1.05, 0.90), axes, paint, MAT_TOON);
                    push_obox(v, at(0.0, 1.95, -0.95), vec3(1.25, 1.35, 3.30), axes, [0.94, 0.94, 0.92, 1.0], MAT_TIN);
                    push_obox(v, at(0.0, 0.62, 0.0), vec3(1.05, 0.14, 4.20), axes, [0.16, 0.16, 0.18, 1.0], MAT_TOON);
                    if far {
                        return;
                    }
                    push_obox(v, at(0.0, 1.95, 3.37), vec3(1.17, 0.36, 0.80), axes, glass, MAT_TOON);
                    push_obox(v, at(0.0, 1.95, 3.37), vec3(1.02, 0.36, 0.905), axes, glass, MAT_TOON);
                    for x in [-1.26f32, 1.26] {
                        push_obox(v, at(x, 1.70, -0.95), vec3(0.01, 0.22, 3.30), axes, paint, MAT_TOON);
                    }
                    push_obox(v, at(0.0, 2.70, 4.0), vec3(0.05, 0.6, 0.05), axes, [0.60, 0.62, 0.66, 1.0], MAT_TOON);
                    wheels(v, 1.22, &[-3.2, -2.2, 3.2], 0.50);
                    lamps(v, 1.15, 4.25, 0.95);
                }
                Camper => {
                    let cream = [0.95, 0.93, 0.86, 1.0];
                    let stripe = rgba(CAR_PAINTS[(rnd(seed, 2) * 6.0) as usize % 6], 1.0);
                    push_obox(v, at(0.0, 1.70, -0.40), vec3(1.20, 1.15, 3.05), axes, cream, MAT_TOON);
                    push_obox(v, at(0.0, 1.25, 3.0), vec3(1.10, 0.70, 0.50), axes, cream, MAT_TOON);
                    // Capucine au-dessus de la cabine.
                    push_obox(v, at(0.0, 2.45, 2.9), vec3(1.20, 0.40, 0.65), axes, cream, MAT_TOON);
                    if far {
                        return;
                    }
                    for x in [-1.21f32, 1.21] {
                        push_obox(v, at(x, 1.35, -0.40), vec3(0.01, 0.12, 3.05), axes, stripe, MAT_TOON);
                        push_obox(v, at(x, 1.10, -0.40), vec3(0.01, 0.05, 3.05), axes, stripe, MAT_TOON);
                        for z in [-2.2f32, -0.6, 1.0] {
                            push_obox(v, at(x, 1.95, z), vec3(0.01, 0.30, 0.55), axes, glass, MAT_TOON);
                        }
                    }
                    push_obox(v, at(0.0, 1.55, 3.51), vec3(0.95, 0.30, 0.01), axes, glass, MAT_TOON);
                    push_obox(v, at(1.22, 1.20, -1.5), vec3(0.01, 0.80, 0.34), axes, [0.80, 0.78, 0.72, 1.0], MAT_TOON);
                    push_log(v, at(1.28, 2.75, -2.6), at(1.28, 2.75, 1.4), 0.10, stripe, MAT_TOON);
                    wheels(v, 1.17, &[-2.2, 2.5], 0.42);
                    lamps(v, 1.10, 3.50, 0.95);
                }
                _ => {
                    // Bus : longue caisse à deux tons, vitrage continu, portes.
                    let body = [[0.20, 0.44, 0.72, 1.0], [0.96, 0.72, 0.12, 1.0], [0.80, 0.22, 0.18, 1.0]][(rnd(seed, 2) * 3.0) as usize % 3];
                    push_obox(v, at(0.0, 1.05, 0.0), vec3(1.28, 0.62, 5.55), axes, body, MAT_TOON);
                    push_obox(v, at(0.0, 2.35, 0.0), vec3(1.28, 0.70, 5.55), axes, [0.96, 0.96, 0.94, 1.0], MAT_TOON);
                    if far {
                        return;
                    }
                    push_obox(v, at(0.0, 2.15, 0.0), vec3(1.30, 0.42, 5.20), axes, glass, MAT_TOON);
                    push_obox(v, at(0.0, 2.10, 0.0), vec3(1.10, 0.48, 5.57), axes, glass, MAT_TOON);
                    for k in 0..7 {
                        push_obox(v, at(0.0, 2.15, -4.5 + k as f32 * 1.5), vec3(1.31, 0.44, 0.05), axes, [0.96, 0.96, 0.94, 1.0], MAT_TOON);
                    }
                    for z in [3.9f32, -1.0] {
                        push_obox(v, at(1.30, 1.45, z), vec3(0.01, 0.98, 0.45), axes, [0.16, 0.20, 0.26, 1.0], MAT_TOON);
                    }
                    push_obox(v, at(0.0, 2.92, 5.56), vec3(0.8, 0.12, 0.01), axes, [1.0, 0.80, 0.30, 1.0], MAT_UNLIT);
                    wheels(v, 1.26, &[-3.6, 3.7], 0.48);
                    lamps(v, 1.28, 5.56, 0.80);
                }
            }
        }
        Sofa | Table | Chair | Bed | Shelf | Fridge | Rack | Altar | Counter | Board | Machine | Console | Stove => {
            if far {
                return;
            }
            furniture(v, p.kind, seed, &at, axes);
        }
        Lamp => {
            if far {
                return;
            }
            let iron = [0.16, 0.17, 0.20, 1.0];
            push_log(v, o, o + Vec3::Y * 4.4, 0.07, iron, MAT_TOON);
            push_log(v, o, o + Vec3::Y * 0.5, 0.13, iron, MAT_TOON);
            push_obox(v, at(0.35, 4.38, 0.0), vec3(0.42, 0.04, 0.04), axes, iron, MAT_TOON);
            push_obox(v, at(0.62, 4.30, 0.0), vec3(0.26, 0.06, 0.15), axes, iron, MAT_TOON);
            push_obox(v, at(0.62, 4.22, 0.0), vec3(0.20, 0.03, 0.11), axes, [1.0, 0.93, 0.70, 1.0], MAT_UNLIT);
        }
    }
}

// ------------------------------------------------------------------------
// Bâtiments.

struct Style {
    wall: [f32; 3],
    wall_mat: f32,
    trim: [f32; 3],
    roof: [f32; 3],
    roof_mat: f32,
    floor: [f32; 3],
}

fn style(skin: u8) -> Style {
    let s = |wall, wall_mat, trim, roof, roof_mat, floor| Style { wall, wall_mat, trim, roof, roof_mat, floor };
    let boards = [0.66, 0.48, 0.29];
    match skin & 0x0f {
        1 => s([0.66, 0.28, 0.21], MAT_BRICKS, [0.93, 0.91, 0.86], [0.27, 0.28, 0.33], MAT_TILES, boards),
        2 => s([0.92, 0.85, 0.66], MAT_SIDING, [0.96, 0.95, 0.92], [0.55, 0.22, 0.17], MAT_TILES, boards),
        3 => s([0.52, 0.68, 0.56], MAT_SIDING, [0.95, 0.92, 0.82], [0.30, 0.25, 0.22], MAT_TILES, boards),
        4 => s([0.64, 0.16, 0.13], MAT_SIDING, [0.94, 0.92, 0.88], [0.58, 0.61, 0.65], MAT_TIN, [0.58, 0.44, 0.28]),
        5 => s([0.36, 0.50, 0.64], MAT_TIN, [0.20, 0.24, 0.30], [0.50, 0.53, 0.57], MAT_TIN, [0.50, 0.50, 0.50]),
        6 => s([0.47, 0.25, 0.20], MAT_BRICKS, [0.62, 0.61, 0.58], [0.34, 0.34, 0.36], MAT_PLASTER, [0.48, 0.48, 0.47]),
        7 => s([0.58, 0.38, 0.21], MAT_LOGS, [0.33, 0.21, 0.12], [0.22, 0.34, 0.25], MAT_TILES, boards),
        // Boutique de station-service : murs blancs, bandeau rouge.
        15 => s([0.95, 0.95, 0.93], MAT_PLASTER, [0.84, 0.16, 0.14], [0.84, 0.16, 0.14], MAT_PLASTER, [0.66, 0.66, 0.64]),
        // Église : murs de pierre claire, toit d'ardoise à deux pentes.
        14 => s([0.90, 0.88, 0.82], MAT_BRICKS, [0.50, 0.44, 0.36], [0.24, 0.26, 0.32], MAT_TILES, [0.56, 0.50, 0.42]),
        // Villa moderne blanche, école en brique claire, hôtel beige, motel turquoise, commerce pastel.
        9 => s([0.96, 0.96, 0.94], MAT_PLASTER, [0.20, 0.22, 0.26], [0.86, 0.86, 0.84], MAT_PLASTER, [0.72, 0.60, 0.44]),
        10 => s([0.86, 0.66, 0.36], MAT_BRICKS, [0.95, 0.94, 0.90], [0.36, 0.36, 0.38], MAT_PLASTER, [0.62, 0.56, 0.46]),
        11 => s([0.90, 0.80, 0.62], MAT_PLASTER, [0.52, 0.20, 0.18], [0.44, 0.40, 0.38], MAT_PLASTER, [0.58, 0.30, 0.26]),
        12 => s([0.36, 0.74, 0.72], MAT_SIDING, [0.98, 0.96, 0.90], [0.94, 0.52, 0.42], MAT_PLASTER, [0.56, 0.52, 0.48]),
        13 => s([0.96, 0.78, 0.50], MAT_PLASTER, [0.74, 0.26, 0.22], [0.50, 0.48, 0.46], MAT_PLASTER, [0.60, 0.58, 0.54]),
        _ => s([0.92, 0.90, 0.84], MAT_PLASTER, [0.18, 0.46, 0.52], [0.40, 0.40, 0.43], MAT_PLASTER, [0.60, 0.58, 0.54]),
    }
}

/// Morceau de bâtiment de l'île. `health` (0 à 1) l'assombrit quand il est abîmé.
pub fn house_mesh(v: &mut Vec<Vertex>, p: &Piece, health: f32) {
    let st = style(p.skin);
    let dim = 0.62 + 0.38 * health.clamp(0.0, 1.0);
    let key = p.key;
    let o = key.origin();
    let roof = p.skin & ROOF != 0;
    match key.slot {
        Slot::WallX | Slot::WallZ => {
            let k = LEVEL / CELL;
            // Point du plan du mur : (u le long du mur, v en hauteur de 0 à CELL, décalage en épaisseur).
            let pt = |u: f32, vv: f32, off: f32| if key.slot == Slot::WallX { o + vec3(off, vv * k, u) } else { o + vec3(u, vv * k, off) };
            let nrm = if key.slot == Slot::WallX { Vec3::X } else { Vec3::Z };
            let (wall, trim) = (rgba(st.wall, dim), rgba(st.trim, dim));
            let h = WALL_T * 0.5;
            if let Some(corner) = wall_triangle(p.edit) {
                // Pignon : un vrai triangle, pas un escalier de bandes.
                let all = [(0.0, 0.0), (CELL, 0.0), (0.0, CELL), (CELL, CELL)];
                let kept: Vec<(f32, f32)> = all.iter().enumerate().filter(|(i, _)| *i != corner as usize).map(|(_, c)| *c).collect();
                for sgn in [-1.0f32, 1.0] {
                    tri(v, [pt(kept[0].0, kept[0].1, h * sgn), pt(kept[1].0, kept[1].1, h * sgn), pt(kept[2].0, kept[2].1, h * sgn)], [nrm * sgn; 3], wall, st.wall_mat);
                }
                return;
            }
            let mut rects = Vec::new();
            plane_rects(key, p.edit, &mut rects);
            // Côté intérieur du mur : enduit peint et plinthe, au lieu de la brique ou du bardage.
            let inner = inner_side(key);
            for r in &rects {
                let (a, b) = key.plane_box(*r);
                push_box(v, a, b, wall, st.wall_mat);
                if let (Some(sgn), Some((paint, mat))) = (inner, finish(p.skin)) {
                    let (a, b) = (pt(r[0], r[2], sgn * h), pt(r[1], r[3], sgn * (h + 0.018)));
                    push_box(v, a.min(b), a.max(b), rgba(paint, dim), mat);
                    if r[2] < 0.01 {
                        let (a, b) = (pt(r[0], 0.0, sgn * h), pt(r[1], 0.16 / k, sgn * (h + 0.04)));
                        push_box(v, a.min(b), a.max(b), rgba([0.36, 0.25, 0.16], dim), MAT_TOON);
                    }
                }
            }
            let bar = |v: &mut Vec<Vertex>, u0: f32, u1: f32, v0: f32, v1: f32, depth: f32, col: [f32; 4]| {
                let (a, b) = (pt(u0, v0, -depth), pt(u1, v1, depth));
                push_box(v, a.min(b), a.max(b), col, MAT_TOON);
            };
            // Bandeau en haut du mur.
            let (cols, rows) = key.tiles();
            for c in 0..cols {
                let t = (rows - 1) * cols + c;
                if p.edit & (1 << t) == 0 {
                    let r = key.tile_rect(t);
                    bar(v, r[0], r[1], CELL - 0.16 / k, CELL, h + 0.035, trim);
                }
            }
            // Encadrement des ouvertures : fenêtres (avec appui et croisillons) et portes.
            let open = |c: i32, r: i32| c >= 0 && r >= 0 && c < cols as i32 && r < rows as i32 && p.edit & (1 << (r * cols as i32 + c)) != 0;
            let w = 0.09;
            for t in 0..key.tile_count() {
                if p.edit & (1 << t) == 0 {
                    continue;
                }
                let (c, r) = ((t % cols) as i32, (t / cols) as i32);
                let q = key.tile_rect(t);
                let wv = w / k;
                if !open(c - 1, r) {
                    bar(v, q[0] - w, q[0], q[2], q[3], h + 0.05, trim);
                }
                if !open(c + 1, r) {
                    bar(v, q[1], q[1] + w, q[2], q[3], h + 0.05, trim);
                }
                if !open(c, r + 1) {
                    bar(v, q[0] - w, q[1] + w, q[3], q[3] + wv, h + 0.05, trim);
                }
                let homey = matches!(p.skin & 0x0f, 1 | 2 | 3 | 7 | 8);
                // Volets et auvent : côté rue seulement.
                let out = -inner.unwrap_or(-1.0);
                let outside = |v: &mut Vec<Vertex>, u0: f32, u1: f32, v0: f32, v1: f32, depth: f32, col: [f32; 4]| {
                    let (a, b) = (pt(u0, v0, out * h), pt(u1, v1, out * (h + depth)));
                    push_box(v, a.min(b), a.max(b), col, MAT_TOON);
                };
                if r > 0 && !open(c, r - 1) && homey && !open(c - 1, r) && !open(c + 1, r) {
                    // Volets ouverts de part et d'autre de la fenêtre.
                    let shut = rgba(st.roof, dim * 1.15);
                    outside(v, q[0] - w - 0.42, q[0] - w - 0.02, q[2], q[3], 0.04, shut);
                    outside(v, q[1] + w + 0.02, q[1] + w + 0.42, q[2], q[3], 0.04, shut);
                }
                if r == 0 && !open(c, r + 1) && homey {
                    // Petit auvent au-dessus de la porte.
                    outside(v, q[0] - 0.30, q[1] + 0.30, q[3] + wv, q[3] + wv + 0.10 / k, 0.60, rgba(st.roof, dim));
                }
                if r > 0 && !open(c, r - 1) {
                    // Fenêtre : appui débordant et croisillons.
                    bar(v, q[0] - 0.16, q[1] + 0.16, q[2] - wv, q[2], h + 0.12, trim);
                    let (um, vm) = ((q[0] + q[1]) * 0.5, (q[2] + q[3]) * 0.5);
                    bar(v, um - 0.025, um + 0.025, q[2], q[3], 0.03, trim);
                    bar(v, q[0], q[1], vm - 0.025 / k, vm + 0.025 / k, 0.03, trim);
                }
            }
        }
        Slot::Floor => {
            let (col, mat) = if roof { (rgba(st.roof, dim), st.roof_mat) } else { (rgba(st.floor, dim), MAT_BOARDS) };
            let mut rects = Vec::new();
            plane_rects(key, p.edit, &mut rects);
            for r in &rects {
                let (a, b) = key.plane_box(*r);
                // Légèrement relevé : le plancher du rez-de-chaussée ne se confond pas avec le sol.
                push_box(v, a, b + Vec3::Y * 0.035, col, mat);
            }
        }
        Slot::Ramp | Slot::Cone => {
            // Bas de la pente, sens de montée et axe transversal.
            let (low, dir, across) = match p.rot % 4 {
                0 => (o, Vec3::X, Vec3::Z),
                1 => (o, Vec3::Z, Vec3::X),
                2 => (o + Vec3::X * CELL, Vec3::NEG_X, Vec3::Z),
                _ => (o + Vec3::Z * CELL, Vec3::NEG_Z, Vec3::X),
            };
            if roof {
                // Pan de toit : une dalle inclinée qui déborde en bas, et le faîtage en haut.
                let col = rgba(st.roof, dim);
                let rise = dir * CELL + Vec3::Y * LEVEL;
                let slope = rise.normalize();
                let n = across.cross(slope).normalize();
                let n = if n.y < 0.0 { -n } else { n };
                let (eave, thick) = (0.45, 0.16);
                let (l0, l1) = (low - slope * eave, low + across * CELL - slope * eave);
                let (h0, h1) = (low + rise, low + across * CELL + rise);
                let up = n * thick;
                quad(v, [l0 + up, l1 + up, h1 + up, h0 + up], n, col, st.roof_mat);
                quad(v, [l0, l1, h1, h0], -n, rgba(st.floor, dim * 0.8), MAT_BOARDS);
                quad(v, [l0, l1, l1 + up, l0 + up], -slope, rgba(st.trim, dim), MAT_TOON);
                for (a, b, out) in [(l0, h0, -across), (l1, h1, across)] {
                    quad(v, [a, b, b + up, a + up], out, rgba(st.trim, dim), MAT_TOON);
                }
                // Une cheminée de brique sur certains pans.
                let pick = (key.x as i32 * 7 + key.z as i32 * 13 + key.y as i32 * 5).rem_euclid(6);
                if pick == 0 && st.roof_mat == MAT_TILES {
                    let c = low + rise * 0.55 + across * CELL * 0.5;
                    push_box(v, c + vec3(-0.34, -0.6, -0.34), c + vec3(0.34, 1.25, 0.34), rgba([0.60, 0.27, 0.21], dim), MAT_BRICKS);
                    push_box(v, c + vec3(-0.42, 1.25, -0.42), c + vec3(0.42, 1.40, 0.42), rgba([0.30, 0.29, 0.30], dim), MAT_TOON);
                }
                let ridge = (h0 + h1) * 0.5 + Vec3::Y * 0.12;
                push_obox(v, ridge, vec3(CELL * 0.5, 0.11, 0.24), [across, Vec3::Y, dir], rgba(st.roof, dim * 0.78), MAT_TOON);
            } else {
                // Escalier intérieur : huit marches pleines.
                let col = rgba(st.floor, dim);
                if p.edit != 0 {
                    // Escalier tournant (tours) : les volées et le palier, tels que le jeu les calcule.
                    for q in shared::world::ramp_quads(key, p.rot, p.edit) {
                        let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::Y);
                        let n = if n.y < 0.0 { -n } else { n };
                        quad(v, q, n, col, MAT_BOARDS);
                        quad(v, [q[3] - Vec3::Y * 0.12, q[2] - Vec3::Y * 0.12, q[1] - Vec3::Y * 0.12, q[0] - Vec3::Y * 0.12], -n, rgba(st.floor, dim * 0.7), MAT_BOARDS);
                    }
                    return;
                }
                const STEPS: usize = 8;
                for i in 0..STEPS {
                    let (f0, f1) = (i as f32 / STEPS as f32, (i + 1) as f32 / STEPS as f32);
                    let c = low + dir * CELL * (f0 + f1) * 0.5 + across * CELL * 0.5 + Vec3::Y * (LEVEL * f1 * 0.5 + LEVEL * f0 * 0.5 - 0.1);
                    let half = vec3(CELL * 0.5 / STEPS as f32, LEVEL * 0.5 / STEPS as f32 + 0.1, CELL * 0.5 - 0.05);
                    push_obox(v, c, half, [dir, Vec3::Y, across], col, MAT_BOARDS);
                }
            }
        }
    }
}

/// Version lointaine d'un bâtiment entier : ses murs en un seul bloc et son toit, dans les
/// couleurs de son style. Remplace ses dizaines de morceaux quand il est hors de portée
/// de chargement (l'équivalent d'un « HLOD »).
pub fn building_proxy(v: &mut Vec<Vertex>, b: &shared::world::Building) {
    let st = style(b.style);
    let (x0, z0) = (b.x as f32 * CELL, b.z as f32 * CELL);
    let (x1, z1) = ((b.x + b.w) as f32 * CELL, (b.z + b.d) as f32 * CELL);
    let (y0, y1) = (b.y as f32 * LEVEL, (b.y + b.levels) as f32 * LEVEL);
    let h = WALL_T * 0.5;
    push_box(v, vec3(x0 - h, y0 - 0.5, z0 - h), vec3(x1 + h, y1, z1 + h), rgba(st.wall, 1.0), st.wall_mat);
    // Bandeau entre les étages.
    for l in 1..=b.levels {
        let y = y0 + l as f32 * LEVEL;
        push_box(v, vec3(x0 - h - 0.04, y - 0.16, z0 - h - 0.04), vec3(x1 + h + 0.04, y, z1 + h + 0.04), rgba(st.trim, 1.0), MAT_TOON);
    }
    let roof = rgba(st.roof, 1.0);
    if b.flat_roof() {
        push_box(v, vec3(x0 - h, y1, z0 - h), vec3(x1 + h, y1 + 0.2, z1 + h), roof, st.roof_mat);
        return;
    }
    // Deux pans qui montent d'un étage sur une cellule, un plat entre eux si le bâtiment est profond.
    let (za, zb) = (z0 + CELL, z1 - CELL);
    let top = y1 + LEVEL;
    let eave = 0.45;
    let k = LEVEL / CELL;
    for (zl, zh, out) in [(z0 - eave, za, Vec3::NEG_Z), (z1 + eave, zb, Vec3::Z)] {
        let yl = y1 - eave * k + 0.16;
        let n = (out * LEVEL + Vec3::Y * CELL).normalize();
        quad(v, [vec3(x0, yl, zl), vec3(x1, yl, zl), vec3(x1, top + 0.16, zh), vec3(x0, top + 0.16, zh)], n, roof, st.roof_mat);
    }
    if zb > za + 0.01 {
        quad(v, [vec3(x0, top + 0.16, za), vec3(x1, top + 0.16, za), vec3(x1, top + 0.16, zb), vec3(x0, top + 0.16, zb)], Vec3::Y, roof, st.roof_mat);
    }
    // Pignons.
    let wall = rgba(st.wall, 1.0);
    for (x, out) in [(x0 - h, Vec3::NEG_X), (x1 + h, Vec3::X)] {
        tri(v, [vec3(x, y1, z0), vec3(x, y1, za), vec3(x, top, za)], [out; 3], wall, st.wall_mat);
        tri(v, [vec3(x, y1, z1), vec3(x, y1, zb), vec3(x, top, zb)], [out; 3], wall, st.wall_mat);
        if zb > za + 0.01 {
            quad(v, [vec3(x, y1, za), vec3(x, y1, zb), vec3(x, top, zb), vec3(x, top, za)], out, wall, st.wall_mat);
        }
    }
}

/// Végétation basse d'une zone de décor (dessinée seulement tout près du joueur) : touffes
/// de cinq brins sombres au pied et clairs à la pointe, fleurs çà et là, roseaux au bord
/// de l'eau. Tout ondule au vent. Rien sur les chemins, les rues ni dans les bâtiments.
pub fn grass_mesh(v: &mut Vec<Vertex>, zx: usize, zz: usize, zone: f32) {
    use shared::terrain::{ground, hash, noise, road_dist, street_dist};
    let step = 2.0;
    let n = (zone / step) as i32;
    // Brin : un triangle effilé, visible des deux côtés, souple à la pointe.
    let blade = |v: &mut Vec<Vertex>, base: Vec3, tip: Vec3, w: f32, dark: [f32; 4], light: [f32; 4], phase: f32| {
        let side = (tip - base).cross(Vec3::Y).normalize_or(Vec3::X) * w;
        let (l, r) = (base - side, base + side);
        for order in [[l, r, tip], [r, l, tip]] {
            v.push(leafy(order[0], Vec3::Y, dark, MAT_LEAVES, 0.0, phase));
            v.push(leafy(order[1], Vec3::Y, dark, MAT_LEAVES, 0.0, phase));
            v.push(leafy(order[2], Vec3::Y, light, MAT_LEAVES, 1.5, phase));
        }
    };
    for j in 0..n {
        for i in 0..n {
            let (ci, cj) = (zx as i32 * 1000 + i, zz as i32 * 1000 + j);
            let x = zx as f32 * zone + (i as f32 + hash(ci, cj, 161)) * step;
            let z = zz as f32 * zone + (j as f32 + hash(ci, cj, 162)) * step;
            let y = ground(x, z);
            let (sa, sb) = street_dist(x, z);
            if y < 0.3 || (ground(x + 1.0, z) - y).abs() > 0.55 || (ground(x, z + 1.0) - y).abs() > 0.55 || road_dist(x, z) < 4.6 || shared::terrain::apron_dist(x, z) < 4.4 || { let (a, b) = shared::terrain::walk_dist(x, z); a.min(b) < 1.7 } || sa.min(sb) < 6.3 || shared::props::in_building(x, z, 0.5) {
                continue;
            }
            let phase = hash(ci, cj, 169) * TAU;
            let tone = 0.85 + 0.3 * hash(ci, cj, 163);
            if y < 1.5 {
                // Rive : une touffe de roseaux hauts, certains coiffés d'un épi brun.
                if hash(ci, cj, 165) < 0.45 {
                    let (dark, light) = ([0.14 * tone, 0.32 * tone, 0.12 * tone, 1.0], [0.42 * tone, 0.62 * tone, 0.22 * tone, 1.0]);
                    for b in 0..5u32 {
                        let a = hash(ci, cj, 180 + b) * TAU;
                        let base = vec3(x + a.cos() * 0.16, y - 0.05, z + a.sin() * 0.16);
                        let h = 0.9 + 0.8 * hash(ci, cj, 186 + b);
                        let tip = base + vec3(a.cos() * 0.14, h, a.sin() * 0.14);
                        blade(v, base, tip, 0.035, dark, light, phase);
                        if b % 2 == 0 {
                            let c = tip - Vec3::Y * 0.12;
                            for q in [vec3(-0.03, -0.10, -0.03), vec3(0.03, 0.10, 0.03)].windows(2) {
                                let (a2, b2) = (c + q[0], c + q[1]);
                                push_box(v, a2, b2, [0.36, 0.22, 0.12, 1.0], MAT_TOON);
                            }
                        }
                    }
                }
                continue;
            }
            let lush = noise(x / 34.0, z / 34.0, 171);
            if lush < 0.20 {
                // Sol nu par endroits : seulement un caillou de temps en temps.
                if hash(ci, cj, 195) < 0.10 {
                    let r = 0.07 + 0.09 * hash(ci, cj, 196);
                    chunk(v, vec3(x, y + r * 0.3, z), vec3(r * 1.3, r, r), [0.56, 0.54, 0.50], (ci as u32).wrapping_mul(31).wrapping_add(cj as u32), 0, y);
                }
                continue;
            }
            let (dark, light) = ([0.13 * tone, 0.36 * tone, 0.09 * tone, 1.0], [0.34 * tone, 0.66 * tone, 0.16 * tone, 1.0]);
            // Hautes herbes là où le pré est le plus dru.
            let tall = if lush > 0.62 { 1.0 + 1.3 * (lush - 0.62) / 0.38 } else { 1.0 };
            for b in 0..if lush > 0.62 { 7u32 } else { 5 } {
                let a = hash(ci, cj, 164 + b) * TAU;
                let dir = vec3(a.cos(), 0.0, a.sin());
                let base = vec3(x, y - 0.03, z) + dir * 0.09;
                let h = (0.38 + 0.46 * hash(ci, cj, 170 + b)) * tall;
                blade(v, base, base + Vec3::Y * h + dir * (0.10 + 0.22 * hash(ci, cj, 176 + b)), 0.065, dark, light, phase);
            }
            // Fleur : une tige et quatre pétales autour d'un cœur.
            let pick = hash(ci, cj, 190);
            if pick < 0.30 && noise(x / 55.0, z / 55.0, 173) > 0.38 {
                // Bouquet : une à trois fleurs de la même couleur, selon le coin de pré.
                let petal = [[0.98, 0.86, 0.22, 1.0], [0.97, 0.97, 0.99, 1.0], [0.92, 0.30, 0.34, 1.0], [0.66, 0.46, 0.92, 1.0], [0.98, 0.58, 0.20, 1.0], [0.42, 0.62, 0.96, 1.0]][((noise(x / 21.0, z / 21.0, 174) * 12.0) as usize + (pick * 40.0) as usize % 2) % 6];
                for f in 0..1 + (pick * 10.0) as u32 % 3 {
                    let fa = hash(ci, cj, 192 + f) * TAU;
                    let fd = 0.10 + 0.28 * f as f32;
                    let top = vec3(x + fa.cos() * fd, y + 0.36 + 0.26 * hash(ci, cj, 191 + f * 3), z + fa.sin() * fd);
                    blade(v, vec3(top.x, y, top.z), top, 0.012, [0.16, 0.40, 0.12, 1.0], [0.30, 0.56, 0.18, 1.0], phase);
                    for k in 0..5 {
                        let a = k as f32 * 1.257;
                        let (p0, p1, p2) = (top, top + vec3(a.cos() * 0.10, 0.025, a.sin() * 0.10), top + vec3((a + 0.9).cos() * 0.09, 0.025, (a + 0.9).sin() * 0.09));
                        for order in [[p0, p1, p2], [p0, p2, p1]] {
                            for q in order {
                                v.push(leafy(q, Vec3::Y, petal, MAT_TOON, 1.5, phase));
                            }
                        }
                    }
                    push_box(v, top - Vec3::splat(0.022) + Vec3::Y * 0.02, top + Vec3::splat(0.022) + Vec3::Y * 0.02, [0.96, 0.78, 0.18, 1.0], MAT_TOON);
                }
            }
        }
    }
}

/// Côté intérieur d'un mur de bâtiment : +1 ou -1 le long de sa normale, s'il est sur le
/// pourtour d'un bâtiment de l'île.
fn inner_side(key: shared::world::PieceKey) -> Option<f32> {
    use std::collections::HashMap;
    static EDGES: std::sync::OnceLock<HashMap<(Slot, i16, i16), f32>> = std::sync::OnceLock::new();
    let edges = EDGES.get_or_init(|| {
        let mut m = HashMap::new();
        for b in shared::world::island_buildings() {
            for z in b.z..b.z + b.d {
                m.insert((Slot::WallX, b.x as i16, z as i16), 1.0);
                m.insert((Slot::WallX, (b.x + b.w) as i16, z as i16), -1.0);
            }
            for x in b.x..b.x + b.w {
                m.insert((Slot::WallZ, x as i16, b.z as i16), 1.0);
                m.insert((Slot::WallZ, x as i16, (b.z + b.d) as i16), -1.0);
            }
        }
        m
    });
    edges.get(&(key.slot, key.x, key.z)).copied()
}

/// Finition intérieure des murs selon le style : couleur et matière. Aucune pour les
/// hangars en tôle et les chalets en rondins, qui gardent leur matière des deux côtés.
fn finish(skin: u8) -> Option<([f32; 3], f32)> {
    Some(match skin & 0x0f {
        1 => ([0.94, 0.89, 0.76], MAT_PLASTER),
        2 => ([0.76, 0.86, 0.90], MAT_PLASTER),
        3 => ([0.95, 0.92, 0.84], MAT_PLASTER),
        4 => ([0.64, 0.48, 0.30], MAT_BOARDS),
        6 => ([0.72, 0.72, 0.70], MAT_PLASTER),
        8 | 9 | 11 | 13 | 14 | 15 => ([0.96, 0.95, 0.92], MAT_PLASTER),
        10 => ([0.90, 0.92, 0.80], MAT_PLASTER),
        12 => ([0.96, 0.90, 0.80], MAT_PLASTER),
        _ => return None,
    })
}

const FABRICS: [[f32; 3]; 5] = [[0.16, 0.50, 0.56], [0.74, 0.24, 0.20], [0.86, 0.66, 0.20], [0.36, 0.42, 0.66], [0.40, 0.58, 0.34]];

/// Mobilier : canapé, table, chaise, lit, bibliothèque, réfrigérateur, rayonnage.
/// `at(x, y, z)` place un point dans le repère du meuble (z vers l'avant du meuble).
fn furniture(v: &mut Vec<Vertex>, kind: PropKind, seed: u32, at: &dyn Fn(f32, f32, f32) -> Vec3, axes: [Vec3; 3]) {
    use PropKind::*;
    let wood = rgba([0.56, 0.38, 0.22], 0.9 + 0.2 * rnd(seed, 1));
    let dark = rgba([0.34, 0.22, 0.13], 1.0);
    let cloth = FABRICS[(rnd(seed, 2) * 5.0) as usize % 5];
    let mut bx = |c: Vec3, half: Vec3, col: [f32; 4], mat: f32| push_obox(v, c, half, axes, col, mat);
    match kind {
        Altar => {
            // Autel : table de pierre sur un socle, nappe blanche, croix dorée et deux cierges.
            let stone = [0.84, 0.82, 0.76, 1.0];
            bx(at(0.0, 0.10, 0.0), vec3(1.0, 0.10, 0.55), [0.70, 0.68, 0.62, 1.0], MAT_STONE);
            bx(at(0.0, 0.55, 0.0), vec3(0.85, 0.35, 0.40), stone, MAT_STONE);
            bx(at(0.0, 0.93, 0.0), vec3(0.92, 0.03, 0.46), [0.97, 0.96, 0.93, 1.0], MAT_TOON);
            bx(at(0.0, 1.45, -0.25), vec3(0.04, 0.48, 0.04), [0.86, 0.72, 0.30, 1.0], MAT_TOON);
            bx(at(0.0, 1.62, -0.25), vec3(0.22, 0.04, 0.04), [0.86, 0.72, 0.30, 1.0], MAT_TOON);
            for x in [-0.6f32, 0.6] {
                bx(at(x, 1.12, 0.0), vec3(0.03, 0.16, 0.03), [0.96, 0.95, 0.90, 1.0], MAT_TOON);
                bx(at(x, 1.31, 0.0), vec3(0.02, 0.03, 0.02), [1.0, 0.80, 0.30, 1.0], MAT_UNLIT);
            }
            return;
        }
        Counter => {
            // Comptoir : meuble en bois, plateau clair, caisse enregistreuse.
            bx(at(0.0, 0.50, 0.0), vec3(1.1, 0.50, 0.30), wood, MAT_BOARDS);
            bx(at(0.0, 1.03, 0.0), vec3(1.16, 0.03, 0.36), [0.90, 0.88, 0.82, 1.0], MAT_TOON);
            bx(at(0.55, 1.20, 0.0), vec3(0.20, 0.14, 0.18), [0.22, 0.24, 0.28, 1.0], MAT_TOON);
            bx(at(0.55, 1.36, -0.05), vec3(0.16, 0.05, 0.02), [0.50, 0.90, 0.60, 1.0], MAT_UNLIT);
            return;
        }
        Board => {
            // Tableau noir dans son cadre, avec sa réglette à craies.
            bx(at(0.0, 1.35, 0.0), vec3(1.2, 0.62, 0.03), dark, MAT_BOARDS);
            bx(at(0.0, 1.35, 0.035), vec3(1.12, 0.54, 0.005), [0.10, 0.20, 0.16, 1.0], MAT_TOON);
            bx(at(0.0, 0.72, 0.08), vec3(1.1, 0.02, 0.06), wood, MAT_BOARDS);
            bx(at(-0.4, 0.75, 0.08), vec3(0.06, 0.012, 0.012), [0.96, 0.96, 0.94, 1.0], MAT_TOON);
            return;
        }
        Machine => {
            // Machine d'atelier : bâti peint, carter, volant et voyant.
            let paint = BOX_PAINTS[(rnd(seed, 2) * 5.0) as usize % 5];
            bx(at(0.0, 0.50, 0.0), vec3(1.1, 0.50, 0.78), rgba(paint, 0.9), MAT_TOON);
            bx(at(-0.3, 1.25, 0.0), vec3(0.72, 0.28, 0.60), [0.62, 0.64, 0.68, 1.0], MAT_TIN);
            bx(at(0.75, 1.35, 0.0), vec3(0.24, 0.36, 0.40), rgba(paint, 1.0), MAT_TOON);
            bx(at(0.75, 1.62, 0.41), vec3(0.06, 0.06, 0.01), [1.0, 0.36, 0.20, 1.0], MAT_UNLIT);
            bx(at(-0.9, 0.9, 0.80), vec3(0.22, 0.22, 0.03), [0.16, 0.16, 0.18, 1.0], MAT_TOON);
            return;
        }
        Console => {
            // Pupitre de commande : meuble incliné, écrans et voyants allumés.
            bx(at(0.0, 0.42, 0.0), vec3(1.0, 0.42, 0.40), [0.60, 0.62, 0.66, 1.0], MAT_TOON);
            bx(at(0.0, 0.90, 0.05), vec3(1.0, 0.07, 0.36), [0.30, 0.32, 0.36, 1.0], MAT_TOON);
            bx(at(0.0, 1.15, -0.30), vec3(1.0, 0.20, 0.06), [0.22, 0.24, 0.28, 1.0], MAT_TOON);
            for (k, x) in [-0.62f32, 0.0, 0.62].into_iter().enumerate() {
                bx(at(x, 1.15, -0.235), vec3(0.24, 0.14, 0.005), [[0.30, 0.90, 0.60, 1.0], [0.40, 0.70, 1.0, 1.0], [1.0, 0.75, 0.30, 1.0]][k], MAT_UNLIT);
                bx(at(x, 0.975, 0.12), vec3(0.20, 0.004, 0.06), [0.90, 0.30, 0.25, 1.0], MAT_UNLIT);
            }
            return;
        }
        Stove => {
            // Cuisinière : four vitré, quatre plaques, bandeau de boutons.
            bx(at(0.0, 0.45, 0.0), vec3(0.36, 0.45, 0.32), [0.93, 0.93, 0.92, 1.0], MAT_TOON);
            bx(at(0.0, 0.40, 0.325), vec3(0.26, 0.22, 0.005), [0.10, 0.11, 0.13, 1.0], MAT_TOON);
            bx(at(0.0, 0.905, 0.0), vec3(0.36, 0.01, 0.32), [0.14, 0.14, 0.16, 1.0], MAT_TOON);
            for (x, z) in [(-0.17f32, -0.14f32), (0.17, -0.14), (-0.17, 0.14), (0.17, 0.14)] {
                bx(at(x, 0.92, z), vec3(0.10, 0.004, 0.10), [0.32, 0.32, 0.34, 1.0], MAT_TOON);
            }
            bx(at(0.0, 0.80, 0.325), vec3(0.30, 0.03, 0.005), [0.60, 0.62, 0.66, 1.0], MAT_TOON);
            return;
        }
        _ => {}
    }
    match kind {
        Sofa => {
            bx(at(0.0, 0.16, 0.0), vec3(1.0, 0.16, 0.44), dark, MAT_TOON);
            bx(at(0.0, 0.42, 0.06), vec3(0.82, 0.11, 0.36), rgba(cloth, 1.0), MAT_TOON);
            bx(at(0.0, 0.62, -0.34), vec3(0.98, 0.34, 0.10), rgba(cloth, 0.9), MAT_TOON);
            for x in [-0.92f32, 0.92] {
                bx(at(x, 0.42, 0.0), vec3(0.09, 0.22, 0.44), rgba(cloth, 0.82), MAT_TOON);
            }
            for x in [-0.40f32, 0.40] {
                bx(at(x, 0.66, -0.18), vec3(0.34, 0.20, 0.08), rgba(cloth, 1.12), MAT_TOON);
            }
        }
        Table => {
            bx(at(0.0, 0.76, 0.0), vec3(0.80, 0.04, 0.50), wood, MAT_BOARDS);
            for (x, z) in [(-0.72f32, -0.42f32), (0.72, -0.42), (-0.72, 0.42), (0.72, 0.42)] {
                bx(at(x, 0.36, z), vec3(0.04, 0.36, 0.04), dark, MAT_TOON);
            }
            // Vaisselle.
            bx(at(-0.25, 0.83, 0.05), vec3(0.11, 0.015, 0.11), [0.93, 0.93, 0.90, 1.0], MAT_TOON);
            bx(at(0.30, 0.86, -0.10), vec3(0.05, 0.06, 0.05), rgba(cloth, 1.0), MAT_TOON);
        }
        Chair => {
            bx(at(0.0, 0.45, 0.0), vec3(0.22, 0.03, 0.22), wood, MAT_BOARDS);
            bx(at(0.0, 0.72, -0.20), vec3(0.22, 0.26, 0.025), wood, MAT_BOARDS);
            for (x, z) in [(-0.19f32, -0.19f32), (0.19, -0.19), (-0.19, 0.19), (0.19, 0.19)] {
                bx(at(x, 0.22, z), vec3(0.025, 0.22, 0.025), dark, MAT_TOON);
            }
        }
        Bed => {
            bx(at(0.0, 0.18, 0.0), vec3(0.60, 0.18, 1.0), dark, MAT_TOON);
            bx(at(0.0, 0.44, 0.0), vec3(0.56, 0.09, 0.96), [0.94, 0.93, 0.90, 1.0], MAT_TOON);
            bx(at(0.0, 0.50, 0.22), vec3(0.58, 0.07, 0.72), rgba(cloth, 1.0), MAT_TOON);
            bx(at(0.0, 0.58, -0.74), vec3(0.34, 0.06, 0.16), [0.98, 0.98, 0.96, 1.0], MAT_TOON);
            bx(at(0.0, 0.55, -0.98), vec3(0.62, 0.55, 0.04), wood, MAT_BOARDS);
        }
        Shelf => {
            bx(at(0.0, 1.0, -0.17), vec3(0.60, 1.0, 0.02), dark, MAT_TOON);
            for x in [-0.58f32, 0.58] {
                bx(at(x, 1.0, 0.0), vec3(0.025, 1.0, 0.19), wood, MAT_BOARDS);
            }
            for k in 0..5u32 {
                let y = 0.04 + k as f32 * 0.48;
                bx(at(0.0, y, 0.0), vec3(0.58, 0.025, 0.19), wood, MAT_BOARDS);
                if k < 4 {
                    // Une rangée de livres de couleurs et de tailles variées.
                    let mut x = -0.52;
                    let mut i = 0u32;
                    while x < 0.46 {
                        let w = 0.035 + 0.035 * rnd(seed, 20 + k * 16 + i);
                        let hgt = 0.14 + 0.07 * rnd(seed, 60 + k * 16 + i);
                        let col = FABRICS[(rnd(seed, 100 + k * 16 + i) * 5.0) as usize % 5];
                        bx(at(x + w, y + 0.025 + hgt, 0.02), vec3(w, hgt, 0.13), rgba(col, 0.95), MAT_TOON);
                        x += 2.0 * w + 0.012;
                        i += 1;
                        if rnd(seed, 140 + k * 16 + i) < 0.12 {
                            x += 0.16;
                        }
                    }
                }
            }
        }
        Fridge => {
            bx(at(0.0, 0.90, 0.0), vec3(0.36, 0.90, 0.33), [0.90, 0.92, 0.93, 1.0], MAT_TOON);
            bx(at(0.0, 1.22, 0.335), vec3(0.34, 0.012, 0.004), [0.55, 0.57, 0.60, 1.0], MAT_TOON);
            for y in [0.70f32, 1.50] {
                bx(at(-0.27, y, 0.35), vec3(0.018, 0.20, 0.018), [0.60, 0.62, 0.65, 1.0], MAT_TOON);
            }
        }
        Rack => {
            let steel = [0.36, 0.42, 0.52, 1.0];
            for (x, z) in [(-0.96f32, -0.30f32), (0.96, -0.30), (-0.96, 0.30), (0.96, 0.30)] {
                bx(at(x, 1.1, z), vec3(0.035, 1.1, 0.035), steel, MAT_TOON);
            }
            for k in 0..4u32 {
                let y = 0.12 + k as f32 * 0.66;
                bx(at(0.0, y, 0.0), vec3(0.98, 0.03, 0.33), [0.62, 0.50, 0.34, 1.0], MAT_BOARDS);
                // Cartons.
                for i in 0..3u32 {
                    if k < 3 && rnd(seed, 30 + k * 4 + i) < 0.7 {
                        let s = 0.16 + 0.07 * rnd(seed, 50 + k * 4 + i);
                        bx(at(-0.6 + i as f32 * 0.6, y + 0.03 + s, 0.0), vec3(s + 0.05, s, 0.24), rgba([0.74, 0.58, 0.36], 0.9 + 0.2 * rnd(seed, 70 + k * 4 + i)), MAT_TOON);
                    }
                }
            }
        }
        _ => {}
    }
}

/// Couleur du toit d'un style de bâtiment (pour la carte).
pub fn roof_color(skin: u8) -> [f32; 3] {
    style(skin).roof
}

/// Ellipsoïde orienté, lisse : `axes` = (avant, haut, côté) et leurs rayons. La couleur
/// dépend du fuseau (tour) et de la tranche (longueur) ; le dessous est assombri.
fn ellipsoid(v: &mut Vec<Vertex>, c: Vec3, axes: [Vec3; 3], radii: Vec3, around: usize, along: usize, color: &dyn Fn(usize, usize) -> [f32; 3]) {
    let point = |i: usize, j: usize| {
        let (phi, th) = (j as f32 / along as f32 * PI, (i % around) as f32 / around as f32 * TAU);
        let d = vec3(phi.cos(), phi.sin() * th.cos(), phi.sin() * th.sin());
        let p = c + axes[0] * d.x * radii.x + axes[1] * d.y * radii.y + axes[2] * d.z * radii.z;
        let n = (axes[0] * d.x / radii.x + axes[1] * d.y / radii.y + axes[2] * d.z / radii.z).normalize_or(Vec3::Y);
        (p, n, 0.80 + 0.22 * (d.y * 0.5 + 0.5))
    };
    for j in 0..along {
        for i in 0..around {
            let (a, b, c2, d) = (point(i, j), point(i + 1, j), point(i + 1, j + 1), point(i, j + 1));
            let base = color(i, j);
            let col = |k: f32| [base[0] * k, base[1] * k, base[2] * k, 1.0];
            if j > 0 {
                tri_sway(v, [a.0, b.0, c2.0], [a.1, b.1, c2.1], [col(a.2), col(b.2), col(c2.2)], MAT_TOON, [0.0; 3], 0.0);
            }
            if j + 1 < along {
                tri_sway(v, [a.0, c2.0, d.0], [a.1, c2.1, d.1], [col(a.2), col(c2.2), col(d.2)], MAT_TOON, [0.0; 3], 0.0);
            }
        }
    }
}

/// Quadrilatère visible des deux côtés (toile, voile), plus sombre dessous.
fn cloth(v: &mut Vec<Vertex>, p: [Vec3; 4], col: [f32; 3]) {
    let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Y);
    let n = if n.y < 0.0 { -n } else { n };
    quad(v, p, n, rgba(col, 1.0), MAT_TOON);
    quad(v, [p[3], p[2], p[1], p[0]], -n, rgba(col, 0.62), MAT_TOON);
}

/// Planeur ouvert au-dessus d'un joueur : une aile delta en toile à panneaux de couleurs,
/// tendue sur une armature (bords d'attaque, quille, barre transversale), avec son trapèze
/// de pilotage où les mains se posent, ses câbles et ses rubans.
pub fn glider_mesh(v: &mut Vec<Vertex>, at: Vec3, yaw: f32, col: [f32; 3], time: f32) {
    let fwd = vec3(yaw.sin(), 0.0, yaw.cos());
    let side = fwd.cross(Vec3::Y);
    let top = at + Vec3::Y * 2.62;
    let flutter = (time * 9.0).sin() * 0.03;
    let (nose, tail) = (top + fwd * 1.55 + Vec3::Y * 0.10, top - fwd * 1.15);
    let tube = [0.17, 0.18, 0.21, 1.0];
    let white = [0.95, 0.94, 0.90];
    let deep = [col[0] * 0.55, col[1] * 0.55, col[2] * 0.55];
    for sgn in [-1.0f32, 1.0] {
        let tip = top + side * (2.75 * sgn) - fwd * 0.95 + Vec3::Y * 0.28;
        // Quatre panneaux en éventail du nez vers le bord de fuite, gonflés par l'air.
        const PANELS: usize = 4;
        for k in 0..PANELS {
            let edge = |t: f32| {
                let p = tip.lerp(tail, t);
                // Bord de fuite festonné : il remonte entre deux lattes.
                p + Vec3::Y * (-(t * PI * PANELS as f32).sin().abs() * 0.10 + flutter * (1.0 - t))
            };
            let (t0, t1) = (k as f32 / PANELS as f32, (k + 1) as f32 / PANELS as f32);
            let belly = Vec3::Y * 0.14;
            let (e0, e1) = (edge(t0), edge(t1));
            let (m0, m1) = (nose.lerp(e0, 0.55) + belly, nose.lerp(e1, 0.55) + belly);
            let paint = [col, white, col, deep][k];
            cloth(v, [nose, m0, m1, nose], paint);
            cloth(v, [m0, e0, e1, m1], paint);
            // Latte entre deux panneaux.
            if k > 0 {
                push_log(v, nose, e0, 0.012, tube, MAT_TOON);
            }
        }
        push_log(v, nose, tip, 0.04, tube, MAT_TOON);
        // Câbles du trapèze vers le bout de l'aile, et ruban au bout.
        let grip = at + Vec3::Y * 1.98 + side * (0.45 * sgn) + fwd * 0.10;
        push_log(v, grip, tip, 0.010, tube, MAT_TOON);
        push_log(v, grip, nose, 0.010, tube, MAT_TOON);
        let wave = (time * 11.0 + sgn).sin() * 0.12;
        cloth(v, [tip, tip - fwd * 0.5 + Vec3::Y * wave, tip - fwd * 0.95 - Vec3::Y * wave * 0.6 + side * 0.04 * sgn, tip - fwd * 0.45 - Vec3::Y * 0.06], white);
        // Montant du trapèze et poignée.
        let apex = top - fwd * 0.05;
        push_log(v, apex, grip, 0.028, tube, MAT_TOON);
        push_box(v, grip - Vec3::splat(0.045), grip + Vec3::splat(0.045), [0.98, 0.80, 0.16, 1.0], MAT_TOON);
    }
    // Quille, barre transversale, barre de pilotage et sangle du harnais.
    push_log(v, nose, tail, 0.035, tube, MAT_TOON);
    let (xl, xr) = (top - side * 1.65 - fwd * 0.5 + Vec3::Y * 0.16, top + side * 1.65 - fwd * 0.5 + Vec3::Y * 0.16);
    push_log(v, xl, xr, 0.03, tube, MAT_TOON);
    let bar = at + Vec3::Y * 1.98 + fwd * 0.10;
    push_log(v, bar - side * 0.52, bar + side * 0.52, 0.03, [0.80, 0.82, 0.86, 1.0], MAT_TOON);
    push_log(v, top - fwd * 0.05, at + Vec3::Y * 1.55 - fwd * 0.12, 0.016, [0.10, 0.10, 0.12, 1.0], MAT_TOON);
}

/// Dirigeable de la traversée : une coque de bois bordée à clin, pont, bastingage et
/// lanternes ; un ballon fuselé à fuseaux de deux couleurs, ceinturé de cordages, avec
/// ses dérives ; deux hélices latérales qui tournent, des sacs de lest et un pavillon.
/// `at` est le pont de la nacelle, `dir` le sens de vol.
pub fn airship_mesh(v: &mut Vec<Vertex>, at: Vec3, dir: Vec3, time: f32) {
    let side = dir.cross(Vec3::Y).normalize_or(Vec3::X);
    let axes = [dir, Vec3::Y, side];
    let p = |f: f32, u: f32, s: f32| at + dir * f + Vec3::Y * u + side * s;
    let (wood, dark, rope) = ([0.56, 0.37, 0.20], [0.33, 0.21, 0.12], [0.80, 0.70, 0.46, 1.0]);
    let brass = [0.86, 0.66, 0.22, 1.0];
    // Coque : neuf couples, cinq bordés de chaque côté, plus sombres vers la quille.
    const HALF: f32 = 6.2;
    let station = |k: i32| {
        let t = k as f32 / 6.0;
        (t * HALF + if t > 0.0 { t * t * 0.9 } else { 0.0 }, 1.95 * (1.0 - t * t * 0.86).max(0.0).sqrt(), 1.35 * (1.0 - t.powi(4) * 0.55), 0.55 * t.max(0.0).powi(3))
    };
    let rib = |k: i32, r: usize, sgn: f32| {
        let (f, w, d, lift) = station(k);
        let a = r as f32 / 5.0 * 1.45;
        p(f, 0.95 - d * a.sin() - 0.0 + lift, sgn * w * a.cos())
    };
    for k in -6..6 {
        for r in 0..5usize {
            for sgn in [-1.0f32, 1.0] {
                let (a, b, c, d) = (rib(k, r, sgn), rib(k + 1, r, sgn), rib(k + 1, r + 1, sgn), rib(k, r + 1, sgn));
                let n = (b - a).cross(d - a).normalize_or(Vec3::Y);
                let out = side * sgn - Vec3::Y * 0.4;
                let n = if n.dot(out) < 0.0 { -n } else { n };
                let shade = 1.0 - 0.09 * r as f32 + if (k + r as i32) % 2 == 0 { 0.05 } else { 0.0 };
                quad(v, [a, b, c, d], n, rgba(wood, shade), MAT_BOARDS);
                quad(v, [d, c, b, a], -n, rgba(dark, 0.9), MAT_BOARDS);
            }
        }
        // Pont entre deux couples, et lisse au sommet du bordé.
        let (l0, l1, r0, r1) = (rib(k, 0, -1.0), rib(k + 1, 0, -1.0), rib(k, 0, 1.0), rib(k + 1, 0, 1.0));
        let deck = Vec3::Y * -0.95;
        quad(v, [l0 + deck, l1 + deck, r1 + deck, r0 + deck], Vec3::Y, rgba([0.66, 0.48, 0.28], 1.0), MAT_BOARDS);
        for (a, b) in [(l0, l1), (r0, r1)] {
            push_log(v, a, b, 0.07, rgba(dark, 1.0), MAT_TOON);
            // Bastingage : un montant par couple et une main courante.
            push_log(v, a, a + Vec3::Y * 0.85, 0.035, rgba(dark, 1.0), MAT_TOON);
            push_log(v, a + Vec3::Y * 0.85, b + Vec3::Y * 0.85, 0.04, rgba(wood, 1.1), MAT_TOON);
            push_log(v, a + Vec3::Y * 0.45, b + Vec3::Y * 0.45, 0.02, rope, MAT_TOON);
        }
    }
    // Bancs, coffre et gouvernail.
    for f in [-2.6f32, 0.0, 2.6] {
        push_obox(v, p(f, 0.42, 0.0), vec3(0.22, 0.05, 1.25), axes, rgba(wood, 1.1), MAT_BOARDS);
    }
    push_obox(v, p(-4.6, 0.32, 0.0), vec3(0.45, 0.32, 0.6), axes, rgba(dark, 1.2), MAT_BOARDS);
    push_obox(v, p(-7.1, 0.9, 0.0), vec3(0.75, 1.0, 0.05), axes, [0.80, 0.22, 0.16, 1.0], MAT_TOON);
    // Figure de proue et lanternes.
    push_log(v, p(6.6, 1.3, 0.0), p(8.6, 2.1, 0.0), 0.10, rgba(dark, 1.0), MAT_TOON);
    for (f, u, s) in [(8.5, 1.75, 0.0), (-6.3, 1.9, 1.2), (-6.3, 1.9, -1.2)] {
        push_obox(v, p(f, u, s), vec3(0.16, 0.20, 0.16), axes, brass, MAT_TOON);
        push_obox(v, p(f, u, s), vec3(0.12, 0.14, 0.12), axes, [1.0, 0.90, 0.55, 1.0], MAT_UNLIT);
    }
    // Ballon : seize fuseaux alternés, calottes sombres au nez et à la queue.
    let center = p(0.0, 9.4, 0.0);
    let radii = vec3(11.0, 3.9, 3.9);
    let (red, cream, ends) = ([0.86, 0.24, 0.17], [0.96, 0.91, 0.78], [0.42, 0.12, 0.10]);
    ellipsoid(v, center, axes, radii, 16, 14, &|i, j| if j == 0 || j == 13 { ends } else if i % 2 == 0 { red } else { cream });
    // Ceintures de cordage autour du ballon, et filet de suspentes vers la coque.
    for f in [-6.0f32, -2.0, 2.0, 6.0] {
        let r = 3.9 * (1.0 - (f / 11.0).powi(2)).sqrt() + 0.03;
        for i in 0..12 {
            let (a0, a1) = (i as f32 / 12.0 * TAU, (i + 1) as f32 / 12.0 * TAU);
            push_log(v, center + dir * f + Vec3::Y * a0.cos() * r + side * a0.sin() * r, center + dir * f + Vec3::Y * a1.cos() * r + side * a1.sin() * r, 0.035, rope, MAT_TOON);
        }
        for sgn in [-1.0f32, 1.0] {
            let hull = rib((f / HALF * 6.0).round() as i32, 0, sgn) + Vec3::Y * 0.85;
            push_log(v, hull, center + dir * f - Vec3::Y * r * 0.74 + side * (r * 0.67 * sgn), 0.03, rope, MAT_TOON);
        }
    }
    // Dérives de queue : une verticale et deux horizontales.
    let tail = center - dir * 9.6;
    push_obox(v, tail + Vec3::Y * 2.6, vec3(1.5, 1.7, 0.07), axes, rgba(red, 1.0), MAT_TOON);
    push_obox(v, tail - Vec3::Y * 2.4, vec3(1.3, 1.3, 0.07), axes, rgba(red, 0.9), MAT_TOON);
    for sgn in [-1.0f32, 1.0] {
        push_obox(v, tail + side * (2.6 * sgn), vec3(1.5, 0.07, 1.7), axes, rgba(cream, 1.0), MAT_TOON);
    }
    // Brûleur sous le ballon.
    push_obox(v, p(0.0, 4.6, 0.0), vec3(0.35, 0.45, 0.35), axes, [0.36, 0.38, 0.42, 1.0], MAT_TIN);
    push_obox(v, p(0.0, 5.2, 0.0), vec3(0.20, 0.22, 0.20), axes, [1.0, 0.62, 0.20, 1.0], MAT_UNLIT);
    for (f, s) in [(-0.3f32, -0.3f32), (0.3, -0.3), (-0.3, 0.3), (0.3, 0.3)] {
        push_log(v, p(f * 4.0, 0.9, s * 5.0), p(f, 4.2, s), 0.035, rope, MAT_TOON);
    }
    // Deux moteurs à hélice sur les flancs arrière.
    for sgn in [-1.0f32, 1.0] {
        let hub = p(-4.2, 0.55, 2.75 * sgn);
        push_log(v, p(-4.2, 0.55, 1.6 * sgn), hub, 0.07, [0.30, 0.32, 0.36, 1.0], MAT_TOON);
        push_log(v, hub + dir * 0.55, hub - dir * 0.55, 0.26, [0.45, 0.48, 0.54, 1.0], MAT_TIN);
        cap(v, hub + dir * 0.55, dir, 0.26, [0.45, 0.48, 0.54, 1.0], MAT_TOON);
        let back = hub - dir * 0.62;
        cap(v, back, -dir, 0.12, brass, MAT_TOON);
        let spin = time * 22.0 * sgn;
        for k in 0..3 {
            let a = spin + k as f32 * 2.094;
            let blade = Vec3::Y * a.cos() + side * a.sin();
            let lead = Vec3::Y * (a + 1.571).cos() + side * (a + 1.571).sin();
            cloth(v, [back, back + blade * 1.25 + lead * 0.22, back + blade * 1.35, back + blade * 1.25 - lead * 0.22], [0.22, 0.22, 0.25]);
        }
    }
    // Sacs de lest pendus le long de la coque.
    for (k, f) in [-3.6f32, -1.2, 1.2, 3.6].into_iter().enumerate() {
        for sgn in [-1.0f32, 1.0] {
            let top = rib((f / HALF * 6.0).round() as i32, 0, sgn);
            let bag = top - Vec3::Y * (0.9 + 0.15 * (time * 1.6 + k as f32).sin()) + side * (0.22 * sgn);
            push_log(v, top, bag, 0.018, rope, MAT_TOON);
            blob(v, bag - Vec3::Y * 0.2, vec3(0.20, 0.26, 0.20), [0.70, 0.62, 0.44, 1.0], MAT_TOON, 77 + k as u32, 6, 4, 0.2);
        }
    }
    // Pavillon qui claque au vent, au sommet de la dérive.
    let mast = tail + Vec3::Y * 4.3;
    push_log(v, mast, mast + Vec3::Y * 1.3, 0.03, rgba(dark, 1.0), MAT_TOON);
    let wave = |t: f32| Vec3::Y * ((time * 9.0 - t * 5.0).sin() * 0.10 * t) + side * ((time * 7.0 - t * 4.0).cos() * 0.16 * t);
    for k in 0..4 {
        let (t0, t1) = (k as f32 / 4.0, (k + 1) as f32 / 4.0);
        let (a, b) = (mast + Vec3::Y * 1.25 - dir * (1.6 * t0) + wave(t0), mast + Vec3::Y * 1.25 - dir * (1.6 * t1) + wave(t1));
        cloth(v, [a, b, b - Vec3::Y * (0.55 * (1.0 - t1 * 0.6)), a - Vec3::Y * (0.55 * (1.0 - t0 * 0.6))], if k % 2 == 0 { [0.98, 0.80, 0.16] } else { red });
    }
}

/// Travée de pont. `p.pos.y` est le dessus du tablier, `p.size` la demi-longueur de la travée.
/// `turn` : bit 0 = le long de x, bit 1 = goudronné, bits 2 et 3 = première et dernière
/// travée, bits 4 et 5 = sorte (0 pierre, 1 suspendu, 2 aqueduc, 3 passerelle en bois).
fn bridge_mesh(v: &mut Vec<Vertex>, p: &Prop, far: bool, fine: bool) {
    let (l, top, w) = (p.size, p.pos.y, shared::props::BRIDGE_HALF_WIDTH);
    let (along, side) = if p.turn & 1 == 1 { (Vec3::X, Vec3::Z) } else { (Vec3::Z, Vec3::X) };
    let axes = [side, Vec3::Y, along];
    let base = vec3(p.pos.x, 0.0, p.pos.z);
    // Repère : x en travers, y au-dessus de l'eau, z le long du pont.
    let at = |x: f32, y: f32, z: f32| base + side * x + Vec3::Y * y + along * z;
    let (kind, seed) = ((p.turn >> 4) & 3, p.seed);
    let tone = 0.9 + 0.2 * rnd(seed, 1);
    let stone = |k: f32| [0.62 * k, 0.60 * k, 0.55 * k, 1.0];
    let tar = [0.25, 0.26, 0.29, 1.0];
    // Chaussée, dans la continuité de la route.
    let roadway = |v: &mut Vec<Vertex>| {
        push_obox(v, at(0.0, top - 0.012, 0.0), vec3(3.6, 0.012, l), axes, tar, MAT_TOON);
        if !far {
            push_obox(v, at(0.0, top + 0.002, 0.0), vec3(0.09, 0.002, l), axes, [0.96, 0.80, 0.16, 1.0], MAT_TOON);
            for x in [-3.25f32, 3.25] {
                push_obox(v, at(x, top + 0.002, 0.0), vec3(0.06, 0.002, l), axes, [0.90, 0.90, 0.88, 1.0], MAT_TOON);
            }
        }
    };
    // Seuil en pente douce à chaque bout du pont.
    let sills = |v: &mut Vec<Vertex>, col: [f32; 4], mat: f32| {
        for (bit, sz) in [(4u8, -1.0f32), (8, 1.0)] {
            if p.turn & bit != 0 {
                let n = (along * sz * 0.14 + Vec3::Y).normalize();
                quad(v, [at(-3.6, top, sz * l), at(3.6, top, sz * l), at(3.6, top - 0.16, sz * (l + 1.1)), at(-3.6, top - 0.16, sz * (l + 1.1))], n, col, mat);
            }
        }
    };
    match kind {
        3 => {
            // Passerelle en bois : platelage, garde-corps, palées de pieux croisillonnées.
            let wood = |k: f32| rgba([0.58, 0.44, 0.28], tone * k);
            let dark = rgba([0.36, 0.27, 0.18], tone);
            let n = if far { 1 } else { (l / 0.24).round().max(1.0) as i32 };
            let step = 2.0 * l / n as f32;
            for k in 0..n {
                let z = -l + step * (k as f32 + 0.5);
                push_obox(v, at(0.0, top - 0.03, z), vec3(3.7, 0.03, step * if far { 0.5 } else { 0.47 }), axes, wood(0.86 + 0.26 * rnd(seed, 10 + k as u32)), MAT_BOARDS);
            }
            for x in [-1.0f32, 1.0] {
                push_obox(v, at(x * 3.0, top - 0.22, 0.0), vec3(0.12, 0.16, l), axes, dark, MAT_BOARDS);
                if far {
                    continue;
                }
                for y in [0.55f32, 1.05] {
                    push_obox(v, at(x * 3.85, top + y, 0.0), vec3(0.05, 0.06, l), axes, wood(1.0), MAT_BOARDS);
                }
                for z in [-l + 0.2, 0.0, l - 0.2] {
                    push_obox(v, at(x * 3.85, top + 0.55, z), vec3(0.08, 0.60, 0.08), axes, dark, MAT_BOARDS);
                }
                push_log(v, at(x * 3.2, -3.0, 0.0), at(x * 3.2, top - 0.1, 0.0), 0.16, dark, MAT_BARK);
            }
            if !far {
                push_log(v, at(-3.2, top - 0.5, 0.0), at(3.2, top - 0.5, 0.0), 0.10, dark, MAT_BARK);
                push_log(v, at(-3.2, -0.2, 0.0), at(3.2, top - 0.6, 0.0), 0.06, dark, MAT_BARK);
                push_log(v, at(3.2, -0.2, 0.0), at(-3.2, top - 0.6, 0.0), 0.06, dark, MAT_BARK);
            }
            sills(v, wood(1.0), MAT_BOARDS);
        }
        1 => {
            // Grand pont suspendu en acier : tablier en caisson, deux pylônes, câbles porteurs
            // en chaînette et suspentes. Rien sous le tablier hors des pylônes : on passe dessous.
            let Some(b) = shared::terrain::bridges().iter().find(|b| b.kind == 1 && (b.x - p.pos.x).abs() < b.half + 1.0 && (b.z - p.pos.z).abs() < b.half + 1.0) else { return };
            let g0 = (vec3(p.pos.x - b.x, 0.0, p.pos.z - b.z)).dot(along);
            let (steel, deep) = ([0.80, 0.27, 0.16, 1.0], [0.52, 0.17, 0.11, 1.0]);
            let (tower, mast) = (b.half * 0.52, 15.0);
            push_obox(v, at(0.0, top - 0.42, 0.0), vec3(w, 0.40, l), axes, deep, MAT_TOON);
            for x in [-1.0f32, 1.0] {
                push_obox(v, at(x * (w + 0.1), top - 0.10, 0.0), vec3(0.14, 0.75, l), axes, steel, MAT_TOON);
            }
            roadway(v);
            // Hauteur du câble porteur au-dessus de l'eau, selon la position le long du pont.
            let cable = |g: f32| {
                let a = g.abs();
                if a <= tower { top + 1.5 + (mast - 1.5) * (a / tower).powi(2) } else { top + mast - (mast - 1.0) * ((a - tower) / (b.half - tower).max(1.0)).min(1.0) }
            };
            let n = (l / 1.5).ceil().max(1.0) as i32;
            for x in [-1.0f32, 1.0] {
                for k in 0..n {
                    let (z0, z1) = (-l + 2.0 * l * k as f32 / n as f32, -l + 2.0 * l * (k + 1) as f32 / n as f32);
                    push_log(v, at(x * (w + 0.1), cable(g0 + z0), z0), at(x * (w + 0.1), cable(g0 + z1), z1), 0.11, steel, MAT_TOON);
                    if !far && cable(g0 + z0) > top + 1.2 {
                        push_log(v, at(x * (w + 0.1), top + 0.6, z0), at(x * (w + 0.1), cable(g0 + z0), z0), 0.03, [0.20, 0.20, 0.22, 1.0], MAT_TOON);
                    }
                }
                if !far {
                    // Garde-corps.
                    push_obox(v, at(x * 3.85, top + 1.0, 0.0), vec3(0.04, 0.04, l), axes, deep, MAT_TOON);
                }
            }
            // Pylône, si cette travée le contient : deux jambes, deux traverses, une pile massive.
            for sz in [-1.0f32, 1.0] {
                let z = sz * tower - g0;
                if z < -l || z >= l {
                    continue;
                }
                for x in [-1.0f32, 1.0] {
                    push_obox(v, at(x * (w + 0.1), (top + mast - 3.0) * 0.5 + 0.0, z), vec3(0.42, (top + mast + 3.0) * 0.5, 0.55), axes, steel, MAT_TOON);
                    push_obox(v, at(x * (w + 0.1), top + mast + 0.25, z), vec3(0.55, 0.25, 0.70), axes, deep, MAT_TOON);
                }
                for y in [top + mast - 1.2, top + mast * 0.55, top - 1.6] {
                    push_obox(v, at(0.0, y, z), vec3(w + 0.1, 0.45, 0.42), axes, deep, MAT_TOON);
                }
                push_obox(v, at(0.0, -1.2, z), vec3(w + 1.2, 2.0, 1.5), axes, [0.60, 0.60, 0.58, 1.0], MAT_STONE);
            }
            sills(v, tar, MAT_TOON);
        }
        2 => {
            // Aqueduc : hautes piles de pierre et arches en plein cintre d'une pile à l'autre.
            push_obox(v, at(0.0, top - 0.30, 0.0), vec3(w, 0.28, l), axes, stone(0.92), MAT_STONE);
            roadway(v);
            for x in [-1.0f32, 1.0] {
                push_obox(v, at(x * (w - 0.24), top + 0.32, 0.0), vec3(0.20, 0.34, l), axes, stone(1.0), MAT_STONE);
                push_obox(v, at(x * (w - 0.24), top + 0.69, 0.0), vec3(0.26, 0.045, l), axes, stone(1.14), MAT_STONE);
            }
            let pier = 0.95f32.min(l * 0.3);
            push_obox(v, at(0.0, (top - 0.6 - 3.0) * 0.5, 0.0), vec3(w - 0.25, (top - 0.6 + 3.0) * 0.5, pier), axes, stone(0.88), MAT_STONE);
            push_obox(v, at(0.0, -1.0, 0.0), vec3(w + 0.1, 1.6, pier + 0.4), axes, stone(0.78), MAT_STONE);
            // Demi-arche de chaque côté de la pile : elle rejoint celle de la travée voisine.
            let (a, rise) = (l - pier, (top - 1.2).min(l - pier));
            let steps = if far { 3 } else if fine { 8 } else { 5 };
            let curve = |k: i32| {
                let t = k as f32 / steps as f32 * FRAC_PI_2;
                (pier + a * (1.0 - t.cos()), top - 0.58 - rise + rise * t.sin())
            };
            for sz in [-1.0f32, 1.0] {
                for k in 0..steps {
                    let ((z0, y0), (z1, y1)) = (curve(k), curve(k + 1));
                    for x in [-1.0f32, 1.0] {
                        // Tympan : du cintre jusqu'au tablier.
                        quad(v, [at(x * (w - 0.24), y0, sz * z0), at(x * (w - 0.24), y1, sz * z1), at(x * (w - 0.24), top - 0.58, sz * z1), at(x * (w - 0.24), top - 0.58, sz * z0)], side * x, stone(0.90), MAT_STONE);
                    }
                    // Intrados : la voûte vue de dessous.
                    let n = vec3(0.0, -(z1 - z0), 0.0) + along * sz * (y1 - y0);
                    quad(v, [at(-(w - 0.24), y0, sz * z0), at(w - 0.24, y0, sz * z0), at(w - 0.24, y1, sz * z1), at(-(w - 0.24), y1, sz * z1)], n.normalize_or(Vec3::NEG_Y), stone(0.70), MAT_STONE);
                }
            }
            sills(v, tar, MAT_TOON);
        }
        _ => {
            // Pont de pierre bas, à la largeur de la route.
            push_obox(v, at(0.0, top - 0.30, 0.0), vec3(w, 0.28, l), axes, stone(0.90), MAT_STONE);
            roadway(v);
            for x in [-1.0f32, 1.0] {
                push_obox(v, at(x * (w - 0.24), top + 0.32, 0.0), vec3(0.20, 0.34, l), axes, stone(1.0), MAT_STONE);
                push_obox(v, at(x * (w - 0.24), top + 0.69, 0.0), vec3(0.26, 0.045, l), axes, stone(1.14), MAT_STONE);
            }
            push_obox(v, at(0.0, -1.7, 0.0), vec3(w - 0.2, 2.3, 0.7), axes, stone(0.86), MAT_STONE);
            if far {
                return;
            }
            push_obox(v, at(0.0, -2.7, 0.0), vec3(w + 0.25, 1.3, 1.05), axes, stone(0.78), MAT_STONE);
            for x in [-1.0f32, 1.0] {
                for z in [-l + 0.3, 0.0, l - 0.3] {
                    push_obox(v, at(x * (w - 0.24), top + 0.46, z), vec3(0.28, 0.46, 0.28), axes, stone(1.06), MAT_STONE);
                }
                for sz in [-1.0f32, 1.0] {
                    let reach = (l - 0.7).min(3.4);
                    let pts = [at(x * (w + 0.01), top - 0.58, sz * 0.7), at(x * (w + 0.01), top - 0.58, sz * (0.7 + reach)), at(x * (w + 0.01), top - 0.58 - reach * 0.55, sz * 0.7)];
                    tri(v, pts, [side * x; 3], stone(0.84), MAT_STONE);
                }
            }
            sills(v, tar, MAT_TOON);
            for (bit, sz) in [(4u8, -1.0f32), (8, 1.0)] {
                if p.turn & bit != 0 {
                    for x in [-1.0f32, 1.0] {
                        push_obox(v, at(x * (w - 0.24), top + 0.40, sz * (l + 0.2)), vec3(0.36, 0.95, 0.36), axes, stone(1.02), MAT_STONE);
                    }
                }
            }
        }
    }
}

/// Parties mobiles redessinées à chaque image : pales d'éolienne et balancier de puits de pétrole.
pub fn moving_mesh(v: &mut Vec<Vertex>, p: &Prop, time: f32) {
    let s = p.size;
    let fwd = [Vec3::Z, Vec3::X, Vec3::NEG_Z, Vec3::NEG_X][p.turn as usize % 4];
    let side = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
    match p.kind {
        PropKind::Turbine => {
            // Trois pales effilées autour du moyeu, face au vent.
            let hub = p.pos + Vec3::Y * 28.4 * s + fwd * 2.4 * s;
            let white = [0.96, 0.96, 0.95, 1.0];
            push_log(v, hub - fwd * 0.5 * s, hub + fwd * 0.6 * s, 0.5 * s, white, MAT_TOON);
            let spin = time * (0.9 + 0.4 * rnd(p.seed, 3)) + rnd(p.seed, 4) * TAU;
            for k in 0..3 {
                let a = spin + k as f32 * TAU / 3.0;
                let (dir, across) = (side * a.cos() + Vec3::Y * a.sin(), -side * a.sin() + Vec3::Y * a.cos());
                let (root, mid, tip) = (hub + dir * 0.4 * s, hub + dir * 5.0 * s, hub + dir * 15.0 * s);
                for n in [fwd, -fwd] {
                    tri(v, [root - across * 0.35 * s, root + across * 0.55 * s, mid + across * 0.85 * s], [n; 3], white, MAT_TOON);
                    tri(v, [root - across * 0.35 * s, mid + across * 0.85 * s, mid - across * 0.30 * s], [n; 3], white, MAT_TOON);
                    tri(v, [mid - across * 0.30 * s, mid + across * 0.85 * s, tip], [n; 3], white, MAT_TOON);
                }
            }
        }
        PropKind::Pumpjack => {
            // Balancier qui oscille sur le chevalet, tête de cheval, bielle et tige de pompage.
            let o = p.pos;
            let at = |x: f32, y: f32, z: f32| o + side * x + Vec3::Y * y + fwd * z;
            let rock = (time * 1.6 + rnd(p.seed, 3) * TAU).sin() * 0.22;
            let pivot = at(0.0, 3.3, 0.2);
            let beam = fwd * rock.cos() + Vec3::Y * rock.sin();
            let up = side.cross(beam).normalize_or(Vec3::Y) * -1.0;
            let (head, tail) = (pivot + beam * 2.5, pivot - beam * 2.3);
            let steel = [0.20, 0.34, 0.26, 1.0];
            push_obox(v, pivot + beam * 0.1, vec3(0.12, 0.16, 2.4), [side, up, beam], steel, MAT_TOON);
            push_obox(v, head + beam * 0.1 - up * 0.35, vec3(0.16, 0.62, 0.22), [side, up, beam], [0.80, 0.56, 0.14, 1.0], MAT_TOON);
            push_log(v, head - up * 0.9, at(0.0, 1.2, 2.55), 0.03, [0.75, 0.75, 0.78, 1.0], MAT_TOON);
            // Manivelle du moteur, reliée à la queue du balancier.
            let crank = at(0.0, 1.3, -2.0) + (fwd * (time * 1.6).cos() + Vec3::Y * (time * 1.6).sin()) * 0.45;
            push_log(v, tail, crank, 0.04, [0.14, 0.14, 0.16, 1.0], MAT_TOON);
            push_log(v, at(-0.3, 1.3, -2.0), at(0.3, 1.3, -2.0), 0.5, [0.14, 0.14, 0.16, 1.0], MAT_TOON);
        }
        _ => {}
    }
}

/// Battant de la porte d'un mur : fermé, il remplit l'ouverture ; ouvert, il est rabattu à
/// l'équerre sur ses gonds. Bois, pierre ou métal selon le mur ; porte peinte pour un bâtiment.
pub fn door_mesh(v: &mut Vec<Vertex>, p: &shared::world::Piece) {
    let Some(tiles) = shared::world::door_tiles(p.key, p.edit) else { return };
    let (a, b) = shared::world::door_box(p.key, tiles);
    let along_x = p.key.slot == shared::world::Slot::WallZ;
    let (lo, hi) = if along_x { (a.x, b.x) } else { (a.z, b.z) };
    let plane = if along_x { (a.z + b.z) * 0.5 } else { (a.x + b.x) * 0.5 };
    let (y0, y1) = (a.y + 0.03, b.y - 0.04);
    let (wide, thick) = (hi - lo - 0.08, 0.09);
    // Repère du battant : `u` le long de sa largeur depuis les gonds, `n` son épaisseur.
    let (u, n) = if along_x { (Vec3::X, Vec3::Z) } else { (Vec3::Z, Vec3::X) };
    let hinge = if along_x { vec3(lo + 0.04, 0.0, plane) } else { vec3(plane, 0.0, lo + 0.04) };
    let (u, n) = if p.open { (n, u) } else { (u, n) };
    let centre = hinge + u * wide * 0.5 + Vec3::Y * (y0 + y1) * 0.5;
    let axes = [u, Vec3::Y, n];
    let half = vec3(wide * 0.5, (y1 - y0) * 0.5, thick * 0.5);
    let (body, trim, mat) = if p.skin != 0 {
        let st = style(p.skin);
        ([st.trim[0] * 0.8 + 0.1, st.trim[1] * 0.8 + 0.08, st.trim[2] * 0.8 + 0.06, 1.0], [0.20, 0.16, 0.12, 1.0], MAT_BOARDS)
    } else {
        match p.mat {
            shared::world::Material::Wood => ([0.62, 0.44, 0.26, 1.0], [0.36, 0.25, 0.15, 1.0], MAT_BOARDS),
            shared::world::Material::Brick => ([0.60, 0.58, 0.54, 1.0], [0.40, 0.38, 0.36, 1.0], MAT_STONE),
            shared::world::Material::Metal => ([0.50, 0.54, 0.60, 1.0], [0.26, 0.28, 0.32, 1.0], MAT_TIN),
        }
    };
    push_obox(v, centre, half, axes, body, mat);
    for side in [-1.0f32, 1.0] {
        let face = centre + n * side * (thick * 0.5 + 0.006);
        // Cadre, traverse et poignée sur chaque face.
        for (du, dv, hu, hv) in [(0.0, 0.94, 0.47, 0.035), (0.0, -0.94, 0.47, 0.035), (-0.92, 0.0, 0.035, 0.97), (0.92, 0.0, 0.035, 0.97), (0.0, 0.05, 0.47, 0.03)] {
            push_obox(v, face + u * du * half.x + Vec3::Y * dv * half.y, vec3(hu * half.x * 2.0 * if hu > 0.1 { 1.0 } else { 0.6 }, hv * half.y * if hv > 0.1 { 1.0 } else { 0.5 }, 0.006), axes, trim, MAT_TOON);
        }
        push_obox(v, face + u * 0.74 * half.x + n * side * 0.04 - Vec3::Y * 0.05, vec3(0.05, 0.05, 0.04), axes, [0.86, 0.72, 0.30, 1.0], MAT_TOON);
    }
}

/// Feu de camp allumé, redessiné à chaque image : braises rougeoyantes (`solid`), halo et
/// langues de flamme qui ondulent, s'étirent et se tordent (`blend`), tournées vers la caméra.
pub fn fire_mesh(solid: &mut Vec<Vertex>, blend: &mut Vec<Vertex>, o: Vec3, time: f32, right: Vec3, seed: u32) {
    let pulse = 0.82 + 0.18 * (time * 9.0 + seed as f32).sin() * (time * 5.3).cos();
    push_obox(solid, o + Vec3::Y * 0.07, vec3(0.27, 0.035, 0.27), [Vec3::X, Vec3::Y, Vec3::Z], [1.9 * pulse, 0.62 * pulse, 0.10, 1.0], MAT_UNLIT);
    push_obox(solid, o + Vec3::Y * 0.10, vec3(0.13, 0.03, 0.13), [Vec3::X, Vec3::Y, Vec3::Z], [2.2 * pulse, 1.3 * pulse, 0.35, 1.0], MAT_UNLIT);
    let depth = right.cross(Vec3::Y).normalize_or(Vec3::Z);
    crate::mesh::push_billboard(blend, o + Vec3::Y * 0.75, right, Vec3::Y, 1.7 + 0.2 * pulse, [1.0, 0.50, 0.12, 0.13 * pulse]);
    crate::mesh::push_billboard(blend, o + Vec3::Y * 0.50, right, Vec3::Y, 0.8, [1.0, 0.70, 0.25, 0.20 * pulse]);
    // Chaque langue : un ruban de six tronçons, large et clair à la base, effilé et rouge en haut.
    for (pass, (wk, hk, heat)) in [(1.0f32, 1.0f32, 0.0f32), (0.55, 0.78, 1.0)].into_iter().enumerate() {
        for k in 0..7u32 {
            let ph = rnd(seed, 400 + k) * TAU;
            let a = k as f32 * 0.898;
            let d = if k == 0 { 0.0 } else { 0.17 };
            let root = o + right * a.cos() * d + depth * a.sin() * d + Vec3::Y * 0.08 + depth * 0.02 * pass as f32;
            let speed = 6.0 + 4.0 * rnd(seed, 410 + k);
            let h = (0.95 + 0.65 * rnd(seed, 420 + k) + if k == 0 { 0.45 } else { 0.0 }) * (0.72 + 0.28 * (time * speed + ph).sin()) * hk;
            let w = (0.19 + 0.09 * rnd(seed, 430 + k)) * wk;
            let point = |j: u32| {
                let t = j as f32 / 6.0;
                let sway = ((time * 5.5 + ph + t * 4.2).sin() * 0.09 + (time * 11.3 + ph * 2.0 + t * 7.0).sin() * 0.04) * t;
                let lean = (time * 7.1 + ph * 1.7 + t * 5.0).cos() * 0.06 * t;
                let width = w * (1.0 - t).powf(0.75) * (1.0 + 0.22 * (time * 13.0 + j as f32 * 1.7 + ph).sin());
                let c = root + right * sway + depth * lean + Vec3::Y * h * t;
                // Du jaune presque blanc au pied, à l'orange, puis au rouge sombre à la pointe.
                let col = if t < 0.30 {
                    let u = t / 0.30;
                    [1.70, 1.15 - 0.50 * u + 0.35 * heat, 0.32 - 0.24 * u + 0.40 * heat]
                } else {
                    let u = (t - 0.30) / 0.70;
                    [1.70 - 0.75 * u, 0.65 - 0.55 * u + 0.30 * heat * (1.0 - u), 0.08 - 0.06 * u]
                };
                (c, width, [col[0], col[1], col[2], 0.95 * (1.0 - t * t * t)])
            };
            for j in 0..6u32 {
                let ((c0, w0, k0), (c1, w1, k1)) = (point(j), point(j + 1));
                let quad = [(c0 - right * w0, k0), (c0 + right * w0, k0), (c1 + right * w1, k1), (c1 - right * w1, k1)];
                for i in [0usize, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2] {
                    blend.push(vtx(quad[i].0, Vec3::Y, quad[i].1, MAT_UNLIT));
                }
            }
        }
    }
}

/// Sous-bois au pied d'un arbre ou d'une souche : fougères et, parfois, champignons.
fn undergrowth(v: &mut Vec<Vertex>, o: Vec3, seed: u32, s: f32) {
    let fern = [0.18, 0.44, 0.16, 1.0];
    let tip = [0.34, 0.62, 0.22, 1.0];
    for k in 0..3u32 {
        let a = rnd(seed, 300 + k) * TAU;
        let c = o + vec3(a.cos(), 0.0, a.sin()) * (0.7 + 0.5 * rnd(seed, 310 + k)) * s;
        // Une rosette de cinq frondes arquées.
        for f in 0..5u32 {
            let b = a + f as f32 * 1.257;
            let (dir, side) = (vec3(b.cos(), 0.0, b.sin()), vec3(-b.sin(), 0.0, b.cos()));
            let (mid, end) = (c + dir * 0.28 + Vec3::Y * 0.30, c + dir * 0.62 + Vec3::Y * 0.16);
            for order in [[c - side * 0.05, c + side * 0.05, mid + side * 0.09], [c - side * 0.05, mid + side * 0.09, mid - side * 0.09], [mid - side * 0.09, mid + side * 0.09, end]] {
                for (pts, _) in [(order, 0), ([order[0], order[2], order[1]], 1)] {
                    for (i, q) in pts.iter().enumerate() {
                        let far_end = (*q - c).length() > 0.2;
                        v.push(leafy(*q, Vec3::Y, if far_end { tip } else { fern }, MAT_LEAVES, if far_end { 1.0 } else { 0.0 } + 0.0 * i as f32, b));
                    }
                }
            }
        }
    }
    if rnd(seed, 320) < 0.45 {
        let cap_col = [[0.86, 0.16, 0.14, 1.0], [0.80, 0.56, 0.26, 1.0], [0.94, 0.90, 0.80, 1.0]][(rnd(seed, 321) * 3.0) as usize % 3];
        for k in 0..3u32 {
            let a = rnd(seed, 330 + k) * TAU;
            let c = o + vec3(a.cos(), 0.0, a.sin()) * (0.5 + 0.35 * rnd(seed, 340 + k)) * s;
            let h = 0.10 + 0.10 * rnd(seed, 350 + k);
            push_log(v, c, c + Vec3::Y * h, 0.025, [0.92, 0.90, 0.84, 1.0], MAT_TOON);
            blob(v, c + Vec3::Y * (h + 0.02), vec3(0.085, 0.05, 0.085), cap_col, MAT_TOON, seed + k, 6, 3, 0.1);
        }
    }
}
