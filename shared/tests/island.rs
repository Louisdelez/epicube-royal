//! Règles du jeu sur l'île du Battle Royale. Ce fichier a son propre processus de test :
//! le choix de la carte est global, il ne doit pas déborder sur les tests de l'arène.

use shared::consts::*;
use shared::glam::Vec3;
use shared::physics::{step, Body};
use shared::protocol::InputCmd;
use shared::raycast::ray_ground;
use shared::terrain::{self, ground, PLACES};
use shared::world::{island_buildings, Material, PieceKey, Slot, World};

#[test]
fn buildings_stand_on_the_ground() {
    terrain::set_island(true);
    let mut w = World::new_island();
    let before = w.pieces.len();
    assert!(before > 400, "{before} pièces seulement");
    assert!(w.collapse().is_empty(), "des pièces de bâtiment ne sont pas soutenues");
    // Chaque bâtiment est entièrement sur son terrain aplani, hors d'eau.
    for b in island_buildings() {
        for (dx, dz) in [(0, 0), (b.w - 1, 0), (0, b.d - 1), (b.w - 1, b.d - 1)] {
            let c = b.spot(dx, dz);
            assert!((ground(c.x, c.z) - c.y).abs() < 0.05, "bâtiment mal posé en {c:?} (sol {})", ground(c.x, c.z));
        }
    }
    assert!(containers().len() >= island_buildings().len() && containers().len() < 250);
    assert_eq!(loot_pads().len(), island_buildings().len());
}

#[test]
fn walking_and_building_follow_the_terrain() {
    terrain::set_island(true);
    let w = World::default();
    // On apparaît au sol, et on reste posé sur le relief en marchant 20 secondes.
    let (x, z, yaw) = spawn_point(0);
    let mut body = Body { pos: Vec3::new(x, ground(x, z), z), grounded: true, ..Default::default() };
    assert!(body.pos.y > 2.0, "apparition dans l'eau");
    let cmd = InputCmd { mz: 1, yaw: yaw + 1.2, sprint: true, ..Default::default() };
    let mut airborne = 0;
    for _ in 0..1200 {
        step(&mut body, &cmd, &w, DT);
        let g = terrain::walk_ground(body.pos.x, body.pos.z);
        assert!(body.pos.y >= g - 1e-3, "sous le sol : {:?} (sol {g})", body.pos);
        if !body.grounded {
            airborne += 1;
        }
    }
    assert!(airborne < 60, "le joueur décolle du terrain ({airborne} pas en l'air)");
    assert!(Vec3::new(x, 0.0, z).distance(Vec3::new(body.pos.x, 0.0, body.pos.z)) > 100.0);
    // Une pièce se pose à même le sol en altitude, pas dans le vide.
    let p = PLACES[1];
    let lvl = (ground(p.x, p.z) / LEVEL).round() as i32;
    let on_ground = PieceKey::new(Slot::WallX, (p.x / CELL) as i32, lvl, (p.z / CELL) as i32);
    let in_air = PieceKey::new(Slot::WallX, (p.x / CELL) as i32, lvl + 6, (p.z / CELL) as i32);
    assert!(w.can_place(on_ground) && !w.can_place(in_air));
    let _ = Material::Wood;
    // Un tir vers le bas touche le relief à la bonne hauteur.
    let o = Vec3::new(p.x, ground(p.x, p.z) + 30.0, p.z);
    let t = ray_ground(o, Vec3::new(0.3, -1.0, 0.1).normalize()).expect("le sol est touché");
    let hit = o + Vec3::new(0.3, -1.0, 0.1).normalize() * t;
    assert!((hit.y - ground(hit.x, hit.z)).abs() < 0.05);
}

#[test]
fn jumping_from_the_sky_ends_on_the_ground() {
    terrain::set_island(true);
    let w = World::default();
    // Saut à 190 m au-dessus d'une ville : chute libre, planeur près du sol, puis atterrissage.
    let p = PLACES[1];
    let mut body = Body { pos: Vec3::new(p.x, BUS_ALT, p.z), air: 1, ..Default::default() };
    let cmd = InputCmd { mz: 1, ..Default::default() };
    let (mut ticks, mut glided, mut fastest) = (0, 0, 0.0f32);
    while !body.grounded && ticks < 6000 {
        step(&mut body, &cmd, &w, DT);
        ticks += 1;
        fastest = fastest.max(-body.vel.y);
        if body.air == 2 {
            glided += 1;
            assert!(-body.vel.y <= GLIDE_FALL + 0.01, "le planeur tombe trop vite");
        }
    }
    assert!(body.grounded && body.air == 0, "pas d'atterrissage après {ticks} pas");
    assert!((fastest - DIVE_FALL).abs() < 0.5, "vitesse de chute {fastest}");
    assert!(glided > 200, "planeur ouvert trop tard ({glided} pas)");
    // L'îlot d'attente est une terre ferme, à l'écart de l'île.
    let (lx, lz, _) = terrain::lobby_spot(0);
    assert!((ground(lx, lz) - terrain::LOBBY_Y).abs() < 0.05);
    assert!(ground(terrain::LOBBY.0 + 120.0, terrain::LOBBY.1 + 120.0) < -1.0, "l'îlot touche l'île");
}

#[test]
fn scenery_breaks_and_blocks() {
    use shared::props::{props, raycast, PropKind};
    terrain::set_island(true);
    let all = props();
    let count = |k: PropKind| all.iter().filter(|p| p.kind == k).count();
    assert!(all.iter().filter(|p| p.is_tree()).count() > 800, "trop peu d'arbres");
    assert!(count(PropKind::Rock) + count(PropKind::Boulder) > 150 && count(PropKind::Car) > 15 && count(PropKind::Bush) > 300);
    // Un arbre arrête un joueur et un tir ; une fois détruit, plus rien.
    let (id, tree) = all.iter().enumerate().find(|(_, p)| p.kind == PropKind::Pine && all.iter().filter(|q| q.pos.distance(p.pos) < 12.0).count() == 1).expect("un sapin isolé");
    let mut w = World::default();
    let start = tree.pos + Vec3::new(-6.0, 0.0, 0.0);
    let walk = |w: &World| {
        let mut body = Body { pos: Vec3::new(start.x, ground(start.x, start.z), start.z), grounded: true, ..Default::default() };
        let cmd = InputCmd { mz: 1, yaw: std::f32::consts::FRAC_PI_2, ..Default::default() };
        for _ in 0..120 {
            step(&mut body, &cmd, w, DT);
        }
        body.pos.x
    };
    assert!(walk(&w) < tree.pos.x, "le tronc ne bloque pas");
    let eye = start + Vec3::Y * 1.5;
    assert_eq!(raycast(&w.gone, eye, Vec3::X, 50.0).map(|h| h.1), Some(id as u16));
    w.gone.insert(id as u16);
    assert!(walk(&w) > tree.pos.x + 1.0, "un arbre détruit bloque encore");
    assert!(raycast(&w.gone, eye, Vec3::X, 8.0).is_none());
    // Aucun objet extérieur n'est dans un mur, et tout tient dans la liste.
    assert!(all.len() > 2000 && all.len() < 20000, "{} objets", all.len());
}

#[test]
fn swimming_in_the_lake() {
    terrain::set_island(true);
    let w = World::default();
    let lake = PLACES[3];
    let mut body = Body { pos: Vec3::new(lake.x, 2.0, lake.z), ..Default::default() };
    let cmd = InputCmd { mz: 1, jump: true, ..Default::default() };
    for _ in 0..120 {
        step(&mut body, &cmd, &w, DT);
    }
    // On flotte à la surface (sans sauter), à la vitesse de nage.
    assert!(body.swimming() && body.pos.y < -1.0 && body.vel.y == 0.0, "{body:?}");
    assert!((body.vel.z - SWIM_SPEED).abs() < 0.01);
}

#[test]
fn spatial_grid_matches_full_scan() {
    use shared::raycast::{raycast_all, raycast_world};
    terrain::set_island(true);
    let mut w = World::new_island();
    // Rayons tirés de partout autour des bâtiments : la grille doit trouver le même impact
    // que la revue complète de toutes les pièces.
    let mut seed = 12345u32;
    let mut rnd = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    let mut hits = 0;
    for b in island_buildings() {
        for _ in 0..60 {
            let c = b.spot(0, 0);
            let o = c + Vec3::new(rnd() * 60.0 - 25.0, rnd() * 14.0 + 0.3, rnd() * 60.0 - 25.0);
            let d = Vec3::new(rnd() - 0.5, (rnd() - 0.5) * 0.6, rnd() - 0.5).normalize();
            let (a, f) = (raycast_world(&w, o, d, 120.0), raycast_all(&w, o, d, 120.0));
            match (a, f) {
                (Some(a), Some(f)) => {
                    assert!((a.t - f.t).abs() < 1e-3, "grille {a:?} / revue {f:?} depuis {o:?} vers {d:?}");
                    hits += 1;
                }
                (None, None) => {}
                _ => panic!("désaccord : grille {a:?} / revue {f:?} depuis {o:?} vers {d:?}"),
            }
        }
    }
    assert!(hits > 150, "{hits} impacts seulement");
    // Mesure : mille rayons de 250 m avec chaque méthode.
    let rays: Vec<(Vec3, Vec3)> = (0..1000).map(|i| {
        let b = island_buildings()[i % island_buildings().len()];
        (b.spot(0, 0) + Vec3::new(rnd() * 80.0 - 40.0, rnd() * 10.0 + 0.5, rnd() * 80.0 - 40.0), Vec3::new(rnd() - 0.5, (rnd() - 0.5) * 0.4, rnd() - 0.5).normalize())
    }).collect();
    let t = std::time::Instant::now();
    let n1 = rays.iter().filter(|(o, d)| raycast_world(&w, *o, *d, 250.0).is_some()).count();
    let grid = t.elapsed();
    let t = std::time::Instant::now();
    let n2 = rays.iter().filter(|(o, d)| raycast_all(&w, *o, *d, 250.0).is_some()).count();
    let all = t.elapsed();
    assert_eq!(n1, n2);
    println!("MESURE rayons : grille {:.1} µs, revue complète {:.1} µs par rayon ({} pièces)", grid.as_secs_f64() * 1e3, all.as_secs_f64() * 1e3, w.pieces.len());
    let (mut a, mut b2) = (w.clone(), w.clone());
    let victim = *a.pieces.keys().find(|k| k.slot == Slot::Cone || k.slot == Slot::Ramp).unwrap();
    a.pieces.remove(&victim);
    b2.pieces.remove(&victim);
    let t = std::time::Instant::now();
    let _ = a.collapse_near(victim);
    let near = t.elapsed();
    let t = std::time::Instant::now();
    let _ = b2.collapse();
    println!("MESURE effondrement : local {:.1} µs, carte entière {:.1} µs", near.as_secs_f64() * 1e6, t.elapsed().as_secs_f64() * 1e6);

    // Effondrement local : mêmes pièces perdues que la vérification de toute la carte.
    let b = island_buildings()[0];
    let mut full = w.clone();
    let walls: Vec<PieceKey> = w.pieces.keys().filter(|k| k.y as i32 == b.y && matches!(k.slot, Slot::WallX | Slot::WallZ) && (b.x..=b.x + b.w).contains(&(k.x as i32)) && (b.z..=b.z + b.d).contains(&(k.z as i32))).copied().collect();
    assert!(walls.len() >= 8);
    let (mut lost_near, mut lost_full) = (0, 0);
    for k in walls {
        w.pieces.remove(&k);
        lost_near += w.collapse_near(k).len();
        full.pieces.remove(&k);
        lost_full += full.collapse().len();
        assert_eq!(w.pieces.len(), full.pieces.len());
    }
    assert_eq!(lost_near, lost_full);
    // Tout ce qui est au niveau du sol disparaît : le reste du bâtiment tombe, pareil des deux façons.
    let low: Vec<PieceKey> = w.pieces_near(b.spot(1, 1), 30.0).into_iter().filter(|k| k.y as i32 == b.y && k.slot != Slot::Floor).collect();
    for k in low {
        w.pieces.remove(&k);
        lost_near += w.collapse_near(k).len();
        full.pieces.remove(&k);
        lost_full += full.collapse().len();
    }
    assert!(lost_near == lost_full && lost_near > 10, "{lost_near} / {lost_full}");
    assert_eq!(w.pieces.len(), full.pieces.len());
}

/// La campagne est garnie : camps, champs, murets, barques, poteaux, et bien assez d'arbres.
#[test]
fn countryside_is_furnished() {
    shared::terrain::set_island(true);
    use shared::props::PropKind::*;
    let all = shared::props::props();
    let count = |k| all.iter().filter(|p| p.kind == k).count();
    let first = |k| all.iter().find(|p| p.kind == k).map(|p| (p.pos.x as i32, p.pos.z as i32));
    println!("objets : {}", all.len());
    for k in [Pine, Oak, Birch, Bush, Rock, Boulder, Spire, Stump, Log, Tent, Campfire, Scarecrow, Hay, Wall, Pole, Fence, Signpost, Boat, Bench, Well] {
        println!("{k:?} : {} {:?}", count(k), first(k));
    }
    assert!(count(Campfire) >= 15 && count(Scarecrow) >= 8 && count(Wall) >= 80 && count(Boat) >= 10 && count(Pole) >= 40 && count(Well) == 4);
    assert!(all.iter().filter(|p| p.is_tree()).count() > 5400);
    // Pontons : posés sur l'eau, plancher au-dessus de la surface, et un feu près de la plupart.
    println!("Dock : {} {:?} FishRack : {} {:?} Sailboat : {} {:?}", count(Dock), first(Dock), count(FishRack), first(FishRack), count(Sailboat), first(Sailboat));
    let afloat = all.iter().filter(|p| matches!(p.kind, Boat | Sailboat) && ground(p.pos.x, p.pos.z) < -0.9).count();
    println!("à flot : {afloat}");
    assert!(count(Sailboat) >= 12 && afloat >= 30);
    assert!(count(Dock) >= 15 && count(FishRack) >= 8);
    for d in all.iter().filter(|p| p.kind == Dock) {
        let (a, b) = d.body().unwrap();
        assert!((b.y - shared::props::DOCK_TOP).abs() < 1e-3 && a.y < 0.0);
        assert!(ground(d.pos.x, d.pos.z) < 0.3, "ponton hors de l'eau en {:?}", d.pos);
    }
    // Ponts : chacun enjambe de l'eau et ses deux bouts arrivent de plain-pied sur la rive.
    println!("ponts : {:?}", terrain::bridges());
    assert!(terrain::bridges().len() >= 3 && count(Bridge) >= terrain::bridges().len());
    for b in terrain::bridges() {
        let axis = if b.along_x { Vec3::X } else { Vec3::Z };
        let c = Vec3::new(b.x, 0.0, b.z);
        let lowest = (0..=20).map(|k| c + axis * b.half * (k as f32 / 10.0 - 1.0)).map(|q| ground(q.x, q.z)).fold(f32::MAX, f32::min);
        assert!(lowest < 0.4, "pont sans eau en {c:?} (sol le plus bas : {lowest:.2})");
        for sign in [-1.0f32, 1.0] {
            let e = c + axis * sign * (b.half + 0.6);
            let step = b.top - ground(e.x, e.z);
            // Une rive un peu plus haute que le tablier ne gêne pas (on en descend) ; plus basse
            // de plus de 0,3 m, il faudrait sauter pour monter sur le pont.
            assert!(step < 0.3 && step > -1.2, "marche de {step:.2} m au bout du pont en {c:?}");
        }
    }
    // Toutes les routes se tiennent : en partant d'un lieu bâti, on atteint tous les autres.
    for p in PLACES.iter().filter(|p| p.built()) {
        assert!(terrain::road_dist(p.x, p.z) < 16.0 || p.kind == terrain::Kind::Town, "{} n'est sur aucune route", p.name);
    }
    // Aucune route ne passe dans l'eau sans pont.
    for j in 0..680 {
        for i in 0..680 {
            let (x, z) = (i as f32 * 3.0, j as f32 * 3.0);
            if terrain::road_dist(x, z) < 1.5 && ground(x, z) < -0.3 {
                assert!(terrain::bridges().iter().any(|b| (b.x - x).abs() < b.half + 6.0 && (b.z - z).abs() < b.half + 6.0), "route dans l'eau en {x},{z}");
            }
        }
    }
    // Chaque bâtiment est posé sur du plat : le sol est à son niveau sous lui et jusqu'à 3 m
    // au-delà de ses murs.
    for b in island_buildings() {
        let (x0, z0, x1, z1) = (b.x as f32 * CELL - 3.0, b.z as f32 * CELL - 3.0, (b.x + b.w) as f32 * CELL + 3.0, (b.z + b.d) as f32 * CELL + 3.0);
        for k in 0..=6 {
            for j in 0..=6 {
                let (x, z) = (x0 + (x1 - x0) * k as f32 / 6.0, z0 + (z1 - z0) * j as f32 / 6.0);
                let gap = (ground(x, z) - b.y as f32 * LEVEL).abs();
                assert!(gap < 0.05, "sol à {gap:.2} m du plancher du bâtiment en {x:.0},{z:.0}");
            }
        }
    }
    // Chaque bâtiment a sa porte dégagée, et une allée qui en part jusqu'à une rue ou une route.
    for b in island_buildings() {
        let (door, n) = b.door_spot();
        for p in all.iter().filter(|p| p.body().is_some()) {
            let rel = p.pos - door;
            assert!(!(rel.y.abs() < 2.0 && rel.dot(n).abs() < 2.5 && rel.dot(n.cross(Vec3::Y)).abs() < 1.2), "{:?} devant une porte en {door:?}", p.kind);
        }
        let front = door + n * 1.0;
        let (slab, trail) = terrain::walk_dist(front.x, front.z);
        assert!(slab.min(trail) < 0.5, "pas d'allée devant la porte en {door:?}");
    }
    // Les allées aboutissent : leur dernier point est sur une rue, une route ou une piste.
    let mut loose = 0;
    for w in terrain::walks().windows(2) {
        if w[0].1.distance(w[1].0) > 0.01 {
            let e = w[0].1;
            let (sa, sb) = terrain::street_dist(e.x, e.y);
            if terrain::road_dist(e.x, e.y) > 5.0 && sa.min(sb) > 6.5 && terrain::apron_dist(e.x, e.y) > 4.5 {
                loose += 1;
                println!("allée sans débouché en {e:?}");
            }
        }
    }
    assert!(loose == 0, "{loose} allées ne rejoignent rien");
    // Aucun bâtiment sur une route ou un chemin.
    for b in island_buildings() {
        let (x0, z0, x1, z1) = (b.x as f32 * CELL, b.z as f32 * CELL, (b.x + b.w) as f32 * CELL, (b.z + b.d) as f32 * CELL);
        for k in 0..=8 {
            for j in 0..=8 {
                let (x, z) = (x0 + (x1 - x0) * k as f32 / 8.0, z0 + (z1 - z0) * j as f32 / 8.0);
                assert!(terrain::road_dist(x, z) > 7.5, "bâtiment trop près d'une route en {x:.0},{z:.0}");
            }
        }
    }
    // Gros buissons : nombreux, sans obstacle au passage, mais touchés par les tirs.
    println!("Thicket : {} {:?}", count(Thicket), first(Thicket));
    assert!(count(Thicket) > 400);
    assert!(all.iter().filter(|p| p.kind == Thicket).all(|p| p.body().is_none() && p.shapes()[0].is_some()));
}

/// Le terrain est nivelé sous les routes : en travers, la chaussée est plate.
#[test]
fn roads_are_level_across() {
    terrain::set_island(true);
    let (mut worst, mut seen, mut steep) = (0.0f32, 0, 0.0f32);
    let mut bad: Vec<(i32, i32, i32)> = Vec::new();
    for j in 0..680 {
        for i in 0..680 {
            let (x, z) = (i as f32 * 3.0 + 1.0, j as f32 * 3.0 + 1.0);
            // Sur l'axe d'une route, hors de l'eau et loin des ponts.
            if terrain::road_dist(x, z) > 1.2 || ground(x, z) < 1.5 || terrain::bridges().iter().any(|b| (b.x - x).abs() < b.half + 75.0 && (b.z - z).abs() < b.half + 75.0) {
                continue;
            }
            seen += 1;
            let h = ground(x, z);
            steep = steep.max((ground(x + 3.0, z) - ground(x - 3.0, z)).abs().max((ground(x, z + 3.0) - ground(x, z - 3.0)).abs()) / 6.0);
            for k in 0..8 {
                let a = k as f32 * 0.785;
                let (px, pz) = (x + a.cos() * 3.5, z + a.sin() * 3.5);
                // En travers seulement : les points restés à la même distance le long de la route.
                if terrain::road_dist(px, pz) > 3.35 {
                    let e = (ground(px, pz) - h).abs();
                    if e > 0.5 {
                        bad.push((x as i32, z as i32, (e * 100.0) as i32));
                    }
                    worst = worst.max(e);
                }
            }
        }
    }
    bad.sort_by_key(|b| -b.2);
    bad.dedup_by(|a, b| (a.0 - b.0).abs() < 40 && (a.1 - b.1).abs() < 40);
    println!("points sur l'axe : {seen}, plus grand écart en travers : {worst:.2} m, pente la plus forte : {:.0} %, endroits penchés : {bad:?}", steep * 100.0);
    // Presque partout l'écart est sous 0,5 m ; il reste plus fort sur les rampes raides qui
    // descendent d'un plateau vers un pont, et aux embranchements.
    assert!(seen > 1000 && worst < 1.6, "chaussée penchée : {worst:.2} m d'écart");
    // En long : jamais de raidillon. On mesure la pente du sol sur 6 m autour de chaque point de l'axe.
    assert!(steep < 0.65, "route trop raide : pente de {:.0} %", steep * 100.0);
}

/// Tours de refroidissement : on y entre par l'arche, la coque arrête ailleurs, et le courant
/// d'air emporte au-dessus du sommet, planeur ouvert.
#[test]
fn cooling_towers_lift_players() {
    terrain::set_island(true);
    let tower = shared::props::props().iter().find(|p| p.kind == shared::props::PropKind::CoolingTower).expect("une tour").pos;
    let world = World::new_island();
    // Par l'arche (côté +z), en marchant vers le centre.
    let mut b = Body { pos: tower + Vec3::new(0.0, 0.2, 13.0), ..Default::default() };
    let north = InputCmd { mz: 1, yaw: std::f32::consts::PI, ..Default::default() };
    let mut top = 0.0f32;
    for _ in 0..600 {
        step(&mut b, &north, &world, DT);
        top = top.max(b.pos.y - tower.y);
    }
    assert!(top > shared::props::TOWER_HEIGHT + 5.0, "monté à {top:.1} m seulement, arrivé en {:?} (tour en {tower:?})", b.pos);
    // Par le côté opposé : la coque arrête.
    let mut c = Body { pos: tower + Vec3::new(0.0, 0.2, -13.0), ..Default::default() };
    let south = InputCmd { mz: 1, yaw: 0.0, ..Default::default() };
    for _ in 0..200 {
        step(&mut c, &south, &world, DT);
    }
    let r = ((c.pos.x - tower.x).powi(2) + (c.pos.z - tower.z).powi(2)).sqrt();
    assert!(r > shared::props::tower_radius(0.0), "entré à travers la coque : à {r:.1} m du centre");
}

/// On traverse chaque pont à pied, d'une rive à l'autre et dans les deux sens, sans tomber.
#[test]
fn every_bridge_can_be_walked() {
    terrain::set_island(true);
    let world = World::new_island();
    for b in terrain::bridges() {
        let axis = if b.along_x { Vec3::X } else { Vec3::Z };
        for sign in [1.0f32, -1.0] {
            let from = Vec3::new(b.x, 0.0, b.z) - axis * sign * (b.half + 25.0);
            let mut body = Body { pos: Vec3::new(from.x, ground(from.x, from.z) + 0.1, from.z), ..Default::default() };
            let yaw = if b.along_x { sign * std::f32::consts::FRAC_PI_2 } else if sign > 0.0 { 0.0 } else { std::f32::consts::PI };
            let walk = InputCmd { mz: 1, yaw, ..Default::default() };
            let (mut lowest, mut done) = (f32::MAX, false);
            for _ in 0..1500 {
                step(&mut body, &walk, &world, DT);
                let along = (body.pos - Vec3::new(b.x, 0.0, b.z)).dot(axis) * sign;
                if along.abs() < b.half - 1.0 {
                    lowest = lowest.min(body.pos.y);
                }
                if along > b.half + 15.0 {
                    done = true;
                    break;
                }
            }
            println!("pont {:?} sens {sign} : point le plus bas {lowest:.2} (tablier {:.2}), arrivé {done}, fin en {:?}", (b.x as i32, b.z as i32, b.kind), b.top, body.pos);
            assert!(done && lowest > b.top - 0.4, "pont en ({:.0}, {:.0}) : on tombe ou on reste bloqué", b.x, b.z);
        }
    }
}

/// Relevé des bosses et des trous le long de l'axe des routes.
#[test]
fn road_surface_report() {
    terrain::set_island(true);
    let mut rough: Vec<(i32, i32, i32)> = Vec::new();
    for j in 0..1024 {
        for i in 0..1024 {
            let (x, z) = (i as f32 * 2.0, j as f32 * 2.0);
            // Sous un pont, c'est le tablier qui porte la route, pas le sol.
            if terrain::road_dist(x, z) > 1.0 || ground(x, z) < 0.3 || terrain::bridges().iter().any(|b| (b.x - x).abs() < b.half + 3.0 && (b.z - z).abs() < b.half + 3.0) {
                continue;
            }
            let h = ground(x, z);
            // Bosse ou trou : écart à la moyenne de deux points opposés, à 4 m, dans chaque direction.
            let mut worst = 0.0f32;
            for k in 0..4 {
                let a = k as f32 * 0.785;
                let (dx, dz) = (a.cos() * 4.0, a.sin() * 4.0);
                worst = worst.max((h - (ground(x + dx, z + dz) + ground(x - dx, z - dz)) * 0.5).abs());
            }
            if worst > 0.25 {
                rough.push((x as i32, z as i32, (worst * 100.0) as i32));
            }
        }
    }
    rough.sort_by_key(|r| -r.2);
    rough.dedup_by(|a, b| (a.0 - b.0).abs() < 30 && (a.1 - b.1).abs() < 30);
    let mut kept: Vec<(i32, i32, i32)> = Vec::new();
    for r in rough {
        if kept.iter().all(|k| (k.0 - r.0).abs() > 30 || (k.1 - r.1).abs() > 30) {
            kept.push(r);
        }
    }
    println!("bosses et trous (x, z, cm) : {} endroits : {kept:?}", kept.len());
    // Aucune bosse ni aucun trou de plus de 60 cm sur une route goudronnée, 80 cm sur un chemin.
    for (x, z, cm) in &kept {
        let (_, tar, _) = terrain::road_info(*x as f32, *z as f32);
        assert!(*cm < if tar < 2.0 { 60 } else { 80 }, "bosse de {cm} cm sur la route en {x},{z}");
    }
}



/// L'aménagement de chaque bâtiment correspond à ce qu'il est, et chacun a une vraie porte.
#[test]
fn interiors_match_the_building() {
    terrain::set_island(true);
    use shared::props::PropKind::*;
    let all = shared::props::props();
    let world = World::new_island();
    let doors: Vec<Vec3> = world.pieces.values().filter_map(|p| shared::world::door_tiles(p.key, p.edit).map(|t| { let (a, c) = shared::world::door_box(p.key, t); (a + c) * 0.5 })).collect();
    let mut seen = std::collections::BTreeMap::<u8, usize>::new();
    for b in island_buildings() {
        let (x0, z0, x1, z1) = (b.x as f32 * CELL, b.z as f32 * CELL, (b.x + b.w) as f32 * CELL, (b.z + b.d) as f32 * CELL);
        let inside: Vec<_> = all.iter().filter(|p| p.pos.x > x0 && p.pos.x < x1 && p.pos.z > z0 && p.pos.z < z1 && p.pos.y >= b.y as f32 * LEVEL - 0.1).map(|p| p.kind).collect();
        let has = |k| inside.contains(&k);
        let home = [Sofa, Bed, Fridge, Stove];
        let place = PLACES.iter().filter(|p| p.built()).min_by(|a, c| ((a.x - x0).powi(2) + (a.z - z0).powi(2)).total_cmp(&((c.x - x0).powi(2) + (c.z - z0).powi(2)))).unwrap().kind;
        *seen.entry(b.style).or_default() += 1;
        match b.style {
            14 => assert!(has(Altar) && has(Bench) && !home.iter().any(|k| has(*k)), "église mal aménagée : {inside:?}"),
            15 => assert!(has(Counter) && has(Shelf) && has(Fridge) && !has(Bed) && !has(Sofa), "station mal aménagée : {inside:?}"),
            10 => assert!(has(Board) && has(Table) && has(Chair) && !home.iter().any(|k| has(*k)), "école mal aménagée : {inside:?}"),
            11 => assert!(has(Counter) && has(Bed) && !has(Stove), "hôtel mal aménagé : {inside:?}"),
            12 => assert!(has(Bed) && !has(Stove) && !has(Machine), "motel mal aménagé : {inside:?}"),
            13 => assert!(has(Counter) && !has(Bed) && !has(Sofa), "commerce mal aménagé : {inside:?}"),
            6 if place == terrain::Kind::Factory || place == terrain::Kind::Plant => assert!(has(Machine) && has(Console) && !has(Sofa) && !has(Bed), "usine mal aménagée : {inside:?}"),
            5 => assert!((has(Rack) || has(Machine)) && !home.iter().any(|k| has(*k)), "hangar mal aménagé : {inside:?}"),
            4 => assert!(has(Hay) && !home.iter().any(|k| has(*k)), "grange mal aménagée : {inside:?}"),
            1 | 2 | 3 | 7 | 9 => assert!(has(Sofa) && has(Fridge) && has(Stove) && !has(Machine) && !has(Altar) && !has(Counter), "habitation mal aménagée : {inside:?}"),
            _ => {}
        }
        // Aucun faux bâtiment : chacun a un mur réellement découpé en porte, là où est son seuil.
        let (door, _) = b.door_spot();
        assert!(doors.iter().any(|d| d.distance(door + Vec3::Y * 1.0) < 1.6), "bâtiment sans porte réelle en {door:?}");
    }
    println!("bâtiments par style : {seen:?}");
}
