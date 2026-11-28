//! Convertit les modèles GLB d'origine (très lourds) en fichiers légers pour le jeu :
//! maillage simplifié, texture de couleur réduite, squelette et animations.
//!
//! Usage : cargo run --release -p assetc -- <dossier des .glb> <client/assets> [dossier d'aperçus]

use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use shared::model::{Clip, Joint, Key, MVert, ModelFile};
use std::collections::HashMap;
use std::path::Path;

struct Prop {
    /// Fragment du nom du fichier d'origine.
    src: &'static str,
    out: &'static str,
    tris: usize,
    tex: u32,
    /// Axes du jeu (objet tenu : +Z vers l'avant, +Y vers le haut) pour les axes X, Y, Z du modèle.
    axes: [[f32; 3]; 3],
    /// Longueur réelle, en mètres, du plus grand côté.
    length: f32,
    /// Point du modèle d'origine placé dans la main.
    grip: [f32; 3],
}

/// Canon vers -X dans le modèle, vers +Z dans le jeu.
const BACK: [[f32; 3]; 3] = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
const ID: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

include!("props.rs");

/// Éléments de construction : (fragment du nom du fichier, nom de sortie, bloc texturé ?).
/// Ils sont centrés, ramenés à une longueur de 1 et tournés pour que leur plus grand
/// côté suive X et leur plus petit Z. Les éléments plats (briques, tôles, planches)
/// deviennent un simple bloc dont les six faces portent une vue de l'objet d'origine ;
/// les branches rondes gardent un maillage simplifié.
const BUILD: &[(&str, &str, bool)] = &[
    ("a197493f", "m0", true), ("0d7e8abf", "m1", true), ("51a1e0ad", "m2", true), ("1b780cc5", "m3", true), ("9940723d", "m4", true),
    ("2591dc6e", "m5", true), ("ca140490", "m6", true), ("cbc729d7", "m7", true), ("09a37484", "m8", true),
    ("Stacked_Red_Bricks", "b0", true), ("Weathered_Red_Brick_20261124_texture-3", "b1", true), ("Cracked_Red_Brick_20261124_texture-2", "b2", true),
    ("Weathered_Brick_", "b3", true), ("Scarlet_Fragment", "b4", true), ("Weathered_Red_Brick_20261124_texture-2", "b5", true),
    ("Cracked_Red_Brick_20261124_texture.", "b6", true), ("Weathered_Red_Brick_20261124_texture.", "b7", true),
    ("Splintered_Timber_20261124_texture-2", "w0", true), ("Emberwood_Spear", "w1", false), ("Weathered_Timber_Beam", "w2", true), ("Timber_Sentinel", "w3", false),
    ("Carved_Wooden_Beam", "w4", false), ("Notched_Timber_Plank", "w5", true), ("Weathered_Wooden_Plank_20261124_texture-2", "w6", true),
    ("Weathered_Wooden_Plank_20261124_texture.", "w7", true), ("Sproutstaff", "w8", false), ("Coiled_Rope", "w9", true), ("Splintered_Timber_20261124_texture.", "w10", true),
    ("Golden_Branch", "w11", false), ("Carved_Wooden_Staff_20261124_texture-2", "w12", false), ("Carved_Ember_Branch", "w13", false),
    ("Carved_Wooden_Staff_20261124_texture.", "w14", false), ("Carved_Timber_Limb", "w15", false), ("Carved_Timber_Flame", "w16", false), ("Golden_Driftwood", "w17", false),
    // Les mêmes branches en blocs texturés, pour les fines branches serrées des murs.
    ("Carved_Wooden_Staff_20261124_texture-2", "s0", true), ("Carved_Ember_Branch", "s1", true), ("Carved_Wooden_Staff_20261124_texture.", "s2", true),
    ("Carved_Timber_Flame", "s3", true), ("Timber_Sentinel", "s4", true), ("Carved_Wooden_Beam", "s5", true), ("Golden_Driftwood", "s6", true), ("Carved_Timber_Limb", "s7", true),
];

const CHARS: [(&str, &str); 5] = [
    ("Skyfox_Maverick", "char0"),
    ("Urban_Trailblazer", "char1"),
    ("Orange_Vanguard", "char2"),
    ("Violet_Velocity", "char3"),
    ("Trailblazer_Maya", "char4"),
];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage : assetc <dossier des .glb> <dossier de sortie> [dossier d'aperçus]");
        std::process::exit(2);
    }
    let (src, out, preview) = (Path::new(&args[1]), Path::new(&args[2]), args.get(3).map(Path::new));
    let only = std::env::var("ONLY").ok();
    let files: Vec<_> = std::fs::read_dir(src).expect("dossier source").flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "glb")).collect();
    let find = |key: &str| files.iter().find(|p| p.file_name().unwrap().to_string_lossy().contains(key));
    // ALL=1 : aperçu de tous les fichiers du dossier, sans les orienter (pour les identifier).
    if std::env::var_os("ALL").is_some() {
        for path in &files {
            let name: &'static str = Box::leak(path.file_stem().unwrap().to_string_lossy().chars().take(8).collect::<String>().into_boxed_str());
            let p = Prop { src: name, out: name, tris: 6000, tex: 512, axes: ID, length: 1.0, grip: [0.0; 3] };
            let m = convert_prop(path, &p);
            finish(&m, name, out, preview);
        }
        return;
    }
    for p in PROPS {
        if only.as_ref().is_some_and(|o| !p.out.contains(o.as_str())) {
            continue;
        }
        let Some(path) = find(p.src) else {
            eprintln!("introuvable : {}", p.src);
            continue;
        };
        let m = convert_prop(path, p);
        finish(&m, p.out, out, preview);
    }
    for (key, name, baked) in BUILD {
        if only.as_ref().is_some_and(|o| !name.starts_with(o.as_str())) {
            continue;
        }
        let Some(path) = find(key) else {
            eprintln!("introuvable : {key}");
            continue;
        };
        let m = convert_element(path, name, *baked);
        finish(&m, name, out, preview);
    }
    for (key, name) in CHARS {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        let Some(path) = find(key) else {
            eprintln!("introuvable : {key}");
            continue;
        };
        let m = convert_char(path);
        finish(&m, name, out, preview);
    }
}

fn finish(m: &ModelFile, name: &str, out: &Path, preview: Option<&Path>) {
    let bytes = m.encode();
    std::fs::write(out.join(format!("{name}.bfm")), &bytes).expect("écriture");
    println!("{name:10} {:6} sommets {:6} triangles, texture {}² ({} Ko), fichier {} Ko", m.verts.len(), m.indices.len() / 3, m.tex_size, m.png.len() / 1024, bytes.len() / 1024);
    if let Some(dir) = preview {
        let tex = image::load_from_memory(&m.png).unwrap().to_rgba8();
        for (view, file) in [(0, "face"), (1, "cote"), (2, "dessus")] {
            render_preview(m, &tex, view).save(dir.join(format!("{name}_{file}.png"))).unwrap();
        }
    }
}

struct Raw {
    pos: Vec<Vec3>,
    nrm: Vec<Vec3>,
    uv: Vec<Vec2>,
    joints: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

fn load(path: &Path) -> (gltf::Document, Vec<gltf::buffer::Data>, Vec<gltf::image::Data>, Raw) {
    let (doc, buffers, images) = gltf::import(path).expect("lecture du GLB");
    let mesh = doc.meshes().next().expect("maillage");
    let prim = mesh.primitives().next().expect("primitive");
    let r = prim.reader(|b| Some(&buffers[b.index()]));
    let pos: Vec<Vec3> = r.read_positions().expect("positions").map(Vec3::from).collect();
    let nrm: Vec<Vec3> = r.read_normals().map(|n| n.map(Vec3::from).collect()).unwrap_or_else(|| vec![Vec3::Y; pos.len()]);
    let uv: Vec<Vec2> = r.read_tex_coords(0).map(|t| t.into_f32().map(Vec2::from).collect()).unwrap_or_else(|| vec![Vec2::ZERO; pos.len()]);
    let joints = r.read_joints(0).map(|j| j.into_u16().collect()).unwrap_or_default();
    let weights = r.read_weights(0).map(|w| w.into_f32().collect()).unwrap_or_default();
    let indices: Vec<u32> = r.read_indices().map(|i| i.into_u32().collect()).unwrap_or_else(|| (0..pos.len() as u32).collect());
    drop(r);
    (doc.clone(), buffers, images, Raw { pos, nrm, uv, joints, weights, indices })
}

/// Texture de couleur du premier matériau, réduite à `size`² et encodée en PNG.
fn base_color(doc: &gltf::Document, images: &[gltf::image::Data], size: u32) -> Vec<u8> {
    let mat = doc.materials().next().expect("matériau");
    let tex = mat.pbr_metallic_roughness().base_color_texture().expect("texture de couleur");
    let img = &images[tex.texture().source().index()];
    use gltf::image::Format as F;
    let rgba: Vec<u8> = match img.format {
        F::R8G8B8 => img.pixels.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        F::R8G8B8A8 => img.pixels.chunks(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        other => panic!("format de texture non géré : {other:?}"),
    };
    let full = image::RgbaImage::from_raw(img.width, img.height, rgba).unwrap();
    let small = image::imageops::resize(&full, size, size, image::imageops::FilterType::Lanczos3);
    use image::ImageEncoder;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(&mut png, image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Adaptive)
        .write_image(&small, size, size, image::ExtendedColorType::Rgba8)
        .unwrap();
    png
}

/// Ne garde que les sommets utilisés, dans l'ordre de leur première utilisation.
fn compact(raw: &Raw, indices: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let mut map: HashMap<u32, u32> = HashMap::new();
    let mut used = Vec::new();
    let out = indices
        .iter()
        .map(|&i| {
            *map.entry(i).or_insert_with(|| {
                used.push(i);
                used.len() as u32 - 1
            })
        })
        .collect();
    let _ = raw;
    (used, out)
}

fn convert_prop(path: &Path, p: &Prop) -> ModelFile {
    let (doc, _buffers, images, raw) = load(path);
    let flat: Vec<f32> = raw.pos.iter().flat_map(|v| v.to_array()).collect();
    let adapter = meshopt::VertexDataAdapter::new(bytemuck::cast_slice(&flat), 12, 0).unwrap();
    let target = p.tris * 3;
    let mut err = 0.0f32;
    let mut idx = meshopt::simplify(&raw.indices, &adapter, target, 0.05, meshopt::SimplifyOptions::None, Some(&mut err));
    let mut how = "précise";
    if idx.len() > target * 3 / 2 {
        // Les coutures de texture bloquent la simplification précise : on passe à la
        // variante qui fusionne les sommets par cases.
        idx = meshopt::simplify_sloppy(&raw.indices, &adapter, target, 0.05, Some(&mut err));
        how = "par cases";
    }
    println!("  {} : {} -> {} triangles (simplification {how}, erreur {:.4})", p.out, raw.indices.len() / 3, idx.len() / 3, err);
    let (used, indices) = compact(&raw, &idx);

    // Passage dans le repère du jeu : rotation, mise à l'échelle, origine dans la main.
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for v in &raw.pos {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    let scale = p.length / (hi - lo).max_element();
    let rot = Mat3::from_cols(Vec3::from(p.axes[0]), Vec3::from(p.axes[1]), Vec3::from(p.axes[2]));
    assert!((rot.determinant() - 1.0).abs() < 1e-3, "{} : les axes doivent former une rotation", p.out);
    let grip = Vec3::from(p.grip);
    let verts = used
        .iter()
        .map(|&i| {
            let i = i as usize;
            MVert { pos: (rot * ((raw.pos[i] - grip) * scale)).to_array(), nrm: (rot * raw.nrm[i]).normalize_or_zero().to_array(), uv: raw.uv[i].to_array(), joints: [0; 4], weights: [255, 0, 0, 0] }
        })
        .collect();
    ModelFile { verts, indices, tex_size: p.tex, png: base_color(&doc, &images, p.tex), joints: Vec::new(), clips: Vec::new() }
}

/// Simplifie un maillage jusqu'à `tris` triangles ; renvoie ses indices.
fn simplify(raw: &Raw, tris: usize, name: &str) -> Vec<u32> {
    let flat: Vec<f32> = raw.pos.iter().flat_map(|v| v.to_array()).collect();
    let adapter = meshopt::VertexDataAdapter::new(bytemuck::cast_slice(&flat), 12, 0).unwrap();
    let target = tris * 3;
    let mut err = 0.0f32;
    let mut idx = meshopt::simplify(&raw.indices, &adapter, target, 0.5, meshopt::SimplifyOptions::None, Some(&mut err));
    // La variante « par cases » détruit les coutures de texture : elle n'est pas utilisée ici.
    println!("  {name} : {} -> {} triangles (erreur {:.4})", raw.indices.len() / 3, idx.len() / 3, err);
    let _ = &mut idx;
    idx
}

/// Vecteurs propres d'une matrice symétrique 3×3 (rotations de Jacobi), en colonnes.
fn eigenvectors(mut a: glam::DMat3) -> glam::DMat3 {
    let mut v = glam::DMat3::IDENTITY;
    for _ in 0..40 {
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            let apq = a.col(q)[p];
            if apq.abs() < 1e-14 {
                continue;
            }
            let theta = (a.col(q)[q] - a.col(p)[p]) / (2.0 * apq);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let sn = t * c;
            let mut j = glam::DMat3::IDENTITY;
            j.col_mut(p)[p] = c;
            j.col_mut(q)[q] = c;
            j.col_mut(q)[p] = sn;
            j.col_mut(p)[q] = -sn;
            a = j.transpose() * a * j;
            v *= j;
        }
    }
    v
}

fn bounds(pos: &[Vec3], rot: Mat3) -> (Vec3, Vec3) {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in pos {
        let q = rot * *p;
        lo = lo.min(q);
        hi = hi.max(q);
    }
    (lo, hi)
}

/// Rotation qui couche l'objet dans sa boîte la plus serrée, plus grand côté sur X,
/// plus petit sur Z ; renvoie aussi le centre et la taille de cette boîte.
fn tight_frame(pos: &[Vec3]) -> (Mat3, Vec3, Vec3) {
    let mean = pos.iter().copied().sum::<Vec3>() / pos.len() as f32;
    let mut cov = glam::DMat3::ZERO;
    for p in pos {
        let d = (*p - mean).as_dvec3();
        cov += glam::DMat3::from_cols(d * d.x, d * d.y, d * d.z);
    }
    let pca = eigenvectors(cov).transpose().as_mat3();
    let pca = if pca.determinant() < 0.0 { Mat3::from_cols(pca.x_axis, pca.y_axis, -pca.z_axis) } else { pca };
    let vol = |r: Mat3| {
        let (lo, hi) = bounds(pos, r);
        let s = hi - lo;
        s.x * s.y * s.z
    };
    // Les axes d'origine sont gardés sauf si la boîte orientée est nettement plus serrée.
    let base = if vol(pca) < 0.8 * vol(Mat3::IDENTITY) { pca } else { Mat3::IDENTITY };
    let (lo, hi) = bounds(pos, base);
    let size = hi - lo;
    let mut order = [0usize, 1, 2];
    order.sort_by(|a, b| size[*b].total_cmp(&size[*a]));
    let mut perm = Mat3::ZERO;
    for (to, &from) in order.iter().enumerate() {
        let mut col = Vec3::ZERO;
        col[to] = 1.0;
        *perm.col_mut(from) = col;
    }
    if perm.determinant() < 0.0 {
        let c = *perm.col_mut(order[2]);
        *perm.col_mut(order[2]) = -c;
    }
    let rot = perm * base;
    let (lo, hi) = bounds(pos, rot);
    (rot, (lo + hi) * 0.5, hi - lo)
}

fn convert_element(path: &Path, name: &str, baked: bool) -> ModelFile {
    let (doc, _buffers, images, mut raw) = load(path);
    let (rot, mid, size) = tight_frame(&raw.pos);
    let scale = 1.0 / size.x;
    for p in &mut raw.pos {
        *p = (rot * *p - mid) * scale;
    }
    for n in &mut raw.nrm {
        *n = (rot * *n).normalize_or_zero();
    }
    let half = size * scale * 0.5;
    if baked {
        return bake_box(&doc, &images, &raw, half, name);
    }
    let idx = simplify(&raw, 110, name);
    let (used, indices) = compact(&raw, &idx);
    let verts = used
        .iter()
        .map(|&i| {
            let i = i as usize;
            MVert { pos: raw.pos[i].to_array(), nrm: raw.nrm[i].to_array(), uv: raw.uv[i].to_array(), joints: [0; 4], weights: [255, 0, 0, 0] }
        })
        .collect();
    ModelFile { verts, indices, tex_size: 512, png: base_color(&doc, &images, 512), joints: Vec::new(), clips: Vec::new() }
}

/// Texture de couleur d'origine, en pleine résolution.
fn source_texture(doc: &gltf::Document, images: &[gltf::image::Data]) -> image::RgbaImage {
    let mat = doc.materials().next().expect("matériau");
    let tex = mat.pbr_metallic_roughness().base_color_texture().expect("texture de couleur");
    let img = &images[tex.texture().source().index()];
    use gltf::image::Format as F;
    let rgba: Vec<u8> = match img.format {
        F::R8G8B8 => img.pixels.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        F::R8G8B8A8 => img.pixels.chunks(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        other => panic!("format de texture non géré : {other:?}"),
    };
    image::RgbaImage::from_raw(img.width, img.height, rgba).unwrap()
}

/// Remplace l'objet par un bloc de 12 triangles. Chacune des six faces porte une vue
/// de l'objet d'origine, dessinée ici ; le contour est gardé en transparence.
fn bake_box(doc: &gltf::Document, images: &[gltf::image::Data], raw: &Raw, half: Vec3, name: &str) -> ModelFile {
    const N: usize = 512;
    const SS: usize = 2;
    let tex = source_texture(doc, images);
    // (normale, droite, haut, x, y, largeur, hauteur) de chaque face dans la texture.
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    let faces: [(Vec3, Vec3, Vec3, usize, usize, usize, usize); 6] =
        [(z, x, y, 0, 0, 512, 192), (-z, -x, y, 0, 192, 512, 192), (y, x, -z, 0, 384, 512, 64), (-y, x, z, 0, 448, 384, 64), (x, -z, y, 384, 448, 64, 64), (-x, z, y, 448, 448, 64, 64)];
    let mut atlas = vec![[0f32; 4]; N * N];
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    let (tw, th) = (tex.width() as f32, tex.height() as f32);
    for (n, r, u, tx, ty, w, h) in faces {
        let (bw, bh) = (w * SS, h * SS);
        let (hr, hu) = (half.dot(r.abs()), half.dot(u.abs()));
        let mut color = vec![[0f32; 3]; bw * bh];
        let mut depth = vec![f32::MIN; bw * bh];
        for tri in raw.indices.chunks_exact(3) {
            let i = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            let s: [(f32, f32); 3] = std::array::from_fn(|k| {
                let p = raw.pos[i[k]];
                ((p.dot(r) + hr) / (2.0 * hr) * bw as f32, (hu - p.dot(u)) / (2.0 * hu) * bh as f32)
            });
            let area = (s[1].0 - s[0].0) * (s[2].1 - s[0].1) - (s[2].0 - s[0].0) * (s[1].1 - s[0].1);
            if area.abs() < 1e-9 {
                continue;
            }
            let x0 = s.iter().map(|s| s.0).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
            let x1 = (s.iter().map(|s| s.0).fold(f32::MIN, f32::max).ceil() as usize).min(bw - 1);
            let y0 = s.iter().map(|s| s.1).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
            let y1 = (s.iter().map(|s| s.1).fold(f32::MIN, f32::max).ceil() as usize).min(bh - 1);
            for py in y0..=y1 {
                for px in x0..=x1 {
                    let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                    let w0 = ((s[1].0 - fx) * (s[2].1 - fy) - (s[2].0 - fx) * (s[1].1 - fy)) / area;
                    let w1 = ((s[2].0 - fx) * (s[0].1 - fy) - (s[0].0 - fx) * (s[2].1 - fy)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let d = (raw.pos[i[0]] * w0 + raw.pos[i[1]] * w1 + raw.pos[i[2]] * w2).dot(n);
                    let o = py * bw + px;
                    if d <= depth[o] {
                        continue;
                    }
                    depth[o] = d;
                    let uv = raw.uv[i[0]] * w0 + raw.uv[i[1]] * w1 + raw.uv[i[2]] * w2;
                    let t = tex.get_pixel((uv.x.rem_euclid(1.0) * tw).min(tw - 1.0) as u32, (uv.y.rem_euclid(1.0) * th).min(th - 1.0) as u32);
                    color[o] = [t[0] as f32, t[1] as f32, t[2] as f32];
                }
            }
        }
        // Réduction : moyenne des points couverts, la couverture devient la transparence.
        for py in 0..h {
            for px in 0..w {
                let mut sum = [0f32; 4];
                for dy in 0..SS {
                    for dx in 0..SS {
                        let o = (py * SS + dy) * bw + px * SS + dx;
                        if depth[o] > f32::MIN {
                            for c in 0..3 {
                                sum[c] += color[o][c];
                            }
                            sum[3] += 1.0;
                        }
                    }
                }
                if sum[3] > 0.0 {
                    atlas[(ty + py) * N + tx + px] = [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3], sum[3] / (SS * SS) as f32];
                }
            }
        }
        // Face du bloc, vue de l'extérieur dans le sens antihoraire.
        let base = verts.len() as u32;
        let hn = half.dot(n.abs());
        let inset = 1.5 / N as f32;
        for (a, b) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = n * hn + r * (a * hr) + u * (b * hu);
            let uu = (tx as f32 + (a * 0.5 + 0.5) * w as f32) / N as f32;
            let vv = (ty as f32 + (0.5 - b * 0.5) * h as f32) / N as f32;
            let uv = [uu.clamp(tx as f32 / N as f32 + inset, (tx + w) as f32 / N as f32 - inset), vv.clamp(ty as f32 / N as f32 + inset, (ty + h) as f32 / N as f32 - inset)];
            verts.push(MVert { pos: p.to_array(), nrm: n.to_array(), uv, joints: [0; 4], weights: [255, 0, 0, 0] });
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    // Les points transparents prennent la couleur de leurs voisins : pas de liseré sombre.
    let mut filled: Vec<bool> = atlas.iter().map(|p| p[3] > 0.0).collect();
    for _ in 0..8 {
        let (prev, was) = (atlas.clone(), filled.clone());
        for py in 0..N {
            for px in 0..N {
                let o = py * N + px;
                if was[o] {
                    continue;
                }
                let mut sum = [0f32; 4];
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (qx, qy) = (px as i32 + dx, py as i32 + dy);
                    if qx < 0 || qy < 0 || qx >= N as i32 || qy >= N as i32 {
                        continue;
                    }
                    let q = qy as usize * N + qx as usize;
                    if was[q] {
                        for c in 0..3 {
                            sum[c] += prev[q][c];
                        }
                        sum[3] += 1.0;
                    }
                }
                if sum[3] > 0.0 {
                    atlas[o] = [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3], 0.0];
                    filled[o] = true;
                }
            }
        }
    }
    let bytes: Vec<u8> = atlas.iter().flat_map(|p| [p[0] as u8, p[1] as u8, p[2] as u8, (p[3] * 255.0) as u8]).collect();
    use image::ImageEncoder;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(&mut png, image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Adaptive)
        .write_image(&bytes, N as u32, N as u32, image::ExtendedColorType::Rgba8)
        .unwrap();
    println!("  {name} : bloc texturé, taille 1 × {:.2} × {:.2}", half.y * 2.0, half.z * 2.0);
    ModelFile { verts, indices, tex_size: N as u32, png, joints: Vec::new(), clips: Vec::new() }
}

fn convert_char(path: &Path) -> ModelFile {
    let (doc, buffers, images, raw) = load(path);
    let skin = doc.skins().next().expect("squelette");
    let nodes: Vec<gltf::Node> = doc.nodes().collect();
    let mut parent_of: HashMap<usize, usize> = HashMap::new();
    for n in &nodes {
        for c in n.children() {
            parent_of.insert(c.index(), n.index());
        }
    }
    let joint_nodes: Vec<usize> = skin.joints().map(|j| j.index()).collect();
    let inv: Vec<Mat4> = skin.reader(|b| Some(&buffers[b.index()])).read_inverse_bind_matrices().map(|m| m.map(|a| Mat4::from_cols_array_2d(&a)).collect()).unwrap_or_else(|| vec![Mat4::IDENTITY; joint_nodes.len()]);
    let slot_of: HashMap<usize, usize> = joint_nodes.iter().enumerate().map(|(i, n)| (*n, i)).collect();

    // Parent de chaque os dans le squelette, et transformation des nœuds intermédiaires.
    let mut parent = vec![-1i32; joint_nodes.len()];
    let mut pre = vec![Mat4::IDENTITY; joint_nodes.len()];
    for (i, &n) in joint_nodes.iter().enumerate() {
        let mut cur = n;
        while let Some(&p) = parent_of.get(&cur) {
            if let Some(&s) = slot_of.get(&p) {
                parent[i] = s as i32;
                break;
            }
            pre[i] = Mat4::from_cols_array_2d(&nodes[p].transform().matrix()) * pre[i];
            cur = p;
        }
    }
    // Ordre : les parents avant leurs enfants.
    let mut order: Vec<usize> = Vec::new();
    let mut placed = vec![false; joint_nodes.len()];
    while order.len() < joint_nodes.len() {
        for i in 0..joint_nodes.len() {
            if !placed[i] && (parent[i] < 0 || placed[parent[i] as usize]) {
                placed[i] = true;
                order.push(i);
            }
        }
    }
    let mut new_of = vec![0usize; joint_nodes.len()];
    for (new, &old) in order.iter().enumerate() {
        new_of[old] = new;
    }
    let joints: Vec<Joint> = order
        .iter()
        .map(|&old| {
            let node = &nodes[joint_nodes[old]];
            let (t, r, s) = node.transform().decomposed();
            Joint {
                name: node.name().unwrap_or("").to_string(),
                parent: if parent[old] < 0 { -1 } else { new_of[parent[old] as usize] as i32 },
                pre: pre[old].to_cols_array(),
                t,
                r,
                s,
                inv_bind: inv[old].to_cols_array(),
            }
        })
        .collect();

    // Animations : une pose par image-clé, pour tous les os.
    let mut clips = Vec::new();
    for anim in doc.animations() {
        let mut times: Vec<f32> = Vec::new();
        let mut tracks: HashMap<(usize, u8), (Vec<f32>, Vec<[f32; 4]>)> = HashMap::new();
        for ch in anim.channels() {
            let Some(&slot) = slot_of.get(&ch.target().node().index()) else { continue };
            let r = ch.reader(|b| Some(&buffers[b.index()]));
            let input: Vec<f32> = r.read_inputs().unwrap().collect();
            if input.len() > times.len() {
                times = input.clone();
            }
            use gltf::animation::util::ReadOutputs as O;
            let (kind, vals): (u8, Vec<[f32; 4]>) = match r.read_outputs().unwrap() {
                O::Translations(t) => (0, t.map(|v| [v[0], v[1], v[2], 0.0]).collect()),
                O::Rotations(q) => (1, q.into_f32().collect()),
                O::Scales(s) => {
                    let v: Vec<[f32; 3]> = s.collect();
                    if v.iter().any(|v| (Vec3::from(*v) - Vec3::ONE).length() > 0.01) {
                        println!("  attention : échelle animée ignorée ({})", joints[new_of[slot]].name);
                    }
                    continue;
                }
                _ => continue,
            };
            tracks.insert((new_of[slot], kind), (input, vals));
        }
        let sample = |track: &(Vec<f32>, Vec<[f32; 4]>), t: f32, rot: bool| -> [f32; 4] {
            let (inp, val) = track;
            let i = inp.partition_point(|&x| x <= t).clamp(1, inp.len().max(2) - 1);
            if inp.len() < 2 {
                return val[0];
            }
            let k = ((t - inp[i - 1]) / (inp[i] - inp[i - 1]).max(1e-6)).clamp(0.0, 1.0);
            if rot {
                Quat::from_array(val[i - 1]).slerp(Quat::from_array(val[i]), k).to_array()
            } else {
                let (a, b) = (glam::Vec4::from(val[i - 1]), glam::Vec4::from(val[i]));
                (a + (b - a) * k).to_array()
            }
        };
        let frames: Vec<Vec<Key>> = times
            .iter()
            .map(|&t| {
                joints
                    .iter()
                    .enumerate()
                    .map(|(j, joint)| {
                        let tr = tracks.get(&(j, 0)).map(|tr| sample(tr, t, false)).map(|v| [v[0], v[1], v[2]]).unwrap_or(joint.t);
                        let r = tracks.get(&(j, 1)).map(|tr| sample(tr, t, true)).unwrap_or(joint.r);
                        Key { t: tr, r }
                    })
                    .collect()
            })
            .collect();
        let fps = if times.len() > 1 { (times.len() - 1) as f32 / (times[times.len() - 1] - times[0]) } else { 30.0 };
        // Écart entre la dernière et la première pose, et déplacement de l'os racine.
        let gap: f32 = frames[0].iter().zip(frames.last().unwrap()).map(|(a, b)| 1.0 - Quat::from_array(a.r).dot(Quat::from_array(b.r)).abs()).sum();
        let root = joints.iter().position(|j| j.parent < 0).unwrap();
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for f in &frames {
            lo = lo.min(Vec3::from(f[root].t));
            hi = hi.max(Vec3::from(f[root].t));
        }
        println!("  clip {} : {} poses à {fps:.1} i/s, écart fin/début {gap:.4}, racine {:?} de {lo:.3} à {hi:.3} (repos {:?})", anim.name().unwrap_or("?"), frames.len(), joints[root].name, joints[root].t);
        clips.push(Clip { name: anim.name().unwrap_or("").to_string(), fps, frames });
    }

    let (used, indices) = compact(&raw, &raw.indices);
    let verts = used
        .iter()
        .map(|&i| {
            let i = i as usize;
            let w = raw.weights[i];
            let sum: f32 = w.iter().sum::<f32>().max(1e-6);
            let mut q = [0u8; 4];
            let mut left = 255i32;
            for k in 0..4 {
                q[k] = ((w[k] / sum * 255.0).round() as i32).clamp(0, left) as u8;
                left -= q[k] as i32;
            }
            // Le reste d'arrondi va à l'os dominant.
            let top = (0..4).max_by(|a, b| w[*a].total_cmp(&w[*b])).unwrap();
            q[top] += left as u8;
            let j = raw.joints[i];
            MVert { pos: raw.pos[i].to_array(), nrm: raw.nrm[i].to_array(), uv: raw.uv[i].to_array(), joints: std::array::from_fn(|k| new_of[j[k] as usize] as u8), weights: q }
        })
        .collect();
    for (i, j) in joints.iter().enumerate() {
        if j.parent < 0 || Mat4::from_cols_array(&j.pre) != Mat4::IDENTITY {
            println!("  os {i} {} parent {} pre {:?}", j.name, j.parent, j.pre);
        }
    }
    ModelFile { verts, indices, tex_size: 1024, png: base_color(&doc, &images, 1024), joints, clips }
}

/// Aperçu orthographique texturé avec une grille (une ligne tous les 10 cm, ou tous
/// les 0,25 pour un modèle non mis à l'échelle). Vues : 0 = depuis +Z, 1 = depuis +X, 2 = depuis +Y.
fn render_preview(m: &ModelFile, tex: &image::RgbaImage, view: usize) -> image::RgbaImage {
    const N: usize = 640;
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for v in &m.verts {
        lo = lo.min(Vec3::from(v.pos));
        hi = hi.max(Vec3::from(v.pos));
    }
    let half = lo.abs().max(hi.abs()).max_element() * 1.08;
    // (droite, haut, profondeur vers l'observateur)
    let proj = |p: Vec3| match view {
        0 => (p.x, p.y, p.z),
        1 => (-p.z, p.y, p.x),
        _ => (p.x, -p.z, p.y),
    };
    let mut img = image::RgbaImage::from_pixel(N as u32, N as u32, image::Rgba([40, 44, 52, 255]));
    let mut depth = vec![f32::MIN; N * N];
    let to_px = |a: f32, b: f32| ((a / half * 0.5 + 0.5) * N as f32, (0.5 - b / half * 0.5) * N as f32);
    for tri in m.indices.chunks(3) {
        let v: Vec<_> = tri.iter().map(|&i| &m.verts[i as usize]).collect();
        let p: Vec<_> = v.iter().map(|v| proj(Vec3::from(v.pos))).collect();
        let s: Vec<_> = p.iter().map(|p| to_px(p.0, p.1)).collect();
        let area = (s[1].0 - s[0].0) * (s[2].1 - s[0].1) - (s[2].0 - s[0].0) * (s[1].1 - s[0].1);
        if area.abs() < 1e-6 {
            continue;
        }
        let (x0, x1) = (s.iter().map(|s| s.0).fold(f32::MAX, f32::min).floor().max(0.0) as usize, s.iter().map(|s| s.0).fold(f32::MIN, f32::max).ceil().min(N as f32 - 1.0) as usize);
        let (y0, y1) = (s.iter().map(|s| s.1).fold(f32::MAX, f32::min).floor().max(0.0) as usize, s.iter().map(|s| s.1).fold(f32::MIN, f32::max).ceil().min(N as f32 - 1.0) as usize);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((s[1].0 - fx) * (s[2].1 - fy) - (s[2].0 - fx) * (s[1].1 - fy)) / area;
                let w1 = ((s[2].0 - fx) * (s[0].1 - fy) - (s[0].0 - fx) * (s[2].1 - fy)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = w0 * p[0].2 + w1 * p[1].2 + w2 * p[2].2;
                if z <= depth[y * N + x] {
                    continue;
                }
                depth[y * N + x] = z;
                let uv = Vec2::from(v[0].uv) * w0 + Vec2::from(v[1].uv) * w1 + Vec2::from(v[2].uv) * w2;
                let (tw, th) = (tex.width() as f32, tex.height() as f32);
                let px = tex.get_pixel((uv.x.rem_euclid(1.0) * tw).min(tw - 1.0) as u32, (uv.y.rem_euclid(1.0) * th).min(th - 1.0) as u32);
                let n = (Vec3::from(v[0].nrm) * w0 + Vec3::from(v[1].nrm) * w1 + Vec3::from(v[2].nrm) * w2).normalize_or_zero();
                let l = 0.55 + 0.45 * proj(n).2.abs();
                img.put_pixel(x as u32, y as u32, image::Rgba([(px[0] as f32 * l) as u8, (px[1] as f32 * l) as u8, (px[2] as f32 * l) as u8, 255]));
            }
        }
    }
    let step = if half > 0.9 && m.joints.is_empty() { 0.25 } else { 0.1 };
    let mut k = -(half / step).floor();
    while k * step <= half {
        let (px, py) = to_px(k * step, k * step);
        let strong = k == 0.0;
        for i in 0..N {
            for (x, y) in [(px as usize, i), (i, py as usize)] {
                if x < N && y < N && (strong || depth[y * N + x] == f32::MIN) {
                    img.put_pixel(x as u32, y as u32, if strong { image::Rgba([255, 60, 60, 255]) } else { image::Rgba([90, 96, 110, 255]) });
                }
            }
        }
        k += 1.0;
    }
    img
}
