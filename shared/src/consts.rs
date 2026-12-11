//! Constantes de jeu partagées par le client et le serveur.

/// Largeur d'une case de la grille.
pub const CELL: f32 = 4.0;
/// Hauteur d'un étage. Comme dans Fortnite (512 de large pour 384 de haut), une case
/// est plus large que haute : un escalier monte de 3 pour 4, soit 36,87°.
pub const LEVEL: f32 = 3.0;
/// Taille de l'arène en cellules (x et z).
pub const ARENA: i32 = 20;
pub const MAX_LEVEL: i32 = 20;
pub const WALL_T: f32 = 0.2;
/// Hauteur de la pyramide : la moitié d'un étage, pour la même pente qu'un escalier.
pub const CONE_H: f32 = 1.5;

pub const DT: f32 = 1.0 / 60.0;
pub const HALF_W: f32 = 0.35;
pub const HEIGHT: f32 = 1.8;
pub const EYE: f32 = 1.6;
pub const RUN: f32 = 6.0;
pub const SPRINT: f32 = 8.5;
pub const JUMP: f32 = 8.2;
pub const GRAVITY: f32 = 22.0;

pub const BUILD_COST: u16 = 10;
/// Déplacements : accroupi, glissade (touche accroupi en plein sprint), escalade d'un rebord, nage.
pub const CROUCH_SPEED: f32 = 3.2;
pub const CROUCH_HEIGHT: f32 = 1.25;
pub const SLIDE_TIME: f32 = 0.95;
pub const SLIDE_SPEED: f32 = 11.5;
pub const CLIMB_TIME: f32 = 0.45;
pub const CLIMB_MIN: f32 = 0.75;
pub const CLIMB_MAX: f32 = 2.4;
pub const SWIM_SPEED: f32 = 4.0;
pub const SWIM_SPRINT: f32 = 5.4;
/// Énergie du sprint : durée d'un sprint complet, temps de recharge, et part à retrouver
/// avant de pouvoir sprinter de nouveau une fois à sec.
pub const SPRINT_TIME: f32 = 10.0;
pub const SPRINT_REFILL: f32 = 5.0;
pub const SPRINT_MIN: f32 = 0.25;
/// Plafond de chaque matériau.
pub const MATS_MAX: u16 = 999;
pub const START_MATS: u16 = 999;
pub const BUILD_RANGE: f32 = 3.2 * CELL;
pub const EDIT_RANGE: f32 = 2.5 * CELL;
pub const MAX_HP: i16 = 100;
pub const MAX_SHIELD: i16 = 100;
pub const RESPAWN_TIME: f32 = 3.0;
pub const PORT: u16 = 7777;
pub const MAX_PLAYERS: usize = 8;
/// Plus grand rang de personnage accepté (le client n'affiche que ceux qu'il connaît).
pub const MAX_CHARACTER: u8 = 31;

pub struct WeaponStats {
    pub name: &'static str,
    /// Temps entre deux tirs.
    pub interval: f32,
    /// Taille du chargeur ; 0 = pas de chargeur (pioche, minigun).
    pub mag: u8,
    pub reload: f32,
    pub pellets: u8,
    pub dmg: f32,
    pub struct_dmg: f32,
    pub spread: f32,
    pub range: f32,
    /// Multiplicateur de dégâts à la tête.
    pub head: f32,
    /// Perte de dégâts avec la distance : (début, fin, multiplicateur minimal).
    pub falloff: (f32, f32, f32),
    /// Tire une roquette au lieu d'une balle.
    pub rocket: bool,
    /// Temps de mise en rotation avant le premier tir (minigun).
    pub spin: f32,
}

const fn gun(name: &'static str, interval: f32, mag: u8, reload: f32, dmg: f32, struct_dmg: f32, spread: f32, head: f32, falloff: (f32, f32, f32)) -> WeaponStats {
    WeaponStats { name, interval, mag, reload, pellets: 1, dmg, struct_dmg, spread, range: 250.0, head, falloff, rocket: false, spin: 0.0 }
}

pub const PICKAXE: u8 = 0;
pub const RIFLE: u8 = 1;
pub const SHOTGUN: u8 = 2;
pub const SMG: u8 = 3;
pub const MINIGUN: u8 = 4;
pub const ROCKET: u8 = 5;
pub const PISTOL: u8 = 6;
pub const SNIPER: u8 = 7;
/// Dernière arme à feu ; les armes à feu vont de RIFLE à LAST_GUN.
pub const LAST_GUN: u8 = SNIPER;
/// Objets de soin : identifiants à la suite des armes.
pub const FIRST_ITEM: u8 = 8;
pub const HELD_COUNT: u8 = 12;

pub const WEAPONS: [WeaponStats; 8] = [
    WeaponStats { range: 3.8, struct_dmg: 75.0, head: 1.0, ..gun("PIOCHE", 0.4, 0, 0.0, 20.0, 75.0, 0.0, 1.0, (1e9, 1e9, 1.0)) },
    gun("FUSIL D'ASSAUT", 0.18, 30, 2.2, 30.0, 30.0, 0.008, 1.5, (50.0, 100.0, 0.75)),
    WeaponStats { pellets: 9, range: 70.0, ..gun("FUSIL À POMPE", 0.95, 5, 3.2, 11.0, 6.0, 0.055, 1.6, (7.0, 30.0, 0.25)) },
    gun("PM", 0.085, 30, 2.0, 16.0, 16.0, 0.022, 1.5, (18.0, 50.0, 0.5)),
    WeaponStats { spin: 0.7, ..gun("MINIGUN", 0.075, 0, 0.0, 17.0, 32.0, 0.030, 1.5, (40.0, 90.0, 0.7)) },
    WeaponStats { rocket: true, ..gun("LANCE-ROQUETTES", 0.8, 1, 2.8, 110.0, 300.0, 0.0, 1.0, (1e9, 1e9, 1.0)) },
    gun("PISTOLET", 0.15, 16, 1.5, 24.0, 24.0, 0.006, 2.0, (25.0, 60.0, 0.6)),
    // Sniper à verrou : un tir à la tête élimine. Imprécis sans la lunette, parfait avec.
    WeaponStats { range: 400.0, ..gun("FUSIL DE SNIPER", 1.2, 1, 2.3, 110.0, 110.0, 0.035, 2.5, (1e9, 1e9, 1.0)) },
];

/// Nombre de cases d'inventaire, en plus de la pioche.
pub const INV_SLOTS: usize = 5;
pub const PICKUP_RANGE: f32 = 3.2;
/// Délai avant qu'un objet de la carte réapparaisse une fois ramassé.
pub const LOOT_RESPAWN: f32 = 15.0;
/// Durée de vie d'un objet lâché par un joueur.
pub const LOOT_TTL: f32 = 120.0;

/// Quantité contenue dans un objet au sol tout neuf : chargeur plein ou pile complète.
pub fn full_count(item: u8) -> u8 {
    if item >= FIRST_ITEM {
        ITEMS[(item - FIRST_ITEM) as usize].start
    } else {
        WEAPONS[item as usize].mag
    }
}

/// Emplacements du butin de la carte : deux rangées au sol, de part et d'autre
/// du V central, chacune avec tous les objets.
/// Caméra à l'épaule, d'après les valeurs par défaut de la caméra orbitale d'Epic (UEFN) :
/// 50 cm sur le côté et 75 cm au-dessus du centre du personnage, soit 5 cm au-dessus des
/// yeux. La caméra regarde le long de la droite qui passe par ce point ; les tirs aussi.
pub const AIM_SIDE: f32 = 0.50;
pub const AIM_UP: f32 = 0.0;

/// Battle Royale : attente sur l'îlot, puis traversée de l'île en véhicule volant.
pub const LOBBY_TIME: f32 = 20.0;
pub const BUS_SPEED: f32 = 48.0;
pub const BUS_ALT: f32 = 190.0;
/// Demi-longueur du trajet, de part et d'autre du centre de l'île.
pub const BUS_HALF: f32 = 1000.0;
/// Chute libre puis planeur : vitesses de chute et de déplacement, hauteur d'ouverture.
pub const DIVE_FALL: f32 = 38.0;
pub const DIVE_SPEED: f32 = 16.0;
pub const GLIDE_FALL: f32 = 6.5;
pub const GLIDE_SPEED: f32 = 11.0;
pub const GLIDE_AT: f32 = 42.0;

/// Types de munitions : 0 légères, 1 moyennes, 2 lourdes, 3 cartouches, 4 roquettes.
pub const AMMO_TYPES: usize = 5;
pub const AMMO_NAMES: [&str; AMMO_TYPES] = ["légères", "moyennes", "lourdes", "cartouches", "roquettes"];
/// Ce qu'une caisse de munitions donne, et le plafond de la réserve, par type.
pub const AMMO_BOX_GIVES: [u16; AMMO_TYPES] = [60, 60, 6, 10, 2];
pub const AMMO_MAX: [u16; AMMO_TYPES] = [300, 300, 30, 50, 10];

/// Type de munitions d'une arme à feu.
pub fn ammo_type(weapon: u8) -> usize {
    match weapon {
        RIFLE => 1,
        SNIPER => 2,
        SHOTGUN => 3,
        ROCKET => 4,
        _ => 0,
    }
}

/// Réserve reçue avec une arme neuve (prise sur la carte ou dans un coffre) : deux chargeurs.
pub fn weapon_reserve(weapon: u8) -> u16 {
    WEAPONS.get(weapon as usize).map_or(0, |w| w.mag as u16 * 2)
}

/// Coffres et caisses de munitions de la carte : (x, z, orientation, coffre ?).
/// Un coffre lâche des objets au sol, une caisse remplit la réserve de munitions.
pub fn containers() -> Vec<(f32, f32, f32, bool)> {
    if crate::terrain::is_island() {
        // Un coffre par bâtiment de l'île, une caisse de munitions dans un sur trois.
        let mut out = Vec::new();
        for (n, b) in crate::world::island_buildings().iter().enumerate() {
            let c = b.spot(b.w - 1, b.d - 1);
            out.push((c.x, c.z, 0.0, true));
            if n % 3 == 0 {
                let a = b.spot(b.w - 1, 0);
                out.push((a.x, a.z, 0.0, false));
            }
        }
        return out;
    }
    let mid = (ARENA / 2) as f32 * CELL;
    let (west, east) = (mid - 0.8, mid + CELL + 0.8);
    let half = std::f32::consts::FRAC_PI_2;
    vec![(west, mid - 7.7, -half, true), (west, mid + 7.7, -half, false), (east, mid - 7.7, half, false), (east, mid + 7.7, half, true)]
}
pub const OPEN_RANGE: f32 = 3.0;
pub const CHEST_REFILL: f32 = 30.0;
pub const AMMO_BOX_REFILL: f32 = 20.0;

pub fn loot_pads() -> Vec<(f32, f32, u8)> {
    if crate::terrain::is_island() {
        // Un objet au sol dans chaque bâtiment de l'île.
        return crate::world::island_buildings()
            .iter()
            .enumerate()
            .map(|(n, b)| {
                let c = b.spot(if b.w > 2 { 1 } else { 0 }, b.d - 1);
                (c.x, c.z, 1 + ((n * 5 + 2) % (HELD_COUNT as usize - 1)) as u8)
            })
            .collect();
    }
    let mid = (ARENA / 2) as f32 * CELL;
    let mut pads = Vec::new();
    for x in [mid - 0.8, mid + CELL + 0.8] {
        for n in 0..HELD_COUNT - 1 {
            pads.push((x, mid - 6.0 + n as f32 * 1.2, n + 1));
        }
    }
    pads
}



/// Bornes qui effacent toutes les constructions : une à droite de chaque plot d'apparition.
pub fn reset_stations() -> [(f32, f32); 4] {
    // Pas de borne d'effacement sur l'île.
    if crate::terrain::is_island() {
        return [(-9999.0, -9999.0); 4];
    }
    std::array::from_fn(|i| {
        let (x, z, yaw) = spawn_point(i);
        (x - yaw.cos() * 7.0, z + yaw.sin() * 7.0)
    })
}

pub const RESET_RANGE: f32 = 3.5;
pub const RESET_COOLDOWN: f32 = 3.0;

pub const ROCKET_SPEED: f32 = 34.0;
pub const ROCKET_RADIUS: f32 = 5.0;
pub const ROCKET_LIFE: f32 = 5.0;

pub struct ItemStats {
    pub name: &'static str,
    /// Durée d'utilisation.
    pub time: f32,
    pub hp: i16,
    pub shield: i16,
    /// Au-delà de cette valeur, l'objet ne sert plus.
    pub cap: i16,
    /// Quantité à chaque réapparition.
    pub start: u8,
}

/// 0 = bandages, 1 = kit de soin, 2 = mini potion, 3 = grosse potion.
pub const ITEMS: [ItemStats; 4] = [
    ItemStats { name: "BANDAGES", time: 3.5, hp: 15, shield: 0, cap: 75, start: 15 },
    ItemStats { name: "KIT DE SOIN", time: 10.0, hp: 100, shield: 0, cap: 100, start: 3 },
    ItemStats { name: "MINI POTION", time: 2.0, hp: 0, shield: 25, cap: 50, start: 6 },
    ItemStats { name: "GROSSE POTION", time: 5.0, hp: 0, shield: 50, cap: 100, start: 3 },
];

/// Points de réapparition : (x, z, yaw). Toujours au centre d'une cellule.
pub fn spawn_point(i: usize) -> (f32, f32, f32) {
    use std::f32::consts::PI;
    if crate::terrain::is_island() {
        // Sur l'île : au sud d'un lieu bâti, tourné vers lui ; chaque joueur dans un lieu différent.
        use crate::terrain::Kind;
        let built: Vec<&crate::terrain::Place> = crate::terrain::PLACES.iter().filter(|p| matches!(p.kind, Kind::Town | Kind::Farm | Kind::Depot | Kind::Factory | Kind::Lodge)).collect();
        let p = built[(i * 3) % built.len()];
        return (p.x + 2.0, p.z + 46.0, PI);
    }
    let c = |cell: i32| (cell as f32 + 0.5) * CELL;
    let mid = ARENA / 2;
    let pts = [
        (c(2), c(mid), PI * 0.5),
        (c(ARENA - 3), c(mid), -PI * 0.5),
        (c(mid), c(2), 0.0),
        (c(mid), c(ARENA - 3), PI),
    ];
    pts[i % pts.len()]
}

/// Feu de camp : portée pour l'allumer, rayon où il soigne, durée, soin par seconde, et bois
/// demandé pour le rallumer une fois qu'il a brûlé.
pub const FIRE_RANGE: f32 = 3.2;
pub const FIRE_HEAL_RANGE: f32 = 4.5;
pub const FIRE_TIME: f32 = 25.0;
pub const FIRE_HEAL_PER_S: f32 = 2.0;
pub const FIRE_WOOD: u16 = 30;

/// Portée pour ouvrir ou fermer une porte.
pub const DOOR_RANGE: f32 = 3.2;

/// Vitesse du courant d'air chaud dans les tours de refroidissement.
pub const UPDRAFT: f32 = 26.0;
