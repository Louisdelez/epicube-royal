// Sous Windows, la version finale s'ouvre sans fenêtre de console.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Client Epicube Royal : fenêtre winit, rendu wgpu sur Vulkan, boucle de jeu.
//!
//! Usage : client [adresse:port] [pseudo]
//! Sans argument, le jeu s'ouvre sur le menu principal.

mod audio;
mod character;
mod fx;
mod game;
mod gfx;
mod hud;
mod local_server;
mod mesh;
mod models;
mod net;
mod scenery;
mod settings;

use game::{Game, Screen, UiRequest};
use gfx::{Frame, Gfx};
use settings::Settings;
use shared::consts::DT;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

/// Scénario automatique (variable BF_DEMO) : rejoue des entrées et enregistre
/// des captures, pour vérifier le rendu sans intervention.
enum Step {
    Key(KeyCode, bool),
    Lmb(bool),
    Rmb,
    Look(f32, f32),
    Orbit(f32),
    /// Impose l'objet tenu (255 = aucun) et le personnage affichés.
    Held(u8),
    Skin(u8),
    /// Posture imposée (voir `Game::demo_pose`).
    Pose(u8),
    /// Clic du curseur libre (carte ou inventaire) : position en fraction de l'écran, clic droit ?
    Click(f32, f32, bool),
    /// Molette sur la grande carte, curseur à cette position (fractions de l'écran).
    Wheel(f32, f32, f32),
    /// Passe directement sur une arme, même sans l'avoir ramassée (affichage seul).
    Weapon(u8),
    Showcase,
    /// Vitrine des trois matériaux.
    Kit,
    /// Vue aérienne de la carte à cette hauteur (0 = retour à la vue normale).
    Aerial(f32),
    /// Ouvre un coffre ou une caisse (s'il est à portée).
    OpenBox(u8),
    /// Remplit la carte de constructions (banc d'essai).
    Bench,
    Open(Screen),
    /// Onglet des paramètres.
    SettingsTab(u8),
    /// Personnage choisi (sans l'enregistrer).
    Character(u8),
    Scores(bool),
    /// Ramasse ces objets au sol, dans l'ordre.
    Grab(&'static [u8]),
    Shot(&'static str),
    Quit,
}

/// Durée du trajet d'ouverture des scénarios de jeu : du point d'apparition
/// jusqu'au butin, au pied du V central.
const PRELUDE: u32 = 490;

fn demo_script(kind: &str) -> Vec<(u32, Step)> {
    let mut s = demo_body(kind);
    if matches!(kind, "menu" | "perso" | "persojeu" | "walker" | "carte" | "edits" | "bench" | "skins" | "tenue" | "vise" | "editvue" | "kit" | "mire" | "ile" | "bus" | "decor" | "anims" | "fixe" | "feu" | "porte" | "vue" | "loin" | "maison" | "tour" | "plan") {
        return s;
    }
    // Marche jusqu'au V, descend la rangée de butin jusqu'au bout, puis la remonte en ramassant.
    let want: &'static [u8] = if kind == "armes" { &[4, 5, 7, 9, 11] } else if kind == "sol" { &[] } else if kind == "coffre" { &[1, 2] } else { &[1, 2, 3, 10, 8] };
    for (t, _) in &mut s {
        *t += PRELUDE;
    }
    use KeyCode::KeyW;
    let mut pre = vec![
        (3, Step::Key(KeyW, true)),
        (275, Step::Look(1.5708, 0.0)),
        (356, Step::Look(-1.5708, 0.0)),
    ];
    for t in (358..480).step_by(12) {
        pre.push((t, Step::Grab(want)));
    }
    pre.push((480, Step::Key(KeyW, false)));
    pre.push((482, Step::Look(0.0, 0.0)));
    pre.extend(s);
    pre
}

fn demo_body(kind: &str) -> Vec<(u32, Step)> {
    use KeyCode::*;
    use Step::*;
    let tap = |t: u32, k: KeyCode| [(t, Key(k, true)), (t + 2, Key(k, false))];
    let click = |t: u32| [(t, Lmb(true)), (t + 3, Lmb(false))];
    let mut s: Vec<(u32, Step)> = Vec::new();
    if kind == "perso" || kind == "persojeu" {
        // Paramètres, onglet Personnage : les cinq personnages l'un après l'autre (« perso » depuis
        // le menu, « persojeu » en partie).
        let t0 = if kind == "perso" { 30 } else { 90 };
        s.push((t0, Step::Open(Screen::Settings)));
        s.push((t0 + 2, Step::SettingsTab(2)));
        for k in 0..5u8 {
            let t = t0 + 10 + k as u32 * 40;
            s.push((t, Step::Character(k)));
            s.push((t + 30, Shot(Box::leak(format!("p{k}.png").into_boxed_str()))));
        }
        s.push((t0 + 220, Quit));
        return s;
    }
    if kind == "menu" {
        // Hors connexion : menu principal puis paramètres.
        s.push((30, Shot("m1_menu.png")));
        s.push((32, Step::Open(Screen::Settings)));
        s.push((45, Shot("m2_parametres.png")));
        s.push((47, Step::Held(254)));
        s.push((58, Shot("m3_construction.png")));
        s.push((62, Quit));
        return s;
    }
    if kind == "hud" {
        // En partie : HUD, tableau des scores, pause.
        s.push((5, Key(KeyW, true)));
        s.push((60, Key(KeyW, false)));
        s.extend(tap(64, KeyQ));
        s.extend(click(70));
        s.push((80, Look(0.8, 0.0)));
        s.extend(tap(84, Digit2));
        s.push((110, Shot("h1_hud.png")));
        s.push((112, Scores(true)));
        s.push((125, Shot("h2_scores.png")));
        s.push((127, Scores(false)));
        s.push((130, Step::Open(Screen::Pause)));
        s.push((142, Shot("h3_pause.png")));
        s.push((146, Quit));
        return s;
    }
    if kind == "carte" {
        // Vues de la carte : départ, marche vers le V central, butin, vue de côté.
        s.push((20, Shot("c1_depart.png")));
        s.push((22, Key(KeyW, true)));
        s.push((190, Key(KeyW, false)));
        s.push((196, Shot("c2_v_central.png")));
        s.push((198, Key(KeyW, true)));
        s.push((258, Key(KeyW, false)));
        s.push((262, Look(0.0, -0.3)));
        s.push((272, Shot("c3_butin.png")));
        s.push((274, Look(0.0, 0.0)));
        s.push((276, Orbit(2.2)));
        s.push((286, Shot("c4_cote.png")));
        s.push((290, Quit));
        return s;
    }
    if kind == "armes" {
        // Butin au sol, ramassage, objets en main vus de côté, puis un tir de roquette.
        s.push((20, Shot("b1_butin.png")));
        s.push((22, Look(0.0, -0.45)));
        s.push((34, Shot("b2_butin_proche.png")));
        s.push((36, Look(0.0, 0.0)));
        s.push((50, Orbit(2.5)));
        let held = [Digit1, Digit2, Digit3, Digit4, Digit5, Digit6];
        let names = ["s0", "s1_minigun", "s2_roquettes", "s3_sniper", "s4_kit", "s5_grosse"];
        for (i, (key, name)) in held.iter().zip(names).enumerate() {
            let t = 56 + i as u32 * 12;
            s.extend(tap(t, *key));
            s.push((t + 9, Shot(Box::leak(format!("{name}.png").into_boxed_str()))));
        }
        s.push((130, Orbit(0.0)));
        s.extend(tap(132, Digit3));
        s.push((134, Look(0.0, -0.06)));
        s.extend(click(146));
        s.push((156, Shot("r1_roquette.png")));
        s.push((176, Shot("r2_explosion.png")));
        // Lunette du sniper.
        s.extend(tap(178, Digit4));
        s.push((179, Rmb));
        s.push((188, Shot("r3_lunette.png")));
        // Lâche l'objet tenu : il retombe au sol.
        s.extend(tap(190, KeyX));
        s.push((202, Shot("b3_lache.png")));
        s.push((210, Quit));
        return s;
    }
    if kind == "skins" {
        // Les cinq personnages vus de trois quarts face, puis en course.
        s.push((4, Look(0.0, 0.0)));
        s.push((5, Orbit(2.6)));
        for k in 0..5u8 {
            let t = 20 + k as u32 * 10;
            s.push((t, Skin(k)));
            s.push((t, Held([1, 2, 5, 0, 6][k as usize])));
            s.push((t + 6, Shot(Box::leak(format!("p{k}.png").into_boxed_str()))));
        }
        s.push((72, Skin(0)));
        s.push((72, Held(1)));
        s.push((73, Key(KeyW, true)));
        for (i, orbit) in [2.0f32, 2.0, 3.6, 0.0].iter().enumerate() {
            let t = 96 + i as u32 * 7;
            s.push((t, Orbit(*orbit)));
            s.push((t + 5, Shot(Box::leak(format!("c{i}.png").into_boxed_str()))));
        }
        s.push((128, Quit));
        return s;
    }
    if kind == "tenue" {
        // Chaque objet en main, vu de côté et de face.
        s.push((4, Look(0.0, 0.0)));
        for h in 0..12u8 {
            let t = 16 + h as u32 * 14;
            s.push((t, Held(h)));
            s.push((t, Orbit(1.9)));
            s.push((t + 5, Shot(Box::leak(format!("t{h:02}a.png").into_boxed_str()))));
            s.push((t + 7, Orbit(-2.3)));
            s.push((t + 12, Shot(Box::leak(format!("t{h:02}b.png").into_boxed_str()))));
        }
        s.push((190, Quit));
        return s;
    }
    if kind == "editvue" {
        // Mode édition de chaque pièce : mur, sol, escalier, cône.
        let piece = |s: &mut Vec<(u32, Step)>, t: u32, key: KeyCode, yaw: f32, pitch: f32, name: &'static str| {
            s.push((t, Look(yaw, pitch)));
            s.extend(tap(t + 2, key));
            s.extend(click(t + 8));
            s.extend(tap(t + 16, KeyG));
            s.push((t + 26, Shot(Box::leak(format!("{name}_a.png").into_boxed_str()))));
            s.push((t + 28, Lmb(true)));
            s.push((t + 30, Look(yaw + 0.12, pitch + 0.10)));
            s.push((t + 34, Lmb(false)));
            s.push((t + 40, Shot(Box::leak(format!("{name}_b.png").into_boxed_str()))));
            s.extend(tap(t + 42, KeyG));
        };
        piece(&mut s, 10, KeyQ, 0.0, 0.0, "e1_mur");
        piece(&mut s, 70, KeyF, 1.5708, -0.45, "e2_sol");
        piece(&mut s, 130, KeyC, 3.1416, -0.25, "e3_escalier");
        piece(&mut s, 190, KeyV, -1.5708, -0.35, "e4_cone");
        s.push((250, Quit));
        return s;
    }
    if kind == "vise" {
        // Visée vers le haut, le bas et droit devant : le canon doit suivre le réticule.
        s.push((4, Held(1)));
        for (i, (pitch, orbit)) in [(0.55f32, 1.7f32), (-0.45, 1.7), (0.0, 0.0), (0.5, 0.0), (-0.4, 0.0)].iter().enumerate() {
            let t = 16 + i as u32 * 10;
            s.push((t, Look(0.0, *pitch)));
            s.push((t, Orbit(*orbit)));
            s.push((t + 7, Shot(Box::leak(format!("v{i}.png").into_boxed_str()))));
        }
        // Visée au clic droit, puis coup de pioche vu de côté.
        s.push((66, Step::Weapon(1)));
        s.push((68, Rmb));
        s.push((90, Shot("v5_visee.png")));
        s.push((91, Look(0.0, 0.35)));
        s.push((98, Shot("v5b_visee_haut.png")));
        s.push((99, Look(0.0, -0.15)));
        s.push((100, Step::Weapon(0)));
        s.push((82, Held(255)));
        s.push((82, Orbit(1.7)));
        s.push((83, Look(0.0, -0.15)));
        s.push((92, Shot("v6_pioche.png")));
        s.push((94, Lmb(true)));
        s.push((100, Shot("v7_arme.png")));
        s.push((108, Shot("v8_frappe.png")));
        s.push((110, Lmb(false)));
        s.push((125, Quit));
        return s;
    }
    if kind == "bus" {
        // Battle Royale : îlot d'attente, traversée, saut, chute, planeur, atterrissage.
        s.push((10, Look(0.6, -0.05)));
        s.push((300, Shot("i1_attente.png")));
        s.push((1500, Shot("i2_traversee.png")));
        s.push((1900, Look(0.6, -0.5)));
        s.push((2096, Shot("i3_avant_saut.png")));
        s.extend(tap(2100, Space));
        s.push((2200, Shot("i4_chute.png")));
        s.push((2440, Shot("i5_planeur.png")));
        s.push((2445, Look(0.6, -0.1)));
        s.push((3100, Shot("i6_sol.png")));
        s.push((3110, Quit));
        return s;
    }
    if kind == "decor" {
        // Décor de l'île : vue d'ensemble, ville, puis récolte d'un arbre à la pioche.
        s.push((20, Aerial(260.0)));
        s.push((60, Shot("d1_haut.png")));
        s.push((62, Aerial(0.0)));
        s.push((64, Look(0.0, 0.0)));
        s.push((66, Key(KeyW, true)));
        s.push((67, Key(ShiftLeft, true)));
        s.push((200, Shot("d2_ville.png")));
        s.push((330, Look(0.9, 0.0)));
        s.push((420, Shot("d3_rue.png")));
        s.push((520, Look(2.2, 0.05)));
        s.push((700, Shot("d4_campagne.png")));
        s.push((1000, Look(3.0, 0.0)));
        s.push((1300, Shot("d5_loin.png")));
        s.push((1310, Quit));
        return s;
    }
    if kind == "anims" {
        // Chaque posture vue de trois quarts, puis un vrai saut et des pas de côté.
        s.push((4, Look(0.0, -0.05)));
        s.push((5, Orbit(2.1)));
        for (i, name) in ["accroupi", "glissade", "nage", "chute", "planeur", "escalade1", "escalade2"].iter().enumerate() {
            let t = 10 + i as u32 * 30;
            s.push((t, Pose(i as u8 + 1)));
            s.push((t + 26, Shot(Box::leak(format!("p{}_{name}.png", i + 1).into_boxed_str()))));
        }
        s.push((222, Pose(0)));
        s.push((240, Key(Space, true)));
        s.push((243, Key(Space, false)));
        s.push((250, Shot("p8_saut.png")));
        s.push((300, Key(KeyD, true)));
        s.push((330, Shot("p9_pas_de_cote.png")));
        s.push((332, Key(KeyD, false)));
        s.push((334, Key(KeyW, true)));
        s.push((335, Key(ControlLeft, true)));
        s.push((370, Shot("p10_marche_accroupie.png")));
        s.push((372, Quit));
        return s;
    }
    if kind == "feu" {
        // Feu de camp (serveur lancé avec BF_SPAWN juste au sud d'un feu, et BF_HP bas) :
        // invite, allumage, flammes, puis les points de vie qui remontent.
        // BF_YAW : cap du regard (0 = nord, 1.57 = ouest).
        let yaw: f32 = std::env::var("BF_YAW").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        s.push((10, Look(yaw, -0.15)));
        s.push((50, Shot("f1_invite.png")));
        s.extend(tap(70, KeyCode::KeyE));
        s.push((110, Shot("f2_allume.png")));
        s.push((130, Shot("f3_flammes.png")));
        s.push((400, Shot("f4_soin.png")));
        s.push((410, Quit));
        return s;
    }
    if kind == "porte" {
        // Porte de bâtiment (serveur lancé avec BF_SPAWN devant une porte, côté sud) :
        // fermée, ouverte, puis on entre.
        s.push((10, Look(0.0, -0.05)));
        s.push((50, Shot("p1_fermee.png")));
        s.push((54, Key(KeyCode::KeyW, true)));
        s.push((110, Shot("p2_bloque.png")));
        s.extend(tap(114, KeyCode::KeyE));
        s.push((150, Shot("p3_ouverte.png")));
        s.push((260, Shot("p4_dedans.png")));
        s.push((264, Quit));
        return s;
    }
    if kind == "vue" {
        // Survol d'un point (BF_VUE="x,z", hauteur BF_ALT) : contrôle des routes et des lieux.
        let alt: f32 = std::env::var("BF_ALT").ok().and_then(|v| v.parse().ok()).unwrap_or(130.0);
        s.push((10, Aerial(alt)));
        s.push((70, Shot("v_vue.png")));
        s.push((74, Quit));
        return s;
    }
    if kind == "fixe" {
        // Mesures : caméra immobile, tournée vers le lieu d'apparition.
        s.push((4, Look(0.0, 0.0)));
        return s;
    }
    if kind == "loin" {
        // Versions lointaines : île entière vue de haut, puis de très haut, puis au sol vers l'horizon.
        s.push((20, Aerial(420.0)));
        s.push((70, Shot("l1_haut.png")));
        s.push((72, Aerial(1100.0)));
        s.push((130, Shot("l2_tres_haut.png")));
        s.push((132, Aerial(0.0)));
        s.push((134, Look(2.4, 0.06)));
        s.push((190, Shot("l3_horizon.png")));
        s.push((192, Quit));
        return s;
    }
    if kind == "maison" {
        // Intérieur d'une maison (serveur lancé avec BF_SPAWN dans le salon) : un tour sur soi-même.
        for (i, yaw) in [0.0f32, 1.5708, 3.1416, -1.5708].iter().enumerate() {
            let t = 20 + i as u32 * 40;
            s.push((t, Look(*yaw, -0.12)));
            s.push((t + 30, Shot(Box::leak(format!("m{}_interieur.png", i + 1).into_boxed_str()))));
        }
        s.push((182, Look(0.0, -0.12)));
        s.push((230, Shot("m5_nord.png")));
        s.push((232, Look(0.0, 0.5)));
        s.push((270, Shot("m6_plafond.png")));
        s.push((272, Quit));
        return s;
    }
    if kind == "tour" {
        // Longue marche en sprint, en changeant de cap : pour surveiller la dérive dans le temps.
        s.push((4, Key(KeyW, true)));
        s.push((5, Key(ShiftLeft, true)));
        for i in 0..400u32 {
            // BF_TOUR : nombre d'images entre deux changements de cap (grand = large boucle).
            let every: u32 = std::env::var("BF_TOUR").ok().and_then(|v| v.parse().ok()).unwrap_or(2500);
            s.push((10 + i * every, Look(i as f32 * 0.9, 0.0)));
        }
        return s;
    }
    if kind == "plan" {
        // Mini-carte, puis grande carte ouverte avec la touche Carte.
        s.push((30, Shot("c1_mini.png")));
        s.extend(tap(34, KeyM));
        s.push((50, Click(0.60, 0.42, false)));
        s.push((60, Shot("c2_grande.png")));
        s.push((64, Wheel(0.52, 0.47, 6.0)));
        s.push((80, Shot("c2b_zoom.png")));
        s.push((88, Wheel(0.52, 0.47, -9.0)));
        s.extend(tap(92, Tab));
        s.push((118, Shot("c3_inventaire.png")));
        s.extend(tap(124, Tab));
        s.push((126, Look(0.9, 0.05)));
        s.push((150, Shot("c4_repere.png")));
        s.push((156, Quit));
        return s;
    }
    if kind == "ile" {
        // Battle Royale : vue d'ensemble de l'île, puis marche vers le lieu d'apparition.
        s.push((20, Aerial(1500.0)));
        s.push((60, Shot("i1_ile.png")));
        s.push((62, Aerial(0.0)));
        s.push((70, Look(0.0, 0.0)));
        s.push((90, Shot("i2_depart.png")));
        s.push((92, Key(KeyW, true)));
        s.push((93, Key(ShiftLeft, true)));
        s.push((330, Shot("i3_ville.png")));
        s.push((520, Key(KeyW, false)));
        s.push((524, Look(0.9, -0.1)));
        s.push((540, Shot("i4_rue.png")));
        s.extend(tap(542, KeyQ));
        s.extend(click(548));
        s.extend(tap(556, KeyC));
        s.extend(click(562));
        s.push((575, Shot("i5_construction.png")));
        s.push((580, Quit));
        return s;
    }
    if kind == "mire" {
        // Chaque arme sans viser puis en visant : son viseur doit tomber sur le réticule.
        s.push((4, Look(0.0, 0.0)));
        for (i, w) in [1u8, 2, 3, 6, 5, 4].iter().enumerate() {
            let t = 10 + i as u32 * 40;
            s.push((t, Step::Weapon(*w)));
            s.push((t + 12, Shot(Box::leak(format!("h{w}.png").into_boxed_str()))));
            s.push((t + 14, Rmb));
            s.push((t + 34, Shot(Box::leak(format!("a{w}.png").into_boxed_str()))));
            s.push((t + 36, Step::Weapon(0)));
        }
        s.push((252, Step::Weapon(1)));
        s.push((254, Look(0.4, 0.40)));
        s.push((266, Shot("h1_haut.png")));
        s.push((268, Look(-0.4, -0.35)));
        s.push((280, Shot("h1_bas.png")));
        s.push((284, Quit));
        return s;
    }
    if kind == "coffre" {
        // Caisse de munitions au sud de la rangée, puis coffre au nord.
        s.push((6, Look(0.5, -0.25)));
        s.push((10, OpenBox(1)));
        s.push((30, Shot("o1_caisse.png")));
        s.push((34, Look(-1.5708, 0.0)));
        s.push((36, Key(KeyW, true)));
        s.push((168, Key(KeyW, false)));
        s.push((170, Look(0.2, -0.3)));
        s.push((174, OpenBox(0)));
        s.push((200, Shot("o2_coffre.png")));
        s.push((205, Quit));
        return s;
    }
    if kind == "sol" {
        // Butin au sol vu de près, puis un saut.
        s.push((22, Look(0.0, -0.5)));
        s.push((30, Shot("g1.png")));
        s.push((32, Look(0.6, -0.35)));
        s.push((40, Shot("g2.png")));
        s.push((42, Look(-0.6, -0.35)));
        s.push((50, Shot("g3.png")));
        s.push((52, Look(0.0, 0.3)));
        s.push((53, Orbit(2.2)));
        s.push((60, Key(Space, true)));
        s.push((62, Key(Space, false)));
        s.push((70, Shot("g4_saut.png")));
        s.push((90, Shot("g5_haut.png")));
        s.push((95, Quit));
        return s;
    }
    if kind == "bench" {
        // Banc d'essai : scène chargée de constructions, le joueur court et tourne la tête.
        s.push((3, Showcase));
        s.push((4, Bench));
        s.push((6, Key(KeyW, true)));
        for i in 0..40u32 {
            s.push((10 + i * 30, Look((i as f32 * 0.7).sin() * 1.2, -0.1 + (i as f32 * 0.4).cos() * 0.15)));
        }
        return s;
    }
    if kind == "walker" {
        // Second joueur : avance vers le centre puis attend.
        s.push((5, Key(KeyW, true)));
        s.push((335, Key(KeyW, false)));
        s.push((1400, Quit));
        return s;
    }
    if kind == "kit" {
        s.push((5, Kit));
        s.push((30, Shot("k1_murs.png")));
        s.push((32, Key(KeyW, true)));
        s.push((82, Key(KeyW, false)));
        s.push((85, Shot("k2_murs_pres.png")));
        s.push((87, Look(0.5, 0.0)));
        s.push((97, Shot("k2b_metal_pres.png")));
        s.push((99, Look(1.5708, 0.05)));
        s.push((110, Shot("k3_cote_a.png")));
        s.push((112, Look(4.7124, 0.05)));
        s.push((124, Shot("k4_cote_b.png")));
        s.push((128, Quit));
        return s;
    }
    if kind == "edits" {
        // Vitrine des formes éditées : murs, escaliers, cônes.
        s.push((5, Showcase));
        s.push((6, Key(KeyW, true)));
        s.push((80, Key(KeyW, false)));
        s.push((84, Look(0.0, -0.08)));
        s.push((95, Shot("e1_escaliers.png")));
        s.push((97, Look(-0.75, -0.05)));
        s.push((108, Shot("e2_cones.png")));
        s.push((110, Look(3.14159, 0.0)));
        s.push((122, Shot("e3_murs.png")));
        s.push((124, Look(-1.35, 0.3)));
        s.push((136, Shot("e4_sols.png")));
        s.push((140, Quit));
        return s;
    }

    s.push((20, Shot("01_depart.png")));
    s.push((24, Orbit(2.7)));
    s.push((32, Shot("01b_face.png")));
    s.push((34, Orbit(0.0)));
    s.push((22, Key(KeyW, true)));
    s.push((96, Orbit(2.0)));
    s.push((104, Shot("01c_course.png")));
    s.push((106, Orbit(0.0)));
    s.push((140, Key(KeyW, false)));
    // Un mur dans chaque matériau : devant, puis de chaque côté.
    s.extend(tap(150, KeyQ));
    s.extend(click(160));
    s.push((170, Look(0.9, 0.0)));
    s.push((172, Rmb));
    s.extend(click(176));
    s.push((186, Look(-0.9, 0.0)));
    s.push((188, Rmb));
    s.extend(click(192));
    s.push((200, Look(0.0, 0.0)));
    s.push((206, Orbit(2.4)));
    s.push((212, Shot("02b_plan.png")));
    s.push((213, Orbit(0.0)));
    s.push((215, Shot("02_murs.png")));
    // Sol au-dessus, cône d'un côté, rampe de l'autre.
    s.push((220, Rmb));
    s.extend(tap(222, KeyF));
    s.push((224, Look(0.0, 0.9)));
    s.extend(click(230));
    s.extend(tap(240, KeyV));
    s.push((242, Look(1.57, 0.0)));
    s.extend(click(248));
    s.extend(tap(256, KeyC));
    s.push((258, Look(-1.57, 0.0)));
    s.extend(click(264));
    s.push((272, Look(0.0, 0.1)));
    s.push((290, Shot("03_pieces.png")));
    // Édition du mur d'en face : une porte (colonne centrale, deux cases du bas).
    s.push((295, Look(0.3, -0.4)));
    s.extend(tap(300, KeyG));
    s.extend(click(308));
    s.push((316, Look(0.3, -0.1)));
    s.extend(click(322));
    s.push((332, Shot("04_edition.png")));
    s.extend(tap(336, KeyG));
    s.push((340, Look(0.0, 0.0)));
    s.push((350, Shot("05_porte.png")));
    // Passe par la porte, se retourne, détruit le mur au fusil.
    s.push((352, Key(KeyW, true)));
    s.push((420, Key(KeyW, false)));
    s.extend(tap(424, Digit2));
    s.push((426, Look(3.1416, 0.0)));
    s.push((445, Lmb(true)));
    s.push((470, Shot("06_tir.png")));
    s.push((540, Lmb(false)));
    // Se tourne vers l'adversaire et l'élimine.
    s.push((545, Look(0.0, 0.0)));
    s.push((560, Shot("07_adversaire.png")));
    s.push((562, Lmb(true)));
    s.push((580, Shot("08_combat.png")));
    s.push((700, Lmb(false)));
    s.push((705, Shot("09_elimination.png")));
    s.push((710, Quit));
    s.sort_by_key(|(t, _)| *t);
    s
}

struct Demo {
    script: Vec<(u32, Step)>,
    next: usize,
    tick: u32,
    dir: String,
    base_yaw: Option<f32>,
    /// Scénario de menus : n'attend pas d'être connecté.
    offline: bool,
}

struct App {
    window: Option<Arc<Window>>,
    gfx: Option<Gfx>,
    game: Game,
    last: Instant,
    acc: f32,
    grabbed: bool,
    focused: bool,
    fps: f32,
    demo: Option<Demo>,
    /// Sortie audio ; absente pendant les démonstrations automatiques.
    audio: Option<audio::Audio>,
    pending_shot: Option<String>,
    atlas: hud::Atlas,
    prof: Prof,
    auto: AutoScale,
    /// Temps de travail de l'image précédente.
    auto_busy: f32,
}

/// Résolution dynamique : cherche la plus grande échelle de rendu qui tient la cadence visée.
struct AutoScale {
    /// Échelle utilisée en ce moment.
    scale: f32,
    since: Instant,
    frames: u32,
    busy: f32,
    /// Essai en cours : (durée moyenne d'une image avant l'essai, sens de l'essai).
    trial: Option<(f32, f32)>,
    /// Pas de nouvelle baisse avant cet instant : les baisses n'aident pas, ce n'est pas la
    /// carte graphique qui limite (plafond du système en fenêtre, par exemple).
    locked_until: Instant,
    lock_secs: f32,
    /// Prochain essai de remontée quand on est sous l'échelle voulue sans tenir la cible.
    probe_at: Instant,
}

impl AutoScale {
    fn new() -> AutoScale {
        let now = Instant::now();
        AutoScale { scale: 0.0, since: now, frames: 0, busy: 0.0, trial: None, locked_until: now + Duration::from_secs(3), lock_secs: 6.0, probe_at: now }
    }

    /// À appeler une fois par image. `dt` : durée de l'image, `busy` : son temps de travail,
    /// `max` : échelle choisie par le joueur, `target` : durée d'image visée (None = pas de cible).
    fn update(&mut self, now: Instant, dt: f32, busy: f32, max: f32, target: Option<f32>) -> f32 {
        let Some(target) = target else {
            self.scale = max;
            return max;
        };
        if self.scale <= 0.0 || self.scale > max {
            self.scale = max;
        }
        // Les à-coups isolés (chargement, changement de fenêtre) ne comptent pas.
        if dt < target * 4.0 {
            self.frames += 1;
            self.busy += busy;
        }
        let span = (now - self.since).as_secs_f32();
        if span < 0.5 || self.frames < 20 {
            return self.scale;
        }
        let avg = span / self.frames as f32;
        let busy = self.busy / self.frames as f32;
        (self.since, self.frames, self.busy) = (now, 0, 0.0);
        if let Some((before, step)) = self.trial.take() {
            if step < 0.0 && avg > before * 0.96 {
                // La baisse n'a rien apporté : retour en arrière, et on attend de plus en plus longtemps.
                self.scale = (self.scale - step).min(max);
                self.locked_until = now + Duration::from_secs_f32(self.lock_secs);
                self.lock_secs = (self.lock_secs * 4.0).min(300.0);
                return self.scale;
            }
            if step > 0.0 && avg > before * 1.04 {
                // La remontée a coûté des images : on la retire.
                self.scale = (self.scale - step).max(0.5);
                self.probe_at = now + Duration::from_secs(8);
                return self.scale;
            }
            if step < 0.0 {
                self.lock_secs = 6.0;
            }
        }
        let missing = avg > target * 1.06;
        if missing && self.scale > 0.5 && now >= self.locked_until {
            self.trial = Some((avg, -0.1));
            self.scale = (self.scale - 0.1).max(0.5);
        } else if self.scale < max && ((!missing && busy < target * 0.62) || (missing && now >= self.probe_at)) {
            // De la marge, ou une échelle réduite qui ne suffit pas : on tente de remonter.
            let step = 0.05f32.min(max - self.scale);
            self.trial = Some((avg, step));
            self.scale += step;
            self.probe_at = now + Duration::from_secs(3);
        }
        self.scale
    }
}

/// Chronométrage des étapes d'une image (variables BF_PROF ou BF_BENCH).
#[derive(Default)]
struct Prof {
    seen: usize,
    on: bool,
    /// Durée du banc d'essai en secondes ; 0 = pas de banc.
    bench: f32,
    /// Banc d'essai avec la limite d'images et la résolution dynamique du joueur.
    limited: bool,
    started: Option<Instant>,
    frames: u32,
    tick: f32,
    build: f32,
    render: f32,
    verts: usize,
    worst: f32,
    window: Option<Instant>,
    total_frames: u32,
}

impl App {
    fn grab(&mut self, on: bool) {
        let Some(win) = &self.window else { return };
        if on {
            let ok = win.set_cursor_grab(CursorGrabMode::Locked).or_else(|_| win.set_cursor_grab(CursorGrabMode::Confined)).is_ok();
            win.set_cursor_visible(!ok);
            self.grabbed = ok;
        } else {
            let _ = win.set_cursor_grab(CursorGrabMode::None);
            win.set_cursor_visible(true);
            self.grabbed = false;
        }
    }

    fn set_fullscreen(&self, on: bool) {
        if let Some(win) = &self.window {
            win.set_fullscreen(on.then(|| Fullscreen::Borderless(None)));
        }
    }

    fn run_demo(&mut self, el: &ActiveEventLoop) {
        let Some(demo) = &mut self.demo else { return };
        if !demo.offline && !self.game.demo_ready() {
            if std::env::var_os("BF_TRACE").is_some() {
                eprintln!("démonstration en attente : {}", self.game.demo_state());
            }
            return;
        }
        let base = *demo.base_yaw.get_or_insert(self.game.yaw);
        demo.tick += 1;
        while demo.next < demo.script.len() && demo.script[demo.next].0 <= demo.tick {
            match &demo.script[demo.next].1 {
                Step::Key(k, down) => self.game.on_key(*k, *down, None),
                Step::Lmb(down) => self.game.lmb = *down,
                Step::Rmb => self.game.on_rmb(true),
                Step::Look(yaw, pitch) => {
                    self.game.yaw = base + yaw;
                    self.game.pitch = *pitch;
                }
                Step::Orbit(a) => self.game.cam_orbit = *a,
                // 254 : onglet « Construction » des paramètres (capture du menu).
                Step::Held(254) => self.game.demo_tab(1),
                Step::Held(h) => self.game.demo_held = (*h != 255).then_some(*h),
                Step::Skin(k) => self.game.demo_skin = Some(*k),
                Step::SettingsTab(t) => self.game.demo_tab(*t),
                Step::Character(k) => self.game.settings.character = *k,
                Step::Pose(k) => self.game.demo_pose = *k,
                Step::Wheel(fx, fy, by) => {
                    if let Some(gfx) = &self.gfx {
                        let (w, h) = gfx.size();
                        self.game.on_mouse_move(w * fx, h * fy);
                        self.game.on_map_wheel(*by);
                    }
                }
                Step::Click(fx, fy, right) => {
                    if let Some(gfx) = &self.gfx {
                        let (w, h) = gfx.size();
                        self.game.on_mouse_move(w * fx, h * fy);
                        self.game.on_ui_click(*right);
                    }
                }
                Step::Weapon(w) => self.game.demo_weapon(*w),
                Step::Showcase => self.game.demo_showcase(),
                Step::Kit => self.game.demo_kit(),
                Step::Aerial(h) => self.game.demo_aerial = (*h > 0.0).then_some(*h),
                Step::OpenBox(id) => self.game.demo_open(*id),
                Step::Bench => self.game.demo_bench_scene(),
                Step::Open(screen) => self.game.demo_screen(*screen),
                Step::Scores(on) => self.game.demo_hold_scores(*on),
                Step::Grab(items) => self.game.demo_grab(items),
                Step::Shot(name) => self.pending_shot = Some(format!("{}/{}", demo.dir, name)),
                Step::Quit => {
                    self.game.quit();
                    el.exit();
                }
            }
            demo.next += 1;
        }
    }

    fn frame(&mut self, el: &ActiveEventLoop) {
        // Limite d'images : on dort l'essentiel de l'attente, puis on attend activement
        // la dernière fraction pour un rythme régulier.
        let st = &self.game.settings;
        let limit = if (self.prof.bench > 0.0 && !self.prof.limited) || st.vsync { 0 } else { st.fps_limit };
        // Fenêtre masquée ou synchro inopérante : on garde un garde-fou à 1000 images/s.
        let min_frame = Duration::from_secs_f64(1.0 / if limit > 0 { limit as f64 } else { 1000.0 });
        let target = self.last + min_frame;
        let now = Instant::now();
        if now < target {
            let left = target - now;
            if left > Duration::from_micros(1500) {
                std::thread::sleep(left - Duration::from_micros(1200));
            }
            while Instant::now() < target {
                std::hint::spin_loop();
            }
        }
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.25);
        self.last = now;
        self.fps += (1.0 / dt.max(1e-4) - self.fps) * 0.05;
        self.acc += dt;
        let frame_start = Instant::now();
        let t0 = Instant::now();
        while self.acc >= DT {
            self.acc -= DT;
            self.run_demo(el);
            self.game.tick();
        }
        self.prof.tick += t0.elapsed().as_secs_f32();
        self.prof.worst = self.prof.worst.max(dt);
        // Sons de l'image, entendus depuis le joueur.
        let cues = std::mem::take(&mut self.game.cues);
        if let Some(audio) = &self.audio {
            let (ear, yaw) = self.game.listener();
            audio.play(&cues, ear, yaw, self.game.settings.volume);
        }
        // Demandes du jeu à la fenêtre.
        for req in std::mem::take(&mut self.game.requests) {
            match req {
                UiRequest::Quit => {
                    self.game.quit();
                    el.exit();
                }
                UiRequest::Fullscreen(on) => self.set_fullscreen(on),
                UiRequest::Vsync(on) => {
                    if let Some(gfx) = &mut self.gfx {
                        gfx.set_vsync(on);
                    }
                }
            }
        }
        // La souris n'est capturée qu'en jeu ; dans un menu elle redevient un curseur.
        let want = self.game.wants_grab() && self.focused && self.demo.is_none();
        if want != self.grabbed {
            self.grab(want);
        }
        let (Some(gfx), Some(win)) = (&mut self.gfx, &self.window) else { return };
        let (w, h) = gfx.size();
        let ui = win.scale_factor() as f32;
        let info = format!("{} - {}", gfx.backend, gfx.adapter_name);
        // Échelle de rendu de cette image : celle du joueur, ou moins si la cadence visée
        // (la limite d'images) n'est pas tenue.
        {
            let st = &self.game.settings;
            let target = (st.auto_scale && !st.vsync && st.fps_limit > 0 && (self.prof.bench == 0.0 || self.prof.limited)).then(|| 1.0 / st.fps_limit as f32);
            let max = st.render_scale.clamp(0.5, 1.0);
            let scale = self.auto.update(now, dt, self.auto_busy, max, target);
            self.game.shown_scale = if scale < max - 0.01 { Some(scale) } else { None };
        }
        let t1 = Instant::now();
        let data = self.game.build_frame(self.acc / DT, dt, w, h, ui, &info, self.fps, &self.atlas);
        self.prof.build += t1.elapsed().as_secs_f32();
        if self.prof.on && t1.elapsed().as_secs_f32() > 0.02 {
            println!("LENT préparation {:.1} ms : {}", t1.elapsed().as_secs_f32() * 1000.0, self.game.slow_note());
        }
        self.prof.seen += data.world_ranges.iter().map(|r| r.1 as usize).sum::<usize>();
        self.prof.verts += data.dynamic.len() + data.blend.len() + data.hud.len() + data.world_updates.iter().map(|u| u.1.len()).sum::<usize>();
        let st = &self.game.settings;
        let frame = Frame {
            view_proj: data.view_proj,
            cam: data.cam,
            world_updates: &data.world_updates,
            world_count: data.world_count,
            world_ranges: &data.world_ranges,
            shadow_ranges: &data.shadow_ranges,
            shadow_center: data.shadow_center,
            day: data.day,
            dynamic: &data.dynamic,
            alpha: &data.blend,
            hud: &data.hud,
            skins: &data.skins,
            models: &data.models,
            bones: &data.bones,
            time: data.time,
            fires: data.fires,
            shadows: st.shadows,
            ao: st.ao,
            post: st.post,
            render_scale: self.auto.scale.max(0.25),
        };
        let shot = self.pending_shot.take();
        let t2 = Instant::now();
        gfx.render(&frame, shot.as_deref());
        self.prof.render += t2.elapsed().as_secs_f32();
        if self.prof.on && t2.elapsed().as_secs_f32() > 0.03 {
            println!("LENT rendu {:.1} ms", t2.elapsed().as_secs_f32() * 1000.0);
        }
        self.auto_busy = frame_start.elapsed().as_secs_f32();
        if let Some(path) = shot {
            println!("capture : {path}");
        }
        // Mesures : moyenne par image sur chaque fenêtre de deux secondes.
        let p = &mut self.prof;
        if p.on {
            p.frames += 1;
            let start = *p.window.get_or_insert(now);
            let span = (now - start).as_secs_f32();
            if span >= 2.0 {
                let n = p.frames as f32;
                println!(
                    "{:6.1} FPS | échelle {:3.0} % | simulation {:5.2} ms | préparation {:5.2} ms | rendu {:5.2} ms | pire image {:5.1} ms | {:6.0} sommets/image | monde {} sommets, {:.0} vus | {}",
                    n / span,
                    self.auto.scale * 100.0,
                    p.tick / n * 1000.0,
                    p.build / n * 1000.0,
                    p.render / n * 1000.0,
                    p.worst * 1000.0,
                    p.verts as f32 / n,
                    self.game.world_len(),
                    p.seen as f32 / n,
                    gfx.present_mode(),
                );
                println!("       {}", self.game.lod_note());
                p.total_frames += p.frames;
                (p.frames, p.tick, p.build, p.render, p.verts, p.worst) = (0, 0.0, 0.0, 0.0, 0, 0.0);
                p.seen = 0;
                p.window = Some(now);
            }
            if p.bench > 0.0 && self.game.demo_ready() {
                let begun = *p.started.get_or_insert(now);
                if (now - begun).as_secs_f32() > p.bench {
                    self.game.quit();
                    el.exit();
                }
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title("Epicube Royal").with_inner_size(LogicalSize::new(1280.0, 720.0));
        let window = Arc::new(el.create_window(attrs).expect("création de la fenêtre"));
        // Premier lancement : pleine résolution. La résolution dynamique la baisse d'elle-même
        // si la cadence visée n'est pas tenue.
        if self.game.settings.render_scale <= 0.0 {
            self.game.settings.render_scale = 1.0;
        }
        let vsync = self.game.settings.vsync && self.prof.bench == 0.0;
        let t_gfx = Instant::now();
        let skins = character::skin_meshes();
        let model_meshes = models::load();
        let t_skins = t_gfx.elapsed();
        let made = Gfx::new(window.clone(), &self.atlas, &skins, &model_meshes, vsync, self.game.settings.metal && cfg!(target_os = "macos"));
        if std::env::var_os("BF_PROF").is_some() {
            println!("modèles : {:.0} ms, initialisation du rendu : {:.0} ms", t_skins.as_secs_f32() * 1000.0, (t_gfx.elapsed() - t_skins).as_secs_f32() * 1000.0);
        }
        match made {
            Ok(gfx) => {
                println!("Rendu : {} sur {}", gfx.backend, gfx.adapter_name);
                window.set_title(&format!("Epicube Royal — {} ({})", gfx.backend, gfx.adapter_name));
                self.gfx = Some(gfx);
            }
            Err(e) => {
                eprintln!("Erreur graphique : {e}");
                el.exit();
                return;
            }
        }
        self.window = Some(window);
        self.last = Instant::now();
        if (self.game.settings.fullscreen && self.demo.is_none()) || std::env::var_os("BF_FULLSCREEN").is_some() {
            self.set_fullscreen(true);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                self.game.settings.save();
                self.game.quit();
                el.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(gfx) = &mut self.gfx {
                    gfx.resize(size.width, size.height);
                }
            }
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                if !focused && self.demo.is_none() {
                    self.game.on_focus_lost();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if self.demo.is_some() {
                    return;
                }
                let PhysicalKey::Code(code) = event.physical_key else { return };
                let pressed = event.state == ElementState::Pressed;
                self.game.on_key(code, pressed, event.text.as_deref());
            }
            WindowEvent::CursorMoved { position, .. } => self.game.on_mouse_move(position.x as f32, position.y as f32),
            WindowEvent::MouseInput { state, button, .. } => {
                if self.demo.is_some() {
                    return;
                }
                let pressed = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => self.game.on_mouse_left(pressed),
                    MouseButton::Right if self.game.wants_grab() => self.game.on_rmb(pressed),
                    MouseButton::Right if pressed && (self.game.map_open || self.game.inv_open) => self.game.on_ui_click(true),
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if self.game.map_open {
                    // Pavé tactile : défilement en pixels, bien plus fin qu'un cran de molette.
                    let step = if matches!(delta, MouseScrollDelta::PixelDelta(_)) { y / 40.0 } else { y };
                    self.game.on_map_wheel(step);
                }
                if self.grabbed && y.abs() > 0.5 {
                    self.game.on_wheel(if y > 0.0 { -1 } else { 1 });
                }
            }
            WindowEvent::RedrawRequested => self.frame(el),
            _ => {}
        }
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if self.grabbed {
                self.game.look(delta.0 as f32, delta.1 as f32);
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        // Démonstration : les images sont produites même si la fenêtre est cachée
        // (macOS n'envoie plus de demande d'affichage à une fenêtre masquée).
        if self.demo.is_some() && self.window.is_some() {
            self.frame(el);
            return;
        }
        if let Some(win) = &self.window {
            win.request_redraw();
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut settings = Settings::load();
    // Une adresse en argument (ou une démonstration) saute le menu principal.
    let addr = args.next();
    let script = std::env::var("BF_SCRIPT").unwrap_or_default();
    let demo = std::env::var("BF_DEMO").ok().map(|dir| {
        let _ = std::fs::create_dir_all(&dir);
        Demo { script: demo_script(&script), next: 0, tick: 0, dir, base_yaw: None, offline: script == "menu" || script == "perso" }
    });
    if let Some(addr) = &addr {
        settings.server = addr.clone();
        if let Some(name) = args.next() {
            settings.name = name;
        }
    }
    // Réglages forcés pour les mesures (sans toucher au fichier de réglages).
    if let Some(v) = std::env::var("BF_SCALE").ok().and_then(|v| v.parse().ok()) {
        settings.render_scale = v;
    }
    if let Ok(v) = std::env::var("BF_METAL") {
        settings.metal = v != "0";
    }
    if let Ok(v) = std::env::var("BF_SHADOWS") {
        settings.shadows = v != "0";
    }
    if let Ok(v) = std::env::var("BF_AO") {
        settings.ao = v != "0";
    }
    if let Ok(v) = std::env::var("BF_POST") {
        settings.post = v != "0";
    }
    let auto = addr.is_some() && script != "menu" && script != "perso";
    let event_loop = EventLoop::new().expect("boucle d'événements");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        window: None,
        gfx: None,
        game: Game::new(settings, auto),
        // Pas de son pendant les démonstrations automatiques (captures).
        audio: if std::env::var_os("BF_DEMO").is_some() { None } else { audio::Audio::new() },
        last: Instant::now(),
        acc: 0.0,
        grabbed: false,
        focused: true,
        fps: 60.0,
        demo,
        pending_shot: None,
        atlas: {
            let t = Instant::now();
            let atlas = hud::Atlas::load();
            if std::env::var_os("BF_PROF").is_some() {
                println!("police : {:.0} ms", t.elapsed().as_secs_f32() * 1000.0);
            }
            atlas
        },
        auto: AutoScale::new(),
        auto_busy: 0.0,
        prof: Prof {
            seen: 0,
            on: std::env::var_os("BF_PROF").is_some() || std::env::var_os("BF_BENCH").is_some(),
            bench: std::env::var("BF_BENCH").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0),
            limited: std::env::var_os("BF_LIMITED").is_some(),
            ..Default::default()
        },
    };
    event_loop.run_app(&mut app).expect("exécution");
    local_server::stop_all();
}
