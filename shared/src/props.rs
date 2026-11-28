//! Décor cassable de l'île : arbres, buissons, rochers, voitures, caisses, clôtures…
//!
//! La liste est calculée une fois à partir de formules fixes : elle est identique côté
//! serveur et côté client, et chaque objet est désigné par son rang dans la liste. Le
//! monde ne retient que les objets détruits (`World::gone`).

use crate::consts::CELL;
use crate::raycast::ray_box;
use crate::terrain::{ground, hash, noise, road_dist, tree, Kind, ISLAND_SIZE, LOBBY, PLACES, TREE_CELL};
use crate::world::{island_buildings, Material};
use glam::{vec3, Vec3};
use std::collections::HashSet;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PropKind {
    Pine,
    Oak,
    Birch,
    Bush,
    Rock,
    Boulder,
    Car,
    Barrel,
    Crate,
    Hay,
    Fence,
    Lamp,
    Container,
    // Mobilier des bâtiments.
    Sofa,
    Table,
    Chair,
    Bed,
    Shelf,
    Fridge,
    Rack,
    // Nature.
    Palm,
    DeadTree,
    Stump,
    Log,
    Spire,
    // Petits lieux de la campagne.
    Tent,
    Campfire,
    Signpost,
    Pole,
    Scarecrow,
    Wall,
    Boat,
    Bench,
    Well,
    /// Gros buisson touffu : on y entre et on s'y cache, il n'arrête ni les joueurs ni la vue de l'intérieur.
    Thicket,
    /// Ponton de bois sur l'eau : on marche dessus.
    Dock,
    /// Séchoir à poissons des camps de pêcheurs.
    FishRack,
    /// Petit voilier au mouillage.
    Sailboat,
    /// Pont de pierre : `size` est sa demi-longueur en mètres, `turn` son sens (+2 : goudronné).
    Bridge,
    // Villes, bords de route et énergie.
    Pool,
    Hedge,
    Terrace,
    GasStation,
    Kiosk,
    BusStop,
    Billboard,
    Turbine,
    Pumpjack,
    Solar,
    CoolingTower,
    Swing,
    /// Clocher d'église.
    Steeple,
    // Véhicules.
    Truck,
    Pickup,
    Camper,
    Bus,
    Taxi,
    // Centrale.
    Dome,
    Barrier,
    Pylon,
    // Mobilier propre à certains bâtiments.
    Altar,
    Counter,
    Board,
    Machine,
    Console,
    Stove,
}

#[derive(Clone, Copy, Debug)]
pub struct Prop {
    pub kind: PropKind,
    /// Point au sol.
    pub pos: Vec3,
    pub size: f32,
    /// Quarts de tour autour de la verticale.
    pub turn: u8,
    /// Graine des variations d'aspect (teinte, forme).
    pub seed: u32,
}

impl Prop {
    pub fn is_tree(&self) -> bool {
        matches!(self.kind, PropKind::Pine | PropKind::Oak | PropKind::Birch | PropKind::Palm | PropKind::DeadTree)
    }

    /// Matériau récolté en le frappant à la pioche.
    pub fn mat(&self) -> Material {
        use PropKind::*;
        match self.kind {
            Pine | Oak | Birch | Bush | Crate | Hay | Fence | Sofa | Table | Chair | Bed | Shelf | Palm | DeadTree | Stump | Log | Tent | Signpost | Pole | Scarecrow | Boat | Bench | Thicket | Dock | FishRack | Sailboat | Hedge | Terrace | Counter | Board => Material::Wood,
            Rock | Boulder | Spire | Campfire | Wall | Well | Bridge | Pool | Kiosk | CoolingTower | Steeple | Dome | Altar => Material::Brick,
            Car | Barrel | Lamp | Container | Fridge | Rack | GasStation | BusStop | Billboard | Turbine | Pumpjack | Solar | Swing | Truck | Pickup | Camper | Bus | Taxi | Barrier | Pylon | Machine | Console | Stove => Material::Metal,
        }
    }

    pub fn max_hp(&self) -> f32 {
        use PropKind::*;
        match self.kind {
            Pine => 350.0,
            Oak => 450.0,
            Birch => 220.0,
            Bush => 40.0,
            Rock => 300.0,
            Boulder => 700.0,
            Car => 450.0,
            Barrel => 120.0,
            Crate => 120.0,
            Hay => 150.0,
            Fence => 100.0,
            Lamp => 200.0,
            Container => 900.0,
            Sofa => 150.0,
            Table => 120.0,
            Chair => 60.0,
            Bed => 150.0,
            Shelf => 140.0,
            Fridge => 200.0,
            Rack => 220.0,
            Palm => 260.0,
            DeadTree => 200.0,
            Stump => 90.0,
            Log => 140.0,
            Spire => 900.0,
            Tent => 160.0,
            Campfire => 80.0,
            Signpost => 80.0,
            Pole => 220.0,
            Scarecrow => 70.0,
            Wall => 260.0,
            Boat => 200.0,
            Bench => 110.0,
            Well => 400.0,
            Thicket => 90.0,
            Dock => 500.0,
            FishRack => 90.0,
            Sailboat => 320.0,
            Bridge => 2500.0,
            Pool => 400.0,
            Hedge => 60.0,
            Terrace => 80.0,
            GasStation => 600.0,
            Kiosk => 500.0,
            BusStop => 250.0,
            Billboard => 300.0,
            Turbine => 1200.0,
            Pumpjack => 500.0,
            Solar => 200.0,
            CoolingTower => 6000.0,
            Swing => 150.0,
            Steeple => 2500.0,
            Truck => 900.0,
            Pickup => 500.0,
            Camper => 650.0,
            Bus => 900.0,
            Taxi => 450.0,
            Dome => 5000.0,
            Barrier => 180.0,
            Pylon => 900.0,
            Altar => 300.0,
            Counter => 160.0,
            Board => 80.0,
            Machine => 400.0,
            Console => 220.0,
            Stove => 160.0,
        }
    }

    /// Matériaux obtenus en le détruisant entièrement à la pioche.
    pub fn total_yield(&self) -> f32 {
        use PropKind::*;
        match self.kind {
            Pine => 45.0,
            Oak => 65.0,
            Birch => 28.0,
            Bush => 4.0,
            Rock => 32.0,
            Boulder => 75.0,
            Car => 48.0,
            Barrel => 12.0,
            Crate => 14.0,
            Hay => 16.0,
            Fence => 9.0,
            Lamp => 16.0,
            Container => 85.0,
            Sofa => 16.0,
            Table => 12.0,
            Chair => 6.0,
            Bed => 16.0,
            Shelf => 15.0,
            Fridge => 18.0,
            Rack => 22.0,
            Palm => 32.0,
            DeadTree => 26.0,
            Stump => 12.0,
            Log => 20.0,
            Spire => 95.0,
            Tent => 18.0,
            Campfire => 8.0,
            Signpost => 8.0,
            Pole => 24.0,
            Scarecrow => 8.0,
            Wall => 28.0,
            Boat => 26.0,
            Bench => 12.0,
            Well => 40.0,
            Thicket => 7.0,
            Dock => 45.0,
            FishRack => 10.0,
            Sailboat => 40.0,
            Bridge => 150.0,
            Pool => 35.0,
            Hedge => 6.0,
            Terrace => 8.0,
            GasStation => 70.0,
            Kiosk => 50.0,
            BusStop => 30.0,
            Billboard => 30.0,
            Turbine => 120.0,
            Pumpjack => 60.0,
            Solar => 25.0,
            CoolingTower => 300.0,
            Swing => 18.0,
            Steeple => 160.0,
            Truck => 80.0,
            Pickup => 50.0,
            Camper => 60.0,
            Bus => 85.0,
            Taxi => 48.0,
            Dome => 250.0,
            Barrier => 14.0,
            Pylon => 90.0,
            Altar => 26.0,
            Counter => 16.0,
            Board => 8.0,
            Machine => 40.0,
            Console => 22.0,
            Stove => 16.0,
        }
    }

    /// Matériaux donnés par un coup de pioche infligeant `dmg`.
    pub fn harvest(&self, dmg: f32) -> u16 {
        (self.total_yield() * (dmg / self.max_hp()).min(1.0)).ceil().max(1.0) as u16
    }

    /// Demi-largeurs (x, z) et hauteur d'une boîte, selon l'orientation.
    fn boxed(&self, hx: f32, h: f32, hz: f32) -> (Vec3, Vec3) {
        let (hx, hz) = if self.turn % 2 == 1 { (hz, hx) } else { (hx, hz) };
        (self.pos + vec3(-hx, -0.6, -hz), self.pos + vec3(hx, h, hz))
    }

    /// Boîte qui arrête les joueurs (aucune pour un buisson).
    pub fn body(&self) -> Option<(Vec3, Vec3)> {
        use PropKind::*;
        let s = self.size;
        Some(match self.kind {
            Pine => self.boxed(0.30 * s, 5.0 * s, 0.30 * s),
            Oak => self.boxed(0.42 * s, 3.6 * s, 0.42 * s),
            Birch => self.boxed(0.20 * s, 4.6 * s, 0.20 * s),
            Bush | Thicket => return None,
            Rock => self.boxed(0.85 * s, 0.95 * s, 0.75 * s),
            Boulder => self.boxed(1.7 * s, 2.3 * s, 1.5 * s),
            Car => self.boxed(0.95, 1.45, 2.15),
            Barrel => self.boxed(0.40, 1.10, 0.40),
            Crate => self.boxed(0.60, 1.20, 0.60),
            Hay => self.boxed(0.75, 1.45, 0.65),
            Fence => self.boxed(2.0, 1.15, 0.12),
            Lamp => self.boxed(0.13, 4.6, 0.13),
            Container => self.boxed(1.25, 2.6, 3.0),
            Sofa => self.boxed(1.0, 0.85, 0.45),
            Table => self.boxed(0.8, 0.8, 0.5),
            Chair => self.boxed(0.24, 0.9, 0.24),
            Bed => self.boxed(0.6, 0.6, 1.0),
            Shelf => self.boxed(0.6, 2.0, 0.2),
            Fridge => self.boxed(0.36, 1.8, 0.34),
            Rack => self.boxed(1.0, 2.2, 0.35),
            Palm => self.boxed(0.22 * s, 5.4 * s, 0.22 * s),
            DeadTree => self.boxed(0.26 * s, 4.2 * s, 0.26 * s),
            Stump => self.boxed(0.42 * s, 0.6 * s, 0.42 * s),
            Log => self.boxed(0.38 * s, 0.7 * s, 1.5 * s),
            Spire => self.boxed(1.5 * s, 6.5 * s, 1.4 * s),
            Tent => self.boxed(1.25, 1.55, 1.6),
            Campfire => self.boxed(0.55, 0.35, 0.55),
            Signpost => self.boxed(0.10, 2.3, 0.10),
            Pole => self.boxed(0.16, 6.6, 0.16),
            Scarecrow => self.boxed(0.14, 2.1, 0.14),
            Wall => self.boxed(1.6, 0.95, 0.30),
            Boat => self.boxed(0.75, 0.6, 1.9),
            Bench => self.boxed(0.9, 0.5, 0.28),
            Well => self.boxed(0.95, 1.0, 0.95),
            Dock => self.boxed(1.1, DOCK_TOP, 4.0),
            FishRack => self.boxed(1.0, 1.7, 0.14),
            Sailboat => self.boxed(0.95, 0.85, 2.7),
            Pool => self.boxed(3.2, 0.45, 2.2),
            Hedge => self.boxed(2.0, 1.15, 0.35),
            Terrace => self.boxed(0.55, 0.78, 0.55),
            GasStation => self.boxed(0.55, 1.5, 3.4),
            Kiosk => self.boxed(2.6, 3.0, 2.0),
            BusStop => self.boxed(1.7, 2.4, 0.5),
            Billboard => self.boxed(0.22, 7.5, 0.22),
            Turbine => self.boxed(0.9, 30.0, 0.9),
            Pumpjack => self.boxed(0.9, 2.4, 2.8),
            Solar => self.boxed(2.0, 1.7, 1.2),
            // Creuse : sa coque est gérée à part par la physique (voir `tower_radius`).
            CoolingTower => return None,
            Swing => self.boxed(1.5, 2.2, 0.15),
            Steeple => self.boxed(1.8, 15.0, 1.8),
            Truck => self.boxed(1.25, 3.3, 4.3),
            Pickup => self.boxed(1.0, 1.75, 2.6),
            Camper => self.boxed(1.2, 3.0, 3.5),
            Bus => self.boxed(1.3, 3.1, 5.6),
            Taxi => self.boxed(0.95, 1.5, 2.15),
            Dome => self.boxed(6.5, 9.0, 6.5),
            Barrier => self.boxed(2.0, 2.3, 0.10),
            Pylon => self.boxed(1.2, 24.0, 1.2),
            Altar => self.boxed(0.9, 1.0, 0.45),
            Counter => self.boxed(1.1, 1.05, 0.32),
            Board => self.boxed(1.2, 2.0, 0.08),
            Machine => self.boxed(1.1, 1.7, 0.8),
            Console => self.boxed(1.0, 1.3, 0.42),
            Stove => self.boxed(0.36, 0.95, 0.32),
            // Seul le tablier arrête : `pos.y` est son dessus, on passe dessous s'il est haut.
            Bridge => {
                let (hx, hz) = if self.turn % 2 == 1 { (s, BRIDGE_HALF_WIDTH) } else { (BRIDGE_HALF_WIDTH, s) };
                (self.pos + vec3(-hx, -(self.pos.y + 0.6).min(1.0), -hz), self.pos + vec3(hx, 0.0, hz))
            }
        })
    }

    /// Boîtes touchées par les tirs et les coups : le corps, plus le feuillage.
    pub fn shapes(&self) -> [Option<(Vec3, Vec3)>; 2] {
        use PropKind::*;
        let s = self.size;
        let crown = |r: f32, y0: f32, y1: f32| Some((self.pos + vec3(-r, y0, -r), self.pos + vec3(r, y1, r)));
        match self.kind {
            Pine => [self.body(), crown(1.5 * s, 2.0 * s, 6.6 * s)],
            Oak => [self.body(), crown(2.2 * s, 2.8 * s, 6.4 * s)],
            Birch => [self.body(), crown(1.3 * s, 3.2 * s, 6.2 * s)],
            Palm => [self.body(), crown(1.8 * s, 4.8 * s, 6.4 * s)],
            Bush => [crown(0.9 * s, -0.2, 1.1 * s), None],
            CoolingTower => [None, None],
            Thicket => [crown(1.9 * s, -0.2, 2.2 * s), None],
            _ => [self.body(), None],
        }
    }

    /// Centre visuel (éclats, barre de vie).
    pub fn center(&self) -> Vec3 {
        let h = self.shapes()[0].map_or(1.0, |b| b.1.y - self.pos.y);
        self.pos + Vec3::Y * (h * 0.5).min(1.6)
    }
}

/// Tour de refroidissement : hauteur, rayon de la coque à une hauteur donnée, demi-largeur
/// de l'arche d'entrée (du côté +z) et hauteur de cette arche.
pub const TOWER_HEIGHT: f32 = 34.0;
pub const TOWER_DOOR: f32 = 2.4;
pub const TOWER_DOOR_TOP: f32 = 4.8;
pub fn tower_radius(y: f32) -> f32 {
    let t = (y / TOWER_HEIGHT).clamp(0.0, 1.0);
    9.0 * (0.62 + 0.38 * ((t - 0.68) / 0.68).powi(2).min(1.0))
}

/// Demi-largeur d'un pont : la chaussée (3,6 m) et ses parapets.
pub const BRIDGE_HALF_WIDTH: f32 = 4.2;

/// Hauteur du plancher d'un ponton au-dessus de l'eau.
pub const DOCK_TOP: f32 = 0.55;

/// Feu de camp encore debout à portée d'un point : son rang.
pub fn campfire_near(gone: &HashSet<u16>, pos: Vec3, range: f32) -> Option<u16> {
    near(pos.x, pos.z).find(|id| !gone.contains(id) && set().all[*id as usize].kind == PropKind::Campfire && set().all[*id as usize].pos.distance(pos) <= range)
}

/// Maille de l'index spatial.
const GRID: f32 = 16.0;
const GRID_N: usize = (ISLAND_SIZE / GRID) as usize;

struct Set {
    all: Vec<Prop>,
    grid: Vec<Vec<u16>>,
}

fn set() -> &'static Set {
    static SET: OnceLock<Set> = OnceLock::new();
    SET.get_or_init(|| {
        let all = generate();
        let mut grid = vec![Vec::new(); GRID_N * GRID_N];
        for (i, p) in all.iter().enumerate() {
            let (cx, cz) = (((p.pos.x / GRID) as usize).min(GRID_N - 1), ((p.pos.z / GRID) as usize).min(GRID_N - 1));
            grid[cz * GRID_N + cx].push(i as u16);
        }
        Set { all, grid }
    })
}

/// Tous les objets de l'île (liste vide dans l'arène).
pub fn props() -> &'static [Prop] {
    if crate::terrain::is_island() {
        &set().all
    } else {
        &[]
    }
}

/// Objets des cases voisines d'un point (3×3 cases de 16 m).
pub fn near(x: f32, z: f32) -> impl Iterator<Item = u16> {
    let on = crate::terrain::is_island();
    let (cx, cz) = ((x / GRID).floor() as i32, (z / GRID).floor() as i32);
    (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| (cx + dx, cz + dz))).filter(move |(i, j)| on && *i >= 0 && *j >= 0 && (*i as usize) < GRID_N && (*j as usize) < GRID_N).flat_map(|(i, j)| set().grid[j as usize * GRID_N + i as usize].iter().copied())
}

/// Premier objet encore debout touché par un rayon : (distance, rang).
pub fn raycast(gone: &HashSet<u16>, o: Vec3, d: Vec3, max_t: f32) -> Option<(f32, u16)> {
    if !crate::terrain::is_island() {
        return None;
    }
    let all = &set().all;
    let mut best: Option<(f32, u16)> = None;
    let mut last = (i32::MIN, i32::MIN);
    let mut t = 0.0f32;
    loop {
        let p = o + d * t;
        let cell = ((p.x / GRID).floor() as i32, (p.z / GRID).floor() as i32);
        if cell != last {
            last = cell;
            for id in near(p.x, p.z) {
                if gone.contains(&id) {
                    continue;
                }
                for (a, b) in all[id as usize].shapes().into_iter().flatten() {
                    if let Some((h, _)) = ray_box(o, d, a, b) {
                        if h <= max_t && best.is_none_or(|(bt, _)| h < bt) {
                            best = Some((h, id));
                        }
                    }
                }
            }
        }
        // Tout ce qui est plus près que le point courant a déjà été examiné.
        if t >= max_t || best.is_some_and(|(bt, _)| bt < t - GRID) {
            return best;
        }
        t = (t + GRID * 0.5).min(max_t);
    }
}

/// Un point est-il dans un bâtiment (avec une marge) ?
pub fn in_building(x: f32, z: f32, margin: f32) -> bool {
    island_buildings().iter().any(|b| {
        x > b.x as f32 * CELL - margin && x < (b.x + b.w) as f32 * CELL + margin && z > b.z as f32 * CELL - margin && z < (b.z + b.d) as f32 * CELL + margin
    })
}

fn on_street(x: f32, z: f32) -> bool {
    let (a, b) = crate::terrain::street_dist(x, z);
    a.min(b) < 6.5
}

fn generate() -> Vec<Prop> {
    use PropKind::*;
    let mut out: Vec<Prop> = Vec::new();
    let put = |out: &mut Vec<Prop>, kind: PropKind, x: f32, z: f32, size: f32, turn: u8| {
        let seed = (out.len() as u32).wrapping_mul(2_654_435_761) ^ 0x9e37;
        out.push(Prop { kind, pos: vec3(x, ground(x, z), z), size, turn, seed });
    };
    let built_near = |x: f32, z: f32, margin: f32| PLACES.iter().any(|p| p.built() && ((x - p.x).powi(2) + (z - p.z).powi(2)).sqrt() < p.r + margin);

    let lobby = |x: f32, z: f32| (x - LOBBY.0).abs() < 80.0 && (z - LOBBY.1).abs() < 80.0;
    let slope = |x: f32, z: f32, d: f32| (ground(x + d, z) - ground(x - d, z)).abs().max((ground(x, z + d) - ground(x, z - d)).abs()) / (2.0 * d);
    // Petits lieux de la campagne, posés avant la végétation : celle-ci leur laisse la place
    // (`clear` : centre et rayon de chaque emplacement dégagé).
    let mut clear: Vec<(f32, f32, f32)> = Vec::new();
    let open = |x: f32, z: f32, far: f32| {
        let h = ground(x, z);
        h > 2.5 && h < crate::terrain::SNOW_LINE - 14.0 && !built_near(x, z, far) && road_dist(x, z) > 12.0 && !lobby(x, z)
    };
    // Ponts : là où une route franchit une rivière.
    for b in crate::terrain::bridges() {
        // En travées de 8 m de demi-longueur au plus : chacune reste dans la maille de collision.
        let n = (b.half / 8.0).ceil().max(1.0);
        let part = b.half / n;
        for k in 0..n as i32 {
            let off = -b.half + part * (2 * k + 1) as f32;
            let (x, z) = if b.along_x { (b.x + off, b.z) } else { (b.x, b.z + off) };
            // `turn` : bit 0 = le long de x, bit 1 = goudronné, bits 2 et 3 = première et dernière
            // travée, bits 4 et 5 = sorte de pont. `pos.y` : dessus du tablier.
            let ends = if k == 0 { 4 } else { 0 } + if k + 1 == n as i32 { 8 } else { 0 };
            put(&mut out, Bridge, x, z, part, b.along_x as u8 + if b.paved { 2 } else { 0 } + ends + (b.kind << 4));
            out.last_mut().unwrap().pos.y = b.top;
        }
        clear.push((b.x, b.z, b.half + 6.0));
    }
    // Stations-service à la sortie de six villes, sur le côté de la route : auvent et pompes,
    // boutique, grand panneau. Et un arrêt de bus en face de chaque sortie de ville.
    let axes = [(0.0f32, -1.0f32), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)];
    for (i, p) in PLACES.iter().enumerate().filter(|(_, p)| p.kind == Kind::Town) {
        let reach = p.r * 0.92;
        for side in 0..4u8 {
            if !crate::terrain::linked(i, side) {
                continue;
            }
            let (ax, az) = axes[side as usize];
            let (lx, lz) = (-az, ax);
            let at = |along: f32, lat: f32| (p.x + ax * along + lx * lat, p.z + az * along + lz * lat);
            // L'auvent est en long dans le sens de la route.
            let turn = if ax != 0.0 { 1 } else { 0 };
            if crate::terrain::STATIONS.contains(&(i, side)) {
                let (x, z) = at(reach + 27.0, 17.0);
                put(&mut out, GasStation, x, z, 1.0, turn);
                let (x, z) = at(reach + 54.0, 9.0);
                put(&mut out, Billboard, x, z, 1.0, turn);
                // Un véhicule à la pompe, un autre garé au bout de la piste.
                let (x, z) = at(reach + 21.0, 13.6);
                put(&mut out, [Car, Pickup, Taxi][(i + side as usize) % 3], x, z, 1.0, turn);
                let (x, z) = at(reach + 33.0, 21.4);
                put(&mut out, [Camper, Truck, Pickup][(i + side as usize) % 3], x, z, 1.0, turn);
                let (x, z) = at(reach + 27.0, 20.0);
                clear.push((x, z, 30.0));
            }
            // L'abri tourne son ouverture vers la chaussée.
            let (x, z) = at(reach + 9.0, -6.6);
            let face = axes.iter().position(|a| (a.0 - lx).abs() < 0.1 && (a.1 - lz).abs() < 0.1).unwrap_or(0);
            put(&mut out, BusStop, x, z, 1.0, [2u8, 1, 0, 3][face]);
            clear.push((x, z, 3.0));
            // Un bus à l'arrêt, une fois sur trois.
            if (i + side as usize) % 3 == 0 {
                let (x, z) = at(reach + 9.0, -2.0);
                put(&mut out, Bus, x, z, 1.0, turn);
            }
        }
    }
    for p in PLACES.iter().filter(|p| p.kind == Kind::Hamlet) {
        put(&mut out, BusStop, p.x - 14.0, p.z + 6.6, 1.0, 2);
    }
    // Parkings de ville : quatre véhicules en deux rangées.
    for (k, (x, z)) in crate::terrain::parkings().into_iter().enumerate() {
        for (j, (dx, dz)) in [(-3.5f32, -3.0f32), (-3.5, 3.6), (3.5, -3.0), (3.5, 3.6)].into_iter().enumerate() {
            put(&mut out, [Car, Pickup, Taxi, Camper, Car, Bus][(k * 2 + j) % 6], x + dx, z + dz, 1.0, 0);
        }
        clear.push((x, z, 13.0));
    }
    // Camions aux Entrepôts et à La Fonderie.
    let (depot, works) = (PLACES[4], PLACES[12]);
    for (dx, dz, turn) in [(16.0f32, -9.5f32, 1u8), (-32.0, -9.5, 1), (10.0, 18.0, 0)] {
        put(&mut out, Truck, depot.x + dx, depot.z + dz, 1.0, turn);
    }
    for (dx, dz, turn) in [(14.0f32, -11.0f32, 1u8), (30.0, -10.0, 0)] {
        put(&mut out, Truck, works.x + dx, works.z + dz, 1.0, turn);
    }
    // Sur les routes, hors des lieux : des véhicules arrêtés sur leur voie.
    let step = 13.0;
    let n = (ISLAND_SIZE / step) as i32;
    for cz in 0..n {
        for cx in 0..n {
            let x = (cx as f32 + hash(cx, cz, 321)) * step;
            let z = (cz as f32 + hash(cx, cz, 322)) * step;
            let (_, tar, signed) = crate::terrain::road_info(x, z);
            if !(1.5..2.1).contains(&tar) || hash(cx, cz, 323) > 0.16 || ground(x, z) < 1.0 || built_near(x, z, 70.0) || lobby(x, z) {
                continue;
            }
            if crate::terrain::bridges().iter().any(|b| (b.x - x).abs() < b.half + 50.0 && (b.z - z).abs() < b.half + 50.0) {
                continue;
            }
            // Dans le sens de la route : celui où l'écart à l'axe ne change pas.
            let side = |dx: f32, dz: f32| crate::terrain::road_info(x + dx, z + dz).2;
            let across_x = (side(1.5, 0.0) - side(-1.5, 0.0)).abs() > (side(0.0, 1.5) - side(0.0, -1.5)).abs();
            let _ = signed;
            let kind = [Car, Car, Taxi, Pickup, Pickup, Truck, Bus, Camper, Car, Taxi][(hash(cx, cz, 324) * 10.0) as usize % 10];
            put(&mut out, kind, x, z, 1.0, if across_x { 0 } else { 1 });
        }
    }
    // Éoliennes sur les hauteurs du Col-du-Vent et au pied du Pic de l'Aigle.
    for (k, (x, z)) in [(1575.0f32, 1238.0f32), (1612.0, 1262.0), (1545.0, 1272.0), (1702.0, 1250.0), (1726.0, 1212.0), (1688.0, 1165.0), (1628.0, 1150.0), (455.0, 610.0), (492.0, 578.0), (430.0, 560.0), (520.0, 545.0)].into_iter().enumerate() {
        if ground(x, z) > 3.0 && road_dist(x, z) > 12.0 && !built_near(x, z, 6.0) {
            put(&mut out, Turbine, x, z, 0.9 + 0.2 * hash(k as i32, 0, 311), (k % 4) as u8);
            clear.push((x, z, 5.0));
        }
    }
    // Champ de panneaux solaires aux Meules, puits de pétrole à La Fonderie, tours de
    // refroidissement à La Centrale.
    let (farm, works, plant) = (PLACES[10], PLACES[12], PLACES[22]);
    for row in 0..4 {
        for col in 0..5 {
            put(&mut out, Solar, farm.x + 38.0 + col as f32 * 5.2, farm.z + 28.0 + row as f32 * 5.6, 1.0, 0);
        }
    }
    clear.push((farm.x + 48.0, farm.z + 36.0, 17.0));
    for (k, (dx, dz)) in [(-8.0f32, 36.0f32), (8.0, 46.0), (-22.0, 48.0), (24.0, 38.0), (38.0, 30.0)].into_iter().enumerate() {
        put(&mut out, Pumpjack, works.x + dx, works.z + dz, 1.0, (k % 4) as u8);
        clear.push((works.x + dx, works.z + dz, 5.0));
    }
    for (dx, dz) in [(46.0f32, -46.0f32), (66.0, -22.0)] {
        put(&mut out, CoolingTower, plant.x + dx, plant.z + dz, 1.0, 0);
        clear.push((plant.x + dx, plant.z + dz, 13.0));
    }
    // Deux dômes de réacteur derrière le bâtiment, six panneaux solaires, un parking.
    for (dx, dz) in [(-60.0f32, -22.0f32), (-60.0, -4.0)] {
        put(&mut out, Dome, plant.x + dx, plant.z + dz, 1.0, 0);
    }
    for k in 0..6 {
        put(&mut out, Solar, plant.x - 30.0 + k as f32 * 5.2, plant.z + 44.0, 1.0, 0);
    }
    for (j, (dx, dz)) in [(24.0f32, 34.0f32), (36.0, 34.0), (24.0, 42.0), (36.0, 42.0)].into_iter().enumerate() {
        put(&mut out, [Car, Pickup, Truck, Car][j], plant.x + dx, plant.z + dz, 1.0, 1);
    }
    // Clôture grillagée tout autour, ouverte à l'entrée (route du nord), avec son poste de garde.
    let half = 76.0f32;
    for k in 0..38 {
        let t = -half + 2.0 + k as f32 * 4.0;
        for (x, z, turn) in [(t, -half, 0u8), (t, half, 0), (-half, t, 1), (half, t, 1)] {
            let gate = turn == 0 && z < 0.0 && x.abs() < 7.0;
            if !gate {
                put(&mut out, Barrier, plant.x + x, plant.z + z, 1.0, turn);
            }
        }
    }
    // Ligne à haute tension qui quitte la centrale vers le nord-est.
    for k in 0..4 {
        let (x, z) = (plant.x + 20.0 + k as f32 * 46.0, plant.z - 92.0 - k as f32 * 30.0);
        if ground(x, z) > 2.0 && road_dist(x, z) > 9.0 && !built_near(x, z, 4.0) {
            put(&mut out, Pylon, x, z, 1.0, 0);
            clear.push((x, z, 5.0));
        }
    }
    clear.push((plant.x, plant.z, 96.0));
    // Campements : un feu, une ou deux tentes, des troncs pour s'asseoir, une caisse.
    let step = 88.0;
    let n = (ISLAND_SIZE / step) as i32;
    for cz in 0..n {
        for cx in 0..n {
            let x = (cx as f32 + 0.15 + 0.7 * hash(cx, cz, 221)) * step;
            let z = (cz as f32 + 0.15 + 0.7 * hash(cx, cz, 222)) * step;
            if hash(cx, cz, 223) > 0.70 || !open(x, z, 30.0) || slope(x, z, 6.0) > 0.10 {
                continue;
            }
            clear.push((x, z, 8.5));
            let a = hash(cx, cz, 224) * std::f32::consts::TAU;
            put(&mut out, Campfire, x, z, 1.0, 0);
            put(&mut out, Tent, x + a.cos() * 4.2, z + a.sin() * 4.2, 1.0, (hash(cx, cz, 225) * 4.0) as u8);
            if hash(cx, cz, 226) < 0.6 {
                put(&mut out, Tent, x + (a + 2.2).cos() * 4.6, z + (a + 2.2).sin() * 4.6, 1.0, (hash(cx, cz, 227) * 4.0) as u8);
            } else if hash(cx, cz, 229) < 0.5 {
                put(&mut out, Camper, x + (a + 2.2).cos() * 5.6, z + (a + 2.2).sin() * 5.6, 1.0, (hash(cx, cz, 227) * 4.0) as u8);
            }
            put(&mut out, Log, x + (a + 3.9).cos() * 2.3, z + (a + 3.9).sin() * 2.3, 0.7, 0);
            put(&mut out, Log, x + (a + 5.2).cos() * 2.3, z + (a + 5.2).sin() * 2.3, 0.7, 1);
            put(&mut out, Crate, x + (a + 1.1).cos() * 3.2, z + (a + 1.1).sin() * 3.2, 1.0, 0);
            if hash(cx, cz, 228) < 0.5 {
                put(&mut out, Barrel, x + (a + 1.4).cos() * 4.1, z + (a + 1.4).sin() * 4.1, 1.0, 0);
            }
        }
    }
    // Champs : des rangs de meules, un épouvantail, une clôture sur deux côtés.
    let step = 110.0;
    let n = (ISLAND_SIZE / step) as i32;
    for cz in 0..n {
        for cx in 0..n {
            let x = (cx as f32 + 0.2 + 0.6 * hash(cx, cz, 231)) * step;
            let z = (cz as f32 + 0.2 + 0.6 * hash(cx, cz, 232)) * step;
            if hash(cx, cz, 233) > 0.6 || !open(x, z, 24.0) || slope(x, z, 12.0) > 0.07 || ground(x, z) > 30.0 || clear.iter().any(|c| (c.0 - x).abs() < 30.0 && (c.1 - z).abs() < 30.0) {
                continue;
            }
            clear.push((x, z, 17.0));
            put(&mut out, Scarecrow, x, z, 1.0, (hash(cx, cz, 234) * 4.0) as u8);
            for k in 0..12 {
                let (i, j) = (k % 4, k / 4);
                if hash(cx * 31 + k, cz, 235) < 0.75 && !(i == 1 && j == 1) {
                    put(&mut out, Hay, x - 9.0 + i as f32 * 6.0 + hash(k, cx, 236), z - 7.0 + j as f32 * 7.0, 1.0, (k % 2) as u8);
                }
            }
            for k in 0..7 {
                put(&mut out, Fence, x - 12.0 + k as f32 * 4.0, z - 13.0, 1.0, 0);
                if k < 6 {
                    put(&mut out, Fence, x - 14.0, z - 11.0 + k as f32 * 4.0, 1.0, 1);
                }
            }
        }
    }
    // Murets de pierres sèches, par tronçons, à travers les prés.
    let step = 80.0;
    let n = (ISLAND_SIZE / step) as i32;
    for cz in 0..n {
        for cx in 0..n {
            let x = (cx as f32 + 0.1 + 0.8 * hash(cx, cz, 241)) * step;
            let z = (cz as f32 + 0.1 + 0.8 * hash(cx, cz, 242)) * step;
            if hash(cx, cz, 243) > 0.5 || !open(x, z, 10.0) || clear.iter().any(|c| (c.0 - x).abs() < c.2 + 14.0 && (c.1 - z).abs() < c.2 + 14.0) {
                continue;
            }
            let along_x = hash(cx, cz, 244) < 0.5;
            let len = 4 + (hash(cx, cz, 245) * 5.0) as i32;
            for k in 0..len {
                // Une brèche de temps en temps.
                if hash(cx * 17 + k, cz, 246) < 0.18 {
                    continue;
                }
                let t = (k as f32 - len as f32 * 0.5) * 3.25;
                let (px, pz) = if along_x { (x + t, z) } else { (x, z + t) };
                if ground(px, pz) > 2.0 && road_dist(px, pz) > 6.0 && slope(px, pz, 2.0) < 0.35 {
                    put(&mut out, Wall, px, pz, 1.0, if along_x { 0 } else { 1 });
                    clear.push((px, pz, 1.8));
                }
            }
        }
    }
    // Le long des chemins : poteaux, bouts de clôture, et un panneau à l'entrée des lieux.
    let step = 9.0;
    let n = (ISLAND_SIZE / step) as i32;
    for cz in 0..n {
        for cx in 0..n {
            let x = (cx as f32 + 0.1 + 0.8 * hash(cx, cz, 251)) * step;
            let z = (cz as f32 + 0.1 + 0.8 * hash(cx, cz, 252)) * step;
            let d = road_dist(x, z);
            if !(5.6..8.6).contains(&d) || ground(x, z) < 1.5 || built_near(x, z, 4.0) || on_street(x, z) || lobby(x, z) {
                continue;
            }
            // Le chemin court dans le sens où la distance change le moins.
            let across_x = (road_dist(x + 2.0, z) - road_dist(x - 2.0, z)).abs() > (road_dist(x, z + 2.0) - road_dist(x, z - 2.0)).abs();
            let r = hash(cx, cz, 253);
            if r < 0.26 {
                put(&mut out, Pole, x, z, 1.0, if across_x { 1 } else { 0 });
                clear.push((x, z, 2.0));
            } else if r < 0.44 {
                put(&mut out, Fence, x, z, 1.0, if across_x { 1 } else { 0 });
                clear.push((x, z, 2.4));
            }
        }
    }
    for (n, p) in PLACES.iter().enumerate().filter(|(_, p)| p.built()) {
        let mut placed = 0;
        for k in 0..40 {
            let a = k as f32 * 0.157;
            let (x, z) = (p.x + a.cos() * (p.r + 16.0), p.z + a.sin() * (p.r + 16.0));
            let d = road_dist(x, z);
            if (5.0..8.0).contains(&d) && ground(x, z) > 1.5 && placed < 3 && hash(n as i32, k, 255) < 0.6 {
                put(&mut out, Signpost, x, z, 1.0, (k % 4) as u8);
                clear.push((x, z, 2.0));
                placed += 1;
            }
        }
        // Hameaux : un puits et un banc au milieu des maisons.
        // Hameaux : un puits et un banc sur la placette, à l'écart de la route qui traverse.
        if p.kind == Kind::Hamlet {
            put(&mut out, Well, p.x + 10.0, p.z - 9.0, 1.0, 0);
            put(&mut out, Bench, p.x + 13.4, p.z - 8.5, 1.0, 1);
        }
        // Villes : des bancs sur les trottoirs autour du carrefour.
        if p.kind == Kind::Town {
            for (dx, dz, turn) in [(7.3f32, 14.0f32, 1u8), (-7.3, -14.0, 1), (14.0, -7.3, 0), (-14.0, 7.3, 0)] {
                if !in_building(p.x + dx, p.z + dz, 0.8) {
                    put(&mut out, Bench, p.x + dx, p.z + dz, 1.0, turn);
                }
            }
        }
    }
    // Pontons sur les rives, et camps de pêcheurs derrière la plupart d'entre eux : un feu,
    // une tente, un séchoir à poissons, des caisses, une barque amarrée.
    let step = 30.0;
    let n = (ISLAND_SIZE / step) as i32;
    let mut docks: Vec<(f32, f32)> = Vec::new();
    for cz in 0..n {
        for cx in 0..n {
            for tries in 0..3 {
                let x = (cx as f32 + hash(cx, cz, 281 + tries * 10)) * step;
                let z = (cz as f32 + hash(cx, cz, 282 + tries * 10)) * step;
                let h = ground(x, z);
                if !(0.35..0.95).contains(&h) || lobby(x, z) || built_near(x, z, 2.0) || clear.iter().any(|c| (c.0 - x).powi(2) + (c.1 - z).powi(2) < (c.2 + 8.0).powi(2)) || docks.iter().any(|d| (d.0 - x).abs() < 45.0 && (d.1 - z).abs() < 45.0) {
                    continue;
                }
                // Sens du ponton : celui où l'eau est franche devant et la terre derrière.
                let dirs = [(0.0f32, 1.0f32), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)];
                let Some(turn) = (0..4usize).find(|t| {
                    let (dx, dz) = dirs[*t];
                    let at = |f: f32, s: f32| ground(x + dx * f + dz * s, z + dz * f - dx * s);
                    at(2.5, 0.0) < 0.2 && at(5.0, 0.0) < -0.45 && at(7.6, 0.0) < -0.6 && at(5.0, 1.3) < -0.3 && at(5.0, -1.3) < -0.3 && at(-1.5, 0.0) > h - 0.05
                }) else {
                    continue;
                };
                let (dx, dz) = dirs[turn];
                let (px, pz) = (dz, -dx);
                docks.push((x, z));
                put(&mut out, Dock, x + dx * 3.7, z + dz * 3.7, 1.0, turn as u8);
                out.last_mut().unwrap().pos.y = 0.0;
                clear.push((x, z, 3.0));
                let (bx, bz) = (x - dx * 8.0, z - dz * 8.0);
                let dry = |x: f32, z: f32| ground(x, z) > 0.6;
                if hash(cx, cz, 291) < 0.72 && (0.7..10.0).contains(&ground(bx, bz)) && slope(bx, bz, 4.0) < 0.62 && !built_near(bx, bz, 8.0) && road_dist(bx, bz) > 7.0 && !on_street(bx, bz) {
                    clear.push((bx, bz, 8.5));
                    put(&mut out, Campfire, bx, bz, 1.0, 0);
                    if dry(bx - dx * 4.2, bz - dz * 4.2) {
                        put(&mut out, Tent, bx - dx * 4.2, bz - dz * 4.2, 1.0, turn as u8);
                    }
                    if dry(bx + px * 3.8, bz + pz * 3.8) {
                        put(&mut out, FishRack, bx + px * 3.8, bz + pz * 3.8, 1.0, turn as u8);
                    }
                    if dry(bx - px * 3.2 + dx, bz - pz * 3.2 + dz) {
                        put(&mut out, Barrel, bx - px * 3.2 + dx, bz - pz * 3.2 + dz, 1.0, 0);
                        put(&mut out, Crate, bx - px * 3.6 - dx * 0.5, bz - pz * 3.6 - dz * 0.5, 1.0, 0);
                    }
                    put(&mut out, Log, bx + px * 1.8 - dx * 1.4, bz + pz * 1.8 - dz * 1.4, 0.7, ((turn + 1) % 4) as u8);
                    let (wx, wz) = (x + dx * 5.2 + px * 2.3, z + dz * 5.2 + pz * 2.3);
                    if ground(wx, wz) < -0.25 {
                        put(&mut out, Boat, wx, wz, 1.0, turn as u8);
                        out.last_mut().unwrap().pos.y = 0.02;
                    }
                }
                break;
            }
        }
    }
    // Sur l'eau : barques et petits voiliers au mouillage, sur le lac, les étangs et près des côtes.
    let step = 21.0;
    let n = (ISLAND_SIZE / step) as i32;
    for cz in 0..n {
        for cx in 0..n {
            let x = (cx as f32 + 0.1 + 0.8 * hash(cx, cz, 301)) * step;
            let z = (cz as f32 + 0.1 + 0.8 * hash(cx, cz, 302)) * step;
            let h = ground(x, z);
            // Assez d'eau sous la coque, et de l'eau tout autour.
            if !(-5.0..-0.9).contains(&h) || lobby(x, z) || crate::terrain::bridges().iter().any(|b| (b.x - x).abs() < b.half + 9.0 && (b.z - z).abs() < b.half + 9.0) || [(3.0f32, 0.0f32), (-3.0, 0.0), (0.0, 3.0), (0.0, -3.0)].iter().any(|(a, b)| ground(x + a, z + b) > -0.6) {
                continue;
            }
            // Les petits plans d'eau (étangs, lac) en portent davantage que la mer.
            let inland = crate::terrain::PONDS.iter().any(|(px, pz, pr)| (x - px).powi(2) + (z - pz).powi(2) < (pr + 12.0).powi(2)) || PLACES.iter().any(|p| p.kind == Kind::Lake && (x - p.x).powi(2) + (z - p.z).powi(2) < (p.r + 20.0).powi(2));
            if hash(cx, cz, 303) > if inland { 0.42 } else { 0.11 } {
                continue;
            }
            let sail = hash(cx, cz, 304) < if h < -1.6 { 0.55 } else { 0.0 };
            put(&mut out, if sail { Sailboat } else { Boat }, x, z, 1.0, (hash(cx, cz, 305) * 4.0) as u8);
            out.last_mut().unwrap().pos.y = 0.02;
        }
    }
    // Barques tirées sur les rives du lac, des étangs et de la mer.
    let step = 20.0;
    let n = (ISLAND_SIZE / step) as i32;
    for cz in 0..n {
        for cx in 0..n {
            let x = (cx as f32 + 0.1 + 0.8 * hash(cx, cz, 261)) * step;
            let z = (cz as f32 + 0.1 + 0.8 * hash(cx, cz, 262)) * step;
            let h = ground(x, z);
            if !(-0.25..0.7).contains(&h) || hash(cx, cz, 263) > 0.40 || lobby(x, z) || road_dist(x, z) < 8.0 || slope(x, z, 3.0) > 0.25 {
                continue;
            }
            put(&mut out, Boat, x, z, 1.0, (hash(cx, cz, 264) * 4.0) as u8);
            out.last_mut().unwrap().pos.y = h.max(0.02);
            clear.push((x, z, 3.0));
        }
    }
    let cleared = |x: f32, z: f32, margin: f32| clear.iter().any(|c| (c.0 - x).powi(2) + (c.1 - z).powi(2) < (c.2 + margin).powi(2));

    // Arbres : sapins en forêt et en altitude, feuillus et bouleaux ailleurs.
    let cells = (ISLAND_SIZE / TREE_CELL) as i32;
    for cz in 0..cells {
        for cx in 0..cells {
            let Some((x, z, s)) = tree(cx, cz) else { continue };
            if road_dist(x, z) < 6.0 || cleared(x, z, 1.5) {
                continue;
            }
            let forest = PLACES.iter().any(|p| p.kind == Kind::Forest && ((x - p.x).powi(2) + (z - p.z).powi(2)).sqrt() < p.r);
            let grove = noise(x / 170.0, z / 170.0, 91);
            let pick = hash(cx, cz, 55);
            let h = ground(x, z);
            // Au-dessus de la limite des neiges : plus d'arbres.
            if h > crate::terrain::SNOW_LINE + 6.0 {
                continue;
            }
            let swamp = PLACES.iter().any(|p| p.kind == Kind::Swamp && ((x - p.x).powi(2) + (z - p.z).powi(2)).sqrt() < p.r);
            let kind = if swamp {
                if pick < 0.55 { DeadTree } else { Oak }
            } else if h < 3.2 && !forest {
                // Près du rivage : palmiers.
                if pick < 0.75 { Palm } else { Oak }
            } else if forest || h > 30.0 {
                if pick < 0.8 { Pine } else { Oak }
            } else if grove > 0.62 {
                if pick < 0.7 { Birch } else { Oak }
            } else if grove < 0.38 {
                if pick < 0.75 { Pine } else { Oak }
            } else if pick < 0.6 {
                Oak
            } else if pick < 0.8 {
                Pine
            } else {
                Birch
            };
            put(&mut out, kind, x, z, s, 0);
        }
    }

    // Souches et troncs couchés, dans les bois et les clairières.
    let step = 22.0;
    let n = (ISLAND_SIZE / step) as i32;
    for cz in 0..n {
        for cx in 0..n {
            let x = (cx as f32 + 0.1 + 0.8 * hash(cx, cz, 201)) * step;
            let z = (cz as f32 + 0.1 + 0.8 * hash(cx, cz, 202)) * step;
            let h = ground(x, z);
            if h < 2.0 || h > crate::terrain::SNOW_LINE || built_near(x, z, 6.0) || road_dist(x, z) < 6.0 || on_street(x, z) || lobby(x, z) || cleared(x, z, 1.0) {
                continue;
            }
            let wooded = 0.08 + 0.26 * noise(x / 130.0, z / 130.0, 61);
            if hash(cx, cz, 203) < wooded {
                let kind = if hash(cx, cz, 204) < 0.55 { Stump } else { Log };
                put(&mut out, kind, x, z, 0.8 + 0.5 * hash(cx, cz, 205), (hash(cx, cz, 206) * 4.0) as u8);
            }
        }
    }
    // Aiguilles rocheuses sur les flancs des montagnes.
    for (k, (mx, mz, _, mr)) in crate::terrain::MOUNTAINS.into_iter().enumerate() {
        for i in 0..15 {
            let a = hash(k as i32, i, 211) * std::f32::consts::TAU;
            let d = mr * (0.25 + 0.5 * hash(k as i32, i, 212));
            let (x, z) = (mx + a.cos() * d, mz + a.sin() * d);
            if ground(x, z) > 12.0 && !built_near(x, z, 10.0) && road_dist(x, z) > 8.0 {
                put(&mut out, Spire, x, z, 0.7 + 0.6 * hash(k as i32, i, 213), (i % 4) as u8);
            }
        }
    }
    // Rochers : surtout sur les pentes et les hauteurs, quelques-uns sur les plages.
    let step = 16.0;
    let n = (ISLAND_SIZE / step) as i32;
    for cz in 0..n {
        for cx in 0..n {
            let x = (cx as f32 + 0.1 + 0.8 * hash(cx, cz, 101)) * step;
            let z = (cz as f32 + 0.1 + 0.8 * hash(cx, cz, 102)) * step;
            let h = ground(x, z);
            if h < 0.4 || built_near(x, z, 6.0) || road_dist(x, z) < 6.0 || on_street(x, z) || lobby(x, z) || cleared(x, z, 1.5) {
                continue;
            }
            let slope = slope(x, z, 4.0);
            let density = 0.07 + 0.08 * noise(x / 90.0, z / 90.0, 107) + slope * 1.1 + (h - 25.0).max(0.0) * 0.012;
            let r = hash(cx, cz, 103);
            if r < density.min(0.6) {
                let big = hash(cx, cz, 104) < 0.3;
                put(&mut out, if big { Boulder } else { Rock }, x, z, 0.8 + 0.5 * hash(cx, cz, 105), (hash(cx, cz, 106) * 4.0) as u8);
            }
        }
    }

    // Gros buissons où se cacher : dans les prés, aux abords des lieux et le long des chemins.
    let step = 24.0;
    let n = (ISLAND_SIZE / step) as i32;
    for cz in 0..n {
        for cx in 0..n {
            let x = (cx as f32 + 0.1 + 0.8 * hash(cx, cz, 271)) * step;
            let z = (cz as f32 + 0.1 + 0.8 * hash(cx, cz, 272)) * step;
            let h = ground(x, z);
            if h < 1.8 || h > crate::terrain::SNOW_LINE || built_near(x, z, 3.0) || road_dist(x, z) < 6.5 || on_street(x, z) || lobby(x, z) || cleared(x, z, 2.5) || slope(x, z, 3.0) > 0.30 {
                continue;
            }
            if hash(cx, cz, 273) < 0.34 {
                put(&mut out, Thicket, x, z, 0.95 + 0.30 * hash(cx, cz, 274), 0);
            }
        }
    }
    // Buissons : un peu partout sur l'herbe, davantage en lisière.
    let step = 7.0;
    let n = (ISLAND_SIZE / step) as i32;
    for cz in 0..n {
        for cx in 0..n {
            let x = (cx as f32 + 0.1 + 0.8 * hash(cx, cz, 111)) * step;
            let z = (cz as f32 + 0.1 + 0.8 * hash(cx, cz, 112)) * step;
            if ground(x, z) < 1.4 || built_near(x, z, 2.0) || road_dist(x, z) < 5.0 || on_street(x, z) || lobby(x, z) || cleared(x, z, 0.8) {
                continue;
            }
            let density = 0.10 + 0.22 * noise(x / 60.0, z / 60.0, 113);
            if hash(cx, cz, 114) < density {
                put(&mut out, Bush, x, z, 0.8 + 0.6 * hash(cx, cz, 115), 0);
            }
        }
    }

    // Autour et à l'intérieur des bâtiments, selon le lieu.
    for (n, b) in island_buildings().iter().enumerate() {
        let (x0, z0) = (b.x as f32 * CELL, b.z as f32 * CELL);
        let (x1, z1) = ((b.x + b.w) as f32 * CELL, (b.z + b.d) as f32 * CELL);
        let (xm, zm) = ((x0 + x1) * 0.5, (z0 + z1) * 0.5);
        let r = |k: u32| hash(n as i32, k as i32, 121);
        let outside = |out: &mut Vec<Prop>, kind: PropKind, x: f32, z: f32, turn: u8| {
            if !in_building(x, z, 0.9) && ground(x, z) > 1.0 && road_dist(x, z) > 5.2 {
                put(out, kind, x, z, 1.0, turn);
            }
        };
        // Mobilier : selon le genre de bâtiment, contre les murs pour laisser le passage.
        // `turn` : 0 fait face au sud, 1 à l'est, 2 au nord, 3 à l'ouest.
        let floor = b.y as f32 * crate::consts::LEVEL;
        let inside = |out: &mut Vec<Prop>, kind: PropKind, x: f32, z: f32, level: i32, turn: u8| {
            put(out, kind, x, z, 1.0, turn);
            out.last_mut().unwrap().pos.y = floor + level as f32 * crate::consts::LEVEL;
        };
        // L'escalier occupe le coin nord-ouest des bâtiments à étages.
        // Chaque genre de bâtiment a son aménagement propre, disposé par rapport à sa porte :
        // `u` court le long du mur de la porte (0 à `wide`), `v` va du mur du fond (0) au mur
        // de la porte (`deep`). Un meuble de face 0 regarde la porte, 2 lui tourne le dos,
        // 1 et 3 regardent vers la droite et vers la gauche.
        let place = PLACES.iter().filter(|p| p.built()).min_by(|a, c| ((a.x - xm).powi(2) + (a.z - zm).powi(2)).total_cmp(&((c.x - xm).powi(2) + (c.z - zm).powi(2)))).map_or(Kind::Town, |p| p.kind);
        let (wide, deep) = if b.door % 2 == 0 { (x1 - x0, z1 - z0) } else { (z1 - z0, x1 - x0) };
        // Pose un meuble s'il ne tombe pas dans la cage d'escalier (coin nord-ouest) ; dit s'il est posé.
        let set = |out: &mut Vec<Prop>, kind: PropKind, u: f32, v: f32, level: i32, face: u8| -> bool {
            let (x, z, turn) = match b.door % 4 {
                2 => (x0 + u, z0 + v, face),
                0 => (x1 - u, z1 - v, (face + 2) % 4),
                1 => (x0 + v, z1 - u, (face + 1) % 4),
                _ => (x1 - v, z0 + u, (face + 3) % 4),
            };
            if b.levels > 1 && x < x0 + CELL + 0.9 && z < z0 + CELL + 0.9 {
                return false;
            }
            inside(out, kind, x, z, level, turn);
            true
        };
        // Pose un meuble au premier emplacement libre d'une liste.
        let first = |out: &mut Vec<Prop>, kind: PropKind, spots: &[(f32, f32, u8)], level: i32| {
            for (u, v, face) in spots {
                if set(out, kind, *u, *v, level, *face) {
                    break;
                }
            }
        };
        let (back, front, left, right) = (0.62f32, deep - 0.62, 0.62f32, wide - 0.62);
        let (um, vm) = (wide * 0.5, deep * 0.5);
        // Tables de travail en rangées, chacune avec sa chaise, tournées vers le mur du fond.
        let desks = |out: &mut Vec<Prop>, level: i32| {
            let mut v = 2.6;
            while v < deep - 2.6 {
                let mut u = 1.8;
                while u < wide - 1.4 {
                    if set(out, Table, u, v, level, 0) {
                        set(out, Chair, u, v + 1.0, level, 2);
                    }
                    u += 3.2;
                }
                v += 2.8;
            }
        };
        // Meubles répétés le long du mur du fond.
        let along_back = |out: &mut Vec<Prop>, kind: PropKind, from: f32, step: f32, depth: f32, level: i32| {
            let mut u = from;
            while u < wide - from * 0.7 {
                set(out, kind, u, depth, level, 0);
                u += step;
            }
        };
        match (b.style, place) {
            // Église : autel au fond, bancs sur deux colonnes tournés vers lui, tribune à l'étage.
            (14, _) => {
                set(&mut out, Altar, um, back + 0.7, 0, 0);
                let mut v = 3.0;
                while v < deep - 1.2 {
                    set(&mut out, Bench, um - 1.7, v, 0, 2);
                    set(&mut out, Bench, um + 1.7, v, 0, 2);
                    v += 1.6;
                }
                for k in 0..2 {
                    set(&mut out, Bench, um - 1.7, deep - 1.6 - k as f32 * 1.6, 1, 2);
                    set(&mut out, Bench, um + 1.7, deep - 1.6 - k as f32 * 1.6, 1, 2);
                }
            }
            // Boutique de station-service : comptoir au fond, rayonnages, frigos à boissons.
            (15, _) => {
                set(&mut out, Counter, um, back + 0.5, 0, 0);
                set(&mut out, Shelf, left, vm - 1.4, 0, 1);
                set(&mut out, Shelf, left, vm + 0.2, 0, 1);
                set(&mut out, Fridge, right, vm - 1.4, 0, 3);
                set(&mut out, Fridge, right, vm - 0.4, 0, 3);
            }
            // École : tableau noir au fond, rangées de tables, et une seconde classe à l'étage.
            (10, _) => {
                for level in 0..b.levels {
                    first(&mut out, Board, &[(um, back, 0), (um + 2.6, back, 0), (um - 2.6, back, 0)], level);
                    desks(&mut out, level);
                    first(&mut out, Shelf, &[(right, vm, 3), (left, vm, 1)], level);
                }
            }
            // Hôtel : réception et salon au rez-de-chaussée, des lits à chaque étage.
            (11, _) => {
                first(&mut out, Counter, &[(um, back + 0.5, 0), (um + 2.4, back + 0.5, 0)], 0);
                set(&mut out, Sofa, left + 0.1, vm, 0, 1);
                set(&mut out, Sofa, right - 0.1, vm, 0, 3);
                for level in 1..b.levels {
                    along_back(&mut out, Bed, 1.6, 3.2, back + 0.7, level);
                    first(&mut out, Shelf, &[(right, vm + 0.4, 3), (left, vm + 0.4, 1)], level);
                }
            }
            // Motel : comptoir d'accueil près de l'entrée, lits alignés contre le mur du fond.
            (12, _) => {
                set(&mut out, Counter, 1.8, front - 0.5, 0, 2);
                along_back(&mut out, Bed, 1.6, 3.6, back + 0.7, 0);
                set(&mut out, Shelf, right, vm + 0.4, 0, 3);
            }
            // Commerce : restaurant ou bistro (bar, cuisine, tables), sinon magasin (comptoir, rayons).
            (13, _) if n % 2 == 0 => {
                set(&mut out, Counter, 2.0, back + 0.5, 0, 0);
                set(&mut out, Fridge, 4.0, back - 0.1, 0, 0);
                set(&mut out, Stove, 5.0, back - 0.1, 0, 0);
                let mut u = 2.2;
                while u < wide - 1.6 {
                    if set(&mut out, Table, u, vm + 0.6, 0, 0) {
                        set(&mut out, Chair, u - 1.2, vm + 0.6, 0, 1);
                        set(&mut out, Chair, u + 1.2, vm + 0.6, 0, 3);
                    }
                    u += 3.6;
                }
            }
            (13, _) | (8, Kind::Town) => {
                set(&mut out, Counter, um, vm - 0.6, 0, 0);
                along_back(&mut out, Shelf, 1.4, 2.0, back - 0.3, 0);
                set(&mut out, Rack, left - 0.2, vm, 0, 1);
                set(&mut out, Fridge, right, vm - 0.6, 0, 3);
            }
            // Centrale : salle de commande et poste de garde (pupitres, tableau de contrôle).
            (8, Kind::Plant) if b.levels == 1 => {
                along_back(&mut out, Console, 1.6, 2.6, back + 0.3, 0);
                set(&mut out, Board, right, vm - 0.6, 0, 3);
                set(&mut out, Chair, um, vm, 0, 2);
            }
            // Bureaux de la centrale et de l'usine : tables de travail, armoires.
            (8, Kind::Plant) | (8, Kind::Factory) => {
                for level in 0..b.levels {
                    desks(&mut out, level);
                    first(&mut out, Shelf, &[(right, vm - 0.6, 3), (left, vm - 0.6, 1)], level);
                }
            }
            // Phare : la table du gardien en bas, sa chambre au premier, des caisses plus haut.
            (8, _) => {
                first(&mut out, Table, &[(wide - 1.6, back + 1.0, 0), (1.6, back + 1.0, 0)], 0);
                first(&mut out, Barrel, &[(right, vm - 0.6, 0), (left, vm - 0.6, 0)], 0);
                if b.levels > 1 {
                    first(&mut out, Bed, &[(wide - 1.4, back + 0.7, 0), (1.4, back + 0.7, 0)], 1);
                }
                for level in 2..b.levels {
                    first(&mut out, Crate, &[(right, vm - 0.6, 0), (left, vm - 0.6, 0)], level);
                }
            }
            // Vieille tour : presque vide, un tonneau et une caisse oubliés.
            (6, Kind::Ruin) => {
                first(&mut out, Barrel, &[(right, vm - 0.6, 0), (left, vm - 0.6, 0)], 0);
                first(&mut out, Crate, &[(right, vm - 0.6, 0), (left, vm - 0.6, 0)], 1);
            }
            // Usine, salle des machines, réacteur : rangées de machines, pupitre, fûts ; bureau à l'étage.
            (6, _) | (5, Kind::Plant) => {
                let mut u = 2.4;
                while u < wide - 2.0 {
                    set(&mut out, Machine, u, back + 1.5, 0, 0);
                    if deep > 9.0 {
                        set(&mut out, Machine, u, vm + 0.4, 0, 2);
                    }
                    u += 4.2;
                }
                first(&mut out, Console, &[(right - 0.4, vm - 0.8, 3), (left + 0.4, vm - 0.8, 1), (um, vm, 0)], 0);
                first(&mut out, Barrel, &[(left, vm + 0.2, 0), (right, vm + 0.2, 0)], 0);
                for level in 1..b.levels {
                    desks(&mut out, level);
                }
            }
            // Hangar : rayonnages contre le mur du fond, caisses et fûts ; une machine s'il est à l'usine.
            (5, _) => {
                along_back(&mut out, Rack, 1.6, 3.2, back - 0.1, 0);
                set(&mut out, Crate, left + 0.2, vm - 0.4, 0, 0);
                set(&mut out, Crate, left + 0.2, vm + 1.0, 0, 0);
                set(&mut out, Barrel, right, vm - 0.4, 0, 0);
                if place == Kind::Factory {
                    set(&mut out, Machine, um, vm, 0, 0);
                }
            }
            // Grange : meules de foin, râtelier à outils, caisses ; du foin encore à l'étage.
            (4, _) => {
                along_back(&mut out, Hay, 1.6, 2.2, back + 0.6, 0);
                set(&mut out, Rack, left - 0.2, vm, 0, 1);
                set(&mut out, Crate, right, vm - 0.6, 0, 0);
                set(&mut out, Barrel, right, vm + 0.4, 0, 0);
                for level in 1..b.levels {
                    along_back(&mut out, Hay, 1.6, 3.0, back + 0.6, level);
                }
            }
            // Habitation : salon contre le mur du fond, cuisine sur un côté, coin repas ; chambres à l'étage
            // (ou dans un coin, pour une villa de plain-pied).
            _ => {
                first(&mut out, Sofa, &[(um, back - 0.1, 0), (wide - 1.7, back - 0.1, 0), (1.7, back - 0.1, 0)], 0);
                first(&mut out, Fridge, &[(right, vm - 0.9, 3), (left, vm - 0.9, 1), (right, vm + 0.2, 3)], 0);
                first(&mut out, Stove, &[(right, vm - 1.9, 3), (left, vm - 1.9, 1), (left, vm + 0.2, 1), (right, vm + 0.2, 3)], 0);
                if deep >= 11.0 || wide >= 11.0 {
                    if set(&mut out, Table, um, vm, 0, 0) {
                        set(&mut out, Chair, um - 1.2, vm, 0, 1);
                        set(&mut out, Chair, um + 1.2, vm, 0, 3);
                    }
                }
                first(&mut out, Shelf, &[(left, vm + 0.3, 1), (right, vm + 0.3, 3)], 0);
                if b.levels == 1 {
                    first(&mut out, Bed, &[(wide - 1.4, back + 0.7, 0), (1.4, back + 0.7, 0)], 0);
                }
                for level in 1..b.levels {
                    along_back(&mut out, Bed, 1.6, 4.0, back + 0.7, level);
                    first(&mut out, Shelf, &[(right, vm, 3), (left, vm, 1)], level);
                }
            }
        }
        // Une maison sur deux a un véhicule garé le long de son allée.
        if matches!(b.style, 1 | 2 | 3 | 9) && r(9) < 0.55 {
            let (door, nrm) = b.door_spot();
            let across = nrm.cross(Vec3::Y);
            let spot = door + nrm * 5.0 + across * if r(10) < 0.5 { 3.4 } else { -3.4 };
            let (sa, sb) = crate::terrain::street_dist(spot.x, spot.z);
            if sa.min(sb) > 7.6 && !in_building(spot.x, spot.z, 2.4) {
                outside(&mut out, [Car, Pickup, Car, Camper][(r(11) * 4.0) as usize % 4], spot.x, spot.z, if nrm.x != 0.0 { 1 } else { 0 });
            }
        }
        // Abords selon le genre de bâtiment.
        match b.style {
            // Villa : piscine et table de jardin sur le côté, haie devant.
            9 => {
                let east = !in_building(x1 + 5.0, zm, 3.5) && road_dist(x1 + 5.0, zm) > 9.0;
                let (px, pz, turn) = if east { (x1 + 4.6, zm, 0) } else { (xm, z1 + 4.2, 1) };
                if !in_building(px, pz, 3.4) && road_dist(px, pz) > 8.5 {
                    outside(&mut out, Pool, px, pz, turn);
                    outside(&mut out, Terrace, if east { px } else { px + 5.0 }, if east { pz + 4.2 } else { pz }, 0);
                }
                for k in 0..(b.w as usize) {
                    outside(&mut out, Hedge, x0 + 2.0 + k as f32 * 4.0, z0 - 2.4, 0);
                }
            }
            // Église : clocher contre le pignon ouest, haie le long du mur.
            14 => {
                outside(&mut out, Steeple, x0 - 2.0, zm, 0);
                for k in 0..(b.w as usize) {
                    outside(&mut out, Hedge, x0 + 2.0 + k as f32 * 4.0, z1 + 2.2, 0);
                }
            }
            // École : balançoires et mât dans la cour.
            10 => {
                outside(&mut out, Swing, xm - 2.5, z1 + 4.0, 0);
                outside(&mut out, Swing, xm + 2.5, z1 + 4.0, 0);
                outside(&mut out, Billboard, x1 + 1.6, z0 - 1.6, 0);
            }
            // Hôtel et motel : grande enseigne ; le motel a sa piscine.
            11 | 12 => {
                outside(&mut out, Billboard, x1 + 1.8, z0 - 1.8, 0);
                if b.style == 12 && !in_building(xm, z1 + 4.4, 3.4) && road_dist(xm, z1 + 4.4) > 8.5 {
                    outside(&mut out, Pool, xm, z1 + 4.4, 1);
                }
            }
            // Commerce : un sur deux est un restaurant, avec sa terrasse du côté de la rue.
            13 if n % 2 == 0 => {
                let toward = if (z1 + 2.2 - (zm + if zm < 0.0 { 0.0 } else { 0.0 })).is_finite() && crate::terrain::street_dist(xm, z1 + 5.0).1 < crate::terrain::street_dist(xm, z0 - 5.0).1 { z1 + 2.0 } else { z0 - 2.0 };
                for k in 0..3 {
                    outside(&mut out, Terrace, x0 + 2.0 + k as f32 * 3.6, toward, 0);
                }
            }
            _ => {}
        }
        // Caisses et fûts : seulement là où ils ont leur place (granges, hangars, usines), et ils
        // y sont déjà rangés par l'aménagement ci-dessus.
        match b.mat {
            Material::Metal => {
                outside(&mut out, Container, x1 + 2.6, zm, 0);
                outside(&mut out, Container, xm, z0 - 2.6, 1);
                outside(&mut out, Barrel, x0 - 0.9, z1 - 1.0, 0);
                outside(&mut out, Barrel, x0 - 0.9, z1 - 2.0, 0);
                outside(&mut out, Car, x0 - 2.6, zm - 1.0, 0);
            }
            _ => {
                if r(1) < 0.75 {
                    outside(&mut out, Car, x1 + 2.4, zm + (r(2) - 0.5) * 2.0, 0);
                }
                outside(&mut out, Lamp, x0 - 1.4, z1 + 3.4, 0);
                outside(&mut out, if r(3) < 0.5 { Barrel } else { Crate }, x0 - 0.9, z0 + 1.2, 0);
                if r(4) < 0.6 {
                    outside(&mut out, Bush, x0 + 1.2, z1 + 1.1, 0);
                    outside(&mut out, Bush, x1 - 1.2, z1 + 1.1, 0);
                }
                // Clôture le long de la façade arrière.
                let mut fx = x0 + 2.0;
                while fx < x1 {
                    outside(&mut out, Fence, fx, z0 - 5.0, 0);
                    fx += 4.0;
                }
            }
        }
    }
    // Rues des villes : lampadaires sur les trottoirs, voitures garées le long de la chaussée.
    for (n, p) in PLACES.iter().filter(|p| p.kind == Kind::Town).enumerate() {
        for (k, t) in [-52.0f32, -30.0, -12.0, 14.0, 32.0, 54.0].into_iter().enumerate() {
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            for (x, z, turn) in [(p.x + 5.0 * side, p.z + t, 0u8), (p.x + t, p.z + 5.0 * side, 1)] {
                if !in_building(x, z, 1.0) {
                    put(&mut out, Lamp, x, z, 1.0, turn);
                }
            }
            if hash(n as i32, k as i32, 151) < 0.6 {
                let (x, z) = (p.x - 2.6 * side, p.z + t + 7.0);
                put(&mut out, [Car, Car, Taxi, Pickup, Car, Taxi][(hash(n as i32, k as i32, 153) * 6.0) as usize % 6], x, z, 1.0, 0);
            }
            if hash(n as i32, k as i32, 152) < 0.5 {
                let (x, z) = (p.x + t + 7.0, p.z + 2.6 * side);
                put(&mut out, [Car, Pickup, Car, Taxi, Camper, Car][(hash(n as i32, k as i32, 154) * 6.0) as usize % 6], x, z, 1.0, 1);
            }
        }
        // Bornes et poubelles au carrefour.
        for (dx, dz) in [(5.2f32, 5.2f32), (-5.2, 5.2), (5.2, -5.2), (-5.2, -5.2)] {
            put(&mut out, Barrel, p.x + dx, p.z + dz, 1.0, 0);
        }
    }
    // Fermes : meules de foin et enclos.
    for p in PLACES.iter().filter(|p| p.kind == Kind::Farm) {
        for k in 0..14 {
            let a = k as f32 * 0.9 + hash(k, 3, 131) * 0.5;
            let d = 16.0 + 30.0 * hash(k, 7, 132);
            let (x, z) = (p.x + a.cos() * d, p.z + a.sin() * d);
            if !in_building(x, z, 1.5) && road_dist(x, z) > 5.5 && !(x > p.x + 30.0 && z > p.z + 20.0) {
                put(&mut out, Hay, x, z, 1.0, (k % 2) as u8);
            }
        }
        for k in 0..8 {
            let (x, z) = (p.x - 14.0 + k as f32 * 4.0, p.z + 52.0);
            if !in_building(x, z, 1.0) && road_dist(x, z) > 5.5 {
                put(&mut out, Fence, x, z, 1.0, 0);
            }
        }
    }
    // Voitures et bancs de ville : seulement le long d'une rue qui existe.
    out.retain(|p| !matches!(p.kind, Car | Bench) || in_building(p.pos.x, p.pos.z, 0.0) || !PLACES.iter().any(|t| t.kind == Kind::Town && (p.pos.x - t.x).abs() < t.r && (p.pos.z - t.z).abs() < t.r) || {
        let (a, b) = crate::terrain::street_dist(p.pos.x, p.pos.z);
        a.min(b) < 16.0
    });
    // Rien devant les portes (dehors comme dedans), ni sur les allées qui y mènent.
    let doors: Vec<(Vec3, Vec3)> = island_buildings().iter().map(|b| b.door_spot()).collect();
    out.retain(|p| {
        let blocked = doors.iter().any(|(d, n)| {
            let rel = p.pos - *d;
            let (along, across) = (rel.dot(*n), rel.dot(n.cross(Vec3::Y)));
            (rel.y).abs() < 2.0 && along.abs() < 3.2 && across.abs() < 1.6
        });
        let on_walk = {
            let (a, b) = crate::terrain::walk_dist(p.pos.x, p.pos.z);
            a.min(b) < 1.5 && !in_building(p.pos.x, p.pos.z, 0.0)
        };
        !(blocked || on_walk) || matches!(p.kind, Bridge | Dock)
    });
    // Rien sur les points d'apparition.
    let spawns: Vec<(f32, f32, f32)> = (0..8).map(crate::consts::spawn_point).collect();
    out.retain(|p| spawns.iter().all(|s| (p.pos.x - s.0).abs() > 3.5 || (p.pos.z - s.1).abs() > 3.5));
    for (i, p) in out.iter_mut().enumerate() {
        p.seed = (i as u32).wrapping_mul(2_654_435_761) ^ 0x9e37;
    }
    assert!(out.len() < u16::MAX as usize, "trop d'objets : {}", out.len());
    out
}
