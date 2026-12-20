// Jarvis desktop host (#607): the Rust server in a Tauri v2 webview, with the tray and the global
// shortcuts that used to be Jarvis.exe's. The page in `public/` is unchanged: it is shown in the
// system webview (WebView2, WKWebView, WebKitGTK), so Chrome is not needed any more.
//
// Not ported here yet: the floating sphere, the screen capture, the native dictation and the C#
// launcher tools. The page still works without them; they are named in the README.

use std::time::Duration;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Serves the API on the loopback, like `jarvis-server` does, on a thread of its own.
fn start_server(paths: jarvis_core::paths::JarvisPaths) -> u16 {
    let port = paths.port;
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
    port
}

fn main() {
    let paths = jarvis_core::paths::JarvisPaths::from_env();
    let port = start_server(paths);

    // wait for the server to answer, then show the page
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let url: tauri::Url = format!("http://127.0.0.1:{port}").parse().unwrap();

    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    // Ctrl + Windows: the launcher's own shortcut, which shows the sphere
                    let action = if *shortcut == ctrl_win() { "show" } else { "show" };
                    jarvis_core::turns::broadcast(action);
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url.clone()))
                .title("Jarvis")
                .inner_size(1100.0, 780.0)
                .min_inner_size(720.0, 520.0)
                .build();

            // the tray: the same "icône près de l'horloge" the C# launcher showed
            let show = tauri::menu::MenuItem::with_id(app, "show", "Ouvrir Jarvis", true, None::<&str>)?;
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
            if let Ok(gs) = app.global_shortcut().register(ctrl_win()) {
                let _ = gs;
            }
            if let Ok(gs) = app
                .global_shortcut()
                .register(Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyJ))
            {
                let _ = gs;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the Jarvis host");
}

/// Ctrl + Windows (the launcher's own shortcut for the sphere).
fn ctrl_win() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SUPER), Code::KeyW)
}
