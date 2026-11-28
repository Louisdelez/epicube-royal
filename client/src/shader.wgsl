struct U {
    vp: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    inv_vp: mat4x4<f32>,
    // xyz : position de la caméra, w : temps en secondes.
    cam: vec4<f32>,
    sun: vec4<f32>,
    // x : première couche des textures peintes répétées ; y, z : taille de l'image en pixels.
    tex: vec4<f32>,
    // Feux allumés : xyz = position de la flamme, w = intensité (0 = aucun).
    fires: array<vec4<f32>, 4>,
};
@group(0) @binding(0) var<uniform> u: U;
// Matrices des os des personnages et des objets animés.
@group(0) @binding(1) var<storage, read> bones: array<mat4x4<f32>>;
// Ombres du décor (recalculées seulement quand il change) et des objets mobiles.
@group(1) @binding(0) var shadow_tex: texture_depth_2d;
@group(1) @binding(1) var shadow_samp: sampler_comparison;
@group(1) @binding(2) var atlas_tex: texture_2d<f32>;
@group(1) @binding(3) var atlas_samp: sampler;
@group(1) @binding(4) var shadow_dyn: texture_depth_2d;
// Image de la scène, recopiée à l'écran (échelle de rendu).
@group(1) @binding(5) var scene_tex: texture_2d<f32>;
// Occlusion ambiante : l'image calculée (lue par la passe principale) et la profondeur de la
// scène (lue par la passe qui la calcule).
@group(2) @binding(0) var ao_tex: texture_2d<f32>;
@group(2) @binding(2) var ao_depth: texture_depth_2d;

// Halo lumineux : image floutée des zones très claires, ajoutée à la scène.
@group(1) @binding(11) var bloom_tex: texture_2d<f32>;

// Fond du ciel précalculé (panorama).
@group(1) @binding(6) var sky_tex: texture_2d<f32>;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) col: vec4<f32>,
    @location(3) mat: f32,
    @location(4) extra: vec2<f32>,
};
struct VOut {
    // `invariant` : la profondeur est rigoureusement la même d'une passe à l'autre.
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) wpos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) col: vec4<f32>,
    @location(3) mat: f32,
    @location(4) extra: vec2<f32>,
};

const HORIZON: vec3<f32> = vec3<f32>(0.035, 0.03, 0.075);
// Ciel de jour (île) : brume claire et lumière ambiante plus forte.
fn fog_color() -> vec3<f32> {
    if (u.sun.w > 1.5) {
        return vec3<f32>(0.60, 0.80, 0.98);
    }
    return HORIZON;
}

// Brume : dense et proche dans l'arène de nuit, légère et lointaine sur l'île de jour.
fn fog_amount(dist: f32) -> f32 {
    if (u.sun.w > 1.5) {
        return clamp((dist - 250.0) / 2600.0, 0.0, 0.55);
    }
    return clamp((dist - 90.0) / 700.0, 0.0, 0.85);
}

// Ambiance de jour façon dessin animé : les ombres ne sont jamais grises ni noires, elles
// tirent sur le bleu-violet, et tout ce qui regarde le ciel est baigné de lumière.
fn day_amb(n: vec3<f32>) -> vec3<f32> {
    return mix(vec3<f32>(0.50, 0.50, 0.72), vec3<f32>(0.90, 0.96, 1.08), n.y * 0.5 + 0.5);
}

// Lumière des feux de camp : chaude, vacillante, qui s'éteint à une dizaine de mètres.
fn fire_light(wpos: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var k = 0; k < 4; k = k + 1) {
        let f = u.fires[k];
        if (f.w > 0.0) {
            let l = f.xyz - wpos;
            let d = length(l);
            if (d < 11.0) {
                let facing = 0.35 + 0.65 * max(dot(n, l / max(d, 0.01)), 0.0);
                let fall = (1.0 - smoothstep(4.0, 11.0, d)) / (1.0 + 0.22 * d * d);
                sum = sum + vec3<f32>(1.0, 0.56, 0.20) * (f.w * fall * facing);
            }
        }
    }
    return sum;
}

const ZENITH: vec3<f32> = vec3<f32>(0.008, 0.008, 0.025);

@vertex
fn vs(i: VIn) -> VOut {
    var o: VOut;
    // Vent : le feuillage et l'herbe (extra.x = souplesse, extra.y = décalage) ondulent.
    var pos = i.pos;
    if ((i.mat < 0.5 || abs(i.mat - 21.0) < 0.5) && i.extra.x > 0.0) {
        let t = u.cam.w;
        let gust = 0.6 + 0.4 * sin(t * 0.37 + pos.x * 0.021 + pos.z * 0.017);
        pos.x = pos.x + i.extra.x * gust * (sin(t * 1.7 + pos.x * 0.35 + i.extra.y) * 0.060 + sin(t * 3.3 + pos.z * 0.9) * 0.018);
        pos.z = pos.z + i.extra.x * gust * (cos(t * 1.3 + pos.z * 0.31 + i.extra.y) * 0.050);
    }
    if (abs(i.mat - 21.0) < 0.5 && i.col.a >= 3.0) {
        // Gros buisson : rabattu à hauteur de taille quand la caméra est dedans ou tout contre.
        let centre = vec2<f32>((i.col.a - 3.0) * 4096.0, i.extra.y);
        let near_bush = smoothstep(4.0, 4.9, length(u.cam.xz - centre));
        pos.y = min(pos.y, u.cam.y - 1.15 + near_bush * 40.0);
    }
    o.clip = u.vp * vec4<f32>(pos, 1.0);
    o.wpos = pos;
    o.nrm = i.nrm;
    o.col = i.col;
    o.mat = i.mat;
    o.extra = i.extra;
    return o;
}

@vertex
fn vs_shadow(i: VIn) -> @builtin(position) vec4<f32> {
    return u.light_vp * vec4<f32>(i.pos, 1.0);
}

// Modèles animés : chaque sommet suit un os, dont la matrice est lue sur la carte graphique.
struct SIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) col: vec3<f32>,
    @location(3) bone: f32,
    // 0 = couleur du modèle, 1 = couleur du joueur, 2 = couleur du joueur assombrie.
    @location(4) tone: f32,
    @location(5) base: f32,
    @location(6) tint: vec3<f32>,
};

fn bone_of(i: SIn) -> mat4x4<f32> {
    return bones[u32(i32(round(i.base)) + i32(round(i.bone)))];
}

@vertex
fn vs_skin(i: SIn) -> VOut {
    var o: VOut;
    let m = bone_of(i);
    let w = m * vec4<f32>(i.pos, 1.0);
    o.clip = u.vp * w;
    o.wpos = w.xyz;
    o.nrm = (m * vec4<f32>(i.nrm, 0.0)).xyz;
    var c = i.col;
    if (i.tone > 1.5) {
        c = i.tint * 0.55;
    } else if (i.tone > 0.5) {
        c = i.tint;
    }
    o.col = vec4<f32>(c, 1.0);
    o.mat = 0.0;
    o.extra = vec2<f32>(0.0, 0.0);
    return o;
}

@vertex
fn vs_skin_shadow(i: SIn) -> @builtin(position) vec4<f32> {
    return u.light_vp * (bone_of(i) * vec4<f32>(i.pos, 1.0));
}

// Modèles texturés : chaque sommet suit jusqu'à quatre os.
@group(1) @binding(7) var prop_tex: texture_2d_array<f32>;
@group(1) @binding(8) var char_tex: texture_2d_array<f32>;
@group(1) @binding(9) var model_samp: sampler;
// Images des objets pour la barre d'inventaire.
@group(1) @binding(10) var icon_tex: texture_2d_array<f32>;

struct MIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) joints: vec4<u32>,
    @location(4) weights: vec4<f32>,
    @location(5) base: f32,
    // x : couche de texture (100 et plus : personnages).
    @location(6) tint: vec3<f32>,
};
struct MOut {
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) wpos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) layer: f32,
};

fn model_matrix(i: MIn) -> mat4x4<f32> {
    let b = i32(round(i.base));
    var m = bones[u32(b + i32(i.joints.x))] * i.weights.x;
    if (i.weights.y > 0.0) {
        m = m + bones[u32(b + i32(i.joints.y))] * i.weights.y;
    }
    if (i.weights.z > 0.0) {
        m = m + bones[u32(b + i32(i.joints.z))] * i.weights.z;
    }
    if (i.weights.w > 0.0) {
        m = m + bones[u32(b + i32(i.joints.w))] * i.weights.w;
    }
    return m;
}

@vertex
fn vs_model(i: MIn) -> MOut {
    var o: MOut;
    let m = model_matrix(i);
    let w = m * vec4<f32>(i.pos, 1.0);
    o.clip = u.vp * w;
    o.wpos = w.xyz;
    o.nrm = (m * vec4<f32>(i.nrm, 0.0)).xyz;
    o.uv = i.uv;
    o.layer = i.tint.x;
    return o;
}

@vertex
fn vs_model_shadow(i: MIn) -> @builtin(position) vec4<f32> {
    return u.light_vp * (model_matrix(i) * vec4<f32>(i.pos, 1.0));
}

@fragment
fn fs_model_depth(i: MOut) {
}

// Recopie de la scène à l'écran.
struct BlitOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_blit(@builtin(vertex_index) vi: u32) -> BlitOut {
    var o: BlitOut;
    let p = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    o.clip = vec4<f32>(p * 2.0 - vec2<f32>(1.0, 1.0), 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}

@fragment
fn fs_blit(i: BlitOut) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSampleLevel(scene_tex, atlas_samp, i.uv, 0.0).rgb, 1.0);
}

// Texture peinte répétée : `uv` en tours de texture, avec ses dérivées (calculées avant
// tout branchement). Le résultat vaut 1 en moyenne : on le multiplie par la couleur.
// Dalles : cellules irrégulières. Renvoie la distance au centre le plus proche, au second,
// et un nombre propre à la cellule.
fn slabs(p: vec2<f32>) -> vec3<f32> {
    let cell = floor(p);
    let fr = fract(p);
    var f1 = 9.0;
    var f2 = 9.0;
    var id = 0.5;
    for (var cj = -1; cj <= 1; cj = cj + 1) {
        for (var ck = -1; ck <= 1; ck = ck + 1) {
            let g = vec2<f32>(f32(ck), f32(cj));
            let h = vec2<f32>(hash2(cell + g), hash2(cell + g + vec2<f32>(31.7, 11.3)));
            let d = length(g + h - fr);
            if (d < f1) {
                f2 = f1;
                f1 = d;
                id = h.x;
            } else if (d < f2) {
                f2 = d;
            }
        }
    }
    return vec3<f32>(f1, f2, id);
}

// Texture peinte répétée. Deux lectures à des échelles et des décalages différents, mêlées
// par de larges taches : ni raccord entre deux dalles, ni motif qui se répète à l'identique.
fn tile(layer: f32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    let l = i32(u.tex.x + layer + 0.5);
    let a = textureSampleGrad(prop_tex, model_samp, uv, l, dx, dy).rgb;
    // Même sens que la première : le fil du bois et les lits de pierre restent alignés.
    let uv2 = uv * 0.73 + vec2<f32>(0.37, 0.61);
    let b = textureSampleGrad(prop_tex, model_samp, uv2, l, dx * 0.73, dy * 0.73).rgb;
    let w = smoothstep(0.38, 0.62, vnoise(uv * 0.45 + vec2<f32>(layer * 3.1, 7.7)));
    return mix(a, b, w) * 2.0;
}

// Routes de l'île au point p : x = distance au chemin de terre, y = distance à la route
// goudronnée, z = écart signé à l'axe de cette route, w = distance à une piste de station (mètres). Lues dans quatre couches de
// 1024 m de côté, rangées après les huit textures peintes.
fn road_at(p: vec2<f32>) -> vec4<f32> {
    let q = clamp(p, vec2<f32>(0.0), vec2<f32>(2047.9));
    let cell = min(floor(q / 1024.0), vec2<f32>(1.0));
    let uv = (1.0 + (q - cell * 1024.0) / 1024.0 * 510.0) / 512.0;
    let t = textureSampleLevel(prop_tex, model_samp, uv, i32(u.tex.x + 8.5 + cell.x + 2.0 * cell.y), 0.0);
    // w : distance à une piste de station-service.
    return vec4<f32>(t.r * 20.0, t.g * 20.0, (t.b - 0.5) * 16.0, t.a * 20.0);
}

// Position dans le monde d'un point de l'image, d'après sa profondeur.
fn ao_world(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let p = u.inv_vp * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    return p.xyz / p.w;
}

// Occlusion ambiante : pour chaque point, on regarde si ses alentours immédiats sont cachés
// par de la géométrie proche (coin de mur, pied d'un arbre, dessous d'un toit). Calculée à
// mi-résolution à partir de la seule profondeur.
@fragment
fn fs_ao(i: BlitOut) -> @location(0) vec4<f32> {
    let dim = vec2<f32>(textureDimensions(ao_depth));
    let px = vec2<i32>(i.uv * dim);
    let d = textureLoad(ao_depth, px, 0);
    let p = ao_world(i.uv, d);
    let dist = length(p - u.cam.xyz);
    if (d >= 0.999999 || dist > 90.0) {
        return vec4<f32>(1.0);
    }
    // Normale : d'après les voisins de droite et du bas.
    let e = 1.0 / dim;
    let pr = ao_world(i.uv + vec2<f32>(e.x, 0.0), textureLoad(ao_depth, px + vec2<i32>(1, 0), 0));
    let pd = ao_world(i.uv + vec2<f32>(0.0, e.y), textureLoad(ao_depth, px + vec2<i32>(0, 1), 0));
    var n = normalize(cross(pd - p, pr - p));
    if (dot(n, u.cam.xyz - p) < 0.0) {
        n = -n;
    }
    // Huit directions fixes, basculées par un vecteur propre à chaque point pour casser les motifs.
    let h = hash2(vec2<f32>(px));
    let h2 = hash2(vec2<f32>(px) + vec2<f32>(17.0, 59.0));
    let flip = normalize(vec3<f32>(h - 0.5, h2 - 0.5, hash1(h * 91.0 + h2 * 37.0) - 0.5) + vec3<f32>(0.001, 0.002, 0.003));
    let kernel = array<vec3<f32>, 8>(
        vec3<f32>(0.53, 0.18, 0.11), vec3<f32>(-0.21, 0.42, 0.30), vec3<f32>(0.10, -0.33, 0.62), vec3<f32>(-0.44, -0.25, 0.20),
        vec3<f32>(0.72, 0.31, -0.40), vec3<f32>(-0.15, 0.80, -0.22), vec3<f32>(0.25, -0.60, -0.55), vec3<f32>(-0.83, 0.12, -0.30));
    let radius = 0.62;
    var occ = 0.0;
    for (var k = 0; k < 8; k = k + 1) {
        var sdir = reflect(kernel[k], flip);
        if (dot(sdir, n) < 0.0) {
            sdir = -sdir;
        }
        // Relevées vers la normale : une direction rasante prendrait la surface elle-même
        // pour un obstacle (grain sur les murs plats).
        sdir = normalize(sdir + n * 0.9) * length(kernel[k]);
        let sp = p + n * (0.06 + dist * 0.004) + sdir * radius;
        let c = u.vp * vec4<f32>(sp, 1.0);
        let suv = vec2<f32>(c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5);
        if (c.w > 0.0 && suv.x > 0.0 && suv.x < 1.0 && suv.y > 0.0 && suv.y < 1.0) {
            let sd = textureLoad(ao_depth, vec2<i32>(suv * dim), 0);
            let q = ao_world(suv, sd);
            let gap = length(sp - u.cam.xyz) - length(q - u.cam.xyz);
            // Caché par quelque chose de proche ; un objet lointain devant ne compte pas.
            // La marge grandit avec la distance, comme l'imprécision de la profondeur.
            occ = occ + smoothstep(0.04 + dist * 0.006, 0.10 + dist * 0.012, gap) * (1.0 - smoothstep(radius, radius * 2.5, gap));
        }
    }
    var ao = 1.0 - min(occ / 6.0, 1.0);
    // Surface vue de biais : la profondeur y est trop imprécise, l'effet s'efface.
    let facing = abs(dot(n, normalize(u.cam.xyz - p)));
    ao = mix(1.0, ao, smoothstep(0.12, 0.42, facing));
    return vec4<f32>(mix(ao, 1.0, smoothstep(55.0, 90.0, dist)));
}

// --- Finition de l'image : halo lumineux, lissage des bords, courbe de tons.

// Ne garde que les zones très claires de la scène (ciel près du soleil, flammes, reflets).
@fragment
fn fs_bright(i: BlitOut) -> @location(0) vec4<f32> {
    let e = 1.0 / vec2<f32>(textureDimensions(scene_tex));
    var c = vec3<f32>(0.0);
    for (var k = 0; k < 4; k = k + 1) {
        let o = vec2<f32>(f32(k % 2) * 2.0 - 1.0, f32(k / 2) * 2.0 - 1.0) * e;
        c = c + textureSampleLevel(scene_tex, atlas_samp, i.uv + o, 0.0).rgb * 0.25;
    }
    let l = max(c.r, max(c.g, c.b));
    // Seuil haut : seuls le soleil, les flammes et les reflets débordent, pas les murs blancs.
    return vec4<f32>(c * smoothstep(0.93, 1.0, l) * 0.7, 1.0);
}

fn blur9(uv: vec2<f32>, dir: vec2<f32>) -> vec3<f32> {
    let e = dir / vec2<f32>(textureDimensions(scene_tex));
    var c = textureSampleLevel(scene_tex, atlas_samp, uv, 0.0).rgb * 0.227;
    c = c + (textureSampleLevel(scene_tex, atlas_samp, uv + e * 1.385, 0.0).rgb + textureSampleLevel(scene_tex, atlas_samp, uv - e * 1.385, 0.0).rgb) * 0.316;
    c = c + (textureSampleLevel(scene_tex, atlas_samp, uv + e * 3.231, 0.0).rgb + textureSampleLevel(scene_tex, atlas_samp, uv - e * 3.231, 0.0).rgb) * 0.070;
    return c;
}

@fragment
fn fs_blur_h(i: BlitOut) -> @location(0) vec4<f32> {
    return vec4<f32>(blur9(i.uv, vec2<f32>(1.6, 0.0)), 1.0);
}

@fragment
fn fs_blur_v(i: BlitOut) -> @location(0) vec4<f32> {
    return vec4<f32>(blur9(i.uv, vec2<f32>(0.0, 1.6)), 1.0);
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.30, 0.59, 0.11));
}

// Image finale : bords lissés (là où le contraste entre voisins est fort, on mélange le
// long du bord), halo ajouté, contraste légèrement renforcé, coins à peine assombris.
@fragment
fn fs_post(i: BlitOut) -> @location(0) vec4<f32> {
    let e = 1.0 / vec2<f32>(textureDimensions(scene_tex));
    let c0 = textureSampleLevel(scene_tex, atlas_samp, i.uv, 0.0).rgb;
    let ln = luma(textureSampleLevel(scene_tex, atlas_samp, i.uv + vec2<f32>(0.0, -e.y), 0.0).rgb);
    let ls = luma(textureSampleLevel(scene_tex, atlas_samp, i.uv + vec2<f32>(0.0, e.y), 0.0).rgb);
    let lw = luma(textureSampleLevel(scene_tex, atlas_samp, i.uv + vec2<f32>(-e.x, 0.0), 0.0).rgb);
    let le = luma(textureSampleLevel(scene_tex, atlas_samp, i.uv + vec2<f32>(e.x, 0.0), 0.0).rgb);
    let lc = luma(c0);
    let range = max(max(ln, ls), max(max(lw, le), lc)) - min(min(ln, ls), min(min(lw, le), lc));
    var c = c0;
    if (range > 0.06) {
        // Direction du bord, puis moyenne de deux points de part et d'autre le long de celui-ci.
        var dir = vec2<f32>(-((ln) - (ls)), (lw) - (le));
        let len = max(abs(dir.x), abs(dir.y)) + 1e-4;
        dir = clamp(dir / len, vec2<f32>(-1.0), vec2<f32>(1.0)) * e;
        let a = textureSampleLevel(scene_tex, atlas_samp, i.uv + dir * 0.5, 0.0).rgb;
        let b = textureSampleLevel(scene_tex, atlas_samp, i.uv - dir * 0.5, 0.0).rgb;
        c = mix(c0, (a + b) * 0.5, 0.75);
    }
    c = c + textureSampleLevel(bloom_tex, atlas_samp, i.uv, 0.0).rgb * 0.30;
    // Courbe en S douce, puis vignette.
    c = mix(c, c * c * (3.0 - 2.0 * c), 0.14);
    let q = i.uv - vec2<f32>(0.5, 0.5);
    c = c * (1.0 - 0.22 * dot(q, q));
    return vec4<f32>(c, 1.0);
}

// Hachages sans sinus : nettement moins coûteux par pixel.
fn hash1(x: f32) -> f32 {
    var p = fract(x * 0.1031);
    p = p * (p + 33.33);
    return fract(p * (p + p));
}

fn hash2(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    q = q + dot(q, q.yzx + vec3<f32>(33.33));
    return fract((q.x + q.y) * q.z);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2<f32>(1.0, 0.0));
    let c = hash2(i + vec2<f32>(0.0, 1.0));
    let d = hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    var v = 0.0;
    var a = 0.5;
    var q = p;
    for (var k = 0; k < 3; k = k + 1) {
        v = v + a * vnoise(q);
        q = q * 2.03 + vec2<f32>(17.0, 5.0);
        a = a * 0.5;
    }
    return v;
}

// 1 sur une ligne périodique, 0 ailleurs ; `aa` est la largeur d'un pixel.
fn line(x: f32, period: f32, width: f32, aa: f32) -> f32 {
    let f = abs(fract(x / period + 0.5) - 0.5) * period;
    return 1.0 - smoothstep(width, width + aa, f);
}

fn shadow(wpos: vec3<f32>, n: vec3<f32>) -> f32 {
    // sun.w = 0 : ombres désactivées.
    if (u.sun.w - 2.0 * floor(u.sun.w * 0.5) < 0.5) {
        return 1.0;
    }
    let lp = u.light_vp * vec4<f32>(wpos + n * 0.09, 1.0);
    let uv = lp.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5, 0.5);
    let z = lp.z - 0.0010;
    // Une seule lecture par carte : le filtrage matériel adoucit déjà le bord sur 2×2 texels.
    // Quatre lectures en croix sur la carte du décor : un bord d'ombre doux, sans escalier.
    let st = 1.1 / vec2<f32>(textureDimensions(shadow_tex));
    let fixed = 0.25 * (textureSampleCompareLevel(shadow_tex, shadow_samp, uv + vec2<f32>(st.x, st.y * 0.4), z) + textureSampleCompareLevel(shadow_tex, shadow_samp, uv + vec2<f32>(-st.x, -st.y * 0.4), z)
        + textureSampleCompareLevel(shadow_tex, shadow_samp, uv + vec2<f32>(-st.x * 0.4, st.y), z) + textureSampleCompareLevel(shadow_tex, shadow_samp, uv + vec2<f32>(st.x * 0.4, -st.y), z));
    let s = min(fixed, textureSampleCompareLevel(shadow_dyn, shadow_samp, uv, z));
    let inside = step(0.0, uv.x) * step(uv.x, 1.0) * step(0.0, uv.y) * step(uv.y, 1.0) * step(lp.z, 1.0);
    return mix(1.0, s, inside);
}

// Pré-passe de profondeur : n'écrit aucune couleur, mais perce les mêmes trous que la
// passe principale dans les éléments pas encore posés.
@fragment
fn fs_depth(i: VOut) {
    let m = i32(i.mat + 0.5);
    let tdx = dpdx(i.col.xy);
    let tdy = dpdy(i.col.xy);
    if (((m >= 9 && m <= 11) || m == 13) && i.extra.y > 0.5 && u.cam.w < i.extra.x) {
        let px = floor(i.clip.xy);
        if (px.x + px.y - 2.0 * floor((px.x + px.y) * 0.5) > 0.5) {
            discard;
        }
    }
    if (m == 13) {
        // Élément texturé : son contour est découpé dans la transparence de la texture.
        if (textureSampleGrad(prop_tex, model_samp, i.col.xy, i32(i.col.z + 0.5), tdx, tdy).a < 0.5) {
            discard;
        }
    }
}

// Coloris des éléments de construction.
fn kit_tint(id: i32) -> vec3<f32> {
    if (id == 1) { return vec3<f32>(0.46, 0.74, 0.30); }
    if (id == 2) { return vec3<f32>(0.34, 0.72, 0.70); }
    if (id == 3) { return vec3<f32>(0.72, 0.42, 0.24); }
    if (id == 4) { return vec3<f32>(0.82, 0.84, 0.74); }
    if (id == 5) { return vec3<f32>(0.40, 0.60, 0.86); }
    if (id == 6) { return vec3<f32>(1.00, 0.46, 0.28); }
    if (id == 7) { return vec3<f32>(0.90, 0.36, 0.22); }
    if (id == 8) { return vec3<f32>(1.00, 0.58, 0.38); }
    return vec3<f32>(1.0, 0.80, 0.50);
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    var n = normalize(i.nrm);
    let v = normalize(u.cam.xyz - i.wpos);
    if (dot(n, v) < 0.0) {
        n = -n;
    }
    let an = abs(n);
    var uv: vec2<f32>;
    if (an.y > 0.6) {
        uv = i.wpos.xz;
    } else if (an.x > an.z) {
        uv = i.wpos.zy;
    } else {
        uv = i.wpos.xy;
    }
    // Dérivées calculées avant tout branchement.
    let aa = max(fwidth(uv.x), fwidth(uv.y)) * 1.2;
    let time = u.cam.w;
    let m = i32(i.mat + 0.5);
    let tdx = dpdx(i.col.xy);
    let tdy = dpdy(i.col.xy);
    let wdx = dpdx(i.wpos.xz);
    let wdy = dpdy(i.wpos.xz);
    // Vitesse de variation des écarts aux rues (voir le terrain) : mesurée ici, hors de tout test.
    let sdx = abs(dpdx(i.extra)) + abs(dpdy(i.extra));
    let swd = abs(wdx) + abs(wdy);
    let udx = dpdx(uv);
    let udy = dpdy(uv);
    let ydx = dpdx(i.wpos.y);
    let ydy = dpdy(i.wpos.y);
    var base = i.col.rgb;

    if (m == 5) {
        return vec4<f32>(base, i.col.a);
    }
    if (m == 12) {
        // Particule ronde aux bords doux : nrm.xy porte la position dans le disque.
        let r = length(i.nrm.xy);
        return vec4<f32>(base, i.col.a * (1.0 - smoothstep(0.55, 1.0, r)));
    }

    // Matériaux de construction : `edge` = joints, `cell` = identifiant aléatoire
    // de la planche / brique / plaque, utilisé pour l'apparition progressive.
    var edge = 0.0;
    var cell = 0.0;
    if (m == 1) {
        let pi = floor(uv.x / 0.5);
        let hp = hash1(pi);
        let seam_y = uv.y + hp * 4.0;
        cell = hash1(pi * 1.7 + floor(seam_y / 2.0) * 3.3);
        base = base * (0.80 + 0.34 * hash1(pi * 3.1 + floor(seam_y / 2.0)));
        let grain = step(0.6, fract(uv.y * 0.85 + hp * 7.0 + 0.14 * sin(uv.x * 9.0 + hp * 20.0)));
        base = base * (1.0 - 0.07 * grain);
        base = base + vec3<f32>(0.10, 0.08, 0.04) * line(uv.x - 0.035, 0.5, 0.010, aa);
        edge = max(line(uv.x, 0.5, 0.016, aa), line(seam_y, 2.0, 0.014, aa));
        base = mix(base, vec3<f32>(0.40, 0.25, 0.12), 0.75 * edge);
    } else if (m == 2) {
        let bw = 0.8;
        let bh = 0.4;
        let row = floor(uv.y / bh);
        let shift = bw * 0.5 * (row - 2.0 * floor(row / 2.0));
        let bx = (uv.x + shift) / bw;
        let f = vec2<f32>(fract(bx), fract(uv.y / bh));
        let hb = hash2(vec2<f32>(floor(bx), row));
        cell = hb;
        base = base * (0.78 + 0.38 * hash2(vec2<f32>(floor(bx) + 9.0, row)));
        base = mix(base, vec3<f32>(0.62, 0.56, 0.52), step(0.86, hb) * 0.55);
        base = base * (1.0 + 0.13 * step(0.78, f.y) - 0.14 * step(f.y, 0.2));
        let d = min(min(f.x, 1.0 - f.x) * bw, min(f.y, 1.0 - f.y) * bh);
        edge = 1.0 - smoothstep(0.022, 0.022 + aa, d);
        base = mix(base, vec3<f32>(0.74, 0.71, 0.68), 0.9 * edge);
    } else if (m == 3) {
        let ps = 1.3333;
        let f = fract(uv / ps);
        let hm = hash2(floor(uv / ps));
        cell = hm;
        base = base * (0.90 + 0.16 * hash2(floor(uv / ps) + vec2<f32>(4.0, 9.0)));
        // Tôle ondulée.
        base = base * (0.90 + 0.10 * sin(uv.x * 26.0));
        let d = min(min(f.x, 1.0 - f.x), min(f.y, 1.0 - f.y)) * ps;
        edge = 1.0 - smoothstep(0.028, 0.028 + aa, d);
        let bevel = smoothstep(0.03, 0.03 + aa, d) * (1.0 - smoothstep(0.06, 0.06 + aa, d));
        base = base + vec3<f32>(0.10, 0.12, 0.14) * bevel;
        let sheen = step(0.84, fract((uv.x + uv.y) * 0.21 + hm));
        base = base + vec3<f32>(0.07, 0.08, 0.09) * sheen;
        let rv = length(min(f, vec2<f32>(1.0) - f) * ps - vec2<f32>(0.14, 0.14));
        let rivet = 1.0 - smoothstep(0.035, 0.035 + aa, rv);
        base = mix(base, vec3<f32>(0.86, 0.91, 0.96), rivet);
        base = mix(base, vec3<f32>(0.13, 0.17, 0.24), 0.9 * edge);
    }
    if (m >= 1 && m <= 3) {
        // Cadre de la pièce, sur la grille de 4 m.
        let fr = max(line(uv.x, 4.0, 0.075, aa), line(uv.y, 4.0, 0.075, aa));
        edge = max(edge, fr);
        base = mix(base, i.col.rgb * 0.55, fr);
        // Fissures quand la pièce est abîmée.
        let dmg = 1.0 - i.col.a;
        let crack = line(uv.x + 0.22 * sin(uv.y * 5.0) + 0.08 * sin(uv.y * 17.0), 1.37, 0.006 + 0.014 * dmg, aa)
            * step(0.5, vnoise(uv * 0.9 + vec2<f32>(3.0, 7.0)));
        base = mix(base, base * 0.42, crack * smoothstep(0.08, 0.5, dmg));
        base = base * (1.0 - 0.22 * dmg);
        // Pièce en cours de construction : plan bleu qui se remplit élément par élément.
        if (i.extra.y > 0.0) {
            let progress = (time - i.extra.x) / i.extra.y;
            if (cell * 0.92 + 0.04 > progress) {
                let px = floor(i.clip.xy);
                let checker = px.x + px.y - 2.0 * floor((px.x + px.y) * 0.5);
                if (edge < 0.5 && checker > 0.5) {
                    discard;
                }
                let bp = mix(vec3<f32>(0.42, 0.72, 1.0), vec3<f32>(0.70, 0.88, 1.0), edge);
                return vec4<f32>(mix(bp, vec3<f32>(0.9, 0.96, 1.0), fr), 1.0);
            }
        }
    } else if (m >= 9 && m <= 11) {
        // Pièces construites élément par élément : la forme vient de la géométrie,
        // le shader n'ajoute que le grain de la matière.
        if (i.extra.y > 0.5 && time < i.extra.x) {
            // Élément pas encore posé : fantôme bleu translucide.
            let px = floor(i.clip.xy);
            let checker = px.x + px.y - 2.0 * floor((px.x + px.y) * 0.5);
            if (checker > 0.5) {
                discard;
            }
            return vec4<f32>(0.50, 0.76, 1.0, 1.0);
        }
        // Un seul bruit par pixel et par matériau.
        if (m == 9) {
            let g = vnoise(uv * vec2<f32>(9.0, 9.0) + uv.yx * 17.0);
            base = base * (0.82 + 0.34 * g);
        } else if (m == 10) {
            let g = vnoise(uv * 9.0);
            base = base * (0.86 + 0.26 * g) + vec3<f32>(0.06, 0.03, 0.02) * step(0.74, g);
        } else {
            let g = vnoise(uv * vec2<f32>(1.8, 15.0));
            base = base * (0.84 + 0.22 * g) * (1.0 - 0.16 * step(0.80, g));
        }
    } else if (m == 13) {
        // Élément de construction texturé : col = (u, v, couche de texture, teinte).
        if (i.extra.y > 0.5 && time < i.extra.x) {
            let px = floor(i.clip.xy);
            let checker = px.x + px.y - 2.0 * floor((px.x + px.y) * 0.5);
            if (checker > 0.5) {
                discard;
            }
            return vec4<f32>(0.50, 0.76, 1.0, 1.0);
        }
        let t = textureSampleGrad(prop_tex, model_samp, i.col.xy, i32(i.col.z + 0.5), tdx, tdy);
        if (t.a < 0.5) {
            discard;
        }
        // col.a = teinte (0 à 1) + 2 × numéro de coloris : tôles peintes, briques plus claires.
        let id = i32(floor(i.col.a * 0.5));
        let shade = i.col.a - 2.0 * f32(id);
        var rgb = t.rgb;
        if (id > 0) {
            // Tôles (1 à 5) et briques (6 à 8) : la texture ne garde que son relief, la
            // couleur vient du coloris. Bois (9) : simplement éclairci et réchauffé.
            let lum = dot(t.rgb, vec3<f32>(0.30, 0.59, 0.11));
            var gain = 3.9;
            var amount = 0.80;
            if (id >= 9) {
                gain = 2.9;
                amount = 0.50;
            } else if (id >= 6) {
                gain = 3.7;
                amount = 0.75;
            }
            rgb = mix(t.rgb, min(kit_tint(id) * lum * gain, vec3<f32>(1.0, 1.0, 1.0)), amount);
        }
        base = rgb * shade * 1.15;
    } else if (m == 4) {
        // Plateforme : grandes plaques de métal sombre cloutées.
        if (an.y > 0.6 && i.wpos.y > -0.01) {
            let p = i.wpos.xz;
            let plate = floor(p / 4.0);
            base = base * (0.88 + 0.18 * hash2(plate));
            // Clous en relief, estompés au loin pour éviter le moiré.
            let near = 1.0 - smoothstep(0.02, 0.10, aa);
            if (near > 0.0) {
                let q = fract(p / 0.4) - vec2<f32>(0.5, 0.5);
                let stud = 1.0 - smoothstep(0.20, 0.26, length(q));
                let lit = clamp(0.5 - (q.x + q.y) * 2.2, 0.0, 1.0);
                base = base * (1.0 + near * stud * (0.34 * lit - 0.10));
            }
            // Joints entre plaques, et joint plus fin au milieu de chacune.
            let seam = max(line(p.x, 4.0, 0.035, aa), line(p.y, 4.0, 0.035, aa));
            let sub = max(line(p.x + 2.0, 4.0, 0.012, aa), line(p.y + 2.0, 4.0, 0.012, aa));
            base = mix(base, base * 0.35, max(seam, 0.5 * sub));
            // Liseré néon au bord et cercles lumineux des points d'apparition.
            let edge = min(min(p.x, 80.0 - p.x), min(p.y, 80.0 - p.y));
            let neon = vec3<f32>(0.20, 0.72, 1.0);
            base = mix(base, neon * 1.6, (1.0 - smoothstep(0.10, 0.10 + aa, abs(edge - 0.6))));
            let pads = array<vec2<f32>, 4>(vec2<f32>(10.0, 42.0), vec2<f32>(70.0, 42.0), vec2<f32>(42.0, 10.0), vec2<f32>(42.0, 70.0));
            let cols = array<vec3<f32>, 4>(vec3<f32>(0.20, 0.60, 1.0), vec3<f32>(1.0, 0.32, 0.26), vec3<f32>(0.22, 0.85, 0.40), vec3<f32>(1.0, 0.80, 0.16));
            // Les plots sont tous à 30-32 m du centre : inutile d'y penser ailleurs.
            if (max(abs(p.x - 40.0), abs(p.y - 40.0)) > 26.0) {
                let pulse = 0.8 + 0.2 * sin(time * 2.5);
                for (var k = 0; k < 4; k = k + 1) {
                    let d = length(p - pads[k]);
                    base = mix(base, cols[k] * 1.5 * pulse, 1.0 - smoothstep(0.07, 0.07 + aa, abs(d - 1.3)));
                    base = mix(base, cols[k] * 0.9, 0.35 * (1.0 - smoothstep(1.2, 1.3, d)));
                }
            }
        } else {
            // Flancs et dessous de la plateforme.
            base = vec3<f32>(0.10, 0.11, 0.14) * (0.8 + 0.2 * step(0.5, fract(i.wpos.y * 1.2)));
        }
    } else if (m == 7) {
        // Mer : reflets doux, et reflet du ciel en vue rasante.
        let w = vnoise(uv * 0.03 + vec2<f32>(time * 0.04, time * 0.025));
        base = base * (0.92 + 0.16 * w);
        let glint = smoothstep(0.70, 0.78, vnoise(vec2<f32>(uv.x * 0.02 + time * 0.02, uv.y * 0.16 - time * 0.015)));
        base = base + vec3<f32>(0.08, 0.10, 0.10) * glint;
        let fres = pow(1.0 - max(v.y, 0.0), 4.0);
        if (u.sun.w > 1.5) {
            // Jour : eau turquoise, vaguelettes claires qui défilent, reflet du ciel au loin.
            let p7 = i.wpos.xz;
            let w1 = vnoise(p7 * 0.22 + vec2<f32>(time * 0.35, time * 0.21));
            let w2 = vnoise(p7 * 0.09 - vec2<f32>(time * 0.12, time * 0.18));
            base = mix(vec3<f32>(0.07, 0.50, 0.72), vec3<f32>(0.14, 0.64, 0.80), 0.5 * w2 + 0.5 * fbm(p7 * 0.04 + vec2<f32>(time * 0.03, 0.0)));
            let crest = smoothstep(0.66, 0.74, w1) * (1.0 - smoothstep(0.02, 0.5, aa));
            base = base + vec3<f32>(0.30, 0.34, 0.32) * crest;
            base = mix(base, vec3<f32>(0.62, 0.84, 0.98), 0.55 * fres);
        } else {
            base = mix(base, HORIZON, 0.75 * fres);
        }
    } else if (m >= 14) {
        // Décor de l'île. Le détail fin s'efface au loin pour ne pas scintiller.
        let near = 1.0 - smoothstep(0.03, 0.30, aa);
        if (m == 14) {
            // Terrain : col.rgb = teinte de l'herbe du lieu, col.a = proximité d'un chemin.
            let p = i.wpos.xz;
            let big = fbm(p * 0.035);
            let mid = vnoise(p * 0.45);
            let fine = vnoise(p * vec2<f32>(7.0, 9.0));
            // Herbe vive, par grandes taches peintes.
            var g = base * vec3<f32>(0.86, 0.98, 0.80) * (0.80 + 0.42 * big);
            // Plaques d'herbe plus sèche, touffes plus sombres.
            g = mix(g, g * vec3<f32>(1.16, 1.06, 0.74), smoothstep(0.52, 0.80, vnoise(p * 0.11 + vec2<f32>(31.0, 7.0))));
            g = g * (0.90 + 0.20 * mid) * (1.0 + (fine - 0.5) * 0.34 * near);
            let tuft = smoothstep(0.66, 0.80, vnoise(p * 2.6)) * near;
            g = g * (1.0 - 0.16 * tuft);
            // Petites fleurs par semis.
            let fl = hash2(floor(p * 3.0));
            let meadow = smoothstep(0.60, 0.75, vnoise(p * 0.06 + vec2<f32>(5.0, 9.0)));
            let dot_ = 1.0 - smoothstep(0.10, 0.18, length(fract(p * 3.0) - vec2<f32>(0.5, 0.5)));
            g = mix(g, mix(vec3<f32>(0.98, 0.92, 0.50), vec3<f32>(0.95, 0.95, 0.98), step(0.985, fl)), step(0.97, fl) * dot_ * meadow * near);
            // Herbe peinte, à deux échelles croisées pour qu'on ne voie pas le motif se répéter.
            let gt = mix(tile(0.0, p / 3.4, wdx / 3.4, wdy / 3.4), tile(0.0, p.yx / 11.0 + vec2<f32>(0.37, 0.11), wdx.yx / 11.0, wdy.yx / 11.0), 0.45);
            g = g * mix(vec3<f32>(1.0), gt, 0.72);
            // Chemin de terre battue, avec deux ornières. Son bord suit le relief de la texture :
            // l'herbe s'avance dans les creux de la terre au lieu d'un fondu flou.
            let dt = tile(1.0, p / 4.6, wdx / 4.6, wdy / 4.6);
            let wob = (fbm(p * 0.35) - 0.45) * 0.10 + (dot(dt, vec3<f32>(0.333)) - 1.0) * 0.045;
            // Tracé lu dans la carte des routes : net et continu, quelle que soit la maille du relief.
            let rd = road_at(p);
            let ra = 1.0 - rd.x / 16.0;
            let road = smoothstep(0.745, 0.765, ra + wob);
            var dirt = vec3<f32>(0.58, 0.45, 0.29) * (0.80 + 0.32 * vnoise(p * 1.3)) * (1.0 + (vnoise(p * 11.0) - 0.5) * 0.26 * near);
            dirt = dirt * (1.0 - 0.14 * smoothstep(0.80, 0.84, ra + wob) * (1.0 - smoothstep(0.87, 0.91, ra + wob)));
            dirt = dirt * dt;
            let pc = floor(p * 4.0);
            let pebble = step(0.90, hash2(pc)) * (1.0 - smoothstep(0.10, 0.20, length(fract(p * 4.0) - vec2<f32>(0.3, 0.3) - 0.4 * vec2<f32>(hash2(pc + vec2<f32>(3.0, 1.0)), hash2(pc + vec2<f32>(1.0, 7.0)))))) * near * near;
            dirt = mix(dirt, vec3<f32>(0.66, 0.63, 0.58), pebble * 0.7);
            g = mix(g, dirt, road);
            // Roche à nu sur les pentes, en strates.
            let slope = 1.0 - n.y;
            // Pas de roche sur les berges : elles restent en herbe et en sable.
            let rockw = smoothstep(0.17, 0.26, slope + (mid - 0.5) * 0.09 + (dot(gt, vec3<f32>(0.333)) - 1.0) * -0.05) * smoothstep(2.0, 5.0, i.wpos.y);
            let strata = fbm(vec2<f32>(p.x * 0.25 + p.y * 0.10, i.wpos.y * 1.6));
            // Talus de terre sur les pentes moyennes, roche grise sur les plus raides.
            var rock = mix(vec3<f32>(0.56, 0.45, 0.31), vec3<f32>(0.56, 0.53, 0.49), smoothstep(0.30, 0.48, slope)) * (0.86 + 0.24 * strata);
            if (rockw > 0.01) {
                // Falaise dessinée : grandes dalles anguleuses couchées, chacune d'une teinte,
                // séparées par un joint sombre et bordées d'un liseré clair.
                let sl = slabs(vec2<f32>(p.x * 0.21 + p.y * 0.15, i.wpos.y * 0.50) + vec2<f32>(strata * 0.8, 0.0));
                let gap = sl.y - sl.x;
                rock = rock * (0.86 + 0.24 * sl.z) * (0.72 + 0.28 * smoothstep(0.0, 0.07, gap));
                rock = rock * (1.0 + 0.16 * (1.0 - smoothstep(0.07, 0.20, gap)) * smoothstep(0.03, 0.07, gap));
                rock = rock * (1.0 - 0.07 * line(i.wpos.y + strata * 1.5, 0.8, 0.03, aa) * near);
                rock = rock * mix(vec3<f32>(1.0), tile(3.0, uv / 5.0, udx / 5.0, udy / 5.0), 0.22);
            }
            g = mix(g, rock, rockw);
            // Neige sur les sommets : elle tient sur le plat, la roche perce sur les pentes raides.
            let snow = smoothstep(72.0, 84.0, i.wpos.y + (mid - 0.5) * 12.0) * (1.0 - smoothstep(0.30, 0.52, slope));
            g = mix(g, vec3<f32>(0.93, 0.96, 1.0) * (0.92 + 0.10 * vnoise(p * 0.5)), snow);
            // Sable des rives, sable mouillé, puis fond de l'eau.
            let hh = i.wpos.y + (mid - 0.5) * 0.6;
            let sand = vec3<f32>(0.87, 0.79, 0.57) * (0.94 + 0.10 * vnoise(p * 2.0)) * tile(2.0, p / 6.0, wdx / 6.0, wdy / 6.0);
            g = mix(g, sand, 1.0 - smoothstep(0.9, 1.8, hh));
            g = mix(g, sand * vec3<f32>(0.62, 0.66, 0.66), 1.0 - smoothstep(-0.05, 0.35, i.wpos.y));
            // Sous l'eau : turquoise clair près du bord, plus sombre au fond, avec les reflets
            // mouvants de la surface sur le sable.
            let depth = clamp(-i.wpos.y / 4.0, 0.0, 1.0);
            g = mix(g, mix(vec3<f32>(0.52, 0.78, 0.70), vec3<f32>(0.08, 0.26, 0.40), depth), smoothstep(0.0, 0.25, depth));
            let ripple = vnoise(p * 1.1 + vec2<f32>(time * 0.45, time * 0.2)) * vnoise(p * 1.6 - vec2<f32>(time * 0.3, time * 0.5));
            g = g + vec3<f32>(0.30, 0.34, 0.26) * smoothstep(0.26, 0.42, ripple) * step(i.wpos.y, 0.0) * (1.0 - depth) * near;
            // Écume : un liseré blanc qui va et vient au bord de l'eau.
            let tide = 0.07 * sin(time * 1.3 + vnoise(p * 0.2) * 6.0);
            let foam = (1.0 - smoothstep(0.02, 0.07, abs(i.wpos.y - 0.10 - tide))) * (0.6 + 0.4 * vnoise(p * 3.0 + vec2<f32>(time * 0.6, 0.0)));
            g = mix(g, vec3<f32>(1.0, 1.0, 1.0), foam * 0.9);
            // Pistes des stations-service : dalle de béton clair, tachée d'huile près des pompes,
            // bordée d'une ligne blanche. La route, dessinée ensuite, garde ses marquages.
            if (rd.w < 4.6 && i.wpos.y > 0.15) {
                var slab2 = vec3<f32>(0.50, 0.50, 0.48) * (0.90 + 0.16 * vnoise(p * 1.4)) * (1.0 + (vnoise(p * 15.0) - 0.5) * 0.14 * near);
                slab2 = slab2 * (1.0 - 0.20 * max(line(p.x, 4.0, 0.03, aa), line(p.y, 4.0, 0.03, aa)) * near);
                slab2 = mix(slab2, slab2 * 0.62, smoothstep(0.62, 0.80, vnoise(p * 0.55 + vec2<f32>(3.0, 8.0))) * 0.6);
                slab2 = mix(slab2, vec3<f32>(0.92, 0.92, 0.90), (1.0 - smoothstep(0.07, 0.07 + aa, abs(rd.w - 3.75))) * 0.8);
                g = mix(g, slab2, 1.0 - smoothstep(4.0, 4.0 + aa + 0.06, rd.w));
            }
            // Route goudronnée entre deux lieux : accotement de gravier, chaussée, bandes de
            // rive blanches, ligne jaune. Un chemin qui la rejoint s'arrête à son bord.
            if (rd.y < 5.2 && i.wpos.y > 0.15) {
                let gravel = vec3<f32>(0.52, 0.50, 0.46) * (0.86 + 0.22 * vnoise(p * 2.3)) * (1.0 + (vnoise(p * 17.0) - 0.5) * 0.25 * near);
                g = mix(g, gravel, 1.0 - smoothstep(4.15 + wob * 4.0, 4.45 + wob * 4.0, rd.y));
            }
            if (rd.y < 4.2 && i.wpos.y > 0.15) {
                var tar2 = vec3<f32>(0.25, 0.26, 0.29) * (0.86 + 0.24 * vnoise(p * 1.7)) * (1.0 + (vnoise(p * 13.0) - 0.5) * 0.20 * near);
                tar2 = mix(tar2, tar2 * 1.18, step(0.72, vnoise(p * 0.13 + vec2<f32>(9.0, 4.0))) * 0.5);
                tar2 = tar2 * (1.0 - 0.22 * line(p.x + p.y * 0.4 + 1.3 * vnoise(p * 0.35), 6.1, 0.02, aa) * step(0.60, vnoise(p * 0.2)) * near);
                tar2 = mix(tar2, vec3<f32>(0.90, 0.90, 0.88), (1.0 - smoothstep(0.06, 0.06 + aa, abs(rd.y - 3.25))) * 0.8);
                tar2 = mix(tar2, vec3<f32>(0.96, 0.80, 0.16), (1.0 - smoothstep(0.09, 0.09 + aa, abs(rd.z))) * step(rd.y, 1.5));
                g = mix(g, tar2, 1.0 - smoothstep(3.6, 3.6 + aa + 0.06, rd.y));
            }
            // Rues des villes : extra = distance aux axes nord-sud et est-ouest de la ville.
            // L'écart à l'axe d'une vraie rue varie d'un mètre par mètre parcouru. Entre un point
            // de rue et un point sans rue, la valeur calculée par la carte graphique varie bien plus
            // vite et passerait par zéro : ce serait une fausse rue, on l'écarte.
            var ex = abs(i.extra.x);
            var ey = abs(i.extra.y);
            if (sdx.x > swd.x * 1.5 + 0.0001) {
                ex = 99.0;
            }
            if (sdx.y > swd.y * 1.5 + 0.0001) {
                ey = 99.0;
            }
            let sd = min(ex, ey);
            if (sd < 7.5) {
                // Trottoir en dalles claires, bordure, puis chaussée goudronnée.
                var slab = vec3<f32>(0.74, 0.73, 0.70) * (0.92 + 0.12 * hash2(floor(p / 2.0)));
                slab = slab * (1.0 - 0.30 * max(line(p.x, 2.0, 0.025, aa), line(p.y, 2.0, 0.025, aa)) * near);
                var tar = vec3<f32>(0.25, 0.26, 0.29) * (0.86 + 0.24 * vnoise(p * 1.7)) * (1.0 + (vnoise(p * 13.0) - 0.5) * 0.20 * near);
                // Fissures et rapiéçages.
                tar = tar * (1.0 - 0.25 * line(p.x + 1.3 * vnoise(p * 0.35), 5.3, 0.02, aa) * step(0.55, vnoise(p * 0.2)) * near);
                tar = mix(tar, tar * 1.18, step(0.72, vnoise(p * 0.13 + vec2<f32>(9.0, 4.0))) * 0.5);
                // Ligne jaune en pointillés au milieu, sauf au carrefour.
                var along = p.y;
                if (ey < ex) {
                    along = p.x;
                }
                let junction = step(max(ex, ey), 4.6);
                let dashes = (1.0 - smoothstep(0.10, 0.10 + aa, sd)) * step(fract(along / 5.0), 0.55) * (1.0 - junction);
                tar = mix(tar, vec3<f32>(0.96, 0.80, 0.16), dashes);
                // Bande blanche le long de la bordure.
                tar = mix(tar, vec3<f32>(0.90, 0.90, 0.88), (1.0 - smoothstep(0.05, 0.05 + aa, abs(sd - 3.55))) * 0.8);
                let kerb = 1.0 - smoothstep(0.10, 0.10 + aa, abs(sd - 4.0));
                var paved = mix(tar, slab, smoothstep(4.0, 4.0 + aa, sd));
                paved = mix(paved, vec3<f32>(0.52, 0.52, 0.50), kerb);
                g = mix(g, paved, 1.0 - smoothstep(6.0, 6.0 + aa + 0.05, sd));
            }
            base = g;
        } else if (m == 15) {
            // Bardage : lames horizontales qui se recouvrent.
            let b = uv.y / 0.24;
            let f = fract(b);
            let hb = hash1(floor(b) + floor(uv.x / 3.1) * 7.0);
            base = base * (0.90 + 0.12 * f) * (0.94 + 0.10 * hb);
            base = base * (1.0 - 0.42 * near * (1.0 - smoothstep(0.0, 0.10, f)));
            base = base * (0.95 + 0.10 * vnoise(uv * vec2<f32>(2.5, 46.0)) * near);
        } else if (m == 16) {
            // Mur de pierre ou de brique peint : la teinte vient du bâtiment.
            base = base * tile(5.0, uv / 2.2, udx / 2.2, udy / 2.2) * (0.94 + 0.12 * vnoise(uv * 0.7));
        } else if (m == 17) {
            // Tuiles plates : rangs décalés, chaque tuile un peu différente.
            let th = 0.36;
            let tw = 0.44;
            let row = floor(uv.y / th);
            let tx = (uv.x + tw * 0.5 * (row - 2.0 * floor(row / 2.0))) / tw;
            let f = vec2<f32>(fract(tx), fract(uv.y / th));
            let ht = hash2(vec2<f32>(floor(tx), row));
            var t = base * (0.80 + 0.36 * ht);
            let fy = min(f.y, 1.0 - f.y);
            t = t * (1.0 - 0.38 * (1.0 - smoothstep(0.0, 0.14, fy)));
            t = t * (1.0 - 0.25 * (1.0 - smoothstep(0.0, 0.05 + aa, min(f.x, 1.0 - f.x) * tw)));
            base = mix(base * 0.92, t, near * 0.85 + 0.15) * (0.92 + 0.14 * vnoise(uv * 0.5));
        } else if (m == 18) {
            // Tôle ondulée : nervures, joints de plaques, coulures de rouille.
            let rib = 0.5 + 0.5 * sin(uv.x * 26.0);
            base = base * (0.84 + 0.20 * mix(0.5, rib, near));
            base = base * (1.0 - 0.30 * line(uv.y, 2.0, 0.015, aa) * near);
            let rust = smoothstep(0.62, 0.86, vnoise(vec2<f32>(uv.x * 1.6, uv.y * 0.35) + vec2<f32>(3.0, 11.0)));
            base = mix(base, vec3<f32>(0.46, 0.27, 0.16), rust * 0.42);
        } else if (m == 19) {
            // Crépi.
            base = base * (0.91 + 0.14 * fbm(uv * 1.3)) * (1.0 + (vnoise(uv * 38.0) - 0.5) * 0.10 * near);
            base = mix(base, base * vec3<f32>(0.80, 0.78, 0.72), smoothstep(0.60, 0.90, vnoise(uv * vec2<f32>(0.9, 0.35) + vec2<f32>(9.0, 2.0))) * 0.35);
        } else if (m == 20) {
            // Écorce : stries verticales.
            let g2 = vnoise(vec2<f32>((i.wpos.x + i.wpos.z) * 9.0, i.wpos.y * 1.3));
            base = base * (0.84 + 0.26 * mix(0.5, g2, near)) * tile(6.0, uv.yx / 1.4, udx.yx / 1.4, udy.yx / 1.4);
        } else if (m == 21) {
            // Feuillage : grandes masses claires et sombres, et de près un semis de feuilles
            // (une cellule par feuille, claire au centre, sombre entre deux feuilles).
            let q = i.wpos.xz * 1.1 + vec2<f32>(i.wpos.y * 0.9, i.wpos.y * 0.6);
            let blot = vnoise(q);
            base = base * vec3<f32>(0.96, 1.08, 0.90) * (0.82 + 0.34 * blot);
            if (i.col.a > 1.5 && near > 0.02) {
                let lp = uv * 4.4 + vec2<f32>(blot * 0.7, blot * 0.4);
                let cell = floor(lp);
                let fr = fract(lp);
                var best = 9.0;
                var id = 0.5;
                for (var cj = -1; cj <= 1; cj = cj + 1) {
                    for (var ck = -1; ck <= 1; ck = ck + 1) {
                        let g = vec2<f32>(f32(ck), f32(cj));
                        let h = vec2<f32>(hash2(cell + g), hash2(cell + g + vec2<f32>(31.7, 11.3)));
                        let dv = g + h - fr;
                        let d = length(dv * vec2<f32>(1.0, 0.72 + 0.5 * h.y));
                        if (d < best) {
                            best = d;
                            id = h.x;
                        }
                    }
                }
                let leafc = (0.72 + 0.46 * id) * (1.18 - 0.52 * smoothstep(0.16, 0.60, best));
                base = base * mix(1.0, leafc, near * 0.85);
                base = base + vec3<f32>(0.07, 0.09, 0.01) * (1.0 - smoothstep(0.0, 0.22, best)) * id * near;
            } else {
                base = base * mix(vec3<f32>(1.0), tile(7.0, uv / 2.4, udx / 2.4, udy / 2.4), 0.8);
            }
        } else if (m == 22) {
            // Pierre : teinte presque unie, strates discrètes, mousse sur le dessus.
            let q = vec2<f32>(i.wpos.x + i.wpos.z * 0.6, i.wpos.y * 1.7 + i.wpos.z * 0.4);
            let f2 = fbm(q * 0.7);
            base = base * (0.90 + 0.18 * f2) * (1.0 + (vnoise(q * 11.0) - 0.5) * 0.08 * near);
            base = base * mix(vec3<f32>(1.0), tile(4.0, uv / 3.2, udx / 3.2, udy / 3.2), 0.38);
            base = base * (1.0 - 0.10 * line(i.wpos.y + f2 * 0.5, 0.55, 0.02, aa) * near * (1.0 - abs(n.y)));
            if (max(i.extra.x, i.extra.y) > 0.5) {
                // Blocs taillés : arêtes usées plus claires, creux des faces un peu plus sombres.
                let ed = min(min(i.extra.x, i.extra.y), i.col.a) - 1.0;
                let worn = 1.0 - smoothstep(0.0, 0.05 + 0.06 * vnoise(q * 5.0), ed);
                base = base * (0.93 + 0.07 * smoothstep(0.0, 0.30, ed));
                base = mix(base, base * 1.32 + vec3<f32>(0.03), worn * 0.8 * (0.25 + 0.75 * near));
            }
            base = mix(base, vec3<f32>(0.36, 0.46, 0.28), smoothstep(0.55, 0.9, n.y) * smoothstep(0.50, 0.72, vnoise(q * 0.8 + vec2<f32>(4.0, 4.0))) * 0.55);
        } else if (m == 23) {
            // Plancher : lames, joints et bouts.
            let pw = 0.28;
            let pi2 = floor(uv.x / pw);
            let hp2 = hash1(pi2);
            base = base * (0.84 + 0.26 * hash1(pi2 * 3.1 + floor((uv.y + hp2 * 4.0) / 1.9)));
            base = base * mix(vec3<f32>(1.0), tile(6.0, uv.yx / 1.8, udx.yx / 1.8, udy.yx / 1.8), 0.55);
            let seam = max(line(uv.x, pw, 0.008, aa), line(uv.y + hp2 * 4.0, 1.9, 0.008, aa));
            base = mix(base, base * 0.50, seam * near);
        } else if (m == 24) {
            // Rondins empilés.
            let b = uv.y / 0.42;
            let f = fract(b);
            let hb = hash1(floor(b));
            base = base * (0.58 + 0.56 * sin(f * 3.14159)) * (0.92 + 0.14 * hb);
            base = base * (0.90 + 0.18 * vnoise(vec2<f32>(uv.x * 1.6 + hb * 9.0, uv.y * 30.0)) * near);
        }
    } else if (m == 8) {
        // Rampes fixes de la carte : métal noir lisse, fines stries, liseré bleu néon.
        base = base * (0.92 + 0.08 * step(0.5, fract(i.wpos.y * 4.0)));
        let fr8 = max(line(uv.x, 4.0, 0.09, aa), line(uv.y, 4.0, 0.09, aa));
        base = mix(base, vec3<f32>(0.20, 0.75, 1.0) * 1.5, fr8);
    }

    // Éclairage doux : soleil chaud, ambiance bleutée du ciel, ombres portées.
    let sun = normalize(u.sun.xyz);
    let ndl = dot(n, sun);
    // Une face qui tourne le dos à la lumière est de toute façon dans l'ombre.
    var sh = 0.0;
    if (ndl > 0.0) {
        sh = shadow(i.wpos, n);
    }
    let direct = max(ndl, 0.0) * sh;
    // Nuit dans l'espace : lumière principale chaude et rasante, ambiance bleu-violet.
    var amb = mix(vec3<f32>(0.34, 0.32, 0.42), vec3<f32>(0.50, 0.54, 0.74), n.y * 0.5 + 0.5);
    if (u.sun.w > 1.5) {
        amb = day_amb(n);
    }
    // Occlusion ambiante : quatre lectures voisines pour lisser le grain de la mi-résolution.
    let auv = i.clip.xy / u.tex.yz;
    let ao_o = 1.6 / u.tex.yz;
    let ao = 0.25 * (textureSampleLevel(ao_tex, atlas_samp, auv + ao_o, 0.0).r + textureSampleLevel(ao_tex, atlas_samp, auv - ao_o, 0.0).r
        + textureSampleLevel(ao_tex, atlas_samp, auv + vec2<f32>(ao_o.x, -ao_o.y), 0.0).r + textureSampleLevel(ao_tex, atlas_samp, auv + vec2<f32>(-ao_o.x, ao_o.y), 0.0).r);
    amb = amb * (0.30 + 0.70 * ao);
    var c = base * (amb * 0.72 + vec3<f32>(1.0, 0.95, 0.86) * direct * 0.78);
    if (u.sun.w > 1.5 && m != 7) {
        // Lumière rebondie par le sol : les faces tournées vers le bas se réchauffent.
        amb = amb + vec3<f32>(0.16, 0.11, 0.04) * (0.5 - n.y * 0.5) * ao;
        // Jour, style dessin animé : passage ombre-lumière resserré, soleil chaud.
        let lit = smoothstep(0.0, 0.42, ndl) * sh;
        c = base * (amb * 0.60 + vec3<f32>(1.10, 0.98, 0.78) * lit * 0.80);
        if (m == 21) {
            // Feuilles traversées par le soleil : le côté à contre-jour s'éclaire en jaune-vert.
            c = c + base * vec3<f32>(0.50, 0.58, 0.10) * max(-ndl, 0.0) * 0.32;
        }
    }
    if (u.fires[0].w > 0.0 && m != 7 && m != 5) {
        c = c + base * fire_light(i.wpos, n) * 2.4;
    }
    if (m == 0) {
        let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0);
        c = c + vec3<f32>(0.22, 0.27, 0.34) * rim * 0.55;
    }
    if (m == 4) {
        let hv4 = normalize(sun + v);
        c = c + vec3<f32>(0.10, 0.10, 0.11) * pow(max(dot(n, hv4), 0.0), 24.0) * sh;
    }
    if (m == 3 || m == 8 || m == 11 || m == 18) {
        let hv = normalize(sun + v);
        c = c + vec3<f32>(0.30, 0.30, 0.28) * pow(max(dot(n, hv), 0.0), 48.0) * sh;
    }
    let dist = length(u.cam.xyz - i.wpos);
    let fog = fog_amount(dist);
    if (u.sun.w > 1.5) {
        // Couleurs franches : saturation relevée avant la brume.
        let l = dot(c, vec3<f32>(0.30, 0.59, 0.11));
        c = max(mix(vec3<f32>(l), c, 1.16), vec3<f32>(0.0));
    }
    c = mix(c, fog_color(), fog);
    var alpha = select(i.col.a, 1.0, (m >= 1 && m <= 3) || m >= 13);
    if (m == 7) {
        // Eau : on voit le fond quand on la regarde d'en haut, elle se referme en vue rasante.
        alpha = mix(0.50, 0.94, pow(1.0 - max(v.y, 0.0), 3.0));
    }
    return vec4<f32>(c, alpha);
}

@fragment
fn fs_model(i: MOut) -> @location(0) vec4<f32> {
    let layer = i32(i.layer + 0.5);
    let prop = textureSample(prop_tex, model_samp, i.uv, min(layer, 99)).rgb;
    let chr = textureSample(char_tex, model_samp, i.uv, max(layer - 100, 0)).rgb;
    let base = select(prop, chr, layer >= 100);
    var n = normalize(i.nrm);
    let v = normalize(u.cam.xyz - i.wpos);
    if (dot(n, v) < 0.0) {
        n = -n;
    }
    let sun = normalize(u.sun.xyz);
    let ndl = dot(n, sun);
    var sh = 0.0;
    if (ndl > 0.0) {
        sh = shadow(i.wpos, n);
    }
    // Éclairage doux de dessin animé : la texture reste lisible même à l'ombre.
    let direct = smoothstep(0.0, 0.45, ndl) * sh;
    var amb = mix(vec3<f32>(0.40, 0.38, 0.48), vec3<f32>(0.56, 0.60, 0.78), n.y * 0.5 + 0.5);
    if (u.sun.w > 1.5) {
        amb = day_amb(n) * 0.9;
    }
    var c = base * (amb * 0.95 + vec3<f32>(1.0, 0.95, 0.86) * direct * 0.75);
    if (u.fires[0].w > 0.0) {
        c = c + base * fire_light(i.wpos, n) * 2.4;
    }
    let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0);
    c = c + vec3<f32>(0.22, 0.27, 0.34) * rim * 0.35;
    let dist = length(u.cam.xyz - i.wpos);
    let fog = fog_amount(dist);
    if (u.sun.w > 1.5) {
        let l = dot(c, vec3<f32>(0.30, 0.59, 0.11));
        c = max(mix(vec3<f32>(l), c, 1.18), vec3<f32>(0.0));
    }
    return vec4<f32>(mix(c, fog_color(), fog), 1.0);
}

// ---------------------------------------------------------------- ciel

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vi: u32) -> SkyOut {
    var o: SkyOut;
    let p = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u)) * 2.0 - vec2<f32>(1.0, 1.0);
    o.clip = vec4<f32>(p, 1.0, 1.0);
    o.ndc = p;
    return o;
}

// Fond du ciel (dégradé, nébuleuse, astre) : coûteux, donc calculé une seule fois au
// démarrage dans une texture panoramique.
fn sky_base(dir: vec3<f32>) -> vec3<f32> {
    let sun = normalize(u.sun.xyz);
    var c = mix(HORIZON, ZENITH, pow(abs(dir.y), 0.5));
    let np = dir.xz / (abs(dir.y) + 0.35) + vec2<f32>(3.0, 1.0) * sign(dir.y);
    let cloud = fbm(np * 1.3);
    let neb = smoothstep(0.42, 0.85, cloud);
    let neb2 = smoothstep(0.50, 0.90, vnoise(np * 1.7 + vec2<f32>(7.0, 2.0)) * 0.6 + cloud * 0.4);
    c = c + vec3<f32>(0.34, 0.10, 0.46) * neb * 0.36 + vec3<f32>(0.10, 0.14, 0.44) * neb2 * 0.26;
    let sd = dot(dir, sun);
    c = c + vec3<f32>(1.0, 0.92, 0.80) * pow(max(sd, 0.0), 900.0) * 1.2 + vec3<f32>(0.6, 0.5, 0.7) * pow(max(sd, 0.0), 40.0) * 0.10;
    return c;
}

const PI: f32 = 3.14159265;

@fragment
fn fs_sky_bake(i: BlitOut) -> @location(0) vec4<f32> {
    let lon = (i.uv.x - 0.5) * 2.0 * PI;
    let lat = (0.5 - i.uv.y) * PI;
    let dir = vec3<f32>(cos(lat) * sin(lon), sin(lat), cos(lat) * cos(lon));
    return vec4<f32>(sky_base(dir), 1.0);
}

@fragment
fn fs_sky(i: SkyOut) -> @location(0) vec4<f32> {
    let far = u.inv_vp * vec4<f32>(i.ndc, 1.0, 1.0);
    let dir = normalize(far.xyz / far.w - u.cam.xyz);
    // Une lecture de texture remplace tout le calcul de la nébuleuse.
    let uv = vec2<f32>(atan2(dir.x, dir.z) / (2.0 * PI) + 0.5, 0.5 - asin(clamp(dir.y, -1.0, 1.0)) / PI);
    var c = textureSampleLevel(sky_tex, atlas_samp, uv, 0.0).rgb;
    if (u.sun.w > 1.5) {
        // Jour : dégradé bleu, halo du soleil, horizon brumeux.
        let up = max(dir.y, 0.0);
        var sky = mix(vec3<f32>(0.60, 0.80, 0.98), vec3<f32>(0.10, 0.40, 0.90), pow(up, 0.50));
        let sd = max(dot(dir, normalize(u.sun.xyz)), 0.0);
        sky = sky + vec3<f32>(1.0, 0.95, 0.80) * (pow(sd, 600.0) * 1.5 + pow(sd, 12.0) * 0.14);
        // Nuages : gros paquets blancs aux bords nets, dessous bleuté, qui dérivent lentement.
        if (dir.y > 0.015) {
            let cp = dir.xz / (dir.y + 0.10) * 0.9 + vec2<f32>(u.cam.w * 0.006, u.cam.w * 0.002);
            let puff = fbm(cp) + 0.35 * vnoise(cp * 3.1);
            let cover = smoothstep(0.66, 0.74, puff) * smoothstep(0.015, 0.14, dir.y);
            let shade = smoothstep(0.66, 0.95, puff);
            let cloud = mix(vec3<f32>(0.74, 0.82, 0.96), vec3<f32>(1.0, 1.0, 1.0), shade) + vec3<f32>(0.10, 0.08, 0.02) * pow(sd, 6.0);
            sky = mix(sky, cloud, cover * 0.95);
        }
        return vec4<f32>(sky, 1.0);
    }
    // Les étoiles restent calculées par pixel pour rester nettes : une par cellule
    // d'une grille posée sur la sphère céleste.
    let sp = dir * 190.0;
    let cell = floor(sp);
    let hs = hash2(cell.xy + cell.z * vec2<f32>(37.0, 91.0));
    let local = fract(sp) - vec3<f32>(0.5);
    let star = step(0.972, hs) * (1.0 - smoothstep(0.05, 0.32, length(local)));
    let twinkle = 0.7 + 0.3 * sin(u.cam.w * 2.0 + hs * 90.0);
    c = c + vec3<f32>(0.9, 0.92, 1.0) * star * twinkle * (0.5 + 0.5 * hash1(hs * 51.0));
    return vec4<f32>(c, 1.0);
}

// ---------------------------------------------------------------- interface

@fragment
fn fs_hud(i: VOut) -> @location(0) vec4<f32> {
    // Texte : nrm.xy porte les coordonnées dans l'atlas de police. Le canal alpha
    // de l'atlas est le tracé de la lettre, le canal rouge son contour élargi.
    let t = textureSample(atlas_tex, atlas_samp, i.nrm.xy);
    let ic = textureSample(icon_tex, model_samp, i.nrm.xy, i32(i.extra.x + 0.5));
    if (i.mat > 2.5) {
        return vec4<f32>(ic.rgb * i.col.rgb, ic.a * i.col.a);
    }
    if (i.mat > 1.5) {
        // Texte avec contour sombre, en un seul passage.
        let rgb = mix(vec3<f32>(0.03, 0.04, 0.08), i.col.rgb, t.a);
        return vec4<f32>(rgb, i.col.a * max(t.a, t.r * 0.92));
    }
    let a = mix(1.0, t.a, step(0.5, i.mat));
    return vec4<f32>(i.col.rgb, i.col.a * a);
}
