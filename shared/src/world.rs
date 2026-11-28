//! Grille de construction : pièces, matériaux, éditions, règles de pose et de support.

use crate::consts::*;
use glam::{vec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Slot {
    /// Mur dans le plan x = x*CELL, couvrant z..z+1.
    WallX,
    /// Mur dans le plan z = z*CELL, couvrant x..x+1.
    WallZ,
    /// Sol dans le plan y = y*CELL.
    Floor,
    Ramp,
    Cone,
}

pub const SLOTS: [Slot; 5] = [Slot::WallX, Slot::WallZ, Slot::Floor, Slot::Ramp, Slot::Cone];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct PieceKey {
    pub slot: Slot,
    pub x: i16,
    pub y: i16,
    pub z: i16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Material {
    Wood,
    Brick,
    Metal,
}

impl Material {
    pub const ALL: [Material; 3] = [Material::Wood, Material::Brick, Material::Metal];
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn max_hp(self) -> f32 {
        [150.0, 300.0, 500.0][self.index()]
    }
    pub fn start_hp(self) -> f32 {
        [90.0, 100.0, 110.0][self.index()]
    }
    pub fn build_time(self) -> f32 {
        [4.0, 11.0, 24.0][self.index()]
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Piece {
    pub key: PieceKey,
    pub mat: Material,
    pub hp: f32,
    /// Direction de montée d'une rampe : 0 = +x, 1 = +z, 2 = -x, 3 = -z.
    pub rot: u8,
    /// Bits des cases retirées par édition.
    pub edit: u16,
    pub building: bool,
    /// Pièce de la carte : indestructible et non éditable.
    pub perm: bool,
    /// 0 : pièce posée par un joueur. Sinon, morceau d'un bâtiment de l'île : son style
    /// (1 à 8) dans les bits bas, plus `ROOF` pour une pièce de toiture. Ces pièces se
    /// cassent et se récoltent, mais ne s'éditent pas.
    pub skin: u8,
    /// Porte ouverte (seulement pour un mur découpé en porte, voir `door_tiles`).
    pub open: bool,
}

/// Marque d'une pièce de toiture dans `Piece::skin`.
pub const ROOF: u8 = 0x10;

impl Piece {
    pub fn new(key: PieceKey, mat: Material, rot: u8) -> Self {
        Piece { key, mat, hp: mat.start_hp(), rot, edit: 0, building: true, perm: false, skin: 0, open: false }
    }

    /// Découpe réelle pour les collisions et les tirs : une porte fermée rebouche son ouverture.
    pub fn solid_edit(&self) -> u16 {
        match door_tiles(self.key, self.edit) {
            Some(m) if !self.open => self.edit & !m,
            _ => self.edit,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Solid {
    Box(Vec3, Vec3),
    Tri([Vec3; 3]),
}

impl PieceKey {
    pub fn new(slot: Slot, x: i32, y: i32, z: i32) -> Self {
        PieceKey { slot, x: x as i16, y: y as i16, z: z as i16 }
    }

    pub fn origin(&self) -> Vec3 {
        vec3(self.x as f32 * CELL, self.y as f32 * LEVEL, self.z as f32 * CELL)
    }

    pub fn aabb(&self) -> (Vec3, Vec3) {
        let o = self.origin();
        let h = WALL_T * 0.5;
        match self.slot {
            Slot::WallX => (o + vec3(-h, 0.0, 0.0), o + vec3(h, LEVEL, CELL)),
            Slot::WallZ => (o + vec3(0.0, 0.0, -h), o + vec3(CELL, LEVEL, h)),
            Slot::Floor => (o + vec3(0.0, -WALL_T, 0.0), o + vec3(CELL, 0.0, CELL)),
            Slot::Ramp | Slot::Cone => (o, o + vec3(CELL, LEVEL, CELL)),
        }
    }

    pub fn center(&self) -> Vec3 {
        let (a, b) = self.aabb();
        (a + b) * 0.5
    }

    pub fn in_bounds(&self) -> bool {
        let (x, y, z) = (self.x as i32, self.y as i32, self.z as i32);
        let (cells, top) = (crate::terrain::map_cells(), crate::terrain::max_level());
        let inside = |v: i32| (0..cells).contains(&v);
        let edge = |v: i32| (0..=cells).contains(&v);
        match self.slot {
            Slot::WallX => edge(x) && inside(z) && (0..top).contains(&y),
            Slot::WallZ => inside(x) && edge(z) && (0..top).contains(&y),
            Slot::Floor => inside(x) && inside(z) && (1..=top).contains(&y),
            Slot::Ramp | Slot::Cone => inside(x) && inside(z) && (0..top).contains(&y),
        }
    }

    /// Grille d'édition : (colonnes, lignes). 3×3 pour les murs et les rampes, 2×2 sinon.
    pub fn tiles(&self) -> (u8, u8) {
        match self.slot {
            Slot::WallX | Slot::WallZ | Slot::Ramp => (3, 3),
            _ => (2, 2),
        }
    }

    pub fn tile_count(&self) -> u8 {
        let (c, r) = self.tiles();
        c * r
    }

    pub fn full_mask(&self) -> u16 {
        (1u16 << self.tile_count()) - 1
    }

    pub fn is_box(&self) -> bool {
        matches!(self.slot, Slot::WallX | Slot::WallZ | Slot::Floor)
    }

    /// Boîte d'un rectangle (u0, u1, v0, v1) du plan d'un mur ou d'un sol. Les deux
    /// coordonnées vont de 0 à CELL ; pour un mur, `v` est ramené à la hauteur d'un étage.
    pub fn plane_box(&self, r: [f32; 4]) -> (Vec3, Vec3) {
        let o = self.origin();
        let h = WALL_T * 0.5;
        let k = LEVEL / CELL;
        match self.slot {
            Slot::WallX => (o + vec3(-h, r[2] * k, r[0]), o + vec3(h, r[3] * k, r[1])),
            Slot::WallZ => (o + vec3(r[0], r[2] * k, -h), o + vec3(r[1], r[3] * k, h)),
            _ => (o + vec3(r[0], -WALL_T, r[2]), o + vec3(r[1], 0.0, r[3])),
        }
    }

    /// Rectangle d'une case de la grille d'édition, dans le plan de la pièce.
    pub fn tile_rect(&self, tile: u8) -> [f32; 4] {
        let (cols, _) = self.tiles();
        let c = (tile % cols) as f32;
        let r = (tile / cols) as f32;
        let t = CELL / cols as f32;
        [c * t, (c + 1.0) * t, r * t, (r + 1.0) * t]
    }

    /// Case de la grille d'édition qui contient un point du monde.
    pub fn tile_at(&self, p: Vec3) -> u8 {
        let o = self.origin();
        let (cols, rows) = self.tiles();
        let t = CELL / cols as f32;
        let rise = LEVEL / rows as f32;
        let (c, r) = match self.slot {
            Slot::WallX => ((p.z - o.z) / t, (p.y - o.y) / rise),
            Slot::WallZ => ((p.x - o.x) / t, (p.y - o.y) / rise),
            _ => ((p.x - o.x) / t, (p.z - o.z) / t),
        };
        let c = (c.floor() as i32).clamp(0, cols as i32 - 1) as u8;
        let r = (r.floor() as i32).clamp(0, rows as i32 - 1) as u8;
        r * cols + c
    }
}

// ---------------------------------------------------------------------------
// Formes éditées.
//
// Le champ `edit` d'une pièce se lit selon son type :
// - mur : masque des cases retirées (3×3). Trois cases en L dans un coin
//   transforment le mur en triangle (coupe en diagonale) ;
// - sol : masque des cases retirées (2×2) ;
// - rampe : code de forme (`RAMP_*`), la direction étant dans `rot` ;
// - cône : masque des coins relevés (2×2).

pub const RAMP_FULL: u16 = 0;
/// Demi-largeur, côté gauche ou droit par rapport au sens de montée.
pub const RAMP_HALF_L: u16 = 1;
pub const RAMP_HALF_R: u16 = 2;
/// Escalier en angle : monte à mi-hauteur, palier, puis tourne de 90°.
pub const RAMP_TURN_L: u16 = 3;
pub const RAMP_TURN_R: u16 = 4;
/// Escalier tournant : monte à mi-hauteur, palier, puis revient en arrière jusqu'en haut.
pub const RAMP_UTURN_L: u16 = 5;
pub const RAMP_UTURN_R: u16 = 6;

/// Coin coupé d'un mur en triangle : 0 = bas gauche, 1 = bas droit, 2 = haut gauche, 3 = haut droit.
pub fn wall_triangle(edit: u16) -> Option<u8> {
    const PATTERNS: [u16; 4] = [
        (1 << 0) | (1 << 1) | (1 << 3),
        (1 << 2) | (1 << 1) | (1 << 5),
        (1 << 6) | (1 << 7) | (1 << 3),
        (1 << 8) | (1 << 7) | (1 << 5),
    ];
    PATTERNS.iter().position(|p| *p == edit).map(|i| i as u8)
}

/// Dans un mur en triangle, partie conservée d'un segment : pour une hauteur `v`,
/// renvoie l'intervalle de `u` gardé (et réciproquement, la coupe étant à 45°).
pub fn triangle_span(corner: u8, at: f32, along_u: bool) -> (f32, f32) {
    // Coin retiré → la diagonale relie les deux coins voisins.
    match (corner, along_u) {
        (3, _) => (0.0, CELL - at),
        (0, _) => (CELL - at, CELL),
        (2, true) | (1, false) => (at, CELL),
        _ => (0.0, at),
    }
}

/// Une édition est-elle une forme permise pour cette pièce ?
pub fn valid_edit(key: PieceKey, edit: u16) -> bool {
    match key.slot {
        Slot::Ramp => edit <= RAMP_UTURN_R,
        Slot::Cone | Slot::Floor => edit < key.full_mask(),
        Slot::WallX | Slot::WallZ => {
            if edit >= key.full_mask() {
                return false;
            }
            if wall_triangle(edit).is_some() {
                return true;
            }
            // Ce qui reste du mur doit tenir d'un seul bloc.
            let kept = !edit & key.full_mask();
            let mut seen = 1u16 << kept.trailing_zeros();
            loop {
                let mut grow = seen;
                for t in 0..9u16 {
                    if seen & (1 << t) == 0 {
                        continue;
                    }
                    let (c, r) = (t % 3, t / 3);
                    if c > 0 {
                        grow |= 1 << (t - 1);
                    }
                    if c < 2 {
                        grow |= 1 << (t + 1);
                    }
                    if r > 0 {
                        grow |= 1 << (t - 3);
                    }
                    if r < 2 {
                        grow |= 1 << (t + 3);
                    }
                }
                grow &= kept;
                if grow == seen {
                    break;
                }
                seen = grow;
            }
            seen == kept
        }
    }
}

/// Cases de la porte d'un mur, s'il en a une : dans les deux rangées du bas, exactement une
/// colonne est retirée (et la case au-dessus est pleine). Une ouverture plus large ou plus
/// haute est un simple passage, sans battant.
pub fn door_tiles(key: PieceKey, edit: u16) -> Option<u16> {
    if !matches!(key.slot, Slot::WallX | Slot::WallZ) || wall_triangle(edit).is_some() {
        return None;
    }
    (0..3u16).map(|c| ((1 << c) | (1 << (c + 3)), 1u16 << (c + 6))).find(|(m, above)| edit & 0b111_111 == *m && edit & above == 0).map(|(m, _)| m)
}

/// Boîte de l'ouverture d'une porte (les deux cases, dans l'épaisseur du mur).
pub fn door_box(key: PieceKey, tiles: u16) -> (Vec3, Vec3) {
    let c = tiles.trailing_zeros() as u8;
    let (low, high) = (key.tile_rect(c), key.tile_rect(c + 3));
    key.plane_box([low[0], low[1], low[2], high[3]])
}

/// Rectangles pleins (u0, u1, v0, v1) d'un mur ou d'un sol, dans son plan.
pub fn plane_rects(key: PieceKey, edit: u16, out: &mut Vec<[f32; 4]>) {
    if edit == 0 {
        out.push([0.0, CELL, 0.0, CELL]);
        return;
    }
    if key.slot != Slot::Floor {
        if let Some(corner) = wall_triangle(edit) {
            // La diagonale est approchée par des bandes horizontales.
            const STRIPS: usize = 8;
            let h = CELL / STRIPS as f32;
            for i in 0..STRIPS {
                let v0 = i as f32 * h;
                let (u0, u1) = triangle_span(corner, v0 + h * 0.5, true);
                out.push([u0, u1, v0, v0 + h]);
            }
            return;
        }
    }
    for t in 0..key.tile_count() {
        if edit & (1 << t) == 0 {
            out.push(key.tile_rect(t));
        }
    }
}

/// Hauteurs d'un cône édité : les quatre coins (indice ligne*2 + colonne) et le centre.
pub fn cone_heights(edit: u16) -> ([f32; 4], f32) {
    // Un coin relevé monte à la hauteur d'une rampe : un cône édité en plan incliné
    // a exactement la pente d'un escalier (la pyramide de base a déjà cette pente).
    let h = |t: u16| if edit & (1 << t) != 0 { LEVEL } else { 0.0 };
    let corners = [h(0), h(1), h(2), h(3)];
    let raised = (edit & 0xf).count_ones();
    let diagonal = edit & 0xf == 0b1001 || edit & 0xf == 0b0110;
    let center = if raised == 3 || diagonal { LEVEL } else { CONE_H };
    (corners, center)
}

/// Coordonnées (s, t) d'une rampe : s le long de la montée, t en travers (0 = côté gauche).
pub fn ramp_st(rot: u8, u: f32, v: f32) -> (f32, f32) {
    match rot & 3 {
        0 => (u, 1.0 - v),
        1 => (v, u),
        2 => (1.0 - u, v),
        _ => (1.0 - v, 1.0 - u),
    }
}

fn ramp_uv(rot: u8, s: f32, t: f32) -> (f32, f32) {
    match rot & 3 {
        0 => (s, 1.0 - t),
        1 => (t, s),
        2 => (1.0 - s, t),
        _ => (1.0 - t, 1.0 - s),
    }
}

/// Pans d'une rampe : quatre coins (s, t, hauteur), en fractions de cellule.
fn ramp_faces(shape: u16) -> Vec<[[f32; 3]; 4]> {
    let quad = |s0: f32, s1: f32, t0: f32, t1: f32, h: [f32; 4]| [[s0, t0, h[0]], [s1, t0, h[1]], [s1, t1, h[2]], [s0, t1, h[3]]];
    let mut faces = match shape {
        RAMP_FULL => vec![quad(0.0, 1.0, 0.0, 1.0, [0.0, 1.0, 1.0, 0.0])],
        RAMP_HALF_L | RAMP_HALF_R => vec![quad(0.0, 1.0, 0.0, 0.5, [0.0, 1.0, 1.0, 0.0])],
        RAMP_TURN_L | RAMP_TURN_R => vec![
            quad(0.0, 0.5, 0.0, 0.5, [0.0, 0.5, 0.5, 0.0]),
            quad(0.5, 1.0, 0.0, 0.5, [0.5; 4]),
            quad(0.5, 1.0, 0.5, 1.0, [0.5, 0.5, 1.0, 1.0]),
        ],
        _ => vec![
            quad(0.0, 0.5, 0.0, 0.5, [0.0, 0.5, 0.5, 0.0]),
            quad(0.5, 1.0, 0.0, 1.0, [0.5; 4]),
            quad(0.0, 0.5, 0.5, 1.0, [1.0, 0.5, 0.5, 1.0]),
        ],
    };
    if matches!(shape, RAMP_HALF_R | RAMP_TURN_R | RAMP_UTURN_R) {
        for f in &mut faces {
            for p in f.iter_mut() {
                p[1] = 1.0 - p[1];
            }
        }
    }
    faces
}

/// Pans d'une rampe dans le monde : quatre coins par pan.
pub fn ramp_quads(key: PieceKey, rot: u8, shape: u16) -> Vec<[Vec3; 4]> {
    let o = key.origin();
    ramp_faces(shape)
        .into_iter()
        .map(|f| {
            f.map(|[s, t, h]| {
                let (u, v) = ramp_uv(rot, s, t);
                o + vec3(u * CELL, h * LEVEL, v * CELL)
            })
        })
        .collect()
}

/// Hauteur de la surface d'une rampe ou d'un cône, relative à l'origine, pour (u, v)
/// dans [0, 1]. `None` là où la forme éditée n'a pas de surface.
pub fn hf_surface(slot: Slot, rot: u8, edit: u16, u: f32, v: f32) -> Option<f32> {
    if slot == Slot::Ramp {
        let (s, mut t) = ramp_st(rot, u, v);
        if matches!(edit, RAMP_HALF_R | RAMP_TURN_R | RAMP_UTURN_R) {
            t = 1.0 - t;
        }
        let h = match edit {
            RAMP_FULL => s,
            RAMP_HALF_L | RAMP_HALF_R => {
                if t > 0.5 {
                    return None;
                }
                s
            }
            RAMP_TURN_L | RAMP_TURN_R => match (s < 0.5, t <= 0.5) {
                (true, true) => s,
                (false, true) => 0.5,
                (false, false) => t,
                (true, false) => return None,
            },
            _ => {
                if s >= 0.5 {
                    0.5
                } else if t <= 0.5 {
                    s
                } else {
                    1.0 - s
                }
            }
        };
        return Some(h * LEVEL);
    }
    // Cône : quatre triangles autour du centre.
    let (c, m) = cone_heights(edit);
    let (du, dv) = (u - 0.5, v - 0.5);
    let w = 1.0 - 2.0 * du.abs().max(dv.abs());
    if w >= 1.0 - 1e-5 {
        return Some(m);
    }
    let edge = if du.abs() >= dv.abs() {
        let k = (0.5 + dv / (1.0 - w)).clamp(0.0, 1.0);
        let col = if du < 0.0 { 0 } else { 1 };
        c[col] + (c[2 + col] - c[col]) * k
    } else {
        let k = (0.5 + du / (1.0 - w)).clamp(0.0, 1.0);
        let row = if dv < 0.0 { 0 } else { 2 };
        c[row] + (c[row + 1] - c[row]) * k
    };
    Some(m * w + edge * (1.0 - w))
}

/// Géométrie pleine d'une pièce, pour les tirs et les aperçus.
pub fn piece_solids(key: PieceKey, rot: u8, edit: u16, out: &mut Vec<Solid>) {
    match key.slot {
        Slot::Ramp => {
            for q in ramp_quads(key, rot, edit) {
                out.push(Solid::Tri([q[0], q[1], q[2]]));
                out.push(Solid::Tri([q[0], q[2], q[3]]));
            }
        }
        Slot::Cone => {
            let o = key.origin();
            let (c, m) = cone_heights(edit);
            let corner = |i: usize| o + vec3((i % 2) as f32 * CELL, c[i], (i / 2) as f32 * CELL);
            let center = o + vec3(CELL * 0.5, m, CELL * 0.5);
            for (a, b) in [(0, 1), (1, 3), (3, 2), (2, 0)] {
                out.push(Solid::Tri([corner(a), corner(b), center]));
            }
        }
        _ => {
            let mut rects = Vec::new();
            plane_rects(key, edit, &mut rects);
            for r in rects {
                let (a, b) = key.plane_box(r);
                out.push(Solid::Box(a, b));
            }
        }
    }
}

/// Direction horizontale de montée d'une rampe.
pub fn ramp_dir(rot: u8) -> Vec3 {
    match rot & 3 {
        0 => Vec3::X,
        1 => Vec3::Z,
        2 => Vec3::NEG_X,
        _ => Vec3::NEG_Z,
    }
}

/// Bâtiment de l'île : emprise en cellules (coin nord-ouest, largeur, profondeur),
/// étage du sol, nombre d'étages et matériau.
#[derive(Clone, Copy, Debug)]
pub struct Building {
    pub x: i32,
    pub z: i32,
    pub w: i32,
    pub d: i32,
    pub y: i32,
    pub levels: i32,
    pub mat: Material,
    /// Apparence : 1 brique rouge, 2 bardage crème, 3 bardage vert, 4 grange rouge,
    /// 5 hangar en tôle, 6 usine en brique, 7 chalet en rondins, 8 boutique crépie,
    /// 9 villa moderne, 10 école, 11 hôtel, 12 motel, 13 commerce (magasin, restaurant, bistro),
    /// 14 église, 15 boutique de station-service.
    pub style: u8,
    /// Façade qui porte la porte d'entrée : 0 nord, 1 est, 2 sud, 3 ouest.
    pub door: u8,
}

impl Building {
    /// Milieu du seuil de la porte, au sol, et direction qui en sort.
    pub fn door_spot(&self) -> (Vec3, Vec3) {
        let y = self.y as f32 * LEVEL;
        let (mx, mz) = ((self.x + self.w / 2) as f32 * CELL + CELL * 0.5, (self.z + self.d / 2) as f32 * CELL + CELL * 0.5);
        match self.door % 4 {
            0 => (Vec3::new(mx, y, self.z as f32 * CELL), Vec3::NEG_Z),
            1 => (Vec3::new((self.x + self.w) as f32 * CELL, y, mz), Vec3::X),
            2 => (Vec3::new(mx, y, (self.z + self.d) as f32 * CELL), Vec3::Z),
            _ => (Vec3::new(self.x as f32 * CELL, y, mz), Vec3::NEG_X),
        }
    }
}

impl Building {
    /// Toit plat (hangars, usines, boutiques) ou à deux pentes.
    pub fn flat_roof(&self) -> bool {
        matches!(self.style, 5 | 6 | 8 | 9 | 10 | 11 | 12 | 13 | 15) || self.d > 3
    }
}

impl Building {
    /// Centre d'une cellule du rez-de-chaussée (en mètres), `dx`/`dz` comptés depuis le coin.
    pub fn spot(&self, dx: i32, dz: i32) -> Vec3 {
        Vec3::new((self.x + dx) as f32 * CELL + CELL * 0.5, self.y as f32 * LEVEL, (self.z + dz) as f32 * CELL + CELL * 0.5)
    }
}

/// Bâtiments de tous les lieux bâtis de l'île, toujours dans le même ordre.
pub fn island_buildings() -> &'static [Building] {
    use crate::terrain::{place_level, Kind, PLACES};
    use Material::*;
    static ALL: std::sync::OnceLock<Vec<Building>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut out = Vec::new();
        let mut towns = 0;
        for (pi, p) in PLACES.iter().enumerate().filter(|(_, p)| p.built()) {
            // (décalage en cellules depuis le centre du lieu, largeur, profondeur, étages, matériau)
            // (décalage en cellules depuis le centre du lieu, largeur, profondeur, étages, matériau, style)
            let mut plan: Vec<(i32, i32, i32, i32, i32, Material, u8)> = match p.kind {
                Kind::Town => vec![
                    (-10, -8, 3, 2, 2, Brick, 1),
                    (3, -9, 2, 2, 1, Wood, 2),
                    (-9, 3, 2, 2, 2, Wood, 3),
                    (4, 3, 3, 3, 2, Brick, 1),
                    (-4, -4, 2, 2, 1, Brick, 8),
                    (-6, 7, 3, 2, 1, Wood, 2),
                    (9, -6, 2, 3, 2, Wood, 3),
                    // Commerces le long de la rue est-ouest, maisons et villas autour.
                    (3, -5, 3, 2, 1, Brick, 13),
                    (-9, -4, 3, 2, 1, Brick, 13),
                    (-6, 2, 3, 3, 2, Wood, 2),
                    (2, 8, 3, 2, 1, Wood, 3),
                    (8, 7, 3, 3, 1, Brick, 9),
                    (-11, 6, 2, 3, 2, Brick, 9),
                    // L'église : la nef ; son clocher est posé contre le pignon ouest.
                    (7, -11, 3, 2, 2, Brick, 14),
                    (-5, -10, 3, 3, 2, Wood, 3),
                ],
                Kind::Farm => vec![(-9, -6, 4, 3, 2, Wood, 4), (5, -4, 2, 2, 1, Wood, 2), (1, 6, 2, 2, 1, Wood, 4), (6, 3, 2, 2, 2, Wood, 2)],
                Kind::Depot => vec![(-10, -7, 4, 3, 1, Metal, 5), (2, -7, 4, 3, 1, Metal, 5), (-6, 3, 4, 3, 1, Metal, 5)],
                Kind::Factory => vec![(-9, -6, 5, 4, 2, Brick, 6), (4, 3, 3, 2, 1, Metal, 5), (-8, 5, 2, 2, 1, Brick, 8)],
                Kind::Hamlet => vec![(-6, -5, 2, 2, 1, Wood, 2), (2, -6, 2, 2, 2, Wood, 3), (-3, 3, 3, 2, 1, Brick, 1), (4, 3, 2, 2, 1, Brick, 9), (-7, 3, 2, 2, 2, Wood, 3)],
                // Phare : une tour blanche de cinq étages et la maison du gardien.
                Kind::Lighthouse => vec![(-1, -1, 2, 2, 5, Brick, 8), (-6, 1, 2, 2, 1, Wood, 2)],
                // Vieille tour de pierre, trois étages.
                Kind::Ruin => vec![(-1, -1, 2, 2, 3, Brick, 6)],
                // Centrale : le bâtiment du réacteur et la salle de commande.
                // le bâtiment du réacteur, la salle des machines, la salle de commande, les bureaux.
                // le poste de garde à l'entrée nord.
                Kind::Plant => vec![(-9, -6, 5, 4, 2, Brick, 6), (-9, 3, 6, 3, 1, Metal, 5), (4, 3, 3, 2, 1, Brick, 8), (5, -7, 3, 2, 2, Brick, 8), (2, -18, 2, 2, 1, Brick, 8)],
                _ => vec![(-2, -2, 3, 3, 2, Wood, 7), (6, 2, 2, 2, 1, Wood, 7)],
            };
            // Le grand bâtiment de chaque ville change de l'une à l'autre : hôtel, école ou motel.
            if p.kind == Kind::Town {
                plan.push(match towns % 3 {
                    0 => (9, 3, 3, 2, 4, Brick, 11),
                    1 => (9, 3, 3, 2, 2, Brick, 10),
                    _ => (9, 3, 4, 2, 1, Wood, 12),
                });
                towns += 1;
            }
            let (cx, cz, y) = ((p.x / CELL) as i32, (p.z / CELL) as i32, (place_level(p) / LEVEL).round() as i32);
            // D'une ville à l'autre, les maisons échangent leurs couleurs.
            let shift = out.len() as u8;
            out.extend(plan.iter().enumerate().map(|(i, &(dx, dz, w, d, levels, mat, style))| {
                let style = match style {
                    2 | 3 if (shift + i as u8) % 2 == 1 => 5 - style,
                    s => s,
                };
                // La porte donne sur la rue la plus proche : en ville, l'une des deux rues qui se
                // croisent au centre ; ailleurs, la route qui traverse le lieu d'est en ouest.
                let (mx, mz) = ((dx as f32 + w as f32 * 0.5) * CELL, (dz as f32 + d as f32 * 0.5) * CELL - crate::terrain::corridors(p.kind).0);
                let (gap_x, gap_z) = (mx.abs() - w as f32 * CELL * 0.5, mz.abs() - d as f32 * CELL * 0.5);
                // Hors des villes, une route arrive aussi par le nord ou par le sud, dans un couloir
                // décalé : si le bâtiment en est plus près que de l'axe est-ouest, sa porte y donne.
                let (_, north, south) = crate::terrain::corridors(p.kind);
                let (lane, side) = if mz < 0.0 { (north, 0u8) } else { (south, 2u8) };
                let gap_lane = (mx - lane).abs() - w as f32 * CELL * 0.5;
                let door = if p.kind == Kind::Town {
                    if gap_x < gap_z { if mx > 0.0 { 3 } else { 1 } } else if mz > 0.0 { 0 } else { 2 }
                } else if crate::terrain::linked(pi, side) && gap_lane < gap_z {
                    if mx > lane { 3 } else { 1 }
                } else if mz > 0.0 {
                    0
                } else {
                    2
                };
                Building { x: cx + dx, z: cz + dz, w, d, y, levels, mat, style, door }
            }));
            // Boutique de la station-service, à la sortie de certaines villes : porte vers les pompes.
            for (i, side) in crate::terrain::STATIONS {
                if std::ptr::eq(p, &PLACES[i]) {
                    let (sx, sz) = crate::terrain::roadside(i, side, p.r * 0.92 + 27.0, 33.0);
                    let (ax, az) = [(0.0f32, -1.0f32), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)][side as usize % 4];
                    // La route est du côté opposé au décalage latéral (-az, ax).
                    let door = if az != 0.0 { if -az > 0.0 { 3 } else { 1 } } else if ax > 0.0 { 0 } else { 2 };
                    out.push(Building { x: (sx / CELL).round() as i32 - 1, z: (sz / CELL).round() as i32 - 1, w: 2, d: 2, y, levels: 1, mat: Brick, style: 15, door });
                }
            }
        }
        out
    })
}

#[derive(Clone, Default)]
pub struct World {
    pub pieces: HashMap<PieceKey, Piece>,
    /// Objets du décor de l'île déjà détruits (rangs dans `props::props()`).
    pub gone: HashSet<u16>,
}

impl World {
    /// Carte de build fight : plateforme plate avec, au centre, deux rampes fixes
    /// en V (bas joints, l'une monte vers le nord, l'autre vers le sud), que les
    /// deux camps voient de côté.
    pub fn new_map() -> Self {
        let mut w = World::default();
        let mid = ARENA / 2;
        for (z, rot) in [(mid - 1, 3u8), (mid, 1u8)] {
            let key = PieceKey::new(Slot::Ramp, mid, 0, z);
            let mut p = Piece::new(key, Material::Metal, rot);
            p.perm = true;
            p.building = false;
            p.hp = p.mat.max_hp();
            w.pieces.insert(key, p);
        }
        w
    }

    /// Île du Battle Royale : les bâtiments de tous les lieux. Chacun est fait de morceaux
    /// (murs, planchers, pans de toit) posés sur la grille : ils se cassent un par un et
    /// s'effondrent quand plus rien ne les porte, mais ont leur propre apparence.
    pub fn new_island() -> Self {
        let mut w = World::default();
        let mut put = |key: PieceKey, mat: Material, rot: u8, edit: u16, skin: u8| {
            let mut p = Piece::new(key, mat, rot);
            p.building = false;
            p.hp = mat.max_hp();
            p.edit = edit;
            p.skin = skin;
            w.pieces.insert(key, p);
        };
        const WINDOW: u16 = 0b000_010_000;
        const DOOR: u16 = 0b000_010_010;
        for (n, b) in island_buildings().iter().enumerate() {
            let (x1, z1) = (b.x + b.w, b.z + b.d);
            let skin = b.style;
            // Plancher du rez-de-chaussée, posé à même le sol.
            for x in b.x..x1 {
                for z in b.z..z1 {
                    put(PieceKey::new(Slot::Floor, x, b.y, z), b.mat, 0, 0, skin);
                }
            }
            for l in 0..b.levels {
                let y = b.y + l;
                let pick = |i: i32, side: i32| (i * 7 + side * 13 + l * 5 + n as i32 * 3) % 3 != 1;
                // Porte au rez-de-chaussée, au milieu de la façade `b.door` ; fenêtres ailleurs.
                let opening = |facade: u8, at_mid: bool, window: bool| if l == 0 && b.door % 4 == facade && at_mid { DOOR } else if window { WINDOW } else { 0 };
                for z in b.z..z1 {
                    let mid = z == b.z + b.d / 2;
                    put(PieceKey::new(Slot::WallX, b.x, y, z), b.mat, 0, opening(3, mid, pick(z, 0)), skin);
                    put(PieceKey::new(Slot::WallX, x1, y, z), b.mat, 0, opening(1, mid, pick(z, 1)), skin);
                }
                for x in b.x..x1 {
                    let mid = x == b.x + b.w / 2;
                    put(PieceKey::new(Slot::WallZ, x, y, z1), b.mat, 0, opening(2, mid, pick(x, 2)), skin);
                    put(PieceKey::new(Slot::WallZ, x, y, b.z), b.mat, 0, opening(0, mid, pick(x, 3)), skin);
                }
                // Plancher de l'étage suivant, sauf au-dessus de l'escalier. Le dernier
                // sert de plafond, ou de toit quand le bâtiment a un toit plat.
                let stairs = l + 1 < b.levels;
                for x in b.x..x1 {
                    for z in b.z..z1 {
                        if !(stairs && x == b.x && z == b.z) {
                            put(PieceKey::new(Slot::Floor, x, y + 1, z), b.mat, 0, 0, if !stairs && b.flat_roof() { skin | ROOF } else { skin });
                        }
                    }
                }
                if stairs && b.levels > 2 {
                    // Tour : escalier tournant, on entre et on sort du même côté à chaque étage.
                    put(PieceKey::new(Slot::Ramp, b.x, y, b.z), b.mat, 2, RAMP_UTURN_L, skin);
                } else if stairs {
                    put(PieceKey::new(Slot::Ramp, b.x, y, b.z), b.mat, 0, 0, skin);
                }
            }
            // Toit à deux pentes : le faîte court d'est en ouest, les pans montent du nord
            // et du sud, et les pignons ferment les deux bouts.
            if !b.flat_roof() {
                let top = b.y + b.levels;
                for z in b.z..z1 {
                    let (first, last) = (z == b.z, z == z1 - 1);
                    for x in b.x..x1 {
                        if first {
                            put(PieceKey::new(Slot::Ramp, x, top, z), b.mat, 1, 0, skin | ROOF);
                        } else if last {
                            put(PieceKey::new(Slot::Ramp, x, top, z), b.mat, 3, 0, skin | ROOF);
                        } else {
                            put(PieceKey::new(Slot::Floor, x, top + 1, z), b.mat, 0, 0, skin | ROOF);
                        }
                    }
                    for x in [b.x, x1] {
                        // Coin retiré : en haut à gauche sous le pan nord, en haut à droite sous le pan sud.
                        let edit = if first { (1 << 6) | (1 << 7) | (1 << 3) } else if last { (1 << 8) | (1 << 7) | (1 << 5) } else { 0 };
                        put(PieceKey::new(Slot::WallX, x, top, z), b.mat, 0, edit, skin);
                    }
                }
            }
        }
        w
    }

    pub fn neighbors(&self, key: PieceKey) -> Vec<PieceKey> {
        let (a, b) = key.aabb();
        let e = Vec3::splat(0.05);
        let (a, b) = (a - e, b + e);
        let mut out = Vec::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    for slot in SLOTS {
                        let k = PieceKey::new(slot, key.x as i32 + dx, key.y as i32 + dy, key.z as i32 + dz);
                        if k == key || !self.pieces.contains_key(&k) {
                            continue;
                        }
                        let (c, d) = k.aabb();
                        // Il faut au moins une arête commune : un simple coin ne soutient rien.
                        let shared = b.min(d) - a.max(c);
                        if a.cmple(d).all() && c.cmple(b).all() && shared.max_element() > 0.2 {
                            out.push(k);
                        }
                    }
                }
            }
        }
        out
    }

    pub fn grounded(&self, key: PieceKey) -> bool {
        let (a, b) = key.aabb();
        crate::terrain::touches_ground(a, b) || self.pieces.get(&key).is_some_and(|p| p.perm)
    }

    pub fn can_place(&self, key: PieceKey) -> bool {
        key.in_bounds()
            && !self.pieces.contains_key(&key)
            && (crate::terrain::touches_ground(key.aabb().0, key.aabb().1) || !self.neighbors(key).is_empty())
    }

    /// Après la disparition de la pièce `removed` : retire ce qui n'est plus relié au sol,
    /// en ne regardant que ce qui lui était attaché (et non toute la carte).
    pub fn collapse_near(&mut self, removed: PieceKey) -> Vec<PieceKey> {
        let mut safe: HashSet<PieceKey> = HashSet::new();
        let mut gone = Vec::new();
        for start in self.neighbors(removed) {
            if safe.contains(&start) || !self.pieces.contains_key(&start) {
                continue;
            }
            // On part d'un voisin et l'on s'étend de proche en proche jusqu'à trouver le sol.
            let mut seen: HashSet<PieceKey> = HashSet::from([start]);
            let mut queue: VecDeque<PieceKey> = VecDeque::from([start]);
            let mut held = false;
            while let Some(k) = queue.pop_front() {
                if self.grounded(k) || safe.contains(&k) {
                    held = true;
                    break;
                }
                for n in self.neighbors(k) {
                    if seen.insert(n) {
                        queue.push_back(n);
                    }
                }
            }
            if held {
                safe.extend(seen);
            } else {
                for k in seen {
                    self.pieces.remove(&k);
                    gone.push(k);
                }
            }
        }
        gone
    }

    /// Pièces dont la boîte est à moins de `r` mètres d'un point (cellules voisines seulement).
    pub fn pieces_near(&self, pos: Vec3, r: f32) -> Vec<PieceKey> {
        let (cx, cy, cz) = ((pos.x / CELL).floor() as i32, (pos.y / LEVEL).floor() as i32, (pos.z / CELL).floor() as i32);
        let (nh, nv) = ((r / CELL).ceil() as i32 + 1, (r / LEVEL).ceil() as i32 + 1);
        let mut out = Vec::new();
        for x in cx - nh..=cx + nh {
            for z in cz - nh..=cz + nh {
                for y in cy - nv..=cy + nv {
                    for slot in SLOTS {
                        let k = PieceKey::new(slot, x, y, z);
                        if self.pieces.contains_key(&k) {
                            let (a, b) = k.aabb();
                            if pos.clamp(a, b).distance(pos) <= r {
                                out.push(k);
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Retire les pièces qui ne sont plus reliées au sol et renvoie leurs clés.
    pub fn collapse(&mut self) -> Vec<PieceKey> {
        let mut seen: HashSet<PieceKey> = HashSet::new();
        let mut queue: VecDeque<PieceKey> = VecDeque::new();
        for k in self.pieces.keys() {
            if self.grounded(*k) {
                seen.insert(*k);
                queue.push_back(*k);
            }
        }
        while let Some(k) = queue.pop_front() {
            for n in self.neighbors(k) {
                if seen.insert(n) {
                    queue.push_back(n);
                }
            }
        }
        let gone: Vec<PieceKey> = self.pieces.keys().filter(|k| !seen.contains(k)).copied().collect();
        for k in &gone {
            self.pieces.remove(k);
        }
        gone
    }

    /// Fait monter les PV des pièces en cours de construction. Renvoie vrai s'il en reste.
    pub fn tick_build(&mut self, dt: f32) -> bool {
        let mut any = false;
        for p in self.pieces.values_mut() {
            if p.building {
                let max = p.mat.max_hp();
                p.hp += (max - p.mat.start_hp()) / p.mat.build_time() * dt;
                if p.hp >= max {
                    p.hp = max;
                    p.building = false;
                } else {
                    any = true;
                }
            }
        }
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(slot: Slot, x: i32, y: i32, z: i32) -> PieceKey {
        PieceKey::new(slot, x, y, z)
    }

    #[test]
    fn placement_needs_support() {
        let mut w = World::default();
        assert!(w.can_place(k(Slot::WallX, 3, 0, 3)));
        assert!(!w.can_place(k(Slot::WallX, 3, 1, 3)), "mur en l'air refusé");
        assert!(!w.can_place(k(Slot::Floor, 3, 1, 3)));
        let key = k(Slot::WallX, 3, 0, 3);
        w.pieces.insert(key, Piece::new(key, Material::Wood, 0));
        assert!(!w.can_place(key), "emplacement occupé");
        assert!(w.can_place(k(Slot::WallX, 3, 1, 3)));
        assert!(w.can_place(k(Slot::Floor, 3, 1, 3)));
        assert!(w.can_place(k(Slot::Floor, 2, 1, 3)));
        assert!(!w.can_place(k(Slot::Floor, 5, 1, 3)));
        assert!(!w.can_place(k(Slot::WallX, -1, 0, 3)));
    }

    #[test]
    fn collapse_removes_unsupported() {
        let mut w = World::default();
        for key in [k(Slot::WallX, 3, 0, 3), k(Slot::WallX, 3, 1, 3), k(Slot::Floor, 3, 2, 3), k(Slot::WallZ, 8, 0, 8)] {
            assert!(w.can_place(key));
            w.pieces.insert(key, Piece::new(key, Material::Brick, 0));
        }
        assert!(w.collapse().is_empty());
        w.pieces.remove(&k(Slot::WallX, 3, 0, 3));
        let mut gone = w.collapse();
        gone.sort_by_key(|g| g.y);
        assert_eq!(gone, vec![k(Slot::WallX, 3, 1, 3), k(Slot::Floor, 3, 2, 3)]);
        assert_eq!(w.pieces.len(), 1);
    }

    #[test]
    fn map_has_a_central_v() {
        let w = World::new_map();
        assert_eq!(w.pieces.len(), 2);
        // Les deux rampes sont basses au centre et hautes vers l'extérieur.
        let h = |z: f32| {
            let key = PieceKey::new(Slot::Ramp, ARENA / 2, 0, (z / CELL).floor() as i32);
            let p = w.pieces[&key];
            hf_surface(Slot::Ramp, p.rot, p.edit, 0.5, z / CELL - (z / CELL).floor()).unwrap()
        };
        assert!(h(39.9) < 0.2 && h(40.1) < 0.2, "bas joints au centre");
        assert!(h(36.1) > 2.8 && h(43.9) > 2.8, "hauts vers l'extérieur");
    }

    #[test]
    fn build_up_reaches_max() {
        let mut w = World::default();
        let key = k(Slot::WallX, 3, 0, 3);
        w.pieces.insert(key, Piece::new(key, Material::Wood, 0));
        for _ in 0..(5 * 60) {
            w.tick_build(DT);
        }
        assert_eq!(w.pieces[&key].hp, 150.0);
        assert!(!w.pieces[&key].building);
    }

    #[test]
    fn edit_validity() {
        let wall = k(Slot::WallX, 3, 0, 3);
        let door = (1 << 1) | (1 << 4);
        let arch = (1 << 0) | (1 << 1) | (1 << 2) | (1 << 4);
        let triangle = (1 << 8) | (1 << 7) | (1 << 5);
        for (edit, ok) in [(0, true), (1 << 4, true), (door, true), (arch, true), (triangle, true), (0b111_000_000, true), (0b111_111_000, true), (0x1ff, false)] {
            assert_eq!(valid_edit(wall, edit), ok, "mur {edit:#b}");
        }
        // Une rangée du milieu retirée laisse deux morceaux séparés : refusé.
        assert!(!valid_edit(wall, 0b000_111_000));
        assert_eq!(wall_triangle(triangle), Some(3));
        assert_eq!(wall_triangle(door), None);
        let ramp = k(Slot::Ramp, 3, 0, 3);
        assert!(valid_edit(ramp, RAMP_UTURN_R) && !valid_edit(ramp, 7));
        let cone = k(Slot::Cone, 3, 0, 3);
        assert!(valid_edit(cone, 0b0111) && !valid_edit(cone, 0b1111));
        assert!(valid_edit(k(Slot::Floor, 3, 1, 3), 0b1001));
    }

    #[test]
    fn cone_shapes() {
        let h = |edit: u16, u: f32, v: f32| hf_surface(Slot::Cone, 0, edit, u, v).unwrap();
        // Pyramide : sommet au centre.
        assert!((h(0, 0.5, 0.5) - CONE_H).abs() < 1e-4 && h(0, 0.0, 0.3).abs() < 1e-4);
        // Deux coins voisins relevés : plan incliné exact.
        for (u, v) in [(0.2, 0.3), (0.5, 0.5), (0.9, 0.1), (0.6, 0.8)] {
            assert!((h(0b1010, u, v) - LEVEL * u).abs() < 1e-4, "plan en ({u}, {v})");
        }
        // Deux coins opposés relevés : faîtage à pleine hauteur le long de la diagonale.
        assert!((h(0b1001, 0.25, 0.25) - LEVEL).abs() < 1e-4 && h(0b1001, 1.0, 0.0).abs() < 1e-4);
        // Même pente qu'une rampe entière qui monte vers +x.
        for (u, v) in [(0.1, 0.5), (0.5, 0.2), (0.8, 0.9)] {
            assert_eq!(hf_surface(Slot::Ramp, 0, RAMP_FULL, u, v), Some(LEVEL * u));
            assert!((h(0b1010, u, v) - LEVEL * u).abs() < 1e-4);
        }
        // Pente d'un escalier : 3 pour 4, soit 36,87°, comme dans Fortnite.
        {
            let angle = (LEVEL / CELL).atan().to_degrees();
            assert!((angle - 36.87).abs() < 0.01, "angle = {angle}");
        }
    }
}
