//! Lancers de rayon contre les pièces (en tenant compte des cases éditées),
//! le sol et les joueurs.

use crate::consts::*;
use crate::world::{piece_solids, PieceKey, Solid, World};
use glam::Vec3;

pub fn ray_box(o: Vec3, d: Vec3, min: Vec3, max: Vec3) -> Option<(f32, Vec3)> {
    let mut t0 = 0.0f32;
    let mut t1 = f32::INFINITY;
    let mut normal = Vec3::ZERO;
    for a in 0..3 {
        if d[a].abs() < 1e-8 {
            if o[a] < min[a] || o[a] > max[a] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / d[a];
        let (mut near, mut far) = ((min[a] - o[a]) * inv, (max[a] - o[a]) * inv);
        let mut n = Vec3::ZERO;
        n[a] = -d[a].signum();
        if near > far {
            std::mem::swap(&mut near, &mut far);
        }
        if near > t0 {
            t0 = near;
            normal = n;
        }
        t1 = t1.min(far);
        if t0 > t1 {
            return None;
        }
    }
    Some((t0, normal))
}

pub fn ray_tri(o: Vec3, d: Vec3, tri: &[Vec3; 3]) -> Option<(f32, Vec3)> {
    let e1 = tri[1] - tri[0];
    let e2 = tri[2] - tri[0];
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-8 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - tri[0];
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    if t < 0.0 {
        return None;
    }
    let mut n = e1.cross(e2).normalize();
    if n.dot(d) > 0.0 {
        n = -n;
    }
    Some((t, n))
}

#[derive(Clone, Copy, Debug)]
pub struct WorldHit {
    pub t: f32,
    pub key: PieceKey,
    pub tile: u8,
    pub normal: Vec3,
}

/// Rayon contre une pièce dans sa forme éditée. Renvoie (distance, case touchée, normale).
pub fn ray_piece(o: Vec3, d: Vec3, key: PieceKey, rot: u8, edit: u16) -> Option<(f32, u8, Vec3)> {
    let (a, b) = key.aabb();
    ray_box(o, d, a - Vec3::splat(0.01), b + Vec3::splat(0.01))?;
    let mut solids = Vec::with_capacity(8);
    piece_solids(key, rot, edit, &mut solids);
    let mut best: Option<(f32, Vec3)> = None;
    for s in &solids {
        let hit = match s {
            Solid::Box(a, b) => ray_box(o, d, *a, *b),
            Solid::Tri(t) => ray_tri(o, d, t),
        };
        if let Some((t, n)) = hit {
            if best.is_none_or(|b| t < b.0) {
                best = Some((t, n));
            }
        }
    }
    // La case est prise un peu à l'intérieur de la pièce, pour ne pas hésiter sur un bord.
    best.map(|(t, n)| (t, key.tile_at(o + d * t - n * 0.01), n))
}

/// Premier morceau du monde touché par un rayon. Le monde est une grille : au lieu de
/// passer toutes les pièces en revue, on avance de cellule en cellule le long du rayon et
/// l'on ne regarde que les pièces de la cellule traversée (comme une grille de partition).
pub fn raycast_world(world: &World, o: Vec3, d: Vec3, max_t: f32) -> Option<WorldHit> {
    use crate::consts::{CELL, LEVEL};
    use crate::world::Slot;
    // Peu de pièces, ou rayon dégénéré : la revue complète est aussi rapide et plus simple.
    if world.pieces.len() < 64 || !d.is_finite() || d.length_squared() < 1e-12 || !o.is_finite() {
        return raycast_all(world, o, d, max_t);
    }
    let size = Vec3::new(CELL, LEVEL, CELL);
    let mut cell = [(o.x / size.x).floor() as i32, (o.y / size.y).floor() as i32, (o.z / size.z).floor() as i32];
    let mut step = [0i32; 3];
    let mut next = [f32::INFINITY; 3];
    let mut delta = [f32::INFINITY; 3];
    for a in 0..3 {
        if d[a] > 1e-9 {
            step[a] = 1;
            next[a] = ((cell[a] + 1) as f32 * size[a] - o[a]) / d[a];
            delta[a] = size[a] / d[a];
        } else if d[a] < -1e-9 {
            step[a] = -1;
            next[a] = (cell[a] as f32 * size[a] - o[a]) / d[a];
            delta[a] = -size[a] / d[a];
        }
    }
    // Pièces qui touchent une cellule : les siennes, plus le mur et le plancher des faces opposées.
    const AROUND: [(Slot, i32, i32, i32); 8] = [
        (Slot::WallX, 0, 0, 0),
        (Slot::WallZ, 0, 0, 0),
        (Slot::Floor, 0, 0, 0),
        (Slot::Ramp, 0, 0, 0),
        (Slot::Cone, 0, 0, 0),
        (Slot::WallX, 1, 0, 0),
        (Slot::WallZ, 0, 0, 1),
        (Slot::Floor, 0, 1, 0),
    ];
    let (cells, top) = (crate::terrain::map_cells(), crate::terrain::max_level());
    let mut best: Option<WorldHit> = None;
    loop {
        let inside = cell[0] >= -1 && cell[0] <= cells && cell[2] >= -1 && cell[2] <= cells && cell[1] >= -1 && cell[1] <= top + 1;
        if inside {
            for (slot, dx, dy, dz) in AROUND {
                let key = PieceKey::new(slot, cell[0] + dx, cell[1] + dy, cell[2] + dz);
                let Some(p) = world.pieces.get(&key) else { continue };
                if let Some((t, tile, normal)) = ray_piece(o, d, key, p.rot, p.solid_edit()) {
                    if t <= max_t && best.is_none_or(|b| t < b.t) {
                        best = Some(WorldHit { t, key, tile, normal });
                    }
                }
            }
        }
        // Sortie de la cellule : un impact trouvé avant est définitif.
        let axis = if next[0] <= next[1] && next[0] <= next[2] { 0 } else if next[1] <= next[2] { 1 } else { 2 };
        let exit = next[axis];
        if best.is_some_and(|b| b.t <= exit) || exit > max_t || !exit.is_finite() {
            return best;
        }
        // Rayon qui s'éloigne de la carte : plus rien à trouver.
        let leaving = |a: usize, lo: i32, hi: i32| (cell[a] < lo && step[a] <= 0) || (cell[a] > hi && step[a] >= 0);
        if leaving(0, -1, cells) || leaving(2, -1, cells) || leaving(1, -1, top + 1) {
            return best;
        }
        cell[axis] += step[axis];
        next[axis] += delta[axis];
    }
}

/// Revue complète de toutes les pièces (référence pour les essais, et petits mondes).
pub fn raycast_all(world: &World, o: Vec3, d: Vec3, max_t: f32) -> Option<WorldHit> {
    let mut best: Option<WorldHit> = None;
    for p in world.pieces.values() {
        // Tri rapide : la boîte englobante de la pièce doit être sur le rayon.
        let (a, b) = p.key.aabb();
        if ray_box(o, d, a - Vec3::splat(0.05), b + Vec3::splat(0.05)).is_none_or(|(t, _)| t > max_t) && !(o.cmpge(a).all() && o.cmple(b).all()) {
            continue;
        }
        if let Some((t, tile, normal)) = ray_piece(o, d, p.key, p.rot, p.solid_edit()) {
            if t <= max_t && best.is_none_or(|b| t < b.t) {
                best = Some(WorldHit { t, key: p.key, tile, normal });
            }
        }
    }
    best
}

/// Distance à laquelle un rayon touche le sol (plat dans l'arène, en relief sur l'île).
pub fn ray_ground(o: Vec3, d: Vec3) -> Option<f32> {
    crate::terrain::ray_ground(o, d, 600.0)
}

/// Rayon contre un joueur (position des pieds). Renvoie (distance, tir à la tête).
pub fn ray_player(o: Vec3, d: Vec3, pos: Vec3) -> Option<(f32, bool)> {
    ray_body(o, d, pos, HEIGHT)
}

/// Rayon contre un joueur de hauteur donnée (plus bas accroupi) : (distance, tête touchée).
pub fn ray_body(o: Vec3, d: Vec3, pos: Vec3, height: f32) -> Option<(f32, bool)> {
    let min = pos - Vec3::new(HALF_W, 0.0, HALF_W);
    let max = pos + Vec3::new(HALF_W, height, HALF_W);
    let (t, _) = ray_box(o, d, min, max)?;
    let y = o.y + d.y * t;
    Some((t, y > pos.y + height - 0.38))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Material, Piece, Slot};

    #[test]
    fn wall_stops_ray_window_lets_it_through() {
        let mut w = World::default();
        let key = PieceKey::new(Slot::WallX, 3, 0, 2);
        w.pieces.insert(key, Piece::new(key, Material::Wood, 0));
        let o = Vec3::new(8.0, 1.5, 10.0);
        let hit = raycast_world(&w, o, Vec3::X, 100.0).expect("touche le mur");
        assert!((hit.t - 3.9).abs() < 1e-3);
        assert_eq!(hit.tile, 4, "case centrale");
        assert_eq!(hit.normal, Vec3::NEG_X);
        w.pieces.get_mut(&key).unwrap().edit = 1 << 4;
        assert!(raycast_world(&w, o, Vec3::X, 100.0).is_none(), "passe par la fenêtre");
        let low = Vec3::new(8.0, 0.5, 10.0);
        assert_eq!(raycast_world(&w, low, Vec3::X, 100.0).unwrap().tile, 1);
    }

    #[test]
    fn ramp_and_cone_hit() {
        let mut w = World::default();
        let ramp = PieceKey::new(Slot::Ramp, 3, 0, 2);
        w.pieces.insert(ramp, Piece::new(ramp, Material::Wood, 0));
        // Rayon horizontal à y = 1,5 : la pente (3 pour 4) y passe à x = 12 + 2.
        let hit = raycast_world(&w, Vec3::new(8.0, 1.5, 9.0), Vec3::X, 100.0).unwrap();
        assert!((hit.t - 6.0).abs() < 1e-3, "t = {}", hit.t);
        let cone = PieceKey::new(Slot::Cone, 6, 0, 2);
        w.pieces.insert(cone, Piece::new(cone, Material::Wood, 0));
        let down = raycast_world(&w, Vec3::new(26.0, 10.0, 10.0), Vec3::NEG_Y, 100.0).unwrap();
        assert_eq!(down.key, cone);
        assert!((down.t - 8.5).abs() < 1e-3, "sommet du cône à 1,5 m");
    }

    #[test]
    fn player_headshot() {
        let pos = Vec3::new(10.0, 0.0, 10.0);
        let (t, head) = ray_player(Vec3::new(0.0, 1.7, 10.0), Vec3::X, pos).unwrap();
        assert!(head && (t - 9.65).abs() < 1e-3);
        let (_, head) = ray_player(Vec3::new(0.0, 1.0, 10.0), Vec3::X, pos).unwrap();
        assert!(!head);
        assert!(ray_player(Vec3::new(0.0, 2.0, 10.0), Vec3::X, pos).is_none());
    }
}
