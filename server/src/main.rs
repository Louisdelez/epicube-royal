use std::sync::atomic::AtomicBool;

fn main() {
    // « --br » : partie de Battle Royale sur l'île (port 7778 par défaut), sinon Build Fight.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let island = args.iter().any(|a| a == "--br");
    let port = args.iter().find_map(|a| a.parse().ok()).unwrap_or(if island { shared::consts::PORT + 1 } else { shared::consts::PORT });
    let mut server = match server::Server::bind_mode(port, island) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Impossible d'ouvrir le port UDP {port} : {e}");
            std::process::exit(1);
        }
    };
    println!("Serveur Epicube Royal ({}) en écoute sur le port UDP {port} (Ctrl+C pour arrêter)", if island { "Battle Royale" } else { "Build Fight" });
    server.run(&AtomicBool::new(false));
}
