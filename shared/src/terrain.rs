//! Île du mode Battle Royale : relief, lieux et bâtiments, identiques côté serveur et client.
//!
//! La carte est une grille de hauteurs (un point tous les 8 m) calculée une fois à partir
//! de formules fixes. Le niveau de la mer est à 0. En mode Build Fight (arène plate), toutes
//! ces fonctions renvoient simplement un sol à 0.

use crate::consts::{ARENA, CELL, LEVEL, MAX_LEVEL};
use glam::{vec2, Vec2, Vec3};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static ISLAND: AtomicBool = AtomicBool::new(false);

/// Choisit la carte de tout le programme : l'île (Battle Royale) ou l'arène (Build Fight).
pub fn set_island(on: bool) {
    ISLAND.store(on, Ordering::Relaxed);
}

pub fn is_island() -> bool {
    ISLAND.load(Ordering::Relaxed)
}

/// Côté de l'île, en cellules de construction (4 m) : 2 048 m.
pub const ISLAND_CELLS: i32 = 512;
pub const ISLAND_SIZE: f32 = ISLAND_CELLS as f32 * CELL;
/// Pas de la grille de hauteurs.
pub const NODE: f32 = 8.0;
pub const NODES: usize = (ISLAND_SIZE / NODE) as usize + 1;
/// Profondeur maximale où l'on a pied (on patauge dans l'eau).
pub const WADE: f32 = -1.15;

pub fn map_cells() -> i32 {
    if is_island() {
        ISLAND_CELLS
    } else {
        ARENA
    }
}

pub fn map_size() -> f32 {
    map_cells() as f32 * CELL
}

pub fn max_level() -> i32 {
    if is_island() {
        56
    } else {
        MAX_LEVEL
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Town,
    Farm,
    Depot,
    Factory,
    Lodge,
    Forest,
    Swamp,
    Lake,
    /// Hameau de trois maisons.
    Hamlet,
    /// Phare sur la côte.
    Lighthouse,
    /// Vieille tour sur une hauteur.
    Ruin,
    /// Sommet de montagne (lieu naturel, sans bâtiment).
    Peak,
    /// Centrale nucléaire.
    Plant,
}

/// Lieu nommé de l'île. `r` : rayon du terrain aplani (lieux bâtis) ou de la zone naturelle.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub name: &'static str,
    pub x: f32,
    pub z: f32,
    pub r: f32,
    pub kind: Kind,
}

impl Place {
    pub fn built(&self) -> bool {
        !matches!(self.kind, Kind::Forest | Kind::Swamp | Kind::Lake | Kind::Peak)
    }
}

/// Les lieux bâtis sont à des coordonnées multiples de 4 m : leurs bâtiments, posés sur une
/// trame de 4 m, sont ainsi exactement centrés sur leurs rues.
pub const PLACES: [Place; 23] = [
    Place { name: "PORT-GALET", x: 472.0, z: 900.0, r: 70.0, kind: Kind::Town },
    Place { name: "LES TUILES", x: 700.0, z: 580.0, r: 75.0, kind: Kind::Town },
    Place { name: "FERME DU CORBEAU", x: 1048.0, z: 472.0, r: 80.0, kind: Kind::Farm },
    Place { name: "LAC D'ARGENT", x: 960.0, z: 900.0, r: 115.0, kind: Kind::Lake },
    Place { name: "LES ENTREPÔTS", x: 1192.0, z: 1032.0, r: 60.0, kind: Kind::Depot },
    Place { name: "BOIS PROFOND", x: 1540.0, z: 640.0, r: 150.0, kind: Kind::Forest },
    Place { name: "VAL-FLEURI", x: 1320.0, z: 800.0, r: 65.0, kind: Kind::Town },
    Place { name: "LE REFUGE", x: 1700.0, z: 980.0, r: 45.0, kind: Kind::Lodge },
    Place { name: "HALLE-NEUVE", x: 1448.0, z: 1200.0, r: 75.0, kind: Kind::Town },
    Place { name: "QUATRE-VENTS", x: 1008.0, z: 1340.0, r: 60.0, kind: Kind::Town },
    Place { name: "LES MEULES", x: 1208.0, z: 1560.0, r: 80.0, kind: Kind::Farm },
    Place { name: "MARAIS SOMBRE", x: 1540.0, z: 1490.0, r: 130.0, kind: Kind::Swamp },
    Place { name: "LA FONDERIE", x: 800.0, z: 1600.0, r: 65.0, kind: Kind::Factory },
    Place { name: "ROCHE-HAUTE", x: 648.0, z: 1208.0, r: 65.0, kind: Kind::Town },
    Place { name: "BELLE-RIVE", x: 820.0, z: 1032.0, r: 40.0, kind: Kind::Hamlet },
    Place { name: "LES PINS", x: 1560.0, z: 820.0, r: 38.0, kind: Kind::Hamlet },
    Place { name: "LES SOURCES", x: 720.0, z: 792.0, r: 36.0, kind: Kind::Hamlet },
    Place { name: "COL-DU-VENT", x: 1648.0, z: 1312.0, r: 36.0, kind: Kind::Hamlet },
    Place { name: "LE PHARE", x: 384.0, z: 1084.0, r: 30.0, kind: Kind::Lighthouse },
    Place { name: "TOUR-VIEILLE", x: 1248.0, z: 1320.0, r: 32.0, kind: Kind::Ruin },
    Place { name: "MONT-GRIS", x: 1700.0, z: 720.0, r: 120.0, kind: Kind::Peak },
    Place { name: "PIC DE L'AIGLE", x: 560.0, z: 720.0, r: 110.0, kind: Kind::Peak },
    Place { name: "LA CENTRALE", x: 572.0, z: 1400.0, r: 84.0, kind: Kind::Plant },
];

/// Montagnes : (x, z, hauteur, rayon). Les deux premières sont de vrais massifs à crêtes.
pub const MOUNTAINS: [(f32, f32, f32, f32); 5] = [(560.0, 720.0, 104.0, 235.0), (1700.0, 720.0, 118.0, 250.0), (820.0, 1420.0, 68.0, 175.0), (1340.0, 1380.0, 50.0, 150.0), (1650.0, 1200.0, 58.0, 155.0)];

/// Étangs : (x, z, rayon).
pub const PONDS: [(f32, f32, f32); 3] = [(1280.0, 620.0, 34.0), (560.0, 1040.0, 30.0), (1560.0, 1090.0, 32.0)];

/// Altitude à partir de laquelle la neige tient.
pub const SNOW_LINE: f32 = 76.0;

pub fn hash(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (z as u32).wrapping_mul(668_265_263) ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

/// Bruit lisse entre 0 et 1.
pub fn noise(x: f32, z: f32, seed: u32) -> f32 {
    let (xi, zi) = (x.floor(), z.floor());
    let (fx, fz) = (x - xi, z - zi);
    let (sx, sz) = (fx * fx * (3.0 - 2.0 * fx), fz * fz * (3.0 - 2.0 * fz));
    let (xi, zi) = (xi as i32, zi as i32);
    let a = hash(xi, zi, seed) + (hash(xi + 1, zi, seed) - hash(xi, zi, seed)) * sx;
    let b = hash(xi, zi + 1, seed) + (hash(xi + 1, zi + 1, seed) - hash(xi, zi + 1, seed)) * sx;
    a + (b - a) * sz
}

fn fbm(x: f32, z: f32, seed: u32) -> f32 {
    noise(x, z, seed) * 0.55 + noise(x * 2.1, z * 2.1, seed + 1) * 0.28 + noise(x * 4.3, z * 4.3, seed + 2) * 0.17
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// Cours d'eau : du lac vers la côte sud, et du lac vers la côte nord-est.
const RIVERS: [&[(f32, f32)]; 3] = [
    &[(960.0, 960.0), (1040.0, 1140.0), (930.0, 1280.0), (900.0, 1480.0), (1010.0, 1680.0), (1000.0, 1960.0)],
    &[(1030.0, 860.0), (1180.0, 760.0), (1210.0, 600.0), (1330.0, 470.0), (1420.0, 250.0), (1480.0, 60.0)],
    // Torrent de l'ouest : du pied du Pic de l'Aigle à la côte, par l'étang.
    &[(660.0, 860.0), (560.0, 1040.0), (430.0, 1180.0), (300.0, 1300.0), (120.0, 1420.0)],
];

/// Bout d'une liaison : un côté d'un lieu (rang dans `PLACES`, côté nord/est/sud/ouest), ou
/// un carrefour en pleine campagne.
#[derive(Clone, Copy)]
enum End {
    At(usize, u8),
    Pt(f32, f32),
}
const NORTH: u8 = 0;
const EAST: u8 = 1;
const SOUTH: u8 = 2;
const WEST: u8 = 3;

struct Link {
    a: End,
    b: End,
    paved: bool,
    /// Points de passage imposés (carrefours traversés, détours).
    via: &'static [(f32, f32)],
}

const fn road(a: End, b: End, via: &'static [(f32, f32)]) -> Link {
    Link { a, b, paved: true, via }
}

const fn path(a: End, b: End, via: &'static [(f32, f32)]) -> Link {
    Link { a, b, paved: false, via }
}

/// Carrefours hors des lieux : entre Roche-Haute et Quatre-Vents, entre Roche-Haute et Les
/// Sources, au sud de Halle-Neuve, à l'est de la rivière sur la route du sud, et à l'ouest
/// du pont de la route du nord.
const J_WEST: (f32, f32) = (800.0, 1255.0);
const J_NORTH_WEST: (f32, f32) = (690.0, 985.0);
const J_EAST: (f32, f32) = (1450.0, 1360.0);
const J_SOUTH: (f32, f32) = (1060.0, 1590.0);
const J_NORTH: (f32, f32) = (1016.0, 690.0);
/// Au sud-ouest de Val-Fleuri, sur la route des Entrepôts : la sortie ouest de la ville y revient.
const J_LAKE: (f32, f32) = (1242.0, 928.0);

/// Plan du réseau. Toutes les liaisons entre lieux sont des routes goudronnées : elles font
/// le tour de l'île, la traversent, et desservent chaque hameau, le phare et la tour. Chaque
/// sortie de ville et chaque côté de lieu ne sert qu'à une route : deux tracés ne se
/// superposent jamais, ils se rejoignent à un carrefour. Les rivières sont franchies là où
/// elles coulent du nord au sud, par des ponts est-ouest bien d'équerre.
/// Les chemins de terre ne sont que de courts tronçons sans issue, qui quittent une route
/// pour mener à un coin de rivage ou de campagne.
const LINKS: [Link; 38] = {
    use End::{At, Pt};
    [
        // Tour de l'île.
        road(At(0, EAST), At(16, WEST), &[]),
        road(At(16, NORTH), At(1, SOUTH), &[]),
        road(At(1, EAST), At(2, WEST), &[]),
        road(At(2, EAST), At(6, NORTH), &[J_NORTH, (1265.0, 690.0)]),
        road(At(6, EAST), At(15, WEST), &[]),
        road(At(15, EAST), At(7, WEST), &[]),
        road(At(7, SOUTH), At(8, EAST), &[]),
        road(At(8, WEST), At(4, EAST), &[]),
        road(At(4, SOUTH), At(9, NORTH), &[]),
        road(At(9, SOUTH), Pt(J_SOUTH.0, J_SOUTH.1), &[]),
        road(At(12, EAST), At(10, WEST), &[J_SOUTH]),
        road(At(12, NORTH), At(13, SOUTH), &[]),
        road(At(13, NORTH), At(16, SOUTH), &[J_NORTH_WEST]),
        // Traversées.
        road(At(6, SOUTH), At(4, NORTH), &[J_LAKE]),
        road(At(9, WEST), At(13, EAST), &[J_WEST]),
        road(Pt(J_WEST.0, J_WEST.1), At(14, SOUTH), &[]),
        road(At(14, WEST), Pt(J_NORTH_WEST.0, J_NORTH_WEST.1), &[]),
        road(At(14, EAST), At(4, WEST), &[]),
        // Les sorties ouest de Val-Fleuri et de Roche-Haute : un contournement, et la centrale.
        road(At(6, WEST), Pt(J_LAKE.0, J_LAKE.1), &[(1205.0, 850.0)]),
        road(At(13, WEST), At(22, NORTH), &[]),
        road(Pt(J_NORTH.0, J_NORTH.1), At(16, EAST), &[V_LAKE]),
        // Le sud-est : la tour, le col, le refuge.
        road(At(9, EAST), At(19, WEST), &[]),
        road(At(19, EAST), Pt(J_EAST.0, J_EAST.1), &[]),
        road(At(8, SOUTH), At(17, WEST), &[J_EAST]),
        road(At(17, EAST), At(7, EAST), &[V_EAST]),
        road(At(8, NORTH), At(15, SOUTH), &[]),
        road(At(10, NORTH), At(19, SOUTH), &[]),
        // Le nord et l'ouest : routes côtières, et la boucle du phare.
        road(At(0, NORTH), At(1, WEST), &[V_WEST]),
        road(At(1, NORTH), At(2, NORTH), &[V_NORTH]),
        road(At(0, SOUTH), At(18, EAST), &[]),
        road(At(0, WEST), At(18, WEST), &[V_CAPE]),
        // La centrale, au sud-ouest.
        // Petits chemins de terre sans issue.
        path(Pt(V_WEST.0, V_WEST.1), Pt(352.0, 656.0), &[]),
        path(Pt(V_NORTH.0, V_NORTH.1), Pt(902.0, 318.0), &[]),
        path(Pt(V_LAKE.0, V_LAKE.1), Pt(955.0, 795.0), &[]),
        path(Pt(V_EAST.0, V_EAST.1), Pt(1812.0, 1168.0), &[]),
        path(Pt(V_CAPE.0, V_CAPE.1), Pt(288.0, 1000.0), &[]),
        // Vers le sud, puis par une passerelle en bois sur la rivière.
        path(Pt(J_SOUTH.0, J_SOUTH.1), Pt(940.0, 1750.0), &[(1066.0, 1690.0), (1056.0, 1750.0)]),
        path(Pt(J_EAST.0, J_EAST.1), Pt(1500.0, 1440.0), &[]),
    ]
};

/// Points de passage des routes côtières et du tour du lac (un chemin de terre en part).
const V_WEST: (f32, f32) = (420.0, 690.0);
const V_NORTH: (f32, f32) = (880.0, 370.0);
const V_LAKE: (f32, f32) = (960.0, 730.0);
const V_EAST: (f32, f32) = (1760.0, 1150.0);
const V_CAPE: (f32, f32) = (325.0, 985.0);

/// Une liaison part-elle de ce côté de ce lieu ?
pub fn linked(place: usize, side: u8) -> bool {
    LINKS.iter().any(|l| [l.a, l.b].iter().any(|e| matches!(e, End::At(i, s) if *i == place && *s == side)))
}

/// Passages libres entre les bâtiments d'un lieu (hors villes) : décalage en z de son axe
/// est-ouest, et décalages en x des couloirs qui y arrivent par le nord et par le sud.
pub fn corridors(kind: Kind) -> (f32, f32, f32) {
    match kind {
        Kind::Hamlet => (0.0, -4.0, 8.0),
        Kind::Farm => (0.0, -4.0, -4.0),
        Kind::Depot => (0.0, -8.0, 0.0),
        Kind::Lodge => (-16.0, 0.0, 14.0),
        Kind::Lighthouse => (-12.0, 0.0, 0.0),
        Kind::Ruin => (12.0, 0.0, 0.0),
        _ => (0.0, 0.0, 0.0),
    }
}

/// Points de départ d'une liaison depuis un bout, du dedans vers le dehors. Dans un lieu,
/// les trois points sont alignés : le tracé y est rigoureusement droit, dans l'axe de la rue
/// ou du passage entre les bâtiments.
fn link_end(e: End) -> Vec<Vec2> {
    match e {
        End::Pt(x, z) => vec![vec2(x, z)],
        End::At(i, side) => {
            let p = &PLACES[i];
            let axis = [vec2(0.0, -1.0), vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(-1.0, 0.0)][side as usize % 4];
            if p.kind == Kind::Town {
                let (c, reach) = (vec2(p.x, p.z), p.r * 0.92);
                // La route commence 16 m avant le bout de la rue : elles se recouvrent, sans jour.
                return vec![c + axis * (reach - 16.0), c + axis * (reach + 16.0), c + axis * (reach + 46.0)];
            }
            let (line, north, south) = corridors(p.kind);
            let start = match side {
                NORTH => vec2(p.x + north, p.z + line),
                SOUTH => vec2(p.x + south, p.z + line),
                _ => vec2(p.x, p.z + line),
            };
            // La sortie se mesure depuis le centre du lieu, pas depuis l'axe décalé.
            let out = p.r - line * axis.y;
            vec![start, start + axis * (out + 6.0), start + axis * (out + 36.0)]
        }
    }
}

/// Niveau du tablier des ponts au-dessus de l'eau.
pub const BRIDGE_TOP: f32 = 1.1;

/// Pont : centre, sens (le long de x ou de z), demi-longueur, et route goudronnée ou chemin.
#[derive(Clone, Copy, Debug)]
pub struct Bridge {
    pub x: f32,
    pub z: f32,
    pub along_x: bool,
    pub half: f32,
    pub paved: bool,
    /// Hauteur du tablier au-dessus de l'eau.
    pub top: f32,
    /// 0 : pont de pierre à arches basses ; 1 : grand pont suspendu en acier ; 2 : aqueduc de
    /// pierre à hautes arches ; 3 : passerelle en bois.
    pub kind: u8,
}

struct Roads {
    /// Tronçons : (début, fin, goudronné, niveau de la chaussée au début, à la fin).
    segs: Vec<(Vec2, Vec2, bool, f32, f32)>,
    /// Tronçons proches de chaque case de 64 m.
    cells: Vec<Vec<u16>>,
    bridges: Vec<Bridge>,
}

const ROAD_CELL: f32 = 64.0;
const ROAD_CELLS: usize = (ISLAND_SIZE / ROAD_CELL) as usize;
/// Au-delà de cette distance, un point est simplement « loin de toute route ».
const ROAD_FAR: f32 = 34.0;

/// Courbe lisse passant par tous les points donnés, découpée en petits tronçons.
fn spline(ctrl: &[Vec2], step: f32) -> Vec<Vec2> {
    let mut out = Vec::new();
    let n = ctrl.len();
    for i in 0..n.saturating_sub(1) {
        let (p0, p1, p2, p3) = (ctrl[i.saturating_sub(1)], ctrl[i], ctrl[i + 1], ctrl[(i + 2).min(n - 1)]);
        let steps = ((p2 - p1).length() / step).ceil().max(1.0) as usize;
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            out.push(0.5 * ((2.0 * p1) + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t * t * t));
        }
    }
    out.extend(ctrl.last());
    out
}

fn roads() -> &'static Roads {
    static ROADS_BUILT: OnceLock<Roads> = OnceLock::new();
    ROADS_BUILT.get_or_init(|| {
        // Obstacles contournés : le lac, les étangs, le cœur des montagnes.
        let lake = PLACES[3];
        let mut avoid: Vec<(Vec2, f32)> = vec![(vec2(lake.x, lake.z), lake.r * 0.75 + 55.0)];
        avoid.extend(PONDS.iter().map(|(x, z, r)| (vec2(*x, *z), r + 32.0)));
        avoid.extend(MOUNTAINS.iter().take(3).map(|(x, z, _, r)| (vec2(*x, *z), r * 0.5)));
        let clear = |mut q: Vec2, side: Vec2| {
            for _ in 0..2 {
                for (c, r) in &avoid {
                    if q.distance(*c) < *r {
                        q = *c + (q - *c).normalize_or(side) * *r;
                    }
                }
            }
            q
        };
        let mut segs: Vec<(Vec2, Vec2, bool, f32, f32)> = Vec::new();
        let mut bridges: Vec<Bridge> = Vec::new();
        let mut anchors: Vec<(Vec2, f32)> = Vec::new();
        // Les routes qui traversent un carrefour passent d'abord : ce sont elles qui fixent son
        // niveau, et celles qui s'y arrêtent viennent ensuite s'y raccorder.
        let mut order: Vec<usize> = (0..LINKS.len()).collect();
        order.sort_by_key(|i| (LINKS[*i].via.is_empty(), !LINKS[*i].paved));
        for ri in order {
            let link = &LINKS[ri];
            let (sa, sb) = (link_end(link.a), link_end(link.b));
            let paved = link.paved;
            // Entre les deux bouts : les points imposés, et entre deux points éloignés, des
            // points intermédiaires à peine décalés pour que le tracé ne soit pas une règle.
            let mut stops: Vec<Vec2> = vec![sa[sa.len() - 1]];
            stops.extend(link.via.iter().map(|v| vec2(v.0, v.1)));
            stops.push(sb[sb.len() - 1]);
            let mut ctrl = sa.clone();
            for (k, w) in stops.windows(2).enumerate() {
                let len = w[0].distance(w[1]).max(1.0);
                let perp = ((w[1] - w[0]) / len).perp();
                let n = (len / 170.0) as usize;
                for j in 1..=n {
                    let q = w[0].lerp(w[1], j as f32 / (n + 1) as f32) + perp * (hash(ri as i32, (k * 16 + j) as i32, 143) - 0.5) * 2.0 * (len * 0.04).min(10.0);
                    ctrl.push(clear(q, perp));
                }
                if k + 2 < stops.len() {
                    ctrl.push(w[1]);
                }
            }
            ctrl.extend(sb.iter().rev());
            // Franchissements d'eau : la route y passe tout droit, dans l'axe d'un pont.
            let pts = spline(&ctrl, 3.0);
            let base = base_heights();
            // Relief avec les lieux aplanis, mais sans les culées (qui dépendent des ponts).
            let level = |x: f32, z: f32| flatten_places(x, z, sample(base, x, z));
            let wet: Vec<bool> = pts.iter().map(|q| level(q.x, q.y) < 0.05).collect();
            let mut spans: Vec<(usize, Vec2, Vec2, f32, f32)> = Vec::new();
            let mut i = 1;
            while i + 1 < pts.len() {
                if !wet[i] {
                    i += 1;
                    continue;
                }
                let i0 = i;
                while i + 1 < pts.len() && wet[i] {
                    i += 1;
                }
                let (a, b) = (pts[i0 - 1], pts[i]);
                let d = b - a;
                let along_x = d.x.abs() >= d.y.abs();
                let axis = if along_x { vec2(d.x.signum(), 0.0) } else { vec2(0.0, d.y.signum()) };
                let mid = (a + b) * 0.5;
                // Un pont déjà posé tout près dans le même sens : on l'emprunte.
                if let Some(old) = bridges.iter().find(|o| o.along_x == along_x && vec2(o.x, o.z).distance(mid) < 30.0) {
                    spans.push(((i0 + i) / 2, vec2(old.x, old.z), axis, old.half, old.top));
                    continue;
                }
                // Rives de part et d'autre, le long de l'axe.
                let bank = |sign: f32| (0..=30).map(|k| k as f32).find(|k| level(mid.x + axis.x * sign * k, mid.y + axis.y * sign * k) >= 0.95);
                let (Some(fwd), Some(back)) = (bank(1.0), bank(-1.0)) else { continue };
                let centre = mid + axis * (fwd - back) * 0.5;
                // Le tablier mord de quelques mètres sur chaque rive : on y monte de plain-pied.
                let half = (fwd + back) * 0.5 + 4.5;
                // Sorte de pont : passerelle en bois pour un chemin ; sur la route du nord, un
                // grand pont suspendu ; à la sortie du lac, un aqueduc. Ces deux-là sont hauts et
                // longs : ils enjambent aussi les berges, et on passe dessous.
                let (kind, top, half) = if !paved {
                    (3, BRIDGE_TOP, half)
                } else if centre.distance(vec2(1184.0, 697.0)) < 60.0 {
                    (1, 8.0, half.max(40.0))
                } else if centre.distance(vec2(1000.0, 1036.0)) < 60.0 {
                    (2, 6.5, half.max(32.0))
                } else {
                    (0, BRIDGE_TOP, half)
                };
                bridges.push(Bridge { x: centre.x, z: centre.y, along_x, half, paved, top, kind });
                spans.push(((i0 + i) / 2, centre, axis, half, top));
            }
            let pts = if spans.is_empty() {
                pts
            } else {
                // Points de passage rangés le long du tracé ; ceux trop proches d'un pont sont
                // remplacés par quatre points alignés sur son axe.
                let at = |q: Vec2| pts.iter().enumerate().min_by(|a, b| a.1.distance(q).total_cmp(&b.1.distance(q))).map_or(0, |m| m.0) as f32;
                let mut list: Vec<(f32, Vec2)> = Vec::new();
                for (k, q) in ctrl.iter().enumerate() {
                    let fixed = k < sa.len() || k >= ctrl.len() - sb.len();
                    let i = at(*q);
                    if fixed || spans.iter().all(|s| (i - s.0 as f32).abs() * 3.0 > s.3 + 75.0) {
                        list.push((if k == 0 { -1.0 } else if k == ctrl.len() - 1 { 1e9 } else { i }, *q));
                    }
                }
                for (i, c, axis, half, _) in &spans {
                    for off in [-(half + 44.0), -(half + 16.0), -(half + 1.0), half + 1.0, half + 16.0, half + 44.0] {
                        list.push((*i as f32 + off / 3.0, *c + *axis * off));
                    }
                }
                list.sort_by(|a, b| a.0.total_cmp(&b.0));
                spline(&list.iter().map(|l| l.1).collect::<Vec<_>>(), 3.0)
            };
            // Profil en long : le niveau du terrain sous l'axe, largement lissé pour que la
            // chaussée monte et descende en pente douce. Les bouts gardent le niveau du lieu,
            // et la route arrive au niveau du tablier à chaque pont.
            let mut lvl: Vec<f32> = pts.iter().map(|q| level(q.x, q.y).max(0.7)).collect();
            // Dans un lieu bâti, le sol est déjà plat et les bâtiments y sont posés : on n'y touche pas.
            // Autour d'une ville, la route reste au niveau de la ville sur 56 m : les stations-service
            // et leurs boutiques, à la sortie, sont ainsi de plain-pied avec elle.
            // (Seulement du côté où il y a une station : ailleurs la route peut commencer à
            // monter ou descendre dès la sortie, sans rampe forcée.)
            let in_place = |q: Vec2| {
                PLACES.iter().enumerate().find(|(i, p)| {
                    let d = q - vec2(p.x, p.z);
                    let side = if d.x.abs() >= d.y.abs() { if d.x > 0.0 { EAST } else { WEST } } else if d.y > 0.0 { SOUTH } else { NORTH };
                    p.built() && d.length() < p.r + if STATIONS.contains(&(*i, side)) { 56.0 } else { 6.0 }
                }).map(|(_, p)| p)
            };
            // Un bout de route en pleine campagne (cul-de-sac, carrefour) est tenu à un seul niveau,
            // la moyenne du terrain sur ses derniers mètres, et non point par point.
            let n = pts.len();
            let flat = |r: std::ops::Range<usize>| lvl[r.clone()].iter().sum::<f32>() / r.len().max(1) as f32;
            let (head, tail) = (flat(0..5.min(n)), flat(n.saturating_sub(5)..n));
            let mut fixed: Vec<Option<f32>> = (0..n).map(|i| in_place(pts[i]).map(|p| if p.kind == Kind::Town { place_level(p) } else { lvl[i] }).or(if i < 5 && paved { Some(head) } else if i + 5 >= n && paved { Some(tail) } else { None })).collect();
            // (Un chemin de terre sans issue n'a pas de palier au bout : il suit le terrain en pente douce.)
            // Aux carrefours déjà nivelés par une autre liaison, on arrive à son niveau.
            for (c, h) in &anchors {
                for (i, q) in pts.iter().enumerate() {
                    // Sur 26 m : tant que deux routes qui se séparent sont encore côte à côte,
                    // elles restent au même niveau, sans dévers entre elles.
                    if q.distance(*c) < 26.0 {
                        fixed[i] = Some(*h);
                    }
                }
            }
            for (_, c, axis, half, top) in &spans {
                for (i, q) in pts.iter().enumerate() {
                    // Le palier dépasse de 14 m chaque bout : après le lissage final, la route est
                    // encore exactement au niveau du tablier sur les 5 premiers mètres.
                    if (*q - *c).dot(*axis).abs() < half + 14.0 && (*q - *c).perp_dot(*axis).abs() < 6.0 {
                        // Dix centimètres sous le tablier : il se détache du sol au lieu de s'y confondre.
                        fixed[i] = Some(top - 0.10);
                    }
                }
            }
            for pass in 0..5 {
                for (i, f) in fixed.iter().enumerate() {
                    if let Some(h) = f {
                        lvl[i] = *h;
                    }
                }
                // Trois grandes moyennes glissantes (±36 m), puis deux petites pour arrondir.
                let reach = if pass < 3 { 12usize } else { 3 };
                let src = lvl.clone();
                for i in 0..lvl.len() {
                    let (a, b) = (i.saturating_sub(reach), (i + reach).min(src.len() - 1));
                    lvl[i] = src[a..=b].iter().sum::<f32>() / (b - a + 1) as f32;
                }
            }
            // Pente limitée à 14 % : la route s'encaisse dans une tranchée ou monte sur un
            // remblai plutôt que de suivre un raidillon.
            // Les points imposés (lieux, ponts) reprennent leur niveau exact après le lissage.
            for (i, f) in fixed.iter().enumerate() {
                if let Some(h) = f {
                    lvl[i] = *h;
                }
            }
            let limit = 0.14 * 3.0;
            for _ in 0..4 {
                for i in 1..lvl.len() {
                    if fixed[i].is_none() {
                        lvl[i] = lvl[i].clamp(lvl[i - 1] - limit, lvl[i - 1] + limit);
                    }
                }
                for i in (0..lvl.len() - 1).rev() {
                    if fixed[i].is_none() {
                        lvl[i] = lvl[i].clamp(lvl[i + 1] - limit, lvl[i + 1] + limit);
                    }
                }
            }
            // Entre deux points imposés trop proches pour une pente douce (un plateau au bord
            // d'une rivière), la route descend d'un trait, en rampe régulière, sans cassure.
            let mut i = 0;
            while i + 1 < lvl.len() {
                if fixed[i].is_none() || fixed[i + 1].is_some() {
                    i += 1;
                    continue;
                }
                let Some(end) = (i + 1..lvl.len()).find(|k| fixed[*k].is_some()) else { break };
                if (lvl[end] - lvl[i]).abs() > limit * (end - i) as f32 {
                    for k in i + 1..end {
                        lvl[k] = lvl[i] + (lvl[end] - lvl[i]) * (k - i) as f32 / (end - i) as f32;
                    }
                }
                i = end;
            }
            // Dernier lissage : les cassures de pente à la sortie des paliers (ponts, lieux,
            // carrefours) sont arrondies. Seul le cœur de chaque palier reste intouché.
            let hard: Vec<bool> = (0..lvl.len()).map(|i| (i.saturating_sub(3)..=(i + 3).min(lvl.len() - 1)).all(|k| fixed[k].is_some())).collect();
            for _ in 0..4 {
                let src = lvl.clone();
                for i in 0..lvl.len() {
                    if !hard[i] {
                        let (a, b) = (i.saturating_sub(3), (i + 3).min(src.len() - 1));
                        lvl[i] = src[a..=b].iter().sum::<f32>() / (b - a + 1) as f32;
                    }
                }
            }
            // Les carrefours de cette liaison gardent son niveau pour celles qui s'y raccordent.
            let mut joints: Vec<Vec2> = link.via.iter().map(|v| vec2(v.0, v.1)).collect();
            joints.extend([link.a, link.b].iter().filter_map(|e| if let End::Pt(x, z) = e { Some(vec2(*x, *z)) } else { None }));
            for j in joints {
                if anchors.iter().all(|a| a.0.distance(j) > 1.0) {
                    if let Some((i, _)) = pts.iter().enumerate().min_by(|a, b| a.1.distance(j).total_cmp(&b.1.distance(j))) {
                        anchors.push((j, lvl[i]));
                    }
                }
            }
            segs.extend((0..pts.len().saturating_sub(1)).map(|i| (pts[i], pts[i + 1], paved, lvl[i], lvl[i + 1])));
        }
        // Dans chaque lieu (hors villes, qui ont leurs rues) : l'axe est-ouest relie entre eux
        // les couloirs par lesquels les liaisons arrivent.
        for (i, p) in PLACES.iter().enumerate().filter(|(_, p)| p.built() && p.kind != Kind::Town) {
            let mine: Vec<(Vec2, bool)> = LINKS
                .iter()
                .flat_map(|l| [(l.a, l.paved), (l.b, l.paved)])
                .filter(|(e, _)| matches!(e, End::At(k, _) if *k == i))
                .map(|(e, paved)| (link_end(e)[0], paved))
                .collect();
            let (lo, hi) = (mine.iter().map(|m| m.0.x).fold(f32::MAX, f32::min), mine.iter().map(|m| m.0.x).fold(f32::MIN, f32::max));
            if hi - lo > 0.5 {
                let (z, h) = (mine[0].0.y, place_level(p));
                let n = ((hi - lo) / 3.0).ceil() as usize;
                let at = |k: usize| vec2(lo + (hi - lo) * k as f32 / n as f32, z);
                segs.extend((0..n).map(|k| (at(k), at(k + 1), mine.iter().any(|m| m.1), h, h)));
            }
        }
        let mut cells = vec![Vec::new(); ROAD_CELLS * ROAD_CELLS];
        for (k, (a, b, ..)) in segs.iter().enumerate() {
            let (lo, hi) = (a.min(*b) - Vec2::splat(ROAD_FAR), a.max(*b) + Vec2::splat(ROAD_FAR));
            let cell = |v: f32| ((v / ROAD_CELL).floor().max(0.0) as usize).min(ROAD_CELLS - 1);
            for cz in cell(lo.y)..=cell(hi.y) {
                for cx in cell(lo.x)..=cell(hi.x) {
                    cells[cz * ROAD_CELLS + cx].push(k as u16);
                }
            }
        }
        Roads { segs, cells, bridges }
    })
}

/// Ponts de l'île (aucun dans l'arène).
pub fn bridges() -> &'static [Bridge] {
    if is_island() {
        &roads().bridges
    } else {
        &[]
    }
}

/// Distances au chemin de terre et à la route goudronnée les plus proches, et écart signé à
/// l'axe de cette route (pour sa ligne médiane). `ROAD_FAR` et plus : rien à proximité.
pub fn road_info(x: f32, z: f32) -> (f32, f32, f32) {
    let r = roads();
    let cell = |v: f32| ((v / ROAD_CELL).floor().max(0.0) as usize).min(ROAD_CELLS - 1);
    let p = vec2(x, z);
    let (mut dirt, mut tar, mut signed) = (99.0f32, 99.0f32, 99.0f32);
    for k in &r.cells[cell(z) * ROAD_CELLS + cell(x)] {
        let (a, b, paved, ..) = r.segs[*k as usize];
        let d = seg_dist(p, a, b);
        if !paved {
            dirt = dirt.min(d);
        } else if d < tar {
            tar = d;
            signed = if (b - a).perp_dot(p - a) < 0.0 { -d } else { d };
        }
    }
    (dirt, tar, signed)
}

/// Distance à l'axe de la route la plus proche et niveau de sa chaussée à cet endroit. Près
/// d'un embranchement, le niveau est un mélange de ceux des routes voisines.
fn road_grade(x: f32, z: f32) -> Option<(f32, f32)> {
    let r = roads();
    let cell = |v: f32| ((v / ROAD_CELL).floor().max(0.0) as usize).min(ROAD_CELLS - 1);
    let p = vec2(x, z);
    let (mut best, mut sum, mut weight) = (f32::MAX, 0.0f32, 0.0f32);
    for k in &r.cells[cell(z) * ROAD_CELLS + cell(x)] {
        let (a, b, _, ha, hb) = r.segs[*k as usize];
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
        let d = (p - (a + ab * t)).length();
        let w = 1.0 / (d + 1.0).powi(4);
        sum += (ha + (hb - ha) * t) * w;
        weight += w;
        best = best.min(d);
    }
    (weight > 0.0).then(|| (best, sum / weight))
}

/// Distance à la route ou au chemin le plus proche.
pub fn road_dist(x: f32, z: f32) -> f32 {
    if !is_island() {
        return f32::MAX;
    }
    let (dirt, tar, _) = road_info(x, z);
    dirt.min(tar)
}

/// Rues goudronnées des villes : une nord-sud et une est-ouest, qui se croisent au centre.
/// Renvoie l'écart signé à l'axe de chacune (très grand hors des villes) ; la distance est
/// sa valeur absolue. Signé, l'écart varie en ligne droite : il reste exact une fois
/// interpolé sur les triangles du relief.
pub fn street_offset(x: f32, z: f32) -> (f32, f32) {
    let mut out = (99.0f32, 99.0f32);
    if !is_island() {
        return out;
    }
    for (i, p) in PLACES.iter().enumerate().filter(|(_, p)| p.kind == Kind::Town) {
        let (dx, dz) = (x - p.x, z - p.z);
        if dx.abs() > p.r || dz.abs() > p.r {
            continue;
        }
        // Chaque bras de rue va jusqu'à la sortie de la ville si une route en part ; sinon il
        // n'existe pas (le carrefour devient un T) : aucune rue ne finit dans le vide.
        let reach = |side: u8| if linked(i, side) { p.r * 0.92 } else { 6.5 };
        if dz > -reach(NORTH) && dz < reach(SOUTH) && dx.abs() < 40.0 && dx.abs() < out.0.abs() {
            out.0 = dx;
        }
        if dx > -reach(WEST) && dx < reach(EAST) && dz.abs() < 40.0 && dz.abs() < out.1.abs() {
            out.1 = dz;
        }
    }
    out
}

/// Distance à la rue nord-sud et à la rue est-ouest les plus proches.
pub fn street_dist(x: f32, z: f32) -> (f32, f32) {
    let (a, b) = street_offset(x, z);
    (a.abs(), b.abs())
}

/// Hauteur du terrain avant aplanissement des lieux bâtis.
fn natural(x: f32, z: f32) -> f32 {
    let c = ISLAND_SIZE * 0.5;
    let (dx, dz) = (x - c, z - c);
    let r = (dx * dx + dz * dz).sqrt();
    let a = dz.atan2(dx);
    // Contour de l'île : un rayon qui ondule avec l'angle, plus un peu de bruit.
    let shore = 800.0 * (1.0 + 0.09 * (2.0 * a + 0.7).sin() + 0.07 * (3.0 * a + 2.1).sin() + 0.045 * (5.0 * a + 4.0).sin() + 0.03 * (9.0 * a + 1.3).sin())
        + (noise(x / 90.0, z / 90.0, 7) - 0.5) * 70.0;
    let land = smooth((shore - r) / 110.0);
    // Collines douces et larges ; le petit relief est léger pour que le sol reste lisse.
    let mut h = 5.0 + fbm(x / 260.0, z / 260.0, 11) * 30.0 + fbm(x / 80.0, z / 80.0, 21) * 3.0;
    // Montagnes : un dôme, creusé de crêtes et de ravines qui rayonnent du sommet.
    for (k, (mx, mz, mh, mr)) in MOUNTAINS.into_iter().enumerate() {
        let d = ((x - mx) * (x - mx) + (z - mz) * (z - mz)).sqrt();
        if d < mr {
            let dome = smooth(1.0 - d / mr).powf(1.2);
            let ridge = 1.0 - (2.0 * fbm(x / 85.0, z / 85.0, 15 + k as u32) - 1.0).abs();
            let crest = if k < 2 { 0.62 + 0.38 * ridge * ridge } else { 0.85 + 0.15 * ridge };
            h += mh * dome * crest;
        }
    }
    let p = vec2(x, z);
    // Marais : terrain bas et presque plat, entre terre et eau.
    let swamp = PLACES[11];
    let ds = (p - vec2(swamp.x, swamp.z)).length();
    h += (0.35 + (noise(x / 14.0, z / 14.0, 31) - 0.5) * 1.6 - h) * smooth(1.0 - (ds - swamp.r * 0.6) / 70.0);
    // Lac.
    let lake = PLACES[3];
    let dl = (p - vec2(lake.x, lake.z)).length() + (noise(x / 50.0, z / 50.0, 41) - 0.5) * 40.0;
    h += (-3.5 - h) * smooth(1.0 - (dl - lake.r * 0.75) / 55.0);
    // Étangs.
    for (px, pz, pr) in PONDS {
        let d = (p - vec2(px, pz)).length() + (noise(x / 30.0, z / 30.0, 43) - 0.5) * 16.0;
        h += (-2.2 - h) * smooth(1.0 - (d - pr * 0.7) / 30.0);
    }
    // Rivières : leur cours ondule, et leur lit s'élargit par endroits.
    let q = vec2(x + (noise(x / 55.0, z / 55.0, 45) - 0.5) * 26.0, z + (noise(x / 55.0, z / 55.0, 46) - 0.5) * 26.0);
    for river in RIVERS {
        let d = river.windows(2).map(|s| seg_dist(q, vec2(s[0].0, s[0].1), vec2(s[1].0, s[1].1))).fold(f32::MAX, f32::min);
        let wide = 9.0 + 6.0 * noise(x / 120.0, z / 120.0, 47);
        h += (-2.0 - h) * smooth(1.0 - (d - wide) / 34.0);
    }
    -9.0 + land * (9.0 + h)
}

/// Îlot d'attente, au large du coin nord-ouest : on y patiente avant le départ.
pub const LOBBY: (f32, f32) = (190.0, 190.0);
pub const LOBBY_Y: f32 = 3.0;

/// Emplacement d'attente du joueur `i`, en cercle autour du centre de l'îlot.
pub fn lobby_spot(i: usize) -> (f32, f32, f32) {
    let a = i as f32 * 0.785;
    (LOBBY.0 + a.sin() * 9.0, LOBBY.1 + a.cos() * 9.0, a + std::f32::consts::PI)
}

/// Hauteur à laquelle un lieu bâti est aplani : un multiple de la hauteur d'étage,
/// pour que les bâtiments posent exactement sur le sol.
pub fn place_level(p: &Place) -> f32 {
    ((natural(p.x, p.z) / LEVEL).round().max(1.0)) * LEVEL
}

#[cfg(test)]
fn height_at(x: f32, z: f32) -> f32 {
    flatten(x, z, natural(x, z))
}

/// Aplanit les lieux bâtis et dresse l'îlot d'attente, à partir du relief naturel `h`.
fn flatten_places(x: f32, z: f32, mut h: f32) -> f32 {
    for p in PLACES.iter().filter(|p| p.built()) {
        let d = ((x - p.x) * (x - p.x) + (z - p.z) * (z - p.z)).sqrt();
        // Le plat déborde de 12 m du lieu : avec un relief à un point tous les 8 m, c'est ce
        // qu'il faut pour que le sol soit vraiment de niveau jusqu'aux derniers bâtiments.
        if d < p.r + 72.0 {
            h += (place_level(p) - h) * smooth(1.0 - (d - p.r - 12.0) / 60.0);
        }
    }
    // Îlot d'attente : un plateau rond qui sort de la mer.
    let d = ((x - LOBBY.0) * (x - LOBBY.0) + (z - LOBBY.1) * (z - LOBBY.1)).sqrt();
    h += (LOBBY_Y - h) * smooth(1.0 - (d - 34.0) / 30.0);
    h
}

/// Relief naturel lissé deux fois (plus de cassures entre deux points voisins), avant que les
/// lieux bâtis soient aplanis. C'est sur lui que les routes repèrent l'eau à franchir.
fn base_heights() -> &'static [f32] {
    static GRID: OnceLock<Vec<f32>> = OnceLock::new();
    GRID.get_or_init(|| {
        let n = NODES;
        let rows: Vec<Vec<f32>> = std::thread::scope(|sc| {
            let jobs: Vec<_> = (0..8usize).map(|part| sc.spawn(move || ((part * n / 8) * n..((part + 1) * n / 8) * n).map(|i| natural((i % n) as f32 * NODE, (i / n) as f32 * NODE)).collect::<Vec<f32>>())).collect();
            jobs.into_iter().map(|j| j.join().unwrap_or_default()).collect()
        });
        let mut g: Vec<f32> = rows.into_iter().flatten().collect();
        g.resize(n * n, -9.0);
        for _ in 0..2 {
            let src = g.clone();
            for j in 1..n - 1 {
                for i in 1..n - 1 {
                    let at = |a: usize, b: usize| src[b * n + a];
                    g[j * n + i] = (at(i, j) * 4.0 + (at(i - 1, j) + at(i + 1, j) + at(i, j - 1) + at(i, j + 1)) * 2.0 + at(i - 1, j - 1) + at(i + 1, j - 1) + at(i - 1, j + 1) + at(i + 1, j + 1)) / 16.0;
                }
            }
        }
        g
    })
}

/// Grille des hauteurs de l'île, calculée au premier appel : le relief lissé, puis les lieux
/// bâtis aplanis et les culées des ponts.
pub fn heights() -> &'static [f32] {
    static GRID: OnceLock<Vec<f32>> = OnceLock::new();
    GRID.get_or_init(|| base_heights().iter().enumerate().map(|(i, h)| flatten((i % NODES) as f32 * NODE, (i / NODES) as f32 * NODE, *h)).collect())
}

/// Hauteur lue dans une grille, avec le même découpage en triangles que l'affichage.
fn sample(g: &[f32], x: f32, z: f32) -> f32 {
    let (fx, fz) = ((x / NODE).clamp(0.0, NODES as f32 - 1.001), (z / NODE).clamp(0.0, NODES as f32 - 1.001));
    let (ix, iz) = (fx as usize, fz as usize);
    let (u, v) = (fx - ix as f32, fz - iz as f32);
    let at = |i: usize, j: usize| g[j * NODES + i];
    let (h00, h10, h01, h11) = (at(ix, iz), at(ix + 1, iz), at(ix, iz + 1), at(ix + 1, iz + 1));
    if u + v <= 1.0 {
        h00 + (h10 - h00) * u + (h01 - h00) * v
    } else {
        h11 + (h01 - h11) * (1.0 - u) + (h10 - h11) * (1.0 - v)
    }
}

/// Hauteur du terrain en un point (0 dans l'arène).
pub fn ground(x: f32, z: f32) -> f32 {
    if !is_island() {
        return 0.0;
    }
    sample(heights(), x, z)
}

/// Relief final en un point de la grille : lieux aplanis, puis culées des ponts.
fn flatten(x: f32, z: f32, h: f32) -> f32 {
    let mut h = flatten_places(x, z, h);
    // Routes et chemins : le terrain est nivelé au niveau de la chaussée sur toute sa largeur
    // (elle est plate en travers), puis rejoint le relief par un talus ou une tranchée. Sous
    // les ponts, la rivière garde son lit.
    if let Some((d, grade)) = road_grade(x, z) {
        let under_bridge = roads().bridges.iter().any(|b| {
            let axis = if b.along_x { vec2(1.0, 0.0) } else { vec2(0.0, 1.0) };
            let rel = vec2(x - b.x, z - b.z);
            rel.dot(axis).abs() < b.half - 2.0 && rel.perp_dot(axis).abs() < 16.0
        });
        // Rien à niveler dans un lieu bâti (déjà plat) ; le raccord se fait à sa lisière.
        let outside = PLACES.iter().filter(|p| p.built()).map(|p| ((x - p.x) * (x - p.x) + (z - p.z) * (z - p.z)).sqrt() - p.r).fold(f32::MAX, f32::min);
        // Plat jusqu'à 15,5 m de l'axe : avec une maille de 8 m, c'est ce qu'il faut pour que
        // les 4 m de chaussée de chaque côté soient vraiment de niveau.
        if d < 32.0 && !under_bridge && outside > 0.0 {
            h += (grade - h) * smooth(1.0 - (d - 15.5) / 16.5) * smooth(outside / 4.0);
        }
    }
    // Stations-service : une plate-forme au niveau de la route, sous l'auvent et la boutique.
    for (i, side) in STATIONS {
        let reach = PLACES[i].r * 0.92;
        let (cx, cz) = roadside(i, side, reach + 27.0, 20.0);
        let d = ((x - cx) * (x - cx) + (z - cz) * (z - cz)).sqrt();
        if d < 40.0 {
            let (rx, rz) = roadside(i, side, reach + 27.0, 0.0);
            if let Some((_, grade)) = road_grade(rx, rz) {
                h += (grade - h) * smooth(1.0 - (d - 28.0) / 12.0);
            }
        }
    }
    // Chaque bâtiment repose sur une plate-forme de niveau, qui déborde de ses murs.
    for b in crate::world::island_buildings() {
        let c = crate::consts::CELL;
        let (x0, z0, x1, z1) = (b.x as f32 * c, b.z as f32 * c, (b.x + b.w) as f32 * c, (b.z + b.d) as f32 * c);
        let d = (x0 - x).max(x - x1).max(z0 - z).max(z - z1);
        if d < 22.0 {
            h += (b.y as f32 * crate::consts::LEVEL - h) * smooth(1.0 - (d - 12.0) / 10.0);
        }
    }
    // Culées des ponts : la rive monte jusqu'au tablier à chaque bout.
    for b in &roads().bridges {
        let axis = if b.along_x { vec2(1.0, 0.0) } else { vec2(0.0, 1.0) };
        let rel = vec2(x - b.x, z - b.z);
        // Sous le tablier, rien ne dépasse : les berges sont taillées pour laisser 2,6 m de
        // passage sous le pont (il fait 1 m d'épaisseur), et remontent juste avant chaque bout.
        let (along, across) = (rel.dot(axis).abs(), rel.perp_dot(axis).abs());
        if along < b.half + 2.0 && across < 26.0 {
            let limit = b.top - 3.6 + 3.5 * smooth((along - (b.half - 7.0)) / 6.0);
            if h > limit {
                h += (limit - h) * smooth(1.0 - (across - 12.0) / 14.0);
            }
        }
        for sign in [-1.0f32, 1.0] {
            let along = rel.dot(axis) * sign;
            let d = (rel - axis * sign * (b.half + 1.0)).length();
            // Tout près du bout, jamais plus bas que le tablier : la maille de 8 m du relief
            // ne doit pas laisser une marche.
            // Seulement sur les derniers mètres du tablier : au-delà, c'est le profil de la route
            // qui règle le niveau, sans palier imposé qui ferait une cassure.
            if d < 12.0 && along > b.half - 9.0 && along < b.half + 3.0 {
                h = h.max(b.top - 0.12);
            }
        }
    }
    h
}

/// Stations-service : (rang de la ville, côté de la sortie).
pub const STATIONS: [(usize, u8); 6] = [(0, EAST), (1, EAST), (6, EAST), (8, WEST), (9, NORTH), (13, SOUTH)];

/// Point au bord d'une sortie de ville : `along` mètres depuis le centre dans le sens de la
/// sortie, `lat` mètres sur le côté de la route.
pub fn roadside(place: usize, side: u8, along: f32, lat: f32) -> (f32, f32) {
    let p = &PLACES[place];
    let (ax, az) = [(0.0f32, -1.0f32), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)][side as usize % 4];
    (p.x + ax * along - az * lat, p.z + az * along + ax * lat)
}

/// Pistes d'une station-service, en tronçons : une voie d'entrée qui quitte la route, une
/// piste de chaque côté de l'îlot des pompes, et une voie de sortie qui la rejoint.
fn aprons() -> &'static [(Vec2, Vec2)] {
    static ALL: OnceLock<Vec<(Vec2, Vec2)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut out = Vec::new();
        for (i, side) in STATIONS {
            let reach = PLACES[i].r * 0.92;
            let at = |along: f32, lat: f32| {
                let (x, z) = roadside(i, side, reach + along, lat);
                vec2(x, z)
            };
            // La dalle commence à 9 m de l'axe : une bande d'herbe la sépare de la chaussée, que
            // seules les deux voies d'accès traversent.
            for (a, b) in [((5.0, 2.5), (16.0, 13.0)), ((16.0, 13.0), (38.0, 13.0)), ((38.0, 13.0), (49.0, 2.5)), ((17.0, 21.0), (37.0, 21.0)), ((16.0, 13.0), (17.0, 21.0)), ((38.0, 13.0), (37.0, 21.0)), ((27.0, 21.0), (27.0, 28.0))] {
                out.push((at(a.0, a.1), at(b.0, b.1)));
            }
        }
        // Centrale : voies de service vers la salle des machines, les tours et le parking.
        let plant = PLACES[22];
        for (a, b) in [((0.0, 0.0), (-46.0, 0.0)), ((-46.0, 0.0), (-46.0, -34.0)), ((-46.0, 0.0), (-46.0, 30.0)), ((46.0, 0.0), (46.0, -28.0)), ((46.0, -14.0), (58.0, -14.0)), ((30.0, 4.0), (30.0, 40.0)), ((23.0, 34.0), (37.0, 34.0)), ((23.0, 42.0), (37.0, 42.0)), ((30.0, 4.0), (30.0, 0.0))] {
            out.push((vec2(plant.x + a.0, plant.z + a.1), vec2(plant.x + b.0, plant.z + b.1)));
        }
        // Parkings : à l'est du grand bâtiment (hôtel, école, motel) des villes dont la sortie
        // est n'a pas de station, deux rangées reliées à la rue.
        for (x, z) in parkings() {
            for (a, b) in [((-3.5, -6.0), (-3.5, 6.0)), ((3.5, -6.0), (3.5, 6.0)), ((0.0, -10.5), (0.0, -6.0)), ((-3.5, -6.0), (3.5, -6.0))] {
                out.push((vec2(x + a.0, z + a.1), vec2(x + b.0, z + b.1)));
            }
        }
        out
    })
}

/// Centres des parkings de ville.
pub fn parkings() -> Vec<(f32, f32)> {
    [8usize, 9, 13].iter().map(|i| (PLACES[*i].x + 62.0, PLACES[*i].z + 15.5)).collect()
}

/// Allées : de la porte de chaque bâtiment jusqu'à la rue ou la route. Tronçons
/// (début, fin, dallée). En ville l'allée est dallée et rejoint le trottoir ; ailleurs c'est
/// un sentier de terre qui rejoint la route du lieu.
pub fn walks() -> &'static [(Vec2, Vec2, bool)] {
    static ALL: OnceLock<Vec<(Vec2, Vec2, bool)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut out = Vec::new();
        let all = crate::world::island_buildings();
        for b in all {
            let (door, n3) = b.door_spot();
            let (d, n) = (vec2(door.x, door.z), vec2(n3.x, n3.z));
            let side = n.perp();
            let Some((pi, place)) = PLACES.iter().enumerate().filter(|(_, p)| p.built()).min_by(|a, b| d.distance(vec2(a.1.x, a.1.z)).total_cmp(&d.distance(vec2(b.1.x, b.1.z)))) else { continue };
            let c = vec2(place.x, place.z);
            // Un trajet est libre s'il ne traverse aucun autre bâtiment.
            let free = |a: Vec2, e: Vec2| (0..=((a.distance(e) / 1.5) as usize)).all(|k| {
                let q = a.lerp(e, k as f32 * 1.5 / a.distance(e).max(0.1));
                !all.iter().any(|o| !std::ptr::eq(o, b) && q.x > o.x as f32 * 4.0 - 1.2 && q.x < (o.x + o.w) as f32 * 4.0 + 1.2 && q.y > o.z as f32 * 4.0 - 1.2 && q.y < (o.z + o.d) as f32 * 4.0 + 1.2)
            });
            let town = place.kind == Kind::Town && d.distance(c) < place.r;
            // Longueur à parcourir tout droit depuis la porte : jusqu'au trottoir (ville), jusqu'à
            // la piste (boutique de station) ou jusqu'à l'axe est-ouest du lieu.
            let reach = if b.style == 15 {
                5.0
            } else if town {
                (if n.x != 0.0 { (d.x - c.x).abs() } else { (d.y - c.y).abs() }) - 5.6
            } else if n.y != 0.0 {
                (d.y - (c.y + corridors(place.kind).0)).abs() - 3.2
            } else {
                // Porte tournée vers le couloir nord ou sud du lieu : jusqu'au bord de sa route.
                let (line, north, south) = corridors(place.kind);
                let lane = c.x + if d.y < c.y + line { north } else { south };
                (d.x - lane).abs() - 3.2
            };
            let reach = reach.clamp(2.0, 60.0);
            let start = d + n * 0.2;
            // Tout droit si c'est libre ; sinon un pas de côté le long de la façade d'abord.
            let mut route = vec![start, d + n * reach];
            if !free(start + n * 1.5, d + n * reach) {
                for k in [1.0f32, -1.0, 2.0, -2.0, 3.0, -3.0, 4.0, -4.0] {
                    let (a, e) = (d + n * 2.2 + side * k * 2.5, d + n * reach + side * k * 2.5);
                    if free(a, e) {
                        route = vec![start, d + n * 2.2, a, e];
                        break;
                    }
                }
            }
            // Hors des villes : le long de l'axe du lieu jusqu'au point où une route arrive.
            if !town && b.style != 15 {
                let ends: Vec<Vec2> = LINKS.iter().flat_map(|l| [l.a, l.b]).filter(|e| matches!(e, End::At(k, _) if *k == pi)).map(|e| link_end(e)[0]).collect();
                let last = route[route.len() - 1];
                if let Some(hub) = ends.iter().min_by(|a, e| a.distance(last).total_cmp(&e.distance(last))) {
                    if hub.distance(last) > 3.0 {
                        route.push(*hub);
                    }
                }
            }
            out.extend(route.windows(2).map(|w| (w[0], w[1], town || b.style == 15)));
        }
        out
    })
}

/// Distances à l'allée dallée et au sentier de terre les plus proches.
pub fn walk_dist(x: f32, z: f32) -> (f32, f32) {
    static CELLS: OnceLock<Vec<Vec<u16>>> = OnceLock::new();
    let cell = |v: f32| ((v / ROAD_CELL).floor().max(0.0) as usize).min(ROAD_CELLS - 1);
    let cells = CELLS.get_or_init(|| {
        let mut cells = vec![Vec::new(); ROAD_CELLS * ROAD_CELLS];
        for (k, (a, b, _)) in walks().iter().enumerate() {
            let (lo, hi) = (a.min(*b) - Vec2::splat(12.0), a.max(*b) + Vec2::splat(12.0));
            for cz in cell(lo.y)..=cell(hi.y) {
                for cx in cell(lo.x)..=cell(hi.x) {
                    cells[cz * ROAD_CELLS + cx].push(k as u16);
                }
            }
        }
        cells
    });
    let p = vec2(x, z);
    let (mut paved, mut dirt) = (99.0f32, 99.0f32);
    for k in &cells[cell(z) * ROAD_CELLS + cell(x)] {
        let (a, b, slab) = walks()[*k as usize];
        let d = seg_dist(p, a, b);
        if slab {
            paved = paved.min(d);
        } else {
            dirt = dirt.min(d);
        }
    }
    (paved, dirt)
}

/// Distance à la piste de station-service la plus proche.
pub fn apron_dist(x: f32, z: f32) -> f32 {
    let p = vec2(x, z);
    aprons().iter().map(|(a, b)| seg_dist(p, *a, *b)).fold(99.0, f32::min)
}

/// Sol sur lequel on marche : le terrain, ou le fond de l'eau tant qu'on a pied.
pub fn walk_ground(x: f32, z: f32) -> f32 {
    ground(x, z).max(if is_island() { WADE } else { 0.0 })
}

/// Distance à laquelle un rayon touche le sol.
pub fn ray_ground(o: Vec3, d: Vec3, max: f32) -> Option<f32> {
    if !is_island() {
        if d.y >= -1e-6 || o.y <= 0.0 {
            return None;
        }
        return Some(-o.y / d.y).filter(|t| *t <= max);
    }
    // On avance par pas, puis on affine par dichotomie.
    let above = |t: f32| {
        let p = o + d * t;
        p.y - ground(p.x, p.z)
    };
    if above(0.0) <= 0.0 {
        return None;
    }
    let (mut t, step) = (0.0f32, 1.5f32);
    while t < max {
        let next = (t + step).min(max);
        if above(next) <= 0.0 {
            let (mut lo, mut hi) = (t, next);
            for _ in 0..12 {
                let mid = (lo + hi) * 0.5;
                if above(mid) <= 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            return Some(hi);
        }
        t = next;
    }
    None
}

/// Maille de la grille des arbres : au plus un arbre par case.
pub const TREE_CELL: f32 = 9.5;

/// Arbre de la case donnée, s'il y en a un : (x, z, taille). Toujours le même pour une
/// case donnée, côté serveur comme côté client. Dense dans la forêt, clairsemé ailleurs,
/// absent des lieux bâtis, de l'eau et des plages.
pub fn tree(cx: i32, cz: i32) -> Option<(f32, f32, f32)> {
    let x = (cx as f32 + 0.15 + 0.7 * hash(cx, cz, 51)) * TREE_CELL;
    let z = (cz as f32 + 0.15 + 0.7 * hash(cx, cz, 52)) * TREE_CELL;
    if x < 0.0 || z < 0.0 || x >= ISLAND_SIZE || z >= ISLAND_SIZE || ground(x, z) < 1.3 {
        return None;
    }
    if (x - LOBBY.0).abs() < 80.0 && (z - LOBBY.1).abs() < 80.0 {
        return None;
    }
    let mut density = 0.22 + 0.50 * smooth(noise(x / 130.0, z / 130.0, 61) * 2.0 - 0.7);
    for p in &PLACES {
        let d = ((x - p.x) * (x - p.x) + (z - p.z) * (z - p.z)).sqrt();
        match p.kind {
            Kind::Forest if d < p.r => density = 0.9,
            Kind::Swamp if d < p.r => density = density.max(0.4),
            Kind::Lake => {}
            _ if p.built() && d < p.r + 14.0 => return None,
            _ => {}
        }
    }
    (hash(cx, cz, 53) < density).then(|| (x, z, 0.8 + 0.6 * hash(cx, cz, 54)))
}

/// Une boîte (en mètres) touche-t-elle le sol ? Sert à savoir si une pièce est soutenue.
pub fn touches_ground(min: Vec3, max: Vec3) -> bool {
    if !is_island() {
        return min.y <= 0.05;
    }
    let (cx, cz) = ((min.x + max.x) * 0.5, (min.z + max.z) * 0.5);
    [(min.x, min.z), (max.x, min.z), (min.x, max.z), (max.x, max.z), (cx, cz)].iter().any(|(x, z)| ground(*x, *z) >= min.y - 0.35)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_is_an_island() {
        // Les bords de la carte sont sous l'eau, les lieux bâtis sont sur la terre ferme.
        for i in 0..NODES {
            let t = i as f32 * NODE;
            for (x, z) in [(t, 0.0), (t, ISLAND_SIZE), (0.0, t), (ISLAND_SIZE, t)] {
                assert!(height_at(x, z) < -3.0, "bord émergé en ({x}, {z})");
            }
        }
        for p in PLACES.iter().filter(|p| p.built()) {
            let h = height_at(p.x, p.z);
            assert!(h >= 3.0 && (h / LEVEL - (h / LEVEL).round()).abs() < 1e-3, "{} à {h} m", p.name);
            // Tout le terrain aplani est hors d'eau.
            assert!(natural(p.x + p.r, p.z) > -2.0 && natural(p.x - p.r, p.z) > -2.0, "{} déborde dans l'eau", p.name);
        }
        let lake = PLACES[3];
        assert!(height_at(lake.x, lake.z) < -1.0, "le lac est à sec");
        let land = (0..NODES * NODES).filter(|i| height_at((i % NODES) as f32 * NODE, (i / NODES) as f32 * NODE) > 0.0).count();
        let share = land as f32 / (NODES * NODES) as f32;
        assert!((0.35..0.60).contains(&share), "part de terre : {share}");
    }
}
