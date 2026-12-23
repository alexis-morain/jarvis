use std::io;
use std::net::SocketAddr;

use nemos_core::keys::read_keys;
use nemos_core::paths::NemosPaths;
use nemos_http::router;
use tokio::net::TcpListener;

fn print_banner(port: u16, has_key: bool) {
    println!("==============================================");
    println!("  Nemos est en ligne : http://localhost:{port}");
    if has_key {
        println!("  Clé Gemini trouvée.");
    } else {
        println!("  ATTENTION : aucune clé Gemini");
    }
    println!("  Gardez cette fenêtre ouverte. Fermez-la pour arrêter Nemos.");
    println!("==============================================");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(unix)]
    let hangup = async {
        if let Ok(mut sig) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    #[cfg(not(unix))]
    let hangup = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
        _ = hangup => {},
    }
}

fn main() {
    let paths = NemosPaths::from_env();
    // MCP over stdin/stdout for another AI app: no port, nothing else on stdout
    if std::env::args().any(|a| a == "--mcp") {
        eprintln!("Nemos MCP : lecture seule de {}", paths.data_dir.display());
        nemos_core::mcp_server::run_stdio(&paths.data_dir);
        return;
    }
    serve(paths);
}

#[tokio::main]
async fn serve(paths: NemosPaths) {
    let app = router(paths.clone());

    let addr = SocketAddr::from(([127, 0, 0, 1], paths.port));
    let listener = match TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
            println!(
                "Nemos tourne déjà sur http://localhost:{} — rien à faire.",
                paths.port
            );
            return;
        }
        Err(e) => {
            eprintln!("Impossible d'écouter sur {addr}: {e}");
            std::process::exit(1);
        }
    };

    let has_key = read_keys(&paths.data_dir)
        .get("GEMINI_API_KEY")
        .is_some_and(|k| !k.is_empty());
    print_banner(paths.port, has_key);

    if let Err(e) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        eprintln!("Erreur du serveur : {e}");
        std::process::exit(1);
    }
}
