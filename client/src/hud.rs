//! Interface 2D : atlas de police, formes vectorielles simples et texte.

use crate::mesh::Vertex;
use std::collections::HashMap;

struct Glyph {
    uv: [f32; 4],
    w: f32,
    h: f32,
    xmin: f32,
    ymin: f32,
    adv: f32,
}

/// Police rastérisée une fois au démarrage dans une texture.
pub struct Atlas {
    pub pixels: Vec<u8>,
    pub size: u32,
    glyphs: HashMap<char, Glyph>,
    px: f32,
    ascent: f32,
}

/// Polices grasses présentes d'origine sur chaque système, par ordre de préférence :
/// macOS, puis Windows, puis les polices libres habituelles des distributions Linux.
const FONT_PATHS: [&str; 22] = [
    "/System/Library/Fonts/Supplemental/Impact.ttf",
    "/System/Library/Fonts/Supplemental/Arial Rounded Bold.ttf",
    "/System/Library/Fonts/Supplemental/Arial Black.ttf",
    "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
    "/Library/Fonts/Arial Unicode.ttf",
    "C:\\Windows\\Fonts\\impact.ttf",
    "C:\\Windows\\Fonts\\ariblk.ttf",
    "C:\\Windows\\Fonts\\arialbd.ttf",
    "C:\\Windows\\Fonts\\segoeuib.ttf",
    "C:\\Windows\\Fonts\\tahomabd.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
    "/usr/share/fonts/liberation-sans/LiberationSans-Bold.ttf",
    "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/truetype/freefont/FreeSansBold.ttf",
];

/// Polices à essayer : `EPICUBE_FONT` si elle est donnée, celles de Windows là où il est
/// réellement installé (`%WINDIR%`), puis la liste ci-dessus.
fn font_paths() -> Vec<std::path::PathBuf> {
    let mut out: Vec<std::path::PathBuf> = std::env::var_os("EPICUBE_FONT").map(Into::into).into_iter().collect();
    if let Some(win) = std::env::var_os("WINDIR") {
        out.extend(["impact.ttf", "ariblk.ttf", "arialbd.ttf", "segoeuib.ttf"].iter().map(|f| std::path::PathBuf::from(&win).join("Fonts").join(f)));
    }
    out.extend(FONT_PATHS.iter().map(std::path::PathBuf::from));
    out
}

impl Atlas {
    pub fn load() -> Atlas {
        let size = 1024u32;
        let mut atlas = Atlas { pixels: vec![0; (size * size * 4) as usize], size, glyphs: HashMap::new(), px: 64.0, ascent: 48.0 };
        let font = font_paths().iter().find_map(|p| {
            let data = std::fs::read(p).ok()?;
            fontdue::Font::from_bytes(data, fontdue::FontSettings::default()).ok()
        });
        let Some(font) = font else {
            eprintln!("Aucune police système trouvée : texte en police de secours.");
            return atlas;
        };
        if let Some(lm) = font.horizontal_line_metrics(atlas.px) {
            atlas.ascent = lm.ascent;
        }
        let chars: Vec<char> = (32u8..127).map(|c| c as char).chain("ÉÈÀÂÇÊËÎÏÔÙÛéèàâçêëîïôùûœ×·…°".chars()).collect();
        // Chaque lettre est rangée avec une marge où l'on trace son contour élargi :
        // le texte à contour se dessine ainsi en un seul rectangle par lettre.
        const PAD: u32 = 6;
        const RADIUS: f32 = 3.4;
        let (mut x, mut y, mut row_h) = (1u32, 1u32, 0u32);
        for ch in chars {
            let (m, bitmap) = font.rasterize(ch, atlas.px);
            let (gw, gh) = (m.width as u32, m.height as u32);
            let (cw, chh) = (gw + 2 * PAD, gh + 2 * PAD);
            if x + cw + 1 > size {
                x = 1;
                y += row_h + 1;
                row_h = 0;
            }
            if y + chh + 1 > size {
                break;
            }
            let cov = |cx: i32, cy: i32| -> f32 {
                let (gx, gy) = (cx - PAD as i32, cy - PAD as i32);
                if gx < 0 || gy < 0 || gx >= gw as i32 || gy >= gh as i32 {
                    0.0
                } else {
                    bitmap[(gy as u32 * gw + gx as u32) as usize] as f32 / 255.0
                }
            };
            let reach = RADIUS.ceil() as i32 + 1;
            for cy in 0..chh as i32 {
                for cx in 0..cw as i32 {
                    let mut outline = 0.0f32;
                    for dy in -reach..=reach {
                        for dx in -reach..=reach {
                            let c = cov(cx + dx, cy + dy);
                            if c > 0.0 {
                                let d = ((dx * dx + dy * dy) as f32).sqrt();
                                outline = outline.max(c * (RADIUS + 0.5 - d).clamp(0.0, 1.0));
                            }
                        }
                    }
                    let i = (((y + cy as u32) * size + x + cx as u32) * 4) as usize;
                    atlas.pixels[i] = (outline * 255.0) as u8;
                    atlas.pixels[i + 1] = 255;
                    atlas.pixels[i + 2] = 255;
                    atlas.pixels[i + 3] = (cov(cx, cy) * 255.0) as u8;
                }
            }
            let s = size as f32;
            atlas.glyphs.insert(
                ch,
                Glyph {
                    uv: [x as f32 / s, y as f32 / s, (x + cw) as f32 / s, (y + chh) as f32 / s],
                    w: cw as f32,
                    h: chh as f32,
                    xmin: m.xmin as f32 - PAD as f32,
                    ymin: m.ymin as f32 - PAD as f32,
                    adv: m.advance_width,
                },
            );
            x += cw + 1;
            row_h = row_h.max(chh);
        }
        atlas
    }
}

pub type Color = [f32; 4];

pub struct Ui<'a> {
    pub v: Vec<Vertex>,
    atlas: &'a Atlas,
}

fn hv(x: f32, y: f32, col: Color) -> Vertex {
    Vertex { pos: [x, y, 0.0], nrm: [0.0; 3], col, mat: 0.0, extra: [0.0; 2] }
}

impl<'a> Ui<'a> {
    pub fn new(atlas: &'a Atlas) -> Ui<'a> {
        Ui { v: Vec::new(), atlas }
    }

    pub fn tri(&mut self, p: [[f32; 2]; 3], col: Color) {
        for q in p {
            self.v.push(hv(q[0], q[1], col));
        }
    }

    pub fn quad(&mut self, p: [[f32; 2]; 4], col: Color) {
        self.quad_c(p, [col; 4]);
    }

    /// Quad avec une couleur par sommet (dégradés).
    pub fn quad_c(&mut self, p: [[f32; 2]; 4], col: [Color; 4]) {
        for i in [0, 1, 2, 0, 2, 3] {
            self.v.push(hv(p[i][0], p[i][1], col[i]));
        }
    }

    /// Image d'un objet (modèle 3D rendu au lancement), dans un carré de côté `size`.
    pub fn icon(&mut self, layer: usize, x: f32, y: f32, size: f32, col: Color) {
        let c = [[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        for i in [0, 1, 2, 0, 2, 3] {
            self.v.push(Vertex { pos: [x + c[i][0] * size, y + c[i][1] * size, 0.0], nrm: [c[i][0], c[i][1], 0.0], col, mat: 3.0, extra: [layer as f32, 0.0] });
        }
    }

    /// Portion d'une image (coordonnées de 0 à 1 dans la couche), étirée dans un rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn icon_part(&mut self, layer: usize, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], col: Color) {
        let c = [[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        for i in [0, 1, 2, 0, 2, 3] {
            let (tu, tv) = (uv[0] + (uv[2] - uv[0]) * c[i][0], uv[1] + (uv[3] - uv[1]) * c[i][1]);
            self.v.push(Vertex { pos: [x + c[i][0] * w, y + c[i][1] * h, 0.0], nrm: [tu, tv, 0.0], col, mat: 3.0, extra: [layer as f32, 0.0] });
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: Color) {
        self.quad([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], col);
    }

    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], t: f32, col: Color) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt().max(1e-4);
        let (nx, ny) = (-dy / len * t * 0.5, dx / len * t * 0.5);
        self.quad([[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]], col);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, col: Color) {
        self.rrect(cx - r, cy - r, 2.0 * r, 2.0 * r, r, col);
    }

    /// Rectangle aux coins arrondis.
    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color) {
        let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
        let (cx, cy) = (x + w * 0.5, y + h * 0.5);
        let corners = [(x + w - r, y + r, -90.0f32), (x + w - r, y + h - r, 0.0), (x + r, y + h - r, 90.0), (x + r, y + r, 180.0)];
        let mut pts: Vec<[f32; 2]> = Vec::with_capacity(24);
        for (ox, oy, start) in corners {
            for i in 0..=5 {
                let a = (start + 18.0 * i as f32).to_radians();
                pts.push([ox + r * a.cos(), oy + r * a.sin()]);
            }
        }
        for i in 0..pts.len() {
            self.tri([[cx, cy], pts[i], pts[(i + 1) % pts.len()]], col);
        }
    }

    pub fn text_w(&self, s: &str, size: f32) -> f32 {
        if self.atlas.glyphs.is_empty() {
            return s.chars().count() as f32 * size * 0.62;
        }
        let k = size / self.atlas.px;
        s.chars().map(|c| self.atlas.glyphs.get(&c).map_or(self.atlas.px * 0.3, |g| g.adv)).sum::<f32>() * k
    }

    /// Texte dont le coin haut-gauche est en (x, y) ; `size` est la hauteur de la police.
    pub fn text(&mut self, x: f32, y: f32, size: f32, s: &str, col: Color) {
        self.glyphs(x, y, size, s, col, 1.0);
    }

    fn glyphs(&mut self, x: f32, y: f32, size: f32, s: &str, col: Color, mode: f32) {
        if self.atlas.glyphs.is_empty() {
            self.text_fallback(x, y, size, s, col);
            return;
        }
        let k = size / self.atlas.px;
        let base = y + self.atlas.ascent * k;
        let mut pen = x;
        for c in s.chars() {
            let Some(g) = self.atlas.glyphs.get(&c) else {
                pen += self.atlas.px * 0.3 * k;
                continue;
            };
            let x0 = pen + g.xmin * k;
            let y1 = base - g.ymin * k;
            let (x1, y0) = (x0 + g.w * k, y1 - g.h * k);
            let corners = [(x0, y0, g.uv[0], g.uv[1]), (x1, y0, g.uv[2], g.uv[1]), (x1, y1, g.uv[2], g.uv[3]), (x0, y1, g.uv[0], g.uv[3])];
            for i in [0, 1, 2, 0, 2, 3] {
                let (px, py, u, v) = corners[i];
                self.v.push(Vertex { pos: [px, py, 0.0], nrm: [u, v, 0.0], col, mat: mode, extra: [0.0; 2] });
            }
            pen += g.adv * k;
        }
    }

    /// Texte avec un contour sombre, lisible sur n'importe quel fond.
    pub fn label(&mut self, x: f32, y: f32, size: f32, s: &str, col: Color) {
        // Le contour est déjà dans l'atlas : un seul passage, dix fois moins de sommets.
        self.glyphs(x, y, size, s, col, 2.0);
    }

    pub fn label_c(&mut self, cx: f32, y: f32, size: f32, s: &str, col: Color) {
        self.label(cx - self.text_w(s, size) * 0.5, y, size, s, col);
    }

    pub fn label_r(&mut self, right: f32, y: f32, size: f32, s: &str, col: Color) {
        self.label(right - self.text_w(s, size), y, size, s, col);
    }

    /// Police bitmap 3×5 de secours, si aucune police système n'a pu être chargée.
    fn text_fallback(&mut self, x: f32, y: f32, size: f32, s: &str, col: Color) {
        let px = size / 6.5;
        let mut cx = x;
        for c in s.chars() {
            let g = fallback_glyph(c.to_ascii_uppercase());
            for (row, bits) in g.iter().enumerate() {
                for bit in 0..3 {
                    if bits & (0b100 >> bit) != 0 {
                        self.rect(cx + bit as f32 * px, y + (row as f32 + 0.8) * px, px, px, col);
                    }
                }
            }
            cx += size * 0.62;
        }
    }
}

fn fallback_glyph(c: char) -> [u8; 5] {
    match c {
        'A' | 'À' => [0b010, 0b101, 0b111, 0b101, 0b101],
        'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'C' | 'Ç' => [0b011, 0b100, 0b100, 0b100, 0b011],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'E' | 'É' | 'È' | 'Ê' => [0b111, 0b100, 0b110, 0b100, 0b111],
        'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
        'G' => [0b011, 0b100, 0b101, 0b101, 0b011],
        'H' => [0b101, 0b101, 0b111, 0b101, 0b101],
        'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'J' => [0b001, 0b001, 0b001, 0b101, 0b010],
        'K' => [0b101, 0b101, 0b110, 0b101, 0b101],
        'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'M' => [0b101, 0b111, 0b111, 0b101, 0b101],
        'N' => [0b110, 0b101, 0b101, 0b101, 0b101],
        'O' | 'Ô' => [0b010, 0b101, 0b101, 0b101, 0b010],
        'P' => [0b110, 0b101, 0b110, 0b100, 0b100],
        'Q' => [0b010, 0b101, 0b101, 0b110, 0b011],
        'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
        'S' => [0b011, 0b100, 0b010, 0b001, 0b110],
        'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'U' | 'Ù' | 'Û' => [0b101, 0b101, 0b101, 0b101, 0b111],
        'V' => [0b101, 0b101, 0b101, 0b101, 0b010],
        'W' => [0b101, 0b101, 0b111, 0b111, 0b101],
        'X' => [0b101, 0b101, 0b010, 0b101, 0b101],
        'Y' => [0b101, 0b101, 0b010, 0b010, 0b010],
        'Z' => [0b111, 0b001, 0b010, 0b100, 0b111],
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b001, 0b001, 0b001],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        ':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        '/' => [0b001, 0b001, 0b010, 0b100, 0b100],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        '+' => [0b000, 0b010, 0b111, 0b010, 0b000],
        _ => [0; 5],
    }
}
