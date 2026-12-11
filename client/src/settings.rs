//! Réglages du joueur et touches, enregistrés dans un fichier texte.

use std::collections::HashMap;
use std::path::PathBuf;
use winit::keyboard::KeyCode;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bind {
    Forward,
    Back,
    Left,
    Right,
    Jump,
    Sprint,
    Wall,
    Floor,
    Ramp,
    Cone,
    Edit,
    Reload,
    Weapon1,
    Weapon2,
    Weapon3,
    Scores,
    Weapon4,
    Weapon5,
    Weapon6,
    Pickup,
    Drop,
    Crouch,
    Map,
}

/// Touches de la barre d'inventaire : la pioche, puis les cinq emplacements.
pub const SLOT_BINDS: [Bind; 6] = [Bind::Weapon1, Bind::Weapon2, Bind::Weapon3, Bind::Weapon4, Bind::Weapon5, Bind::Weapon6];

pub const BIND_COUNT: usize = 23;

/// Actions réassignables : nom dans le fichier, libellé affiché, touche par défaut
/// (position physique ; les lettres affichées dépendent du clavier).
pub const BINDS: [(Bind, &str, &str, KeyCode); BIND_COUNT] = [
    (Bind::Forward, "forward", "Avancer", KeyCode::KeyW),
    (Bind::Back, "back", "Reculer", KeyCode::KeyS),
    (Bind::Left, "left", "Gauche", KeyCode::KeyA),
    (Bind::Right, "right", "Droite", KeyCode::KeyD),
    (Bind::Jump, "jump", "Sauter", KeyCode::Space),
    (Bind::Sprint, "sprint", "Sprinter", KeyCode::ShiftLeft),
    (Bind::Wall, "wall", "Mur", KeyCode::KeyQ),
    (Bind::Floor, "floor", "Sol", KeyCode::KeyF),
    (Bind::Ramp, "ramp", "Rampe", KeyCode::KeyC),
    (Bind::Cone, "cone", "Cône", KeyCode::KeyV),
    (Bind::Edit, "edit", "Éditer", KeyCode::KeyG),
    (Bind::Reload, "reload", "Recharger", KeyCode::KeyR),
    (Bind::Weapon1, "weapon1", "Pioche", KeyCode::Digit1),
    (Bind::Weapon2, "weapon2", "Emplacement 1", KeyCode::Digit2),
    (Bind::Weapon3, "weapon3", "Emplacement 2", KeyCode::Digit3),
    (Bind::Scores, "scores", "Inventaire", KeyCode::Tab),
    (Bind::Weapon4, "weapon4", "Emplacement 3", KeyCode::Digit4),
    (Bind::Weapon5, "weapon5", "Emplacement 4", KeyCode::Digit5),
    (Bind::Weapon6, "weapon6", "Emplacement 5", KeyCode::Digit6),
    (Bind::Pickup, "pickup", "Ramasser", KeyCode::KeyE),
    (Bind::Drop, "drop", "Lâcher l'objet", KeyCode::KeyX),
    (Bind::Crouch, "crouch", "S'accroupir / glisser", KeyCode::ControlLeft),
    (Bind::Map, "map", "Carte", KeyCode::KeyM),
];

/// Touches que l'on peut assigner (Échap reste réservée aux menus).
const KNOWN_KEYS: &[KeyCode] = {
    use KeyCode::*;
    &[
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW,
        KeyX, KeyY, KeyZ, Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Space, Tab, ShiftLeft, ShiftRight,
        ControlLeft, ControlRight, AltLeft, AltRight, SuperLeft, SuperRight, CapsLock, Enter, Backspace, ArrowUp, ArrowDown, ArrowLeft, ArrowRight,
        Comma, Period, Semicolon, Quote, Slash, Backslash, Minus, Equal, BracketLeft, BracketRight, Backquote, IntlBackslash, F1, F2, F3, F4, F5,
        F6, F7, F8, F9, F10, F11, F12,
    ]
};

#[derive(Clone)]
pub struct Settings {
    /// Multiplicateur de sensibilité de la souris.
    pub sens: f32,
    /// Champ de vision vertical, en degrés.
    pub fov: f32,
    pub invert_y: bool,
    pub show_fps: bool,
    pub fullscreen: bool,
    /// Synchro verticale : plafonne les images à la fréquence de l'écran.
    pub vsync: bool,
    /// Limite d'images par seconde sans synchro verticale ; 0 = illimité.
    pub fps_limit: u32,
    /// Part de la résolution de l'écran utilisée pour dessiner la scène (0,5 à 1).
    pub render_scale: f32,
    pub shadows: bool,
    /// Occlusion ambiante.
    pub ao: bool,
    /// Finition de l'image (halo, lissage des bords).
    pub post: bool,
    /// Baisse l'échelle de rendu quand la cadence visée n'est pas tenue, la remonte sinon.
    pub auto_scale: bool,
    /// Moteur graphique Metal natif au lieu de Vulkan (macOS ; pris en compte au redémarrage).
    pub metal: bool,
    /// Personnage choisi (rang dans `models::CHARACTERS`).
    pub character: u8,
    /// Construction, comme dans Fortnite. Confirmer l'édition au relâchement : relâcher le
    /// clic valide l'édition, sans rappuyer sur la touche d'édition.
    pub edit_on_release: bool,
    /// Construction turbo : garder le clic enfoncé pose les pièces à la chaîne.
    pub turbo_build: bool,
    /// Changement de matériau automatique quand celui en main est épuisé.
    pub auto_material: bool,
    /// Édition simple : la touche d'édition modifie directement la case visée.
    pub simple_edit: bool,
    /// Volume des sons, de 0 à 1.
    pub volume: f32,
    pub keys: [KeyCode; BIND_COUNT],
    /// Lettre réellement gravée sur une touche, apprise quand le joueur l'utilise.
    pub labels: HashMap<String, String>,
    pub name: String,
    pub server: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            sens: 1.0,
            // 80° à l'horizontale en 16:9, la valeur par défaut des caméras d'Epic.
            fov: 50.5,
            invert_y: false,
            show_fps: true,
            fullscreen: false,
            vsync: false,
            fps_limit: 240,
            // 0 = pas encore choisi : réglé au premier lancement selon l'écran.
            render_scale: 0.0,
            shadows: true,
            ao: true,
            post: true,
            auto_scale: true,
            metal: false,
            character: 0,
            edit_on_release: true,
            turbo_build: true,
            auto_material: true,
            simple_edit: false,
            volume: 0.7,
            keys: BINDS.map(|b| b.3),
            labels: HashMap::new(),
            name: "Joueur".into(),
            server: format!("127.0.0.1:{}", shared::consts::PORT),
        }
    }
}

/// Dossier des réglages, à l'endroit habituel de chaque système : `%APPDATA%\<nom>` sous
/// Windows, `$XDG_CONFIG_HOME/<nom>` (ou `~/.config/<nom>`) sous Linux et macOS.
fn config_dir(windows_name: &str, unix_name: &str) -> Option<PathBuf> {
    Some(if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA").or_else(|| std::env::var_os("USERPROFILE"))?).join(windows_name)
    } else if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        PathBuf::from(xdg).join(unix_name)
    } else {
        PathBuf::from(std::env::var_os("HOME")?).join(".config").join(unix_name)
    })
}

fn path() -> Option<PathBuf> {
    Some(config_dir("Epicube Royal", "epicube-royal")?.join("settings.cfg"))
}

/// Réglages enregistrés du temps où le jeu s'appelait Blockade : relus une fois, pour ne
/// pas perdre les touches et les préférences du joueur.
fn old_path() -> Option<PathBuf> {
    Some(config_dir("Blockade", "blockade")?.join("settings.cfg"))
}

fn parse_key(name: &str) -> Option<KeyCode> {
    KNOWN_KEYS.iter().copied().find(|k| format!("{k:?}") == name)
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = Settings::default();
        let Some(text) = path().and_then(|p| std::fs::read_to_string(p).ok()).or_else(|| old_path().and_then(|p| std::fs::read_to_string(p).ok())) else { return s };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "sens" => s.sens = v.parse().unwrap_or(s.sens).clamp(0.1, 4.0),
                "fov" => {
                    s.fov = v.parse().unwrap_or(s.fov).clamp(40.0, 80.0);
                    // Ancienne valeur par défaut : remplacée par la nouvelle.
                    if s.fov == 54.0 {
                        s.fov = 50.5;
                    }
                }
                "invert_y" => s.invert_y = v == "true",
                "show_fps" => s.show_fps = v == "true",
                "fullscreen" => s.fullscreen = v == "true",
                "vsync" => s.vsync = v == "true",
                "render_scale" => s.render_scale = v.parse().unwrap_or(0.0f32).clamp(0.5, 1.0),
                "shadows" => s.shadows = v == "true",
                "ao" => s.ao = v == "true",
                "post" => s.post = v == "true",
                "metal" => s.metal = v == "true",
                "character" => s.character = v.parse().unwrap_or(0),
                "auto_scale" => s.auto_scale = v == "true",
                "edit_on_release" => s.edit_on_release = v == "true",
                "turbo_build" => s.turbo_build = v == "true",
                "auto_material" => s.auto_material = v == "true",
                "simple_edit" => s.simple_edit = v == "true",
                "volume" => s.volume = v.parse().unwrap_or(s.volume).clamp(0.0, 1.0),
                "fps_limit" => s.fps_limit = v.parse().unwrap_or(s.fps_limit).min(1000),
                "name" if !v.is_empty() => s.name = v.chars().take(16).collect(),
                "server" if !v.is_empty() => s.server = v.to_string(),
                _ => {
                    if let Some(name) = k.strip_prefix("key.") {
                        if let (Some(i), Some(code)) = (BINDS.iter().position(|b| b.1 == name), parse_key(v)) {
                            s.keys[i] = code;
                        }
                    } else if let Some(code) = k.strip_prefix("label.") {
                        s.labels.insert(code.to_string(), v.to_string());
                    }
                }
            }
        }
        s
    }

    pub fn save(&self) {
        // Les démonstrations automatiques ne touchent pas aux réglages du joueur.
        if std::env::var_os("BF_DEMO").is_some() {
            return;
        }
        let Some(p) = path() else { return };
        let mut out = format!(
            "sens={}\nfov={}\ninvert_y={}\nshow_fps={}\nfullscreen={}\nvsync={}\nfps_limit={}\nrender_scale={}\nshadows={}\nao={}\npost={}\nmetal={}\ncharacter={}\nauto_scale={}\nedit_on_release={}\nturbo_build={}\nauto_material={}\nsimple_edit={}\nvolume={}\nname={}\nserver={}\n",
            self.sens, self.fov, self.invert_y, self.show_fps, self.fullscreen, self.vsync, self.fps_limit, self.render_scale, self.shadows, self.ao, self.post, self.metal, self.character, self.auto_scale, self.edit_on_release, self.turbo_build, self.auto_material, self.simple_edit, self.volume, self.name, self.server
        );
        for (i, b) in BINDS.iter().enumerate() {
            out += &format!("key.{}={:?}\n", b.1, self.keys[i]);
        }
        for (code, label) in &self.labels {
            out += &format!("label.{code}={label}\n");
        }
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&p, out) {
            eprintln!("Réglages non enregistrés ({}) : {e}", p.display());
        }
    }

    pub fn key(&self, b: Bind) -> KeyCode {
        self.keys[BINDS.iter().position(|x| x.0 == b).unwrap()]
    }

    pub fn bind_of(&self, code: KeyCode) -> Option<Bind> {
        self.keys.iter().position(|k| *k == code).map(|i| BINDS[i].0)
    }

    pub fn can_bind(code: KeyCode) -> bool {
        KNOWN_KEYS.contains(&code)
    }

    /// Retient la lettre gravée sur une touche (les claviers AZERTY et QWERTY diffèrent).
    pub fn learn(&mut self, code: KeyCode, text: &str) {
        let name = format!("{code:?}");
        let mut chars = text.chars();
        if let (true, Some(c), None) = (name.starts_with("Key"), chars.next(), chars.next()) {
            if c.is_alphabetic() {
                self.labels.insert(name, c.to_uppercase().collect());
            }
        }
    }

    /// Nom affiché d'une touche.
    pub fn label(&self, code: KeyCode) -> String {
        let name = format!("{code:?}");
        if let Some(l) = self.labels.get(&name) {
            return l.clone();
        }
        if let Some(letter) = name.strip_prefix("Key") {
            // Sans autre information, on suppose un clavier AZERTY.
            return match letter {
                "Q" => "A",
                "W" => "Z",
                "A" => "Q",
                "Z" => "W",
                other => other,
            }
            .to_string();
        }
        if let Some(d) = name.strip_prefix("Digit") {
            return d.to_string();
        }
        match name.as_str() {
            "Minus" => ")",
            "Equal" => "=",
            "Space" => "Espace",
            "ShiftLeft" => "Maj",
            "ShiftRight" => "Maj droite",
            "ControlLeft" => "Ctrl",
            "ControlRight" => "Ctrl droite",
            "AltLeft" => "Alt",
            "AltRight" => "Alt droite",
            "SuperLeft" | "SuperRight" => "Cmd",
            "CapsLock" => "Verr. maj",
            "Enter" => "Entrée",
            "Backspace" => "Retour",
            "ArrowUp" => "Haut",
            "ArrowDown" => "Bas",
            "ArrowLeft" => "Gauche",
            "ArrowRight" => "Droite",
            other => other,
        }
        .to_string()
    }
}
