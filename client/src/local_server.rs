//! Serveur local démarré par le jeu.
//!
//! Le jeu et le serveur sont livrés côte à côte (archives des releases, installation par
//! Epicube Hub). Quand le joueur rejoint une adresse locale et qu'aucun serveur n'y écoute,
//! le jeu lance lui-même `epicube-royal-server` depuis son propre dossier, sans fenêtre, et
//! l'arrête en quittant. Un serveur déjà lancé à la main sur ce port est utilisé tel quel.

use std::net::UdpSocket;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

static STARTED: Mutex<Vec<(u16, Child)>> = Mutex::new(Vec::new());

/// L'adresse désigne-t-elle cette machine ?
fn is_local(host: &str) -> bool {
    matches!(host.trim_matches(['[', ']']), "127.0.0.1" | "localhost" | "0.0.0.0" | "::1" | "")
}

/// Le programme serveur, à côté de l'exécutable du jeu.
fn server_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent()?.join(format!("epicube-royal-server{}", std::env::consts::EXE_SUFFIX));
    path.is_file().then_some(path)
}

/// Démarre un serveur local pour `addr` (« hôte:port ») s'il le faut. `island` : mode Battle
/// Royale. Renvoie vrai si un serveur vient d'être lancé (il lui faut un instant pour répondre).
pub fn ensure(addr: &str, island: bool) -> bool {
    let Some((host, port)) = addr.rsplit_once(':') else { return false };
    let Ok(port) = port.parse::<u16>() else { return false };
    if !is_local(host) {
        return false;
    }
    let mut started = STARTED.lock().unwrap_or_else(|e| e.into_inner());
    // Celui qu'on a lancé tourne encore : rien à faire.
    if let Some((_, child)) = started.iter_mut().find(|(p, _)| *p == port) {
        if matches!(child.try_wait(), Ok(None)) {
            return false;
        }
    }
    started.retain(|(p, _)| *p != port);
    // Le port est-il libre ? S'il est pris, un serveur (lancé à la main) y écoute déjà.
    match UdpSocket::bind(("0.0.0.0", port)) {
        Ok(probe) => drop(probe),
        Err(_) => return false,
    }
    let Some(path) = server_path() else {
        eprintln!("Pas de serveur local à côté du jeu : rien n'écoute sur le port {port}.");
        return false;
    };
    let mut cmd = Command::new(&path);
    if island {
        cmd.arg("--br");
    }
    cmd.arg(port.to_string()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Pas de fenêtre de console pour le serveur.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.spawn() {
        Ok(child) => {
            println!("Serveur local démarré ({}) sur le port {port}.", if island { "Battle Royale" } else { "Build Fight" });
            started.push((port, child));
            true
        }
        Err(e) => {
            eprintln!("Impossible de démarrer le serveur local {} : {e}", path.display());
            false
        }
    }
}

/// Arrête les serveurs lancés par le jeu (à la fermeture).
pub fn stop_all() {
    let mut started = STARTED.lock().unwrap_or_else(|e| e.into_inner());
    for (_, child) in started.iter_mut() {
        let _ = child.kill();
        let _ = child.wait();
    }
    started.clear();
}
