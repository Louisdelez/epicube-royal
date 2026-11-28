//! Déplacement du joueur et collisions avec le monde. Utilisé à l'identique
//! par le serveur (autorité) et par le client (prédiction).

use crate::consts::*;
use crate::protocol::{forward_h, right_h, InputCmd};
use crate::world::{hf_surface, plane_rects, PieceKey, World, SLOTS};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Body {
    /// Position des pieds.
    pub pos: Vec3,
    pub vel: Vec3,
    pub grounded: bool,
    /// Descente depuis le véhicule volant : 0 = non, 1 = chute libre, 2 = planeur ouvert.
    #[serde(default)]
    pub air: u8,
    #[serde(default)]
    pub crouch: bool,
    /// Glissade : secondes restantes.
    #[serde(default)]
    pub slide: f32,
    /// Escalade d'un rebord : secondes restantes et point d'arrivée.
    #[serde(default)]
    pub climb: f32,
    #[serde(default)]
    pub climb_to: Vec3,
    /// Énergie de sprint dépensée, de 0 (pleine) à 1 (à sec), et verrou tant qu'elle se recharge.
    #[serde(default)]
    pub spent: f32,
    #[serde(default)]
    pub tired: bool,
}

impl Body {
    /// Hauteur touchée par les tirs : plus basse accroupi ou en glissade.
    pub fn height(&self) -> f32 {
        if self.crouch || self.slide > 0.0 {
            CROUCH_HEIGHT
        } else {
            HEIGHT
        }
    }

    /// Dans l'eau profonde, à la surface.
    pub fn swimming(&self) -> bool {
        swimming(self.pos)
    }
}

/// Un joueur à cette position nage-t-il ? (eau plus profonde que là où l'on a pied)
pub fn swimming(pos: Vec3) -> bool {
    crate::terrain::is_island() && pos.y <= crate::terrain::WADE + 0.05 && crate::terrain::ground(pos.x, pos.z) < crate::terrain::WADE - 0.15
}

/// Hauteur de marche franchissable sur une rampe.
const STEP: f32 = 0.7;
/// Épaisseur de collision sous la surface d'une rampe.
const SLAB: f32 = 0.3;
const STICK: f32 = 0.35;
const LEDGE: f32 = 0.3;
const E: f32 = 1e-4;

struct Near {
    boxes: Vec<(Vec3, Vec3)>,
    /// Pieds des tours de refroidissement proches (coque ronde et creuse).
    towers: Vec<Vec3>,
    hfs: Vec<(PieceKey, u8, u16)>,
}

fn gather(world: &World, pos: Vec3) -> Near {
    let mut near = Near { boxes: Vec::new(), hfs: Vec::new(), towers: Vec::new() };
    // Décor de l'île : troncs, rochers, voitures… tant qu'ils sont debout.
    for id in crate::props::near(pos.x, pos.z) {
        if world.gone.contains(&id) {
            continue;
        }
        if crate::props::props()[id as usize].kind == crate::props::PropKind::CoolingTower {
            near.towers.push(crate::props::props()[id as usize].pos);
        }
        if let Some((a, b)) = crate::props::props()[id as usize].body() {
            if pos.x > a.x - 3.0 && pos.x < b.x + 3.0 && pos.z > a.z - 3.0 && pos.z < b.z + 3.0 {
                near.boxes.push((a, b));
            }
        }
    }
    if world.pieces.is_empty() {
        return near;
    }
    let cx = (pos.x / CELL).floor() as i32;
    let cz = (pos.z / CELL).floor() as i32;
    let y0 = ((pos.y - 1.0) / LEVEL).floor() as i32 - 1;
    let y1 = ((pos.y + HEIGHT + 1.0) / LEVEL).floor() as i32 + 1;
    let mut rects = Vec::new();
    for x in cx - 1..=cx + 1 {
        for z in cz - 1..=cz + 1 {
            for y in y0..=y1 {
                for slot in SLOTS {
                    let key = PieceKey::new(slot, x, y, z);
                    let Some(p) = world.pieces.get(&key) else { continue };
                    if key.is_box() {
                        rects.clear();
                        plane_rects(key, p.solid_edit(), &mut rects);
                        near.boxes.extend(rects.iter().map(|r| key.plane_box(*r)));
                    } else {
                        near.hfs.push((key, p.rot, p.edit));
                    }
                }
            }
        }
    }
    near
}

fn overlap(pos: Vec3, b: &(Vec3, Vec3)) -> bool {
    pos.x + HALF_W > b.0.x + E
        && pos.x - HALF_W < b.1.x - E
        && pos.z + HALF_W > b.0.z + E
        && pos.z - HALF_W < b.1.z - E
        && pos.y + HEIGHT > b.0.y + E
        && pos.y < b.1.y - E
}

const SAMPLES: [(f32, f32); 5] = [(0.0, 0.0), (HALF_W, HALF_W), (HALF_W, -HALF_W), (-HALF_W, HALF_W), (-HALF_W, -HALF_W)];

/// Hauteur absolue de la surface au point (x, z), si ce point est sur une case présente.
pub fn hf_sample(key: PieceKey, rot: u8, edit: u16, x: f32, z: f32) -> Option<f32> {
    let o = key.origin();
    let u = (x - o.x) / CELL;
    let v = (z - o.z) / CELL;
    if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
        return None;
    }
    hf_surface(key.slot, rot, edit, u, v).map(|h| o.y + h)
}

fn hf_blocked(pos: Vec3, near: &Near) -> bool {
    for (key, rot, edit) in &near.hfs {
        for (dx, dz) in SAMPLES {
            if let Some(h) = hf_sample(*key, *rot, *edit, pos.x + dx, pos.z + dz) {
                if pos.y < h - STEP && pos.y + HEIGHT > h - SLAB {
                    return true;
                }
            }
        }
    }
    false
}

fn hf_top(pos: Vec3, near: &Near) -> Option<f32> {
    let mut best: Option<f32> = None;
    for (key, rot, edit) in &near.hfs {
        for (dx, dz) in SAMPLES {
            if let Some(h) = hf_sample(*key, *rot, *edit, pos.x + dx, pos.z + dz) {
                if pos.y >= h - STEP && best.is_none_or(|b| h > b) {
                    best = Some(h);
                }
            }
        }
    }
    best
}

/// Avance le joueur d'un pas de simulation.
pub fn step(body: &mut Body, inp: &InputCmd, world: &World, dt: f32) {
    // En visée, on avance au pas : précision contre mobilité.
    // Chute libre : le planeur s'ouvre de lui-même près du sol.
    if body.air == 1 && body.pos.y - crate::terrain::walk_ground(body.pos.x, body.pos.z) < GLIDE_AT {
        body.air = 2;
    }
    // Escalade en cours : on monte, puis on passe le rebord ; rien d'autre ne compte.
    if body.climb > 0.0 {
        let n = (body.climb / dt).ceil().max(1.0);
        let to = body.climb_to;
        body.pos.y += (to.y - body.pos.y) / (n * 0.55).max(1.0);
        body.pos.x += (to.x - body.pos.x) / n;
        body.pos.z += (to.z - body.pos.z) / n;
        body.climb -= dt;
        body.vel = Vec3::ZERO;
        body.grounded = false;
        (body.crouch, body.slide) = (false, 0.0);
        if body.climb <= 1e-4 {
            body.climb = 0.0;
            body.pos = to;
            body.grounded = true;
        }
        return;
    }
    let started_grounded = body.grounded;
    let swim = body.swimming();
    // Sprint : il consomme de l'énergie, qui revient dès qu'on ne sprinte plus.
    let sprint = inp.sprint && !body.tired && (inp.mx != 0 || inp.mz != 0) && body.air == 0;
    if sprint {
        body.spent += dt / SPRINT_TIME;
        if body.spent >= 1.0 {
            (body.spent, body.tired) = (1.0, true);
        }
    } else {
        body.spent = (body.spent - dt / SPRINT_REFILL).max(0.0);
        if body.spent <= 1.0 - SPRINT_MIN {
            body.tired = false;
        }
    }
    // Accroupi ; en plein sprint, la touche lance une glissade.
    let hv = (body.vel.x * body.vel.x + body.vel.z * body.vel.z).sqrt();
    let want = inp.crouch && body.grounded && body.air == 0 && !swim;
    if want && !body.crouch && body.slide <= 0.0 && sprint && hv > SPRINT * 0.85 {
        body.slide = SLIDE_TIME;
    }
    body.crouch = want;
    if !want || inp.jump {
        body.slide = 0.0;
    }
    let speed = match body.air {
        1 => DIVE_SPEED,
        2 => GLIDE_SPEED,
        _ if swim && sprint => SWIM_SPRINT,
        _ if swim => SWIM_SPEED,
        _ if body.crouch => CROUCH_SPEED,
        _ if inp.ads => RUN * 0.5,
        _ if sprint => SPRINT,
        _ => RUN,
    };
    let mut wish = forward_h(inp.yaw) * inp.mz as f32 + right_h(inp.yaw) * inp.mx as f32;
    if wish.length_squared() > 0.0 {
        wish = wish.normalize() * speed;
    }
    if body.slide > 0.0 {
        // Glissade : on garde sa direction, la vitesse retombe peu à peu.
        let dir = Vec3::new(body.vel.x, 0.0, body.vel.z).normalize_or(forward_h(inp.yaw));
        let sp = CROUCH_SPEED + (SLIDE_SPEED - CROUCH_SPEED) * (body.slide / SLIDE_TIME);
        wish = dir * sp;
        body.slide = (body.slide - dt).max(0.0);
    }
    body.vel.x = wish.x;
    body.vel.z = wish.z;
    if body.grounded && inp.jump && body.air == 0 && !swim {
        body.vel.y = JUMP;
    }
    let mut ledge: Option<(f32, usize, f32)> = None;
    let fall = match body.air {
        1 => DIVE_FALL,
        2 => GLIDE_FALL,
        _ => 40.0,
    };
    body.vel.y = (body.vel.y - GRAVITY * dt).max(-fall);
    let was_grounded = body.grounded && body.vel.y <= 0.0;
    body.grounded = false;

    let near = gather(world, body.pos);
    // Dans une tour de refroidissement, le courant d'air chaud emporte vers le haut ; on en
    // sort par le sommet, planeur ouvert.
    for t in &near.towers {
        let (dx, dz, up) = (body.pos.x - t.x, body.pos.z - t.z, body.pos.y - t.y);
        if up > -1.0 && up < crate::props::TOWER_HEIGHT + 3.0 && (dx * dx + dz * dz).sqrt() < crate::props::tower_radius(up) - 1.0 {
            body.vel.y = body.vel.y.max(UPDRAFT);
            body.air = 2;
        }
    }
    let max = crate::terrain::map_size() - HALF_W;

    // Axes horizontaux, l'un après l'autre pour glisser le long des murs.
    for axis in [0usize, 2] {
        let v = body.vel[axis];
        if v == 0.0 {
            continue;
        }
        let old = body.pos;
        let mut p = old;
        p[axis] = (p[axis] + v * dt).clamp(HALF_W, max);
        for b in &near.boxes {
            if overlap(p, b) && !overlap(old, b) {
                if b.1.y - p.y <= LEDGE {
                    // Petit rebord (haut de rampe vers un sol) : on monte dessus.
                    p.y = b.1.y;
                } else {
                    // Rebord à portée de bras, en sautant ou en l'air : on pourra s'y hisser.
                    let h = b.1.y - old.y;
                    if body.air == 0 && inp.mz > 0 && (inp.jump || !started_grounded) && h > CLIMB_MIN && h <= CLIMB_MAX && ledge.is_none_or(|l| b.1.y > l.0) {
                        ledge = Some((b.1.y, axis, v.signum()));
                    }
                    p[axis] = if v > 0.0 { b.0[axis] - HALF_W - 1e-3 } else { b.1[axis] + HALF_W + 1e-3 };
                }
            }
        }
        if hf_blocked(p, &near) && !hf_blocked(old, &near) {
            p[axis] = old[axis];
        }
        body.pos = p;
    }

    // Coque des tours de refroidissement : un mur rond, percé d'une arche au pied côté +z.
    for t in &near.towers {
        let up = body.pos.y - t.y;
        if up < -1.5 || up > crate::props::TOWER_HEIGHT {
            continue;
        }
        let (dx, dz) = (body.pos.x - t.x, body.pos.z - t.z);
        let r = (dx * dx + dz * dz).sqrt().max(0.01);
        let wall = crate::props::tower_radius(up.max(0.0));
        let gap = 0.45 + HALF_W;
        let in_door = dz > 0.0 && dx.abs() < crate::props::TOWER_DOOR - HALF_W && up < crate::props::TOWER_DOOR_TOP - HEIGHT * 0.5;
        if (r - wall).abs() < gap && !in_door {
            // Repoussé du côté où il se trouvait déjà.
            let to = if r < wall { wall - gap } else { wall + gap };
            body.pos.x = t.x + dx / r * to;
            body.pos.z = t.z + dz / r * to;
        }
    }

    // Escalade : il faut une surface où se tenir juste derrière le rebord, et la place d'y être debout.
    if let Some((top, axis, sign)) = ledge {
        let mut to = body.pos;
        to[axis] += sign * (2.0 * HALF_W + 0.12);
        to.y = top;
        let stands = near.boxes.iter().any(|b| (b.1.y - top).abs() < 0.06 && to.x > b.0.x && to.x < b.1.x && to.z > b.0.z && to.z < b.1.z);
        let free = !near.boxes.iter().any(|b| overlap(to, b)) && !hf_blocked(to, &near);
        if stands && free {
            body.climb = CLIMB_TIME;
            body.climb_to = to;
            body.vel = Vec3::ZERO;
            return;
        }
    }

    // Axe vertical.
    let old = body.pos;
    let mut p = old;
    p.y += body.vel.y * dt;
    for b in &near.boxes {
        if overlap(p, b) && !overlap(old, b) {
            if body.vel.y <= 0.0 {
                p.y = b.1.y;
                body.grounded = true;
            } else {
                p.y = b.0.y - HEIGHT - 1e-3;
            }
            body.vel.y = 0.0;
        }
    }
    if body.vel.y > 0.0 && hf_blocked(p, &near) && !hf_blocked(old, &near) {
        p.y = old.y;
        body.vel.y = 0.0;
    }
    // Sol de la carte : plat dans l'arène, en relief sur l'île (où l'on reste collé
    // au terrain en descendant une pente, au lieu de rebondir).
    let floor = crate::terrain::walk_ground(p.x, p.z);
    let downhill = crate::terrain::is_island() && was_grounded && !body.grounded && body.vel.y <= 0.0 && p.y - floor < STICK;
    if p.y <= floor || downhill {
        p.y = floor;
        body.vel.y = 0.0;
        body.grounded = true;
    }

    // Rampes et cônes : on se pose sur la surface, et on y reste collé en descente.
    if let Some(h) = hf_top(p, &near) {
        let landing = p.y < h;
        let sticking = was_grounded && !body.grounded && p.y >= h && p.y - h < STICK;
        if (landing && body.vel.y <= JUMP * 0.5) || sticking {
            p.y = h;
            body.vel.y = 0.0;
            body.grounded = true;
        } else if landing {
            p.y = h;
        }
    }
    body.pos = p;
    // Posé : la descente est terminée.
    if body.grounded {
        body.air = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Material, Piece, Slot};

    fn run(body: &mut Body, world: &World, inp: InputCmd, ticks: usize) {
        for _ in 0..ticks {
            step(body, &inp, world, DT);
        }
    }

    fn put(w: &mut World, slot: Slot, x: i32, y: i32, z: i32, rot: u8) -> PieceKey {
        let key = PieceKey::new(slot, x, y, z);
        w.pieces.insert(key, Piece::new(key, Material::Wood, rot));
        key
    }

    // yaw = PI/2 regarde vers +x.
    const EAST: f32 = std::f32::consts::FRAC_PI_2;

    #[test]
    fn falls_to_ground() {
        let w = World::default();
        let mut b = Body { pos: Vec3::new(10.0, 5.0, 10.0), ..Default::default() };
        run(&mut b, &w, InputCmd::default(), 120);
        assert_eq!(b.pos.y, 0.0);
        assert!(b.grounded);
    }

    #[test]
    fn wall_blocks_and_door_lets_through() {
        let mut w = World::default();
        let key = put(&mut w, Slot::WallX, 3, 0, 2, 0);
        let fwd = InputCmd { mz: 1, yaw: EAST, ..Default::default() };
        let mut b = Body { pos: Vec3::new(10.0, 0.0, 10.0), ..Default::default() };
        run(&mut b, &w, fwd, 120);
        assert!(b.pos.x < 12.0 - HALF_W, "le mur bloque : x = {}", b.pos.x);
        // Porte : colonne centrale, deux cases du bas.
        w.pieces.get_mut(&key).unwrap().edit = (1 << 1) | (1 << 4);
        // Fermée, elle arrête comme le mur ; ouverte, on passe.
        run(&mut b, &w, fwd, 120);
        assert!(b.pos.x < 12.0 - HALF_W, "la porte fermée bloque : x = {}", b.pos.x);
        w.pieces.get_mut(&key).unwrap().open = true;
        run(&mut b, &w, fwd, 120);
        assert!(b.pos.x > 14.0, "la porte ouverte laisse passer : x = {}", b.pos.x);
        // Une ouverture plus large que la porte n'a pas de battant : toujours libre.
        let wide = &mut w.pieces.get_mut(&key).unwrap();
        (wide.edit, wide.open) = (0b011_011, false);
        assert_eq!(crate::world::door_tiles(key, wide.edit), None);
    }

    #[test]
    fn walks_up_ramp_onto_floor() {
        let mut w = World::default();
        put(&mut w, Slot::Ramp, 3, 0, 2, 0);
        put(&mut w, Slot::Floor, 4, 1, 2, 0);
        let fwd = InputCmd { mz: 1, yaw: EAST, ..Default::default() };
        let mut b = Body { pos: Vec3::new(10.0, 0.0, 10.0), ..Default::default() };
        run(&mut b, &w, fwd, 40);
        assert!(b.pos.y > 1.0 && b.pos.y < LEVEL, "en train de monter : y = {}", b.pos.y);
        assert!(b.grounded);
        run(&mut b, &w, fwd, 40);
        assert!((b.pos.y - LEVEL).abs() < 0.01, "sur le sol du haut : y = {}", b.pos.y);
        assert!(b.pos.x > 16.5);
    }

    #[test]
    fn stays_grounded_walking_down_ramp() {
        let mut w = World::default();
        put(&mut w, Slot::Ramp, 3, 0, 2, 0);
        let mut b = Body { pos: Vec3::new(15.0, 3.0, 10.0), ..Default::default() };
        run(&mut b, &w, InputCmd::default(), 30);
        assert!(b.grounded);
        let back = InputCmd { mz: -1, yaw: EAST, ..Default::default() };
        for _ in 0..20 {
            step(&mut b, &back, &w, DT);
            assert!(b.grounded, "reste collé à la rampe en descente");
        }
    }

    #[test]
    fn ramp_underside_blocks() {
        let mut w = World::default();
        put(&mut w, Slot::Ramp, 3, 0, 2, 2); // monte vers -x : le côté haut est à x = 12
        let fwd = InputCmd { mz: 1, yaw: EAST, ..Default::default() };
        let mut b = Body { pos: Vec3::new(10.0, 0.0, 10.0), ..Default::default() };
        run(&mut b, &w, fwd, 120);
        assert!(b.pos.y < 0.01);
        assert!(b.pos.x < 15.0, "bloqué sous la rampe : x = {}", b.pos.x);
    }

    #[test]
    fn stands_on_floor() {
        let mut w = World::default();
        put(&mut w, Slot::Floor, 2, 1, 2, 0);
        let mut b = Body { pos: Vec3::new(10.0, 6.0, 10.0), ..Default::default() };
        run(&mut b, &w, InputCmd::default(), 120);
        assert!((b.pos.y - LEVEL).abs() < 1e-3);
        assert!(b.grounded);
    }

    #[test]
    fn half_ramp_only_has_one_side() {
        use crate::world::{RAMP_HALF_L, RAMP_HALF_R};
        let mut w = World::default();
        // Rampe vers +x en (3, 0, 2) : le côté gauche de la montée est vers +z... ou -z selon le repère ;
        // on vérifie simplement que les deux moitiés sont complémentaires.
        let key = put(&mut w, Slot::Ramp, 3, 0, 2, 0);
        let fwd = InputCmd { mz: 1, yaw: EAST, ..Default::default() };
        let mut climbed = Vec::new();
        for shape in [RAMP_HALF_L, RAMP_HALF_R] {
            w.pieces.get_mut(&key).unwrap().edit = shape;
            for z in [9.0, 11.0] {
                let mut b = Body { pos: Vec3::new(11.0, 0.0, z), ..Default::default() };
                run(&mut b, &w, fwd, 50);
                climbed.push(b.pos.y > 2.0);
            }
        }
        assert_eq!(climbed.iter().filter(|c| **c).count(), 2, "chaque demi-rampe ne se monte que d'un côté : {climbed:?}");
        assert_ne!(climbed[0], climbed[2], "les deux demi-rampes sont de côtés opposés");
    }

    #[test]
    fn uturn_stairs_reach_the_top_above_the_entry() {
        use crate::world::RAMP_UTURN_L;
        let mut w = World::default();
        let key = put(&mut w, Slot::Ramp, 3, 0, 2, 0);
        w.pieces.get_mut(&key).unwrap().edit = RAMP_UTURN_L;
        // Hauteurs de la surface : bas à l'entrée, palier à mi-hauteur au fond, sommet au retour.
        let h = |s: f32, t: f32| {
            let (x, z) = (12.0 + s * 4.0, 8.0 + (1.0 - t) * 4.0);
            hf_sample(key, 0, RAMP_UTURN_L, x, z).unwrap()
        };
        assert!(h(0.05, 0.25) < 0.3);
        let half = LEVEL * 0.5;
        assert!((h(0.75, 0.25) - half).abs() < 1e-3 && (h(0.75, 0.75) - half).abs() < 1e-3);
        assert!(h(0.05, 0.75) > LEVEL - 0.3);
        // On monte la première volée, on traverse le palier, on revient par la seconde.
        let mut b = Body { pos: Vec3::new(11.0, 0.0, 11.0), ..Default::default() };
        run(&mut b, &w, InputCmd { mz: 1, yaw: EAST, ..Default::default() }, 45);
        assert!((b.pos.y - half).abs() < 0.05, "sur le palier : {:?}", b.pos);
        run(&mut b, &w, InputCmd { mz: 1, yaw: std::f32::consts::PI, ..Default::default() }, 22);
        assert!(b.pos.z < 9.6, "passé sur l'autre moitié : {:?}", b.pos);
        run(&mut b, &w, InputCmd { mz: 1, yaw: -EAST, ..Default::default() }, 28);
        assert!(b.pos.y > LEVEL - 0.5, "en haut de la seconde volée : {:?}", b.pos);
    }

    #[test]
    fn triangle_wall_blocks_only_its_solid_half() {
        let mut w = World::default();
        let key = put(&mut w, Slot::WallX, 3, 0, 2, 0);
        // Coin haut droit retiré (u le long de z) : plein en bas à gauche.
        w.pieces.get_mut(&key).unwrap().edit = (1 << 8) | (1 << 7) | (1 << 5);
        let fwd = InputCmd { mz: 1, yaw: EAST, ..Default::default() };
        let mut low = Body { pos: Vec3::new(10.0, 0.0, 9.0), ..Default::default() };
        run(&mut low, &w, fwd, 60);
        assert!(low.pos.x < 12.0, "bloqué en bas");
        let mut high = Body { pos: Vec3::new(10.0, 2.2, 11.5), ..Default::default() };
        run(&mut high, &w, fwd, 20);
        assert!(high.pos.x > 12.0, "passe au-dessus de la diagonale : {:?}", high.pos);
    }

    #[test]
    fn cone_edited_into_a_ramp() {
        let mut w = World::default();
        let key = put(&mut w, Slot::Cone, 3, 0, 2, 0);
        // Deux coins relevés du côté +x : plan incliné qui monte vers +x.
        w.pieces.get_mut(&key).unwrap().edit = 0b1010;
        let mut b = Body { pos: Vec3::new(11.0, 0.0, 10.0), ..Default::default() };
        run(&mut b, &w, InputCmd { mz: 1, yaw: EAST, ..Default::default() }, 45);
        assert!((b.pos.y - LEVEL * (b.pos.x - 12.0 + HALF_W).min(4.0) / 4.0).abs() < 0.05, "sur le plan incliné : {:?}", b.pos);
        assert!(b.pos.y > 2.2);
    }

    #[test]
    fn crouch_slide_and_climb() {
        let w = World::default();
        let walk = |cmd: InputCmd, ticks: usize| {
            let mut b = Body { pos: Vec3::new(10.0, 0.0, 10.0), grounded: true, ..Default::default() };
            run(&mut b, &w, cmd, ticks);
            b
        };
        // Accroupi : plus lent, et plus bas pour les tirs.
        let fwd = InputCmd { mz: 1, yaw: EAST, ..Default::default() };
        let (up, down) = (walk(fwd, 60), walk(InputCmd { crouch: true, ..fwd }, 60));
        assert!(down.crouch && down.height() < up.height());
        assert!((down.pos.x - 10.0) < (up.pos.x - 10.0) * 0.6);
        // Glissade : accroupi en plein sprint, on file plus vite que la course, puis ça retombe.
        let sprint = InputCmd { sprint: true, ..fwd };
        let mut b = Body { pos: Vec3::new(10.0, 0.0, 10.0), grounded: true, ..Default::default() };
        run(&mut b, &w, sprint, 30);
        run(&mut b, &w, InputCmd { crouch: true, ..sprint }, 2);
        assert!(b.slide > 0.0 && b.vel.x > SPRINT, "pas de glissade : {b:?}");
        run(&mut b, &w, InputCmd { crouch: true, ..sprint }, 90);
        assert!(b.slide == 0.0 && b.crouch && b.vel.x <= CROUCH_SPEED + 0.01);

        // Escalade : un mur surmonté d'un plancher ; en sautant contre lui, on se hisse dessus.
        let mut w = World::default();
        put(&mut w, Slot::WallX, 3, 0, 2, 0);
        put(&mut w, Slot::Floor, 3, 1, 2, 0);
        let mut b = Body { pos: Vec3::new(10.0, 0.0, 10.0), grounded: true, ..Default::default() };
        run(&mut b, &w, InputCmd { jump: true, ..fwd }, 58);
        assert!(b.pos.y > LEVEL - 0.01 && b.pos.x > 12.0, "pas monté : {b:?}");
        // Un mur seul ne s'enjambe pas : rien où se tenir derrière.
        let mut w = World::default();
        put(&mut w, Slot::WallX, 3, 0, 2, 0);
        let mut b = Body { pos: Vec3::new(10.0, 0.0, 10.0), grounded: true, ..Default::default() };
        run(&mut b, &w, InputCmd { jump: true, ..fwd }, 120);
        assert!(b.pos.x < 12.0, "mur franchi : {b:?}");
    }
}
