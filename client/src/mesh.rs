//! Génération des maillages : boîtes, triangles, pièces de construction, décor.

use bytemuck::{Pod, Zeroable};
use glam::{vec3, Vec3};
use shared::consts::*;
use shared::world::{Material, Piece, Slot, Solid};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    pub col: [f32; 4],
    pub mat: f32,
    /// Pièces en construction : (instant de pose, durée). Sinon zéro.
    pub extra: [f32; 2],
}

pub const MAT_TOON: f32 = 0.0;
pub const MAT_GROUND: f32 = 4.0;
pub const MAT_UNLIT: f32 = 5.0;
pub const MAT_GLASS: f32 = 8.0;
pub const MAT_DISC: f32 = 12.0;

pub fn vtx(p: Vec3, n: Vec3, col: [f32; 4], mat: f32) -> Vertex {
    Vertex { pos: p.to_array(), nrm: n.to_array(), col, mat, extra: [0.0; 2] }
}

pub fn push_quad(v: &mut Vec<Vertex>, p: [Vec3; 4], n: Vec3, col: [f32; 4], mat: f32) {
    for i in [0, 1, 2, 0, 2, 3] {
        v.push(vtx(p[i], n, col, mat));
    }
}

pub fn push_tri(v: &mut Vec<Vertex>, t: &[Vec3; 3], col: [f32; 4], mat: f32) {
    let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
    for p in t {
        v.push(vtx(*p, n, col, mat));
    }
}

/// Boîte orientée : centre, demi-dimensions et axes locaux.
pub fn push_obox(v: &mut Vec<Vertex>, c: Vec3, half: Vec3, axes: [Vec3; 3], col: [f32; 4], mat: f32) {
    let [ax, ay, az] = [axes[0] * half.x, axes[1] * half.y, axes[2] * half.z];
    let faces = [(ax, ay, az), (-ax, az, ay), (ay, az, ax), (-ay, ax, az), (az, ax, ay), (-az, ay, ax)];
    // Les faces sont toujours tournées vers l'extérieur (sens antihoraire), même si le
    // repère donné est inversé : la carte graphique peut alors ignorer les faces arrière.
    let flipped = axes[0].cross(axes[1]).dot(axes[2]) < 0.0;
    for (n, a, b) in faces {
        let o = c + n;
        let (a, b) = if flipped { (b, a) } else { (a, b) };
        push_quad(v, [o - a - b, o + a - b, o + a + b, o - a + b], n.normalize_or_zero(), col, mat);
    }
}

pub fn push_box(v: &mut Vec<Vertex>, min: Vec3, max: Vec3, col: [f32; 4], mat: f32) {
    push_obox(v, (min + max) * 0.5, (max - min) * 0.5, [Vec3::X, Vec3::Y, Vec3::Z], col, mat);
}

/// Quad toujours face à la caméra (étincelles, fumée, éclairs de tir).
pub fn push_billboard(v: &mut Vec<Vertex>, c: Vec3, right: Vec3, up: Vec3, size: f32, col: [f32; 4]) {
    let (r, u) = (right * size, up * size);
    let corners = [(c - r - u, -1.0, -1.0), (c + r - u, 1.0, -1.0), (c + r + u, 1.0, 1.0), (c - r + u, -1.0, 1.0)];
    for i in [0, 1, 2, 0, 2, 3] {
        let (p, x, y) = corners[i];
        v.push(vtx(p, vec3(x, y, 0.0), col, MAT_DISC));
    }
}

/// Halo rond posé à plat sur le sol (sous les objets à ramasser).
pub fn push_ground_disc(v: &mut Vec<Vertex>, c: Vec3, radius: f32, col: [f32; 4]) {
    let corners = [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for i in [0, 1, 2, 0, 2, 3] {
        let (x, z) = corners[i];
        v.push(vtx(c + vec3(x * radius, 0.0, z * radius), vec3(x, z, 0.0), col, MAT_DISC));
    }
}

pub fn material_color(mat: Material) -> [f32; 3] {
    match mat {
        Material::Wood => [0.82, 0.60, 0.34],
        Material::Brick => [0.68, 0.30, 0.24],
        Material::Metal => [0.40, 0.46, 0.55],
    }
}

/// Apparence d'une pièce posée.
pub struct PieceLook {
    /// Remplace la couleur du matériau (aperçus).
    pub tint: Option<[f32; 4]>,
    /// (instant de pose, durée) tant que la pièce se construit.
    pub build: Option<(f32, f32)>,
    /// PV rapportés aux PV attendus, de 0 à 1 (fissures).
    pub health: f32,
}

pub fn piece_mesh(v: &mut Vec<Vertex>, p: &Piece, edit: u16, look: &PieceLook) {
    // Aperçus de pose : volumes simples translucides.
    if let Some(col) = look.tint {
        let mut solids = Vec::with_capacity(8);
        shared::world::piece_solids(p.key, p.rot, edit, &mut solids);
        for s in &solids {
            match s {
                Solid::Box(a, b) => push_box(v, *a, *b, col, MAT_UNLIT),
                Solid::Tri(t) => push_tri(v, t, col, MAT_UNLIT),
            }
        }
        return;
    }
    if p.perm && p.key.slot == Slot::Ramp {
        map_ramp_mesh(v, p);
        return;
    }
    if p.skin != 0 {
        crate::scenery::house_mesh(v, p, look.health);
        return;
    }
    let mut b = Builder::new(v, p, edit, look);
    match p.key.slot {
        Slot::Cone => b.cone(),
        _ => b.panel(),
    }
}

// ------------------------------------------------------------------------
// Pièces construites élément par élément : planches, briques, tôles.

pub const MAT_PLANK: f32 = 9.0;
pub const MAT_BRICK: f32 = 10.0;
pub const MAT_SHEET: f32 = 11.0;
/// Élément texturé : la couleur du sommet porte (u, v, couche de texture, teinte).
pub const MAT_ASSET: f32 = 13.0;

use crate::models::{Element, Kit, Part};

const STICK: &[Part] = &[Part::Stick];
const TREAD: &[Part] = &[Part::Plank, Part::Stick];
const BRANCH: &[Part] = &[Part::Branch];
const BRICKS: &[Part] = &[Part::Brick];
const METAL: &[Part] = &[Part::Sheet, Part::Panel, Part::Bar];
const BAR: &[Part] = &[Part::Bar];

/// Recopie un élément de construction dans la boîte orientée donnée. Son grand côté
/// suit le plus long des deux côtés de la boîte ; `flips` le retourne pour varier.
fn push_asset(v: &mut Vec<Vertex>, e: &Element, c: Vec3, half: Vec3, axes: [Vec3; 3], shade: f32, tint: u8, flips: (bool, bool)) {
    let shade = shade.clamp(0.0, 0.99) + 2.0 * tint as f32;
    let (ax, ay, hx, hy) = if half.x >= half.y { (axes[0], axes[1], half.x, half.y) } else { (axes[1], axes[0], half.y, half.x) };
    let ax = if flips.0 { -ax } else { ax };
    let n = if flips.1 { -axes[2] } else { axes[2] };
    let s = vec3(2.0 * hx / e.size.x.max(1e-4), 2.0 * hy / e.size.y.max(1e-4), 2.0 * half.z / e.size.z.max(1e-4));
    // Repère inversé : les triangles sont retournés pour rester face à l'extérieur.
    let order = if ax.cross(ay).dot(n) < 0.0 { [0, 2, 1] } else { [0, 1, 2] };
    for tri in e.tris.chunks_exact(3) {
        for k in order {
            let (p, nr, uv) = tri[k];
            let pos = c + ax * (p.x * s.x) + ay * (p.y * s.y) + n * (p.z * s.z);
            let nrm = (ax * (nr.x / s.x) + ay * (nr.y / s.y) + n * (nr.z / s.z)).normalize_or_zero();
            v.push(Vertex { pos: pos.to_array(), nrm: nrm.to_array(), col: [uv[0], uv[1], e.layer, shade], mat: MAT_ASSET, extra: [0.0; 2] });
        }
    }
}

const WOOD_TONES: [[f32; 3]; 8] = [
    [0.80, 0.66, 0.46],
    [0.68, 0.52, 0.34],
    [0.88, 0.76, 0.56],
    [0.56, 0.40, 0.25],
    [0.74, 0.58, 0.38],
    [0.62, 0.50, 0.38],
    [0.84, 0.70, 0.48],
    [0.48, 0.33, 0.20],
];
const WOOD_BEAM: [f32; 3] = [0.44, 0.29, 0.16];
const ROPE: [f32; 3] = [0.86, 0.76, 0.52];
const BRICK_TONES: [[f32; 3]; 7] = [
    [0.86, 0.34, 0.14],
    [0.74, 0.25, 0.12],
    [0.93, 0.45, 0.20],
    [0.62, 0.19, 0.11],
    [0.82, 0.30, 0.16],
    [0.90, 0.38, 0.14],
    [0.70, 0.30, 0.18],
];
const BRICK_BACK: [f32; 3] = [0.13, 0.06, 0.05];
const SHEET_TONES: [[f32; 3]; 9] = [
    [0.18, 0.30, 0.52],
    [0.14, 0.40, 0.46],
    [0.24, 0.26, 0.42],
    [0.26, 0.44, 0.64],
    [0.20, 0.36, 0.38],
    [0.50, 0.30, 0.18],
    [0.42, 0.46, 0.52],
    [0.16, 0.22, 0.36],
    [0.30, 0.48, 0.42],
];
const SHEET_BACK: [f32; 3] = [0.08, 0.10, 0.15];
const BOLT: [f32; 3] = [0.74, 0.78, 0.84];

/// Rondin : cylindre à six pans entre deux points, avec des normales lisses.
pub fn push_log(v: &mut Vec<Vertex>, a: Vec3, b: Vec3, r: f32, col: [f32; 4], mat: f32) {
    let axis = (b - a).normalize_or_zero();
    if axis == Vec3::ZERO {
        return;
    }
    let helper = if axis.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let p1 = axis.cross(helper).normalize();
    let p2 = axis.cross(p1);
    const N: usize = 6;
    let ring: Vec<Vec3> = (0..N)
        .map(|i| {
            let t = i as f32 / N as f32 * std::f32::consts::TAU;
            p1 * t.cos() + p2 * t.sin()
        })
        .collect();
    for i in 0..N {
        let (n0, n1) = (ring[i], ring[(i + 1) % N]);
        let quad = [(a + n0 * r, n0), (a + n1 * r, n1), (b + n1 * r, n1), (b + n0 * r, n0)];
        for k in [0, 1, 2, 0, 2, 3] {
            v.push(vtx(quad[k].0, quad[k].1, col, mat));
        }
        // Bouts du rondin, un peu plus clairs (bois coupé).
        let cut = [col[0] * 1.12, col[1] * 1.12, col[2] * 1.10, col[3]];
        // Chaque bout est orienté vers l'extérieur du rondin.
        v.push(vtx(a, -axis, cut, mat));
        v.push(vtx(a + n1 * r, -axis, cut, mat));
        v.push(vtx(a + n0 * r, -axis, cut, mat));
        v.push(vtx(b, axis, cut, mat));
        v.push(vtx(b + n0 * r, axis, cut, mat));
        v.push(vtx(b + n1 * r, axis, cut, mat));
    }
}

/// Surface plane d'une pièce (mur, sol ou rampe) : un point se repère par
/// (u, v) de 0 à 4 dans le plan, et une profondeur le long de la normale.
struct Panel {
    o: Vec3,
    u: Vec3,
    v: Vec3,
    n: Vec3,
}

/// Morceau posé sur un panneau : une boîte ou un rondin.
struct El {
    r: [f32; 4],
    d: f32,
    th: f32,
    tilt: f32,
    col: [f32; 3],
    mat: f32,
    /// Rondin couché le long du plus grand côté du rectangle.
    log: bool,
    /// Les morceaux de structure restent en place quand la pièce est abîmée.
    core: bool,
    /// Familles d'éléments texturés qui peuvent tenir ce rôle (sinon : boîte ou rondin).
    part: Option<&'static [Part]>,
}

/// Partie d'un panneau réellement occupée par la pièce éditée.
enum Clip {
    /// Tout le panneau : les morceaux gardent leur inclinaison et leurs coudes.
    None,
    /// Cases restantes d'un mur ou d'un sol.
    Rects(Vec<[f32; 4]>),
    /// Mur en triangle : coin retiré.
    Tri(u8),
}

struct Builder<'a> {
    v: &'a mut Vec<Vertex>,
    p: &'a Piece,
    edit: u16,
    clip: Clip,
    seed: u32,
    health: f32,
    build: Option<(f32, f32)>,
    kit: Option<&'static Kit>,
}

impl<'a> Builder<'a> {
    fn new(v: &'a mut Vec<Vertex>, p: &'a Piece, edit: u16, look: &PieceLook) -> Self {
        let k = p.key;
        let seed = (k.x as u32).wrapping_mul(73856093) ^ (k.y as u32).wrapping_mul(19349663) ^ (k.z as u32).wrapping_mul(83492791) ^ (k.slot as u32 + 1).wrapping_mul(2654435761);
        Builder { v, p, edit, clip: Clip::None, seed: seed | 1, health: look.health.clamp(0.0, 1.0), build: look.build, kit: crate::models::kit() }
    }

    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.rand()
    }

    fn pick<const N: usize>(&mut self, tones: &[[f32; 3]; N]) -> [f32; 3] {
        let i = (self.rand() * N as f32) as usize;
        let c = tones[i.min(N - 1)];
        let k = self.range(0.92, 1.08);
        [c[0] * k, c[1] * k, c[2] * k]
    }

    /// Décide si un morceau est visible, sa teinte et son instant d'apparition.
    fn style(&mut self, col: [f32; 3], core: bool) -> Option<([f32; 4], [f32; 2])> {
        let (r1, r2) = (self.rand(), self.rand());
        // Pièce abîmée : des morceaux manquent.
        if !core && r1 < (1.0 - self.health) * 0.65 {
            return None;
        }
        let k = 0.72 + 0.28 * self.health;
        let extra = match self.build {
            Some((t0, dur)) => [t0 + r2 * dur * if core { 0.3 } else { 1.0 }, 1.0],
            None => [0.0, 0.0],
        };
        Some(([col[0] * k, col[1] * k, col[2] * k, 1.0], extra))
    }

    fn emit(&mut self, pan: &Panel, el: El) {
        let Some((col, extra)) = self.style(el.col, el.core) else { return };
        let (kink, bend) = (self.rand(), self.range(-0.05, 0.05));
        let start = self.v.len();
        let (ul, vl) = (pan.u.length(), pan.v.length());
        let (un, vn) = (pan.u / ul, pan.v / vl);
        let [u0, u1, v0, v1] = el.r;
        // Élément texturé choisi d'après les proportions du rectangle.
        let (su, sv) = ((u1 - u0) * ul, (v1 - v0) * vl);
        let (rnd, fx, fz) = (self.rand(), self.rand() < 0.5, self.rand() < 0.5);
        let asset = match (el.part, self.kit) {
            (Some(parts), Some(kit)) => kit.pick(parts, su.min(sv) / su.max(sv).max(1e-3), rnd),
            _ => None,
        };
        let shade = 0.72 + 0.28 * self.health;
        // Coloris : tôles peintes de plusieurs couleurs, briques de trois tons, bois clair.
        let tr = self.rand();
        let tint = if el.mat == MAT_SHEET { [4u8, 1, 2, 3, 4, 5, 1, 2][(tr * 8.0) as usize % 8] } else if el.mat == MAT_BRICK { 6 + (tr * 3.0) as u8 % 3 } else { 9 };
        // Dessine un morceau dans un rectangle (en mètres, autour de `center`).
        let draw = |v: &mut Vec<Vertex>, center: Vec3, hu: f32, hv: f32, tilt: f32, whole: bool| {
            let (s, c) = tilt.sin_cos();
            let (au, av) = (un * c + vn * s, vn * c - un * s);
            if let Some(e) = asset {
                push_asset(v, e, center, vec3(hu, hv, el.th * 0.5), [au, av, pan.n], shade, tint, (fx, fz));
                return;
            }
            if !el.log {
                push_obox(v, center, vec3(hu, hv, el.th * 0.5), [au, av, pan.n], col, el.mat);
                return;
            }
            let (long, half, radius) = if hu > hv { (au, hu, hv) } else { (av, hv, hu) };
            let radius = radius.min(el.th * 0.5);
            let (a, b) = (center - long * half, center + long * half);
            if whole && kink < 0.4 && half > 0.8 {
                // Branche tordue : deux tronçons avec un coude.
                let side = if hu > hv { av } else { au };
                let mid = center + side * bend + long * (bend * 4.0);
                push_log(v, a, mid, radius, col, el.mat);
                push_log(v, mid, b, radius * 0.94, col, el.mat);
            } else {
                push_log(v, a, b, radius, col, el.mat);
            }
        };
        // Morceaux découpés : (u0, u1, v0, v1), droits et sans coude.
        let mut parts: Vec<[f32; 4]> = Vec::new();
        match &self.clip {
            Clip::None => {
                let center = pan.o + pan.u * ((u0 + u1) * 0.5) + pan.v * ((v0 + v1) * 0.5) + pan.n * el.d;
                draw(self.v, center, (u1 - u0) * 0.5 * ul, (v1 - v0) * 0.5 * vl, el.tilt, true);
            }
            Clip::Rects(rects) => {
                for r in rects {
                    let part = [u0.max(r[0]), u1.min(r[1]), v0.max(r[2]), v1.min(r[3])];
                    if part[1] - part[0] > 0.02 && part[3] - part[2] > 0.02 {
                        parts.push(part);
                    }
                }
            }
            Clip::Tri(corner) => {
                // Un grand élément (fond de mur) est découpé en bandes le long de la diagonale ;
                // un petit morceau est recoupé d'un seul trait.
                let bands = if u1 - u0 > 1.0 && v1 - v0 > 1.0 { 16 } else { 1 };
                let tall = bands > 1 || v1 - v0 < u1 - u0;
                for i in 0..bands {
                    let h = (v1 - v0) / bands as f32;
                    let (b0, b1) = if bands > 1 { (v0 + h * i as f32, v0 + h * (i + 1) as f32) } else { (v0, v1) };
                    let part = if tall {
                        let (lo, hi) = shared::world::triangle_span(*corner, (b0 + b1) * 0.5, true);
                        [u0.max(lo), u1.min(hi), b0, b1]
                    } else {
                        let (lo, hi) = shared::world::triangle_span(*corner, (u0 + u1) * 0.5, false);
                        [u0, u1, b0.max(lo), b1.min(hi)]
                    };
                    if part[1] - part[0] > 0.02 && part[3] - part[2] > 0.02 {
                        parts.push(part);
                    }
                }
            }
        }
        for [a0, a1, b0, b1] in parts {
            let mid = pan.o + pan.u * ((a0 + a1) * 0.5) + pan.v * ((b0 + b1) * 0.5) + pan.n * el.d;
            draw(self.v, mid, (a1 - a0) * 0.5 * ul, (b1 - b0) * 0.5 * vl, 0.0, false);
        }
        for vert in &mut self.v[start..] {
            vert.extra = extra;
        }
    }

    fn panel(&mut self) {
        let key = self.p.key;
        let o = key.origin();
        if key.slot == Slot::Ramp {
            // Une rampe éditée a jusqu'à trois pans : volées et palier.
            for q in shared::world::ramp_quads(key, self.p.rot, self.edit) {
                let (es, et) = (q[1] - q[0], q[3] - q[0]);
                // `v` suit la pente, pour que les morceaux soient posés en travers de la marche.
                let (eu, ev) = if et.y.abs() > 1e-4 { (es, et) } else { (et, es) };
                let flat = vec3(ev.x, 0.0, ev.z).length();
                let (u, v) = (eu.normalize(), ev / flat);
                let n = u.cross(v).normalize();
                let pan = Panel { o: q[0], u, v, n: if n.y < 0.0 { -n } else { n } };
                let size = [0.0, eu.length(), 0.0, flat];
                self.clip = if size[1] > CELL - 0.01 && size[3] > CELL - 0.01 { Clip::None } else { Clip::Rects(vec![size]) };
                self.layout(&pan, 0.0, false);
            }
            return;
        }
        // `top` : profondeur de la face utile (où l'on marche, pour un sol).
        let (pan, top, upright) = match key.slot {
            // Un mur est plus large que haut : son axe vertical est ramené à la hauteur d'un étage.
            Slot::WallX => (Panel { o, u: Vec3::Z, v: Vec3::Y * (LEVEL / CELL), n: Vec3::X }, 0.0, true),
            Slot::WallZ => (Panel { o, u: Vec3::X, v: Vec3::Y * (LEVEL / CELL), n: Vec3::Z }, 0.0, true),
            _ => (Panel { o: o - Vec3::Y * 0.1, u: Vec3::X, v: Vec3::Z, n: Vec3::Y }, 0.1, false),
        };
        self.clip = if self.edit == 0 {
            Clip::None
        } else if let (true, Some(corner)) = (upright, shared::world::wall_triangle(self.edit)) {
            Clip::Tri(corner)
        } else {
            let mut rects = Vec::new();
            shared::world::plane_rects(key, self.edit, &mut rects);
            Clip::Rects(rects)
        };
        self.layout(&pan, top, upright);
    }

    fn layout(&mut self, pan: &Panel, top: f32, upright: bool) {
        match self.p.mat {
            Material::Wood => self.wood(pan, top, upright),
            Material::Brick => self.brick(pan, top, upright),
            Material::Metal => self.metal(pan, top, upright),
        }
    }

    /// Bois : rondins et branches de bois flotté, serrés côte à côte et ligotés sur des traverses.
    fn wood(&mut self, pan: &Panel, top: f32, upright: bool) {
        // Cadre en gros rondins (mur) ou longerons (sol, rampe).
        let frame = 0.19;
        if upright {
            for c in [0.095, 3.905] {
                self.emit(pan, El { r: [0.0, 4.0, c - frame * 0.5, c + frame * 0.5], d: 0.0, th: frame, tilt: 0.0, col: WOOD_BEAM, mat: MAT_PLANK, log: true, core: true, part: Some(BRANCH) });
                self.emit(pan, El { r: [c - frame * 0.5, c + frame * 0.5, 0.0, 4.0], d: 0.0, th: frame, tilt: 0.0, col: WOOD_BEAM, mat: MAT_PLANK, log: true, core: true, part: Some(BRANCH) });
            }
        } else {
            for c in [0.25, 2.0, 3.75] {
                self.emit(pan, El { r: [c - 0.08, c + 0.08, 0.0, 4.0], d: top - 0.22, th: 0.16, tilt: 0.0, col: WOOD_BEAM, mat: MAT_PLANK, log: true, core: true, part: Some(BRANCH) });
            }
        }
        // Les branches : diamètres, longueurs, teintes et inclinaisons tous différents.
        let (lo_edge, hi_edge) = if upright { (0.18, 3.82) } else { (0.02, 3.98) };
        let mut x = lo_edge;
        while x < hi_edge - 0.05 {
            let dia = if upright { self.range(0.10, 0.21) } else { self.range(0.15, 0.30) }.min(hi_edge - x);
            let (lo, hi) = (self.range(0.03, 0.34), 4.0 - self.range(0.03, 0.34));
            let r = if upright { [x, x + dia, lo, hi] } else { [lo, hi, x, x + dia] };
            // Mur : fines branches. Sol et rampe : planches et branches plates.
            let th = if upright || self.kit.is_none() { dia } else { 0.09 };
            let d = if upright { self.range(-0.035, 0.035) } else { top - th * 0.5 - self.range(0.0, 0.02) };
            let (tilt, col) = (self.range(-0.035, 0.035), self.pick(&WOOD_TONES));
            self.emit(pan, El { r, d, th, tilt, col, mat: MAT_PLANK, log: true, core: false, part: Some(if upright { STICK } else { TREAD }) });
            // Les branches se chevauchent : on ne voit presque pas au travers.
            x += dia * if upright && self.kit.is_some() { self.range(0.55, 0.78) } else { self.range(0.80, 0.98) };
        }
        if upright {
            // Deux branches en diagonale devant, ligotées par des cordes.
            for (c, lean) in [(1.35f32, 0.50f32), (2.70, -0.42)] {
                let c = c + self.range(-0.15, 0.15);
                let tilt = lean + self.range(-0.08, 0.08);
                let col = self.pick(&WOOD_TONES);
                // Une diagonale de chaque côté du mur.
                let side = if lean > 0.0 { 1.0 } else { -1.0 };
                self.emit(pan, El { r: [0.55, 3.45, c - 0.08, c + 0.08], d: 0.15 * side, th: 0.13, tilt, col, mat: MAT_PLANK, log: true, core: true, part: Some(BRANCH) });
                for _ in 0..2 {
                    let u = self.range(0.5, 3.5);
                    let v = self.range(0.5, 3.5);
                    self.emit(pan, El { r: [u - 0.05, u + 0.05, v - 0.11, v + 0.11], d: 0.10, th: 0.24, tilt: 0.0, col: ROPE, mat: MAT_PLANK, log: false, core: true, part: None });
                }
            }
        }
    }

    /// Brique : une multitude de briques individuelles, de travers, plus ou moins enfoncées.
    fn brick(&mut self, pan: &Panel, top: f32, upright: bool) {
        let row_h = 4.0 / 14.0;
        let back_d = if upright { 0.0 } else { top - 0.13 };
        self.emit(pan, El { r: [0.04, 3.96, 0.04, 3.96], d: back_d, th: 0.06, tilt: 0.0, col: BRICK_BACK, mat: MAT_BRICK, log: false, core: true, part: None });
        let mut y = 0.0;
        let mut row = 0;
        while y < 3.99 {
            let mut x = -self.range(0.0, 0.45);
            while x < 3.99 {
                let len = self.range(0.46, 0.82);
                let (x0, x1) = (x.max(0.0) + 0.014, (x + len).min(4.0) - 0.014);
                x += len;
                // Quelques briques manquent, on voit le fond sombre.
                if x1 - x0 < 0.10 || self.rand() < 0.07 {
                    continue;
                }
                let th = if upright { self.range(0.15, 0.25) } else { self.range(0.09, 0.12) };
                let d = if upright { self.range(-0.03, 0.03) } else { top - th * 0.5 - self.range(0.0, 0.02) };
                let (tilt, col) = (self.range(-0.03, 0.03), self.pick(&BRICK_TONES));
                let dy = self.range(-0.008, 0.008);
                self.emit(pan, El { r: [x0, x1, y + 0.014 + dy, y + row_h - 0.014 + dy], d, th, tilt, col, mat: MAT_BRICK, log: false, core: false, part: Some(BRICKS) });
            }
            y += row_h;
            row += 1;
        }
        let _ = row;
    }

    /// Métal : bouts de tôle, plaques et barres de ferraille empilés et boulonnés.
    fn metal(&mut self, pan: &Panel, top: f32, upright: bool) {
        let back_d = if upright { 0.0 } else { top - 0.11 };
        self.emit(pan, El { r: [0.0, 4.0, 0.0, 4.0], d: back_d, th: 0.07, tilt: 0.0, col: SHEET_BACK, mat: MAT_SHEET, log: false, core: true, part: None });
        if !upright {
            // Sol ou rampe : poutrelles porteuses sous les tôles.
            for c in [0.2, 2.0, 3.8] {
                self.emit(pan, El { r: [c - 0.09, c + 0.09, 0.0, 4.0], d: top - 0.24, th: 0.18, tilt: 0.0, col: [0.20, 0.23, 0.30], mat: MAT_SHEET, log: false, core: true, part: Some(BAR) });
            }
        }
        let mut layer = [0.0f32; 2];
        let mut piece = |b: &mut Self, cu: f32, cv: f32, hw: f32, hh: f32, tilt: f32, front: bool, bolts: bool| {
            let side = if front { 0 } else { 1 };
            layer[side] += 0.0045;
            let off = 0.04 + layer[side];
            let d = if upright { if front { off } else { -off } } else { top - 0.06 + layer[0] * 0.5 };
            let col = b.pick(&SHEET_TONES);
            let r = [(cu - hw).max(0.01), (cu + hw).min(3.99), (cv - hh).max(0.01), (cv + hh).min(3.99)];
            b.emit(pan, El { r, d, th: 0.03, tilt, col, mat: MAT_SHEET, log: false, core: false, part: Some(METAL) });
            // Les tôles texturées portent déjà leurs rivets.
            if bolts && b.kit.is_none() {
                let bd = d + if d >= back_d { 0.016 } else { -0.016 };
                for (bu, bv) in [(r[0] + 0.08, r[3] - 0.08), (r[1] - 0.08, r[2] + 0.08)] {
                    b.emit(pan, El { r: [bu - 0.032, bu + 0.032, bv - 0.032, bv + 0.032], d: bd, th: 0.018, tilt: 0.7, col: BOLT, mat: MAT_SHEET, log: false, core: false, part: None });
                }
            }
        };
        for side in 0..(if upright { 2 } else { 1 }) {
            let front = side == 0;
            // Grandes tôles qui couvrent le fond…
            for i in 0..3 {
                for j in 0..3 {
                    let (cu, cv) = (0.67 + 1.33 * i as f32 + self.range(-0.18, 0.18), 0.67 + 1.33 * j as f32 + self.range(-0.18, 0.18));
                    let (hw, hh, tilt) = (self.range(0.55, 0.80), self.range(0.55, 0.80), self.range(-0.09, 0.09));
                    piece(self, cu, cv, hw, hh, tilt, front, true);
                }
            }
            // … puis des chutes plus petites, des bandes et des barres par-dessus.
            for _ in 0..(if upright { 9 } else { 12 }) {
                let (cu, cv) = (self.range(0.35, 3.65), self.range(0.35, 3.65));
                let strip = self.rand() < 0.4;
                let (hw, hh) = if strip { (self.range(0.5, 1.1), self.range(0.05, 0.11)) } else { (self.range(0.2, 0.5), self.range(0.2, 0.45)) };
                let tilt = self.range(-0.45, 0.45);
                let bolts = self.rand() < 0.5;
                piece(self, cu, cv, hw, hh, tilt, front, bolts);
            }
        }
    }

    /// Cône (éventuellement édité) : quatre pans triangulaires autour du centre,
    /// couverts de rangées de morceaux, avec des arêtiers.
    fn cone(&mut self) {
        let o = self.p.key.origin();
        let (heights, center_h) = shared::world::cone_heights(self.edit);
        let corner = |i: usize| o + vec3((i % 2) as f32 * CELL, heights[i], (i / 2) as f32 * CELL);
        let apex = o + vec3(2.0, center_h, 2.0);
        let kit = self.kit;
        let (rows, mat) = match (self.p.mat, kit.is_some()) {
            (Material::Wood, false) => (11, MAT_PLANK),
            (Material::Brick, false) => (9, MAT_BRICK),
            (Material::Metal, false) => (5, MAT_SHEET),
            (Material::Wood, true) => (9, MAT_PLANK),
            (Material::Brick, true) => (9, MAT_BRICK),
            (Material::Metal, true) => (4, MAT_SHEET),
        };
        let beam = match self.p.mat {
            Material::Wood => WOOD_BEAM,
            Material::Brick => BRICK_BACK,
            Material::Metal => SHEET_BACK,
        };
        for (ia, ib) in [(0usize, 1usize), (1, 3), (3, 2), (2, 0)] {
            let (pa, pb) = (corner(ia), corner(ib));
            let mid = (pa + pb) * 0.5;
            let n = (pb - pa).cross(apex - pa).normalize_or_zero();
            let n = if n.y < 0.0 { -n } else { n };
            let edge = (pb - pa).length();
            let along = (pb - pa) / edge;
            let up = (apex - mid).normalize();
            let row_h = (apex - mid).length() / rows as f32;
            for k in 0..rows {
                let fm = (k as f32 + 0.5) / rows as f32;
                let width = edge * (1.0 - fm);
                let row_start = pa.lerp(apex, fm);
                let unit = match (self.p.mat, kit.is_some()) {
                    (Material::Wood, _) => width,
                    (Material::Brick, false) => 0.55,
                    (Material::Metal, false) => 0.85,
                    (Material::Brick, true) => 0.6,
                    (Material::Metal, true) => 1.0,
                };
                let count = (width / unit).ceil().max(1.0) as usize;
                let seg = width / count as f32;
                for j in 0..count {
                    let tone = match self.p.mat {
                        Material::Wood => self.pick(&WOOD_TONES),
                        Material::Brick => self.pick(&BRICK_TONES),
                        Material::Metal => self.pick(&SHEET_TONES),
                    };
                    let Some((col, extra)) = self.style(tone, false) else { continue };
                    let lift = self.range(0.0, 0.025);
                    let center = row_start + along * (seg * (j as f32 + 0.5));
                    let start = self.v.len();
                    if let Some(kit) = kit {
                        // Élément texturé couché sur le pan.
                        let (parts, th): (&[Part], f32) = match self.p.mat {
                            Material::Wood => (TREAD, 0.10),
                            Material::Brick => (BRICKS, 0.13),
                            Material::Metal => (METAL, 0.035),
                        };
                        let tr = self.rand();
                        let tint = match self.p.mat {
                            Material::Wood => 9,
                            Material::Brick => 6 + (tr * 3.0) as u8 % 3,
                            Material::Metal => [4u8, 1, 2, 3, 4, 5, 1, 2][(tr * 8.0) as usize % 8],
                        };
                        let (rnd, fx, fz) = (self.rand(), self.rand() < 0.5, self.rand() < 0.5);
                        let half = vec3(seg * 0.5 - 0.008, row_h * 0.5 - 0.006, th * 0.5);
                        if let Some(e) = kit.pick(parts, half.x.min(half.y) / half.x.max(half.y).max(1e-3), rnd) {
                            let shade = 0.72 + 0.28 * self.health;
                            push_asset(self.v, e, center - n * (th * 0.5 - lift), half, [along, up, n], shade, tint, (fx, fz));
                        }
                        for vert in &mut self.v[start..] {
                            vert.extra = extra;
                        }
                        continue;
                    }
                    match self.p.mat {
                        Material::Wood => {
                            let r = row_h * 0.5;
                            let c = center - n * (r - lift);
                            push_log(self.v, c - along * (seg * 0.5 - 0.01), c + along * (seg * 0.5 - 0.01), r, col, mat);
                        }
                        Material::Brick => {
                            let th = 0.12;
                            push_obox(self.v, center - n * (th * 0.5 - lift), vec3(seg * 0.5 - 0.012, row_h * 0.5 - 0.012, th * 0.5), [along, up, n], col, mat);
                        }
                        Material::Metal => {
                            let t = self.range(-0.12, 0.12);
                            let (s, c) = t.sin_cos();
                            push_obox(self.v, center - n * (0.012 - lift), vec3(seg * 0.5 + 0.03, row_h * 0.5 + 0.03, 0.012), [along * c + up * s, up * c - along * s, n], col, mat);
                        }
                    }
                    for vert in &mut self.v[start..] {
                        vert.extra = extra;
                    }
                }
            }
            // Arêtier du coin jusqu'au centre.
            if let Some((col, extra)) = self.style(beam, true) {
                let start = self.v.len();
                push_log(self.v, pa, apex, 0.08, col, mat);
                for vert in &mut self.v[start..] {
                    vert.extra = extra;
                }
            }
        }
    }
}

/// Aspect d'une tuile de la grille d'édition.
#[derive(Clone, Copy, PartialEq)]
pub enum Tile {
    /// Partie conservée : tuile bleue pleine.
    Kept,
    /// Partie retirée : il ne reste qu'un voile sombre.
    Removed,
    /// Case du tracé d'un escalier.
    Path,
}

/// Tuile bleue de la grille d'édition : dalle au liseré clair, divisée en quatre.
/// `a`-`b` est la boîte de la case ; sa plus petite dimension est l'épaisseur.
pub fn edit_tile(solid: &mut Vec<Vertex>, blend: &mut Vec<Vertex>, a: Vec3, b: Vec3, kind: Tile, hovered: bool, valid: bool) {
    let size = b - a;
    let thin = if size.x <= size.y && size.x <= size.z {
        0
    } else if size.y <= size.z {
        1
    } else {
        2
    };
    // Rétrécit la case dans son plan et la fait dépasser en épaisseur.
    let inset = |d: f32, out: f32| {
        let (mut lo, mut hi) = (a, b);
        for i in 0..3 {
            if i == thin {
                lo[i] -= out;
                hi[i] += out;
            } else {
                lo[i] += d;
                hi[i] -= d;
            }
        }
        (lo, hi)
    };
    let lift = if hovered { 0.30 } else { 0.0 };
    let tone = |c: [f32; 3], k: f32, alpha: f32| [(c[0] + (1.0 - c[0]) * lift) * k, (c[1] + (1.0 - c[1]) * lift) * k, (c[2] + (1.0 - c[2]) * lift) * k, alpha];
    let (base, edge) = match (valid, kind) {
        (false, _) => ([0.85, 0.10, 0.08], [1.0, 0.55, 0.50]),
        (true, Tile::Path) => ([0.35, 0.80, 1.0], [0.90, 0.98, 1.0]),
        (true, _) => ([0.04, 0.30, 1.0], [0.50, 0.78, 1.0]),
    };
    if kind == Tile::Removed {
        let (lo, hi) = inset(0.035, -size[thin] * 0.35);
        push_box(blend, lo, hi, tone([base[0] * 0.5, base[1] * 0.5, base[2] * 0.6], 1.0, if hovered { 0.38 } else { 0.20 }), MAT_UNLIT);
        return;
    }
    let (lo, hi) = inset(0.03, 0.0);
    push_box(solid, lo, hi, tone(edge, 1.0, 1.0), MAT_UNLIT);
    let (lo, hi) = inset(0.085, 0.012);
    let (u, v) = ((thin + 1) % 3, (thin + 2) % 3);
    let mid = (lo + hi) * 0.5;
    for iu in 0..2 {
        for iv in 0..2 {
            let (mut qa, mut qb) = (lo, hi);
            if iu == 0 { qb[u] = mid[u] } else { qa[u] = mid[u] }
            if iv == 0 { qb[v] = mid[v] } else { qa[v] = mid[v] }
            push_box(solid, qa, qb, tone(base, if (iu + iv) % 2 == 0 { 1.0 } else { 0.86 }, 1.0), MAT_UNLIT);
        }
    }
}

/// Case de la grille d'édition, dessinée par-dessus la pièce (surbrillance).
#[allow(dead_code)]
pub fn tile_mesh(v: &mut Vec<Vertex>, p: &Piece, tile: u8, col: [f32; 4]) {
    let key = p.key;
    if key.is_box() {
        let (a, b) = key.plane_box(key.tile_rect(tile));
        push_box(v, a - Vec3::splat(0.03), b + Vec3::splat(0.03), col, MAT_UNLIT);
        return;
    }
    // Rampe : grille 3×3 sur le plan de la rampe entière. Cône : 2×2 sur la pyramide.
    let o = key.origin();
    let (cols, _) = key.tiles();
    let (c, r) = ((tile % cols) as f32, (tile / cols) as f32);
    let n = cols as f32;
    let shape_rot = if key.slot == Slot::Ramp { p.rot } else { 0 };
    let at = |u: f32, w: f32| {
        let h = shared::world::hf_surface(key.slot, shape_rot, 0, u, w).unwrap_or(0.0);
        o + vec3(u * CELL, h + 0.07, w * CELL)
    };
    let (u0, u1, w0, w1) = (c / n + 0.012, (c + 1.0) / n - 0.012, r / n + 0.012, (r + 1.0) / n - 0.012);
    let quad = [at(u0, w0), at(u1, w0), at(u1, w1), at(u0, w1)];
    if key.slot == Slot::Cone {
        // Sur la pyramide, la case se plie le long de l'arête qui va du coin au sommet.
        let (inner, outer) = if (c == 0.0) == (r == 0.0) { ((1, 3), (0, 2)) } else { ((0, 2), (1, 3)) };
        push_tri(v, &[quad[outer.0], quad[inner.0], quad[outer.1]], col, MAT_UNLIT);
        push_tri(v, &[quad[outer.0], quad[inner.1], quad[outer.1]], col, MAT_UNLIT);
    } else {
        push_tri(v, &[quad[0], quad[1], quad[2]], col, MAT_UNLIT);
        push_tri(v, &[quad[0], quad[2], quad[3]], col, MAT_UNLIT);
    }
}

/// Île du Battle Royale : relief et fond marin. Les triangles du relief suivent exactement
/// le découpage utilisé pour les collisions (`terrain::ground`). La matière (herbe, roche,
/// sable, chemins) est dessinée par le shader ; les arbres et le reste du décor sont à part.
/// Nœuds du relief par côté de zone : le terrain est découpé en carrés de 128 m, pour
/// ne dessiner que ceux que l'on voit.
pub const LAND_ZONE: usize = 16;

/// Zone (zi, zj) du relief ; `None` : toute l'île d'un coup.
/// `step` : un point sur 1, 2 ou 4 (relief lointain simplifié). Chaque zone a une « jupe »
/// qui descend sous ses bords, pour qu'aucun jour n'apparaisse entre deux zones de
/// finesses différentes.
pub fn island_mesh(v: &mut Vec<Vertex>, zone: Option<(usize, usize)>, step: usize) {
    use shared::terrain::{heights, noise, road_dist, Kind, NODE, NODES, PLACES};
    let g = heights();
    let at = |i: usize, j: usize| g[j.min(NODES - 1) * NODES + i.min(NODES - 1)];
    // Teinte de l'herbe en un point (selon le lieu) et proximité d'un chemin : calculées une fois.
    static LOOK: std::sync::OnceLock<Vec<([f32; 4], Vec3, [f32; 2])>> = std::sync::OnceLock::new();
    let look = LOOK.get_or_init(|| (0..NODES * NODES)
        .map(|n| {
            let (i, j) = (n % NODES, n / NODES);
            let (x, z) = (i as f32 * NODE, j as f32 * NODE);
            let (dx, dz) = (at(i + 1, j) - at(i.saturating_sub(1), j), at(i, j + 1) - at(i, j.saturating_sub(1)));
            let nrm = vec3(-dx, 2.0 * NODE, -dz).normalize();
            let patch = noise(x / 45.0, z / 45.0, 71);
            let mut c = vec3(0.25, 0.50, 0.16).lerp(vec3(0.40, 0.62, 0.20), patch);
            for p in &PLACES {
                let d = ((x - p.x) * (x - p.x) + (z - p.z) * (z - p.z)).sqrt();
                let tone = match p.kind {
                    Kind::Swamp => vec3(0.22, 0.31, 0.15),
                    Kind::Forest => vec3(0.17, 0.38, 0.14),
                    Kind::Lake => continue,
                    Kind::Farm => vec3(0.62, 0.60, 0.25),
                    Kind::Depot | Kind::Factory => vec3(0.46, 0.47, 0.36),
                    _ => vec3(0.36, 0.60, 0.20),
                };
                c = c.lerp(tone, (1.0 - (d - p.r * 0.85) / 26.0).clamp(0.0, 1.0) * 0.85);
            }
            let road = if at(i, j) > -1.0 { (1.0 - road_dist(x, z) / 16.0).clamp(0.0, 1.0) } else { 0.0 };
            let (sx, sz) = shared::terrain::street_offset(x, z);
            ([c.x, c.y, c.z, road], nrm, [sx, sz])
        })
        .collect());
    let (is, js) = match zone {
        Some((zi, zj)) => (zi * LAND_ZONE..((zi + 1) * LAND_ZONE).min(NODES - 1), zj * LAND_ZONE..((zj + 1) * LAND_ZONE).min(NODES - 1)),
        None => (0..NODES - 1, 0..NODES - 1),
    };
    let step = step.max(1);
    let p = |a: usize, b: usize| vec3(a as f32 * NODE, at(a, b), b as f32 * NODE);
    let mut any = false;
    for j in js.clone().step_by(step) {
        for i in is.clone().step_by(step) {
            let (i1, j1) = ((i + step).min(NODES - 1), (j + step).min(NODES - 1));
            // Fond plat du large : remplacé par une seule grande dalle.
            if at(i, j) < -8.8 && at(i1, j) < -8.8 && at(i, j1) < -8.8 && at(i1, j1) < -8.8 {
                continue;
            }
            any = true;
            for (a, b, c) in [((i, j), (i, j1), (i1, j)), ((i1, j1), (i1, j), (i, j1))] {
                for q in [a, b, c] {
                    let (col, n, extra) = look[q.1 * NODES + q.0];
                    v.push(Vertex { extra, ..vtx(p(q.0, q.1), n, col, crate::scenery::MAT_TERRAIN) });
                }
            }
        }
    }
    // Jupe : une bande verticale sous chacun des quatre bords, visible des deux côtés.
    if any && zone.is_some() {
        let (i0, i9, j0, j9) = (is.start, is.end, js.start, js.end);
        let mut edge = |a: (usize, usize), b: (usize, usize)| {
            if at(a.0, a.1) < -8.8 && at(b.0, b.1) < -8.8 {
                return;
            }
            let (pa, pb) = (p(a.0, a.1), p(b.0, b.1));
            let (ca, cb) = (look[a.1 * NODES + a.0], look[b.1 * NODES + b.0]);
            let drop = Vec3::Y * (6.0 * step as f32);
            for order in [[0usize, 1, 2, 0, 2, 3], [0, 2, 1, 0, 3, 2]] {
                let quad = [(pa, ca), (pb, cb), (pb - drop, cb), (pa - drop, ca)];
                for k in order {
                    v.push(Vertex { extra: quad[k].1 .2, ..vtx(quad[k].0, quad[k].1 .1, quad[k].1 .0, crate::scenery::MAT_TERRAIN) });
                }
            }
        };
        for i in (i0..i9).step_by(step) {
            let i1 = (i + step).min(NODES - 1);
            edge((i, j0), (i1, j0));
            edge((i, j9.min(NODES - 1)), (i1, j9.min(NODES - 1)));
        }
        for j in (j0..j9).step_by(step) {
            let j1 = (j + step).min(NODES - 1);
            edge((i0, j), (i0, j1));
            edge((i9.min(NODES - 1), j), (i9.min(NODES - 1), j1));
        }
    }
}

/// Fond plat de la mer, autour et sous l'île.
pub fn sea_floor_mesh(v: &mut Vec<Vertex>) {
    use shared::terrain::ISLAND_SIZE;
    let far = 6000.0;
    push_quad(v, [vec3(-far, -9.0, -far), vec3(-far, -9.0, ISLAND_SIZE + far), vec3(ISLAND_SIZE + far, -9.0, ISLAND_SIZE + far), vec3(ISLAND_SIZE + far, -9.0, -far)], Vec3::Y, [0.10, 0.20, 0.30, 1.0], MAT_UNLIT);
}

/// Carte de build fight : dalle de métal sombre flottant dans l'espace, bordée
/// d'un rebord bas, avec les bornes d'effacement.
pub fn arena_mesh(v: &mut Vec<Vertex>) {
    let a = ARENA as f32 * CELL;
    push_box(v, vec3(0.0, -3.0, 0.0), vec3(a, 0.0, a), [0.25, 0.25, 0.23, 1.0], MAT_GROUND);
    // Châssis sous la dalle, en retrait.
    let steel = [0.10, 0.11, 0.15, 1.0];
    push_box(v, vec3(4.0, -5.0, 4.0), vec3(a - 4.0, -3.0, a - 4.0), steel, MAT_TOON);
    push_box(v, vec3(14.0, -8.0, 14.0), vec3(a - 14.0, -5.0, a - 14.0), steel, MAT_TOON);
    // Rebord bas, juste à l'extérieur de la zone de jeu, souligné de néon.
    let (t, h) = (0.5, 0.35);
    for (lo, hi) in [(vec3(-t, -3.0, -t), vec3(a + t, h, 0.0)), (vec3(-t, -3.0, a), vec3(a + t, h, a + t)), (vec3(-t, -3.0, 0.0), vec3(0.0, h, a)), (vec3(a, -3.0, 0.0), vec3(a + t, h, a))] {
        push_box(v, lo, hi, steel, MAT_TOON);
        push_box(v, vec3(lo.x, h, lo.z), vec3(hi.x, h + 0.05, hi.z), [0.25, 0.85, 1.3, 1.0], MAT_UNLIT);
    }
    // Bornes d'effacement : pupitre et gros bouton rouge lumineux.
    for (x, z) in reset_stations() {
        push_box(v, vec3(x - 0.45, 0.0, z - 0.45), vec3(x + 0.45, 0.12, z + 0.45), steel, MAT_TOON);
        push_box(v, vec3(x - 0.16, 0.12, z - 0.16), vec3(x + 0.16, 1.05, z + 0.16), steel, MAT_TOON);
        push_box(v, vec3(x - 0.42, 1.05, z - 0.42), vec3(x + 0.42, 1.22, z + 0.42), [0.34, 0.37, 0.44, 1.0], MAT_TOON);
        push_log(v, vec3(x, 1.22, z), vec3(x, 1.40, z), 0.26, [1.3, 0.16, 0.14, 1.0], MAT_UNLIT);
    }
}

/// Rampe fixe de la carte : dalle lisse à liseré néon, avec un sabot massif en haut.
fn map_ramp_mesh(v: &mut Vec<Vertex>, p: &Piece) {
    for q in shared::world::ramp_quads(p.key, p.rot, p.edit) {
        let (eu, ev) = (q[3] - q[0], q[1] - q[0]);
        let n = eu.cross(ev).normalize();
        let n = if n.y < 0.0 { -n } else { n };
        let axes = [eu.normalize(), ev.normalize(), n];
        let center = (q[0] + q[2]) * 0.5 - n * 0.13;
        push_obox(v, center, vec3(eu.length() * 0.5, ev.length() * 0.5, 0.13), axes, [0.075, 0.085, 0.11, 1.0], MAT_GLASS);
        // Longerons latéraux et sabot au sommet.
        let steel = [0.20, 0.22, 0.27, 1.0];
        for side in [-1.0f32, 1.0] {
            let c = center + axes[0] * side * (eu.length() * 0.5 + 0.10) - n * 0.02;
            push_obox(v, c, vec3(0.12, ev.length() * 0.5 + 0.1, 0.20), axes, steel, MAT_TOON);
        }
        let top = (q[1] + q[2]) * 0.5 - n * 0.10;
        push_obox(v, top, vec3(eu.length() * 0.5 + 0.34, 0.34, 0.30), axes, steel, MAT_TOON);
        for side in [-1.0f32, 1.0] {
            push_obox(v, top + axes[0] * side * (eu.length() * 0.5 + 0.25), vec3(0.22, 0.46, 0.40), axes, [0.13, 0.14, 0.18, 1.0], MAT_TOON);
        }
    }
}

pub const PLAYER_COLORS: [[f32; 3]; 8] = [
    [0.16, 0.50, 0.98],
    [0.96, 0.30, 0.22],
    [0.22, 0.78, 0.36],
    [0.98, 0.76, 0.14],
    [0.66, 0.36, 0.94],
    [0.10, 0.78, 0.82],
    [0.98, 0.48, 0.74],
    [0.90, 0.90, 0.92],
];

/// Traînée de tir : deux quads croisés.
pub fn tracer_mesh(v: &mut Vec<Vertex>, from: Vec3, to: Vec3, alpha: f32) {
    let d = (to - from).normalize_or_zero();
    let s1 = d.cross(Vec3::Y).normalize_or_zero() * 0.03;
    let s2 = d.cross(s1).normalize_or_zero() * 0.03;
    let col = [1.0, 0.90, 0.45, alpha];
    for s in [s1, s2] {
        push_quad(v, [from - s, from + s, to + s, to - s], Vec3::Y, col, MAT_UNLIT);
    }
}
