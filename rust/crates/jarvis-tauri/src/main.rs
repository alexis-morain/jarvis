// Jarvis desktop host (#607, #608): the whole app. It starts the Rust server in-process on the
// loopback and shows the page of `public/` in the system webview (WebView2, WKWebView, WebKitGTK),
// so neither Chrome nor the C# launcher is needed any more. It replaces Jarvis.exe: the window, the
// tray icon and the global shortcuts.
//
// Not ported here yet: the floating sphere, the screen capture, the native dictation, the meeting
// recorder's audio and the C# launcher tools. The page degrades from each of them.

mod audio;
mod recorder;

use std::path::PathBuf;
use std::time::Duration;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Where `public/` is: the bundled resources in the shipped app, the repository next to it in dev.
fn public_dir(app: &tauri::App) -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(res) = app.path().resource_dir() {
        // Tauri copies the resources as given, or under `_up_/` when the path climbs out of the crate
        candidates.push(res.join("public"));
        candidates.push(res.join("_up").join("_up").join("_up").join("public"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("public"));
        }
    }
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("public"),
    );
    candidates
        .into_iter()
        .find(|p| p.join("index.html").is_file())
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("..")
                .join("public")
        })
}

/// Serves the API on the loopback, like `jarvis-server` does, on a thread of its own.
fn start_server(paths: jarvis_core::paths::JarvisPaths, port: u16) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(_) => return,
        };
        rt.block_on(async move {
            let app = jarvis_http::router(paths.clone());
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            match tokio::net::TcpListener::bind(addr).await {
                Ok(listener) => {
                    let _ = axum::serve(listener, app).await;
                }
                Err(_) => eprintln!("Jarvis tourne déjà sur http://localhost:{port}"),
            }
        });
    });
}

fn main() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    // the launcher's own shortcut: it shows the sphere, which the page listens for
                    jarvis_core::turns::broadcast("show");
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                })
                .build(),
        )
        .setup(move |app| {
            // the server serves the page from the bundled resources
            std::env::set_var("JARVIS_PUBLIC", public_dir(app));
            let paths = jarvis_core::paths::JarvisPaths::from_env();
            let port = paths.port;
            start_server(paths, port);
            // the recorder stands in for Jarvis.exe: it answers the server's commands
            recorder::spawn(port);

            // wait for the server to answer, then show the page
            for _ in 0..150 {
                if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let url: tauri::Url = format!("http://127.0.0.1:{port}").parse().unwrap();
            let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title("Jarvis")
                .inner_size(1100.0, 780.0)
                .min_inner_size(720.0, 520.0)
                .build();

            // the tray: the same "icône près de l'horloge" the C# launcher showed
            let show =
                tauri::menu::MenuItem::with_id(app, "show", "Ouvrir Jarvis", true, None::<&str>)?;
            let quit = tauri::menu::MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
            let menu = tauri::menu::Menu::with_items(app, &[&show, &quit])?;
            let _ = tauri::tray::TrayIconBuilder::new()
                .tooltip("Jarvis")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app);

            // the launcher's shortcuts: Ctrl + Windows shows the sphere, Ctrl + Alt + J opens the window
            let _ = app.global_shortcut().register(ctrl_win());
            let _ = app
                .global_shortcut()
                .register(Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyJ));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the Jarvis host");
}

/// Ctrl + Windows (the launcher's own shortcut for the sphere).
fn ctrl_win() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SUPER), Code::KeyW)
}
