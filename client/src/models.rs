//! Modèles 3D texturés (personnages, armes, objets) : convertis par `tools/assetc`,
//! intégrés au programme et décodés au lancement.

use crate::character::Rig;
use crate::gfx::{ModelMeshes, ModelVertex, CHAR_TEX, ICON_TEX, PROP_TEX};
use glam::{Mat3, Vec2, Vec3};
use shared::world::{Material, Piece, PieceKey, Slot};
use shared::model::ModelFile;
use std::sync::OnceLock;

/// Objets tenus, dans l'ordre des identifiants du serveur (0 = pioche … 11 = grosse potion).
pub const PROP_COUNT: usize = 12;

/// Personnages jouables, dans l'ordre des modèles `char0` à `char4`.
pub const CHARACTERS: [&str; 5] = ["SKYFOX MAVERICK", "URBAN TRAILBLAZER", "ORANGE VANGUARD", "VIOLET VELOCITY", "TRAILBLAZER MAYA"];

/// Premier des modèles ajoutés après les personnages : coffres, caisses, munitions, matériaux.
pub const EXTRA_FIRST: usize = 17;
pub const MESH_CHEST: usize = 17;
pub const MESH_CHEST_OPEN: usize = 18;
pub const MESH_AMMO_BOX: usize = 19;
pub const MESH_AMMO_BOX_OPEN: usize = 20;
/// Icônes : les 12 objets tenus, puis les modèles ajoutés, puis les pièces de construction
/// (matériau × 4 + pièce).
pub const ICON_AMMO_RIFLE: usize = 16;
pub const ICON_AMMO_SHELL: usize = 17;
pub const ICON_AMMO_HEAVY: usize = 18;
pub const ICON_AMMO_LIGHT: usize = 19;
pub const ICON_AMMO_ROCKET: usize = 20;
pub const ICON_MATERIAL: usize = 21;
pub const ICON_BUILD: usize = 24;

static FILES: [&[u8]; 29] = [
    include_bytes!("../assets/pickaxe.bfm"),
    include_bytes!("../assets/rifle.bfm"),
    include_bytes!("../assets/shotgun.bfm"),
    include_bytes!("../assets/smg.bfm"),
    include_bytes!("../assets/minigun.bfm"),
    include_bytes!("../assets/rocket.bfm"),
    include_bytes!("../assets/pistol.bfm"),
    include_bytes!("../assets/sniper.bfm"),
    include_bytes!("../assets/bandage.bfm"),
    include_bytes!("../assets/medkit.bfm"),
    include_bytes!("../assets/mini.bfm"),
    include_bytes!("../assets/big.bfm"),
    include_bytes!("../assets/char0.bfm"),
    include_bytes!("../assets/char1.bfm"),
    include_bytes!("../assets/char2.bfm"),
    include_bytes!("../assets/char3.bfm"),
    include_bytes!("../assets/char4.bfm"),
    include_bytes!("../assets/x_chest.bfm"),
    include_bytes!("../assets/x_chesto.bfm"),
    include_bytes!("../assets/x_abox.bfm"),
    include_bytes!("../assets/x_aboxo.bfm"),
    include_bytes!("../assets/x_arifle.bfm"),
    include_bytes!("../assets/x_ashell.bfm"),
    include_bytes!("../assets/x_aheavy.bfm"),
    include_bytes!("../assets/x_alight.bfm"),
    include_bytes!("../assets/x_arocket.bfm"),
    include_bytes!("../assets/x_mwood.bfm"),
    include_bytes!("../assets/x_mbrick.bfm"),
    include_bytes!("../assets/x_mmetal.bfm"),
];

/// Famille d'un élément de construction.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Plank,
    /// Fine branche en bloc texturé.
    Stick,
    Branch,
    Brick,
    Sheet,
    Panel,
    Bar,
    Frame,
}

/// Éléments de construction : planches, branches, briques, tôles, barres.
static KIT_FILES: [(&[u8], Part); 36] = [
    (include_bytes!("../assets/build/m0.bfm"), Part::Panel),
    (include_bytes!("../assets/build/m7.bfm"), Part::Panel),
    (include_bytes!("../assets/build/m8.bfm"), Part::Panel),
    (include_bytes!("../assets/build/m2.bfm"), Part::Sheet),
    (include_bytes!("../assets/build/m6.bfm"), Part::Sheet),
    (include_bytes!("../assets/build/m4.bfm"), Part::Bar),
    (include_bytes!("../assets/build/m5.bfm"), Part::Bar),
    (include_bytes!("../assets/build/m1.bfm"), Part::Frame),
    (include_bytes!("../assets/build/b0.bfm"), Part::Brick),
    (include_bytes!("../assets/build/b1.bfm"), Part::Brick),
    (include_bytes!("../assets/build/b2.bfm"), Part::Brick),
    (include_bytes!("../assets/build/b4.bfm"), Part::Brick),
    (include_bytes!("../assets/build/b5.bfm"), Part::Brick),
    (include_bytes!("../assets/build/b6.bfm"), Part::Brick),
    (include_bytes!("../assets/build/b7.bfm"), Part::Brick),
    (include_bytes!("../assets/build/w0.bfm"), Part::Plank),
    (include_bytes!("../assets/build/w2.bfm"), Part::Plank),
    (include_bytes!("../assets/build/w5.bfm"), Part::Plank),
    (include_bytes!("../assets/build/w6.bfm"), Part::Plank),
    (include_bytes!("../assets/build/w7.bfm"), Part::Plank),
    (include_bytes!("../assets/build/w10.bfm"), Part::Plank),
    (include_bytes!("../assets/build/w1.bfm"), Part::Branch),
    (include_bytes!("../assets/build/w3.bfm"), Part::Branch),
    (include_bytes!("../assets/build/w4.bfm"), Part::Branch),
    (include_bytes!("../assets/build/w12.bfm"), Part::Branch),
    (include_bytes!("../assets/build/w13.bfm"), Part::Branch),
    (include_bytes!("../assets/build/w14.bfm"), Part::Branch),
    (include_bytes!("../assets/build/w16.bfm"), Part::Branch),
    (include_bytes!("../assets/build/s0.bfm"), Part::Stick),
    (include_bytes!("../assets/build/s1.bfm"), Part::Stick),
    (include_bytes!("../assets/build/s2.bfm"), Part::Stick),
    (include_bytes!("../assets/build/s3.bfm"), Part::Stick),
    (include_bytes!("../assets/build/s4.bfm"), Part::Stick),
    (include_bytes!("../assets/build/s5.bfm"), Part::Stick),
    (include_bytes!("../assets/build/s6.bfm"), Part::Stick),
    (include_bytes!("../assets/build/s7.bfm"), Part::Stick),
];

/// Un élément de construction prêt à être recopié dans une pièce : ses triangles
/// (position, normale, coordonnées de texture), sa taille (longueur 1 sur X) et sa texture.
pub struct Element {
    pub part: Part,
    pub tris: Vec<(Vec3, Vec3, [f32; 2])>,
    pub size: Vec3,
    pub layer: f32,
}

#[derive(Default)]
pub struct Kit {
    pub elements: Vec<Element>,
}

impl Kit {
    /// Un élément d'une des familles données, de proportions proches de `aspect`
    /// (largeur / longueur) ; `rnd` (0 à 1) choisit parmi les candidats.
    pub fn pick(&self, parts: &[Part], aspect: f32, rnd: f32) -> Option<&Element> {
        let all: Vec<&Element> = self.elements.iter().filter(|e| parts.contains(&e.part)).collect();
        let close: Vec<&Element> = all.iter().copied().filter(|e| (e.size.y / aspect.max(0.01)).ln().abs() < 0.45).collect();
        let list = if close.is_empty() { &all } else { &close };
        if list.is_empty() {
            return None;
        }
        Some(list[((rnd * list.len() as f32) as usize).min(list.len() - 1)])
    }
}

pub fn kit() -> Option<&'static Kit> {
    // BF_NOKIT : constructions d'origine, sans les éléments texturés (comparaisons).
    static OFF: OnceLock<bool> = OnceLock::new();
    if *OFF.get_or_init(|| std::env::var_os("BF_NOKIT").is_some()) {
        return None;
    }
    INFO.get().map(|i| &i.kit).filter(|k| !k.elements.is_empty())
}

struct Info {
    kit: Kit,
    rigs: Vec<Rig>,
    /// Centre de chaque objet, pour le poser au sol.
    centers: Vec<Vec3>,
}
static INFO: OnceLock<Info> = OnceLock::new();

pub fn rigs() -> &'static [Rig] {
    INFO.get().map(|i| i.rigs.as_slice()).unwrap_or(&[])
}

pub fn prop_center(prop: usize) -> Vec3 {
    INFO.get().and_then(|i| i.centers.get(prop).copied()).unwrap_or(Vec3::ZERO)
}

fn decode_png(bytes: &[u8], size: u32) -> Option<Vec<u8>> {
    let mut reader = png::Decoder::new(bytes).read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.width != size || info.height != size || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    buf.truncate(info.buffer_size());
    match info.color_type {
        png::ColorType::Rgba => Some(buf),
        png::ColorType::Rgb => Some(buf.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect()),
        _ => None,
    }
}

/// Triangle à dessiner dans une icône, déjà tourné face à l'observateur
/// (x vers la droite, y vers le haut, z vers l'observateur).
struct IconTri {
    p: [Vec3; 3],
    /// Composante de la normale vers l'observateur, pour l'ombrage.
    nz: [f32; 3],
    uv: [[f32; 2]; 3],
    /// Texture (indice dans la liste fournie), sinon couleur unie.
    tex: Option<usize>,
    flat: [f32; 3],
    /// Coloris des éléments de construction (voir le shader).
    tint: u8,
}

/// Mêmes coloris que `kit_tint` dans le shader.
fn kit_tint(id: u8) -> [f32; 3] {
    match id {
        1 => [0.46, 0.74, 0.30],
        2 => [0.34, 0.72, 0.70],
        3 => [0.72, 0.42, 0.24],
        4 => [0.82, 0.84, 0.74],
        5 => [0.40, 0.60, 0.86],
        6 => [1.00, 0.46, 0.28],
        7 => [0.90, 0.36, 0.22],
        8 => [1.00, 0.58, 0.38],
        _ => [1.0, 0.80, 0.50],
    }
}

/// Dessine une icône carrée (deux fois trop grande, puis réduite pour lisser les bords).
fn raster(tris: &[IconTri], textures: &[&[u8]]) -> Vec<u8> {
    const N: usize = ICON_TEX as usize * 2;
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for t in tris {
        for p in t.p {
            lo = lo.min(p.truncate());
            hi = hi.max(p.truncate());
        }
    }
    let scale = N as f32 * 0.94 / (hi - lo).max_element().max(1e-4);
    let mid = (lo + hi) * 0.5;
    let px = |p: Vec3| ((p.x - mid.x) * scale + N as f32 * 0.5, N as f32 * 0.5 - (p.y - mid.y) * scale);
    let mut big = vec![0f32; N * N * 4];
    let mut depth = vec![f32::MIN; N * N];
    let tw = PROP_TEX as usize;
    for t in tris {
        let s = [px(t.p[0]), px(t.p[1]), px(t.p[2])];
        let area = (s[1].0 - s[0].0) * (s[2].1 - s[0].1) - (s[2].0 - s[0].0) * (s[1].1 - s[0].1);
        if area.abs() < 1e-6 {
            continue;
        }
        let x0 = s.iter().map(|s| s.0).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let x1 = s.iter().map(|s| s.0).fold(f32::MIN, f32::max).ceil().min(N as f32 - 1.0) as usize;
        let y0 = s.iter().map(|s| s.1).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let y1 = s.iter().map(|s| s.1).fold(f32::MIN, f32::max).ceil().min(N as f32 - 1.0) as usize;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((s[1].0 - fx) * (s[2].1 - fy) - (s[2].0 - fx) * (s[1].1 - fy)) / area;
                let w1 = ((s[2].0 - fx) * (s[0].1 - fy) - (s[0].0 - fx) * (s[2].1 - fy)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = w0 * t.p[0].z + w1 * t.p[1].z + w2 * t.p[2].z;
                if z <= depth[y * N + x] {
                    continue;
                }
                let mut rgb = t.flat;
                if let Some(tex) = t.tex.and_then(|k| textures.get(k)) {
                    let uv = Vec2::from(t.uv[0]) * w0 + Vec2::from(t.uv[1]) * w1 + Vec2::from(t.uv[2]) * w2;
                    let (tx, ty) = ((uv.x.rem_euclid(1.0) * tw as f32) as usize % tw, (uv.y.rem_euclid(1.0) * tw as f32) as usize % tw);
                    let o = (ty * tw + tx) * 4;
                    // Contour découpé dans la transparence de la texture.
                    if tex[o + 3] < 128 {
                        continue;
                    }
                    rgb = [tex[o] as f32, tex[o + 1] as f32, tex[o + 2] as f32];
                    if t.tint > 0 {
                        // Même recoloration que dans le shader, faite en lumière linéaire.
                        let lin = rgb.map(|c| (c / 255.0).powf(2.2));
                        let lum = 0.30 * lin[0] + 0.59 * lin[1] + 0.11 * lin[2];
                        let (gain, amount) = if t.tint >= 9 { (2.9, 0.50) } else if t.tint >= 6 { (3.7, 0.75) } else { (3.9, 0.80) };
                        let tint = kit_tint(t.tint);
                        rgb = std::array::from_fn(|c| {
                            let v = lin[c] + ((tint[c] * lum * gain).min(1.0) - lin[c]) * amount;
                            v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0
                        });
                    }
                }
                depth[y * N + x] = z;
                let light = 0.78 + 0.34 * (w0 * t.nz[0] + w1 * t.nz[1] + w2 * t.nz[2]).abs().min(1.0);
                let o = (y * N + x) * 4;
                for c in 0..3 {
                    big[o + c] = (rgb[c] * light).min(255.0);
                }
                big[o + 3] = 1.0;
            }
        }
    }
    let n = N / 2;
    let mut out = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let mut sum = [0f32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let o = ((y * 2 + dy) * N + x * 2 + dx) * 4;
                for c in 0..3 {
                    sum[c] += big[o + c] * big[o + 3];
                }
                sum[3] += big[o + 3];
            }
            let o = (y * n + x) * 4;
            if sum[3] > 0.0 {
                for c in 0..3 {
                    out[o + c] = (sum[c] / sum[3]) as u8;
                }
                out[o + 3] = (sum[3] * 63.75) as u8;
            }
        }
    }
    out
}

/// Icône d'un modèle. Armes : de profil, canon relevé vers la droite. Autres objets : de trois quarts.
fn icon(m: &ModelFile, tex: &[u8], file: usize) -> Vec<u8> {
    let view = if file < 8 {
        let angle: f32 = if file == 0 { 0.9 } else { 0.38 };
        let (sin, cos) = angle.sin_cos();
        // Lignes : droite, haut, vers l'observateur.
        Mat3::from_cols(Vec3::new(0.0, 0.0, -1.0), Vec3::new(-sin, cos, 0.0), Vec3::new(cos, sin, 0.0))
    } else {
        Mat3::from_rotation_x(0.32) * Mat3::from_rotation_y(-0.55)
    };
    let tris: Vec<IconTri> = m
        .indices
        .chunks_exact(3)
        .map(|t| {
            let v = [&m.verts[t[0] as usize], &m.verts[t[1] as usize], &m.verts[t[2] as usize]];
            IconTri { p: v.map(|v| view * Vec3::from(v.pos)), nz: v.map(|v| (view * Vec3::from(v.nrm)).z), uv: v.map(|v| v.uv), tex: Some(0), flat: [0.0; 3], tint: 0 }
        })
        .collect();
    raster(&tris, &[tex])
}

/// Icône d'une pièce de construction, dessinée à partir de la vraie pièce.
fn build_icon(mat: Material, slot: Slot, textures: &[&[u8]]) -> Vec<u8> {
    let piece = Piece::new(PieceKey::new(slot, 0, 0, 0), mat, 0);
    let mut verts = Vec::new();
    crate::mesh::piece_mesh(&mut verts, &piece, 0, &crate::mesh::PieceLook { tint: None, build: None, health: 1.0 });
    let view = Mat3::from_rotation_x(if slot == Slot::WallZ { 0.22 } else { 0.50 }) * Mat3::from_rotation_y(-0.62);
    let tris: Vec<IconTri> = verts
        .chunks_exact(3)
        .map(|t| {
            let textured = t[0].mat == crate::mesh::MAT_ASSET;
            let code = t[0].col[3];
            IconTri {
                p: std::array::from_fn(|k| view * Vec3::from(t[k].pos)),
                nz: std::array::from_fn(|k| (view * Vec3::from(t[k].nrm)).z),
                uv: std::array::from_fn(|k| [t[k].col[0], t[k].col[1]]),
                tex: textured.then_some((t[0].col[2] + 0.5) as usize),
                flat: std::array::from_fn(|c| t[0].col[c].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0),
                tint: if textured { (code * 0.5).floor() as u8 } else { 0 },
            }
        })
        .collect();
    raster(&tris, textures)
}

/// Décode tous les modèles (en parallèle) et prépare leurs tampons pour la carte graphique.
pub fn load() -> ModelMeshes {
    let files: Vec<&[u8]> = FILES.iter().copied().chain(KIT_FILES.iter().map(|k| k.0)).collect();
    let is_char = |i: usize| (PROP_COUNT..EXTRA_FIRST).contains(&i);
    let decoded: Vec<Option<(ModelFile, Vec<u8>, Vec<u8>)>> = std::thread::scope(|s| {
        let jobs: Vec<_> = files
            .iter()
            .enumerate()
            .map(|(i, bytes)| {
                s.spawn(move || {
                    let m = ModelFile::decode(bytes)?;
                    let tex = decode_png(&m.png, if is_char(i) { CHAR_TEX } else { PROP_TEX })?;
                    let icon = if i < FILES.len() && !is_char(i) { icon(&m, &tex, i) } else { Vec::new() };
                    Some((m, tex, icon))
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().ok().flatten()).collect()
    });
    let mut out = ModelMeshes::default();
    let mut info = Info { kit: Kit::default(), rigs: Vec::new(), centers: Vec::new() };
    for (i, d) in decoded.into_iter().enumerate() {
        let Some((m, tex, icon)) = d else {
            eprintln!("modèle {i} illisible");
            if i >= FILES.len() {
                continue;
            }
            if !is_char(i) {
                out.icons.push(Vec::new());
            }
            out.ranges.push((0, 0, 0, 0.0));
            if i < PROP_COUNT {
                info.centers.push(Vec3::ZERO);
            }
            continue;
        };
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for v in &m.verts {
            lo = lo.min(Vec3::from(v.pos));
            hi = hi.max(Vec3::from(v.pos));
        }
        if i >= FILES.len() {
            // Élément de construction : sa texture rejoint celles des objets.
            out.prop_tex.push(tex);
            let tris = m.indices.iter().map(|&k| &m.verts[k as usize]).map(|v| (Vec3::from(v.pos), Vec3::from(v.nrm), v.uv)).collect();
            info.kit.elements.push(Element { part: KIT_FILES[i - FILES.len()].1, tris, size: hi - lo, layer: out.prop_tex.len() as f32 - 1.0 });
            continue;
        }
        let layer = if is_char(i) {
            info.rigs.push(Rig::new(&m, hi.y));
            out.char_tex.push(tex);
            100.0 + out.char_tex.len() as f32 - 1.0
        } else {
            if i < PROP_COUNT {
                info.centers.push((lo + hi) * 0.5);
            }
            out.prop_tex.push(tex);
            out.icons.push(icon);
            out.prop_tex.len() as f32 - 1.0
        };
        out.ranges.push((out.indices.len() as u32, m.indices.len() as u32, out.verts.len() as i32, layer));
        out.indices.extend_from_slice(&m.indices);
        out.verts.extend(m.verts.iter().map(|v| ModelVertex { pos: v.pos, nrm: v.nrm, uv: v.uv, joints: v.joints, weights: v.weights }));
    }
    let _ = INFO.set(info);
    // Icônes des pièces de construction, dans les trois matériaux (il faut les éléments chargés).
    if kit().is_some() && out.icons.len() == ICON_BUILD {
        let textures: Vec<&[u8]> = out.prop_tex.iter().map(|t| t.as_slice()).collect();
        let icons: Vec<Vec<u8>> = std::thread::scope(|s| {
            let jobs: Vec<_> = Material::ALL
                .into_iter()
                .flat_map(|mat| [Slot::WallZ, Slot::Floor, Slot::Ramp, Slot::Cone].map(|slot| (mat, slot)))
                .map(|(mat, slot)| {
                    let textures = &textures;
                    s.spawn(move || build_icon(mat, slot, textures))
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap_or_default()).collect()
        });
        out.icons.extend(icons);
    }
    // Textures peintes répétées (sol, roche, mur, bois, feuillage), à la suite des modèles.
    let _ = TILE_LAYER.set(out.prop_tex.len());
    for bytes in TILE_FILES {
        out.prop_tex.push(decode_png(bytes, PROP_TEX).map(|px| detail_map(&px)).unwrap_or_else(|| vec![188; (PROP_TEX * PROP_TEX * 4) as usize]));
    }
    // Routes et chemins : quatre couches de distances, lues par le shader du terrain.
    out.prop_tex.extend(road_layers());
    // Carte de l'île : vingt-cinq dalles (1,6 m par point) ajoutées à la suite des icônes.
    let _ = MAP_LAYER.set(out.icons.len());
    out.icons.extend(map_tiles());
    out
}

/// Textures peintes à la main, libres de droits (CC0, voir `assets/tex/SOURCES.md`) : herbe,
/// terre, sable, roche fissurée, rochers, mur de pierre, bois, feuillage.
const TILE_FILES: [&[u8]; 8] = [
    include_bytes!("../assets/tex/0_grass_34.png"),
    include_bytes!("../assets/tex/1_dirt_9.png"),
    include_bytes!("../assets/tex/2_sand_8.png"),
    include_bytes!("../assets/tex/3_rock_02.png"),
    include_bytes!("../assets/tex/4_rock_01.png"),
    include_bytes!("../assets/tex/5_ruin_wall_02.png"),
    include_bytes!("../assets/tex/6_hp_wood.png"),
    include_bytes!("../assets/tex/7_grass_01b.png"),
];
static TILE_LAYER: OnceLock<usize> = OnceLock::new();

/// Première couche des textures répétées dans le tableau de textures des modèles.
pub fn tile_layer() -> usize {
    TILE_LAYER.get().copied().unwrap_or(0)
}

/// Routes de l'île, en quatre couches de 1024 m de côté (2 m par point, un point de garde au
/// bord). Rouge : distance au chemin de terre ; vert : distance à la route goudronnée ; bleu :
/// écart signé à l'axe de cette route. Les valeurs sont rangées de façon à être lues telles
/// quelles par la carte graphique (qui applique la courbe des images en couleurs).
fn road_layers() -> Vec<Vec<u8>> {
    let was = shared::terrain::is_island();
    shared::terrain::set_island(true);
    let n = PROP_TEX as usize;
    let enc = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0 + 0.5) as u8
    };
    let layers = (0..4usize)
        .map(|layer| {
            let (ox, oz) = ((layer % 2) as f32 * 1024.0, (layer / 2) as f32 * 1024.0);
            let mut px = Vec::with_capacity(n * n * 4);
            for j in 0..n {
                for i in 0..n {
                    let (x, z) = (ox + (i as f32 - 0.5) * 1024.0 / 510.0, oz + (j as f32 - 0.5) * 1024.0 / 510.0);
                    let (dirt, tar, signed) = shared::terrain::road_info(x, z);
                    // Quatrième valeur : distance à une piste de station-service (rangée telle quelle).
                    // Les allées sont plus étroites que les pistes et les chemins : leur distance est
                    // décalée pour qu'elles se dessinent avec les mêmes seuils (1,1 m et 1,3 m de demi-largeur).
                    let (slab, trail) = shared::terrain::walk_dist(x, z);
                    let apron = (shared::terrain::apron_dist(x, z).min(slab + 2.9) / 20.0).clamp(0.0, 1.0);
                    let dirt = dirt.min(trail + 2.8);
                    px.extend([enc(dirt / 20.0), enc(tar / 20.0), enc(0.5 + signed.clamp(-8.0, 8.0) / 16.0), (apron * 255.0 + 0.5) as u8]);
                }
            }
            px
        })
        .collect();
    shared::terrain::set_island(was);
    layers
}

/// Transforme une texture en « carte de détail » : chaque point divisé par la couleur
/// moyenne de l'image (0,5 = moyenne). Le shader la multiplie par la couleur de la matière :
/// le dessin peint est conservé, la teinte reste celle choisie par le jeu.
fn detail_map(px: &[u8]) -> Vec<u8> {
    let lin = |v: u8| (v as f32 / 255.0).powf(2.2);
    let n = (px.len() / 4).max(1) as f32;
    let mut avg = [0.0f32; 3];
    for p in px.chunks(4) {
        for k in 0..3 {
            avg[k] += lin(p[k]) / n;
        }
    }
    let mut out: Vec<u8> = px
        .chunks(4)
        .flat_map(|p| {
            // Moitié variation de clarté, moitié variation de teinte : assez pour garder le
            // dessin, pas assez pour faire virer la couleur de la matière.
            let lum = |q: &[u8]| 0.30 * lin(q[0]) + 0.59 * lin(q[1]) + 0.11 * lin(q[2]);
            let grey = lum(p) / (0.30 * avg[0] + 0.59 * avg[1] + 0.11 * avg[2]).max(1e-4);
            let c = |k: usize| (((lin(p[k]) / avg[k].max(1e-4)) * 0.45 + grey * 0.55) * 0.5).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0;
            let c = |k: usize| c(k) as u8;
            [c(0), c(1), c(2), 255]
        })
        .collect();
    seamless(&mut out);
    out
}

/// Rend une texture carrée répétable sans raccord : près de chaque bord, on fond l'image
/// avec elle-même décalée d'une demi-largeur (dont le milieu, lui, est continu d'un bord à
/// l'autre). Un axe après l'autre ; le contraste perdu par le mélange est rétabli.
fn seamless(px: &mut [u8]) {
    let n = ((px.len() / 4) as f32).sqrt() as usize;
    if n < 8 || n * n * 4 != px.len() {
        return;
    }
    let mean: Vec<f32> = (0..3).map(|k| px.chunks(4).map(|p| p[k] as f32).sum::<f32>() / (n * n) as f32).collect();
    for axis in 0..2 {
        let src = px.to_vec();
        for y in 0..n {
            for x in 0..n {
                let t = if axis == 0 { x } else { y };
                // 0 au bord, 1 dès le quart de l'image.
                let e = (t.min(n - 1 - t) as f32 / (n as f32 * 0.25)).clamp(0.0, 1.0);
                let w = e * e * (3.0 - 2.0 * e);
                let (sx, sy) = if axis == 0 { ((x + n / 2) % n, y) } else { (x, (y + n / 2) % n) };
                let norm = (w * w + (1.0 - w) * (1.0 - w)).sqrt();
                for k in 0..3 {
                    let (a, b) = (src[(y * n + x) * 4 + k] as f32 - mean[k], src[(sy * n + sx) * 4 + k] as f32 - mean[k]);
                    px[(y * n + x) * 4 + k] = (mean[k] + (a * w + b * (1.0 - w)) / norm).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// Dalles de la carte par côté, et texels utiles par dalle (un texel de garde de chaque côté).
pub const MAP_TILES: usize = 5;
pub const MAP_INNER: usize = ICON_TEX as usize - 2;
static MAP_LAYER: OnceLock<usize> = OnceLock::new();

/// Première couche d'image de la carte de l'île.
pub fn map_layer() -> usize {
    MAP_LAYER.get().copied().unwrap_or(0)
}

/// Dessine la carte de l'île vue de dessus : mer plus claire près des côtes, plages, herbe
/// ombrée par le relief, forêts, chemins, rues, arbres, rochers et toits des bâtiments.
fn map_tiles() -> Vec<Vec<u8>> {
    use shared::terrain::{ground, is_island, set_island, street_dist, Kind, ISLAND_SIZE, PLACES};
    // La carte se calcule sur l'île, quel que soit le mode de jeu en cours.
    let was = is_island();
    set_island(true);
    let n = MAP_TILES * MAP_INNER;
    let mpt = ISLAND_SIZE / n as f32;
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let rows: Vec<Vec<[f32; 3]>> = std::thread::scope(|sc| {
        let jobs: Vec<_> = (0..8usize)
            .map(|part| {
                sc.spawn(move || {
                    let mut out = Vec::new();
                    for j in (part * n / 8)..((part + 1) * n / 8) {
                        for i in 0..n {
                            let (x, z) = ((i as f32 + 0.5) * mpt, (j as f32 + 0.5) * mpt);
                            let h = ground(x, z);
                            let c = if h <= 0.0 {
                                mix([0.36, 0.72, 0.90], [0.10, 0.38, 0.70], (-h / 6.0).clamp(0.0, 1.0))
                            } else if h < 1.5 {
                                [0.92, 0.86, 0.62]
                            } else {
                                let mut g = mix([0.40, 0.70, 0.28], [0.66, 0.82, 0.40], (h / 48.0).clamp(0.0, 1.0));
                                for p in &PLACES {
                                    let d = ((x - p.x).powi(2) + (z - p.z).powi(2)).sqrt();
                                    let t = (1.0 - (d - p.r * 0.85) / 26.0).clamp(0.0, 1.0);
                                    match p.kind {
                                        Kind::Forest => g = mix(g, [0.22, 0.50, 0.22], t * 0.8),
                                        Kind::Swamp => g = mix(g, [0.34, 0.46, 0.26], t * 0.8),
                                        Kind::Farm => g = mix(g, [0.78, 0.74, 0.36], t * 0.7),
                                        _ => {}
                                    }
                                }
                                // Sommets enneigés.
                                g = mix(g, [0.95, 0.96, 0.98], ((h - 70.0) / 14.0).clamp(0.0, 1.0));
                                // Relief : éclairé du nord-ouest.
                                let slope = (ground(x - 3.0, z) - ground(x + 3.0, z)) + (ground(x, z - 3.0) - ground(x, z + 3.0));
                                let k = 1.0 + (slope * 0.07).clamp(-0.28, 0.24);
                                g = [g[0] * k, g[1] * k, g[2] * k];
                                let (sa, sb) = street_dist(x, z);
                                let sd = sa.min(sb);
                                if sd < 4.0 {
                                    g = [0.40, 0.41, 0.45];
                                } else if sd < 6.0 {
                                    g = [0.82, 0.81, 0.77];
                                } else if h > 0.2 {
                                    let (dirt, tar, _) = shared::terrain::road_info(x, z);
                                    if tar < 3.8 {
                                        g = [0.46, 0.47, 0.50];
                                    } else if dirt < 4.2 || tar < 5.0 {
                                        g = [0.82, 0.70, 0.46];
                                    }
                                }
                                g
                            };
                            out.push(c);
                        }
                    }
                    out
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap_or_default()).collect()
    });
    let mut img: Vec<[f32; 3]> = rows.into_iter().flatten().collect();
    img.resize(n * n, [0.1, 0.38, 0.7]);
    let mut dot = |x: f32, z: f32, r: f32, c: [f32; 3], a: f32| {
        let (ci, cj, rr) = (x / mpt, z / mpt, (r / mpt).max(0.6));
        for j in (cj - rr).floor() as i32..=(cj + rr).ceil() as i32 {
            for i in (ci - rr).floor() as i32..=(ci + rr).ceil() as i32 {
                if i >= 0 && j >= 0 && (i as usize) < n && (j as usize) < n && ((i as f32 + 0.5 - ci).powi(2) + (j as f32 + 0.5 - cj).powi(2)).sqrt() <= rr {
                    let p = &mut img[j as usize * n + i as usize];
                    *p = mix(*p, c, a);
                }
            }
        }
    };
    // Arbres et rochers.
    for p in shared::props::props() {
        use shared::props::PropKind::*;
        match p.kind {
            Pine => dot(p.pos.x, p.pos.z, 2.6 * p.size, [0.14, 0.40, 0.20], 0.85),
            Oak => dot(p.pos.x, p.pos.z, 3.2 * p.size, [0.24, 0.52, 0.18], 0.85),
            Birch => dot(p.pos.x, p.pos.z, 2.2 * p.size, [0.50, 0.68, 0.24], 0.8),
            Palm => dot(p.pos.x, p.pos.z, 2.4 * p.size, [0.30, 0.62, 0.26], 0.85),
            DeadTree => dot(p.pos.x, p.pos.z, 1.4 * p.size, [0.44, 0.42, 0.38], 0.8),
            Spire => dot(p.pos.x, p.pos.z, 2.6 * p.size, [0.50, 0.50, 0.52], 0.95),
            Boulder => dot(p.pos.x, p.pos.z, 2.4, [0.56, 0.56, 0.56], 0.9),
            Tent => dot(p.pos.x, p.pos.z, 2.2, [0.86, 0.58, 0.30], 0.95),
            Hay => dot(p.pos.x, p.pos.z, 1.3, [0.88, 0.76, 0.36], 0.9),
            Wall => dot(p.pos.x, p.pos.z, 1.7, [0.60, 0.59, 0.56], 0.85),
            Boat => dot(p.pos.x, p.pos.z, 1.6, [0.70, 0.52, 0.34], 0.95),
            Well => dot(p.pos.x, p.pos.z, 1.6, [0.66, 0.30, 0.24], 0.95),
            Dock => {
                let (a, b) = p.body().unwrap_or((p.pos, p.pos));
                for k in 0..5 {
                    let q = a.lerp(b, k as f32 / 4.0);
                    dot(q.x, q.z, 1.3, [0.66, 0.50, 0.32], 1.0);
                }
            }
            Sailboat => dot(p.pos.x, p.pos.z, 2.2, [0.96, 0.95, 0.90], 1.0),
            Pool => dot(p.pos.x, p.pos.z, 2.6, [0.24, 0.72, 0.92], 1.0),
            Steeple => dot(p.pos.x, p.pos.z, 2.2, [0.30, 0.32, 0.40], 1.0),
            GasStation => dot(p.pos.x, p.pos.z, 5.5, [0.92, 0.30, 0.26], 1.0),
            CoolingTower => dot(p.pos.x, p.pos.z, 9.0, [0.86, 0.85, 0.82], 1.0),
            Solar => dot(p.pos.x, p.pos.z, 2.2, [0.12, 0.20, 0.42], 1.0),
            Turbine => dot(p.pos.x, p.pos.z, 2.0, [0.97, 0.97, 0.97], 1.0),
            Bridge => {
                let (c, len) = (p.pos, p.size);
                let axis = if p.turn % 2 == 1 { glam::Vec3::X } else { glam::Vec3::Z };
                for k in -4..=4 {
                    let q = c + axis * len * k as f32 / 4.0;
                    dot(q.x, q.z, 4.4, [0.74, 0.72, 0.68], 1.0);
                }
            }
            _ => {}
        }
    }
    // Bâtiments : le toit, cerné de sombre.
    for b in shared::world::island_buildings() {
        let cell = shared::consts::CELL;
        let (x0, z0, x1, z1) = (b.x as f32 * cell, b.z as f32 * cell, (b.x + b.w) as f32 * cell, (b.z + b.d) as f32 * cell);
        let roof = crate::scenery::roof_color(b.style);
        let (i0, j0, i1, j1) = ((x0 / mpt) as i32 - 1, (z0 / mpt) as i32 - 1, (x1 / mpt) as i32 + 1, (z1 / mpt) as i32 + 1);
        for j in j0..=j1 {
            for i in i0..=i1 {
                if i >= 0 && j >= 0 && (i as usize) < n && (j as usize) < n {
                    let edge = i == i0 || j == j0 || i == i1 || j == j1;
                    img[j as usize * n + i as usize] = if edge { [0.12, 0.13, 0.16] } else { [roof[0] * 1.5 + 0.12, roof[1] * 1.5 + 0.12, roof[2] * 1.5 + 0.12] };
                }
            }
        }
    }
    set_island(was);
    // Découpe en dalles, chacune avec un texel de garde emprunté à ses voisines.
    let size = ICON_TEX as usize;
    let mut tiles = Vec::new();
    for ty in 0..MAP_TILES {
        for tx in 0..MAP_TILES {
            let mut px = vec![0u8; size * size * 4];
            for j in 0..size {
                for i in 0..size {
                    let gi = (tx * MAP_INNER + i).saturating_sub(1).min(n - 1);
                    let gj = (ty * MAP_INNER + j).saturating_sub(1).min(n - 1);
                    let c = img[gj * n + gi];
                    let o = (j * size + i) * 4;
                    for k in 0..3 {
                        px[o + k] = (c[k].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
                    }
                    px[o + 3] = 255;
                }
            }
            tiles.push(px);
        }
    }
    tiles
}
