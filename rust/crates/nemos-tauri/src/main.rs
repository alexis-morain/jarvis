// Nemos desktop host (#607, #608): the whole app. It starts the Rust server in-process on the
// loopback and shows the page of `public/` in the system webview (WebView2, WKWebView, WebKitGTK).
// ui.rs holds the windows (main, small sphere, Assistant). The rest is the same everywhere, on top of two
// modules each system has its own file for: `win` (windows, typing, controls) and `keys` (shortcuts).

// no console window next to the app; a debug build keeps it for its messages
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod audio;
mod calls;
mod caret;
mod focus;
mod hotkeys;
#[cfg_attr(windows, path = "hook.rs")]
#[cfg_attr(not(windows), path = "grab.rs")]
mod keys;
mod recorder;
mod screen;
mod single;
#[cfg(not(target_os = "linux"))]
#[cfg_attr(target_os = "macos", path = "speech_mac.rs")]
mod speech;
mod ui;
#[cfg_attr(target_os = "macos", path = "mac.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
mod win;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nemos_core::paths::{NemosPaths, DEFAULT_PORT};
use nemos_core::wake_log::wake_log;
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Manager;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Where `public/` is: the bundled resources in the shipped app, the repository in dev.
fn public_dir(app: &tauri::App) -> PathBuf {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public");
    // a debug build reads the page being edited, not the copy made when it was compiled
    if cfg!(debug_assertions) && repo.is_dir() {
        return repo;
    }
    // Tauri copies the resources as given, or under `_up_/` when the path climbs out of the crate
    app.path()
        .resource_dir()
        .map(|res| [res.join("public"), res.join("_up_/_up_/_up_/public")])
        .into_iter()
        .flatten()
        .find(|p| p.join("index.html").is_file())
        .unwrap_or(repo)
}

/// The data folder: `NEMOS_DATA`, or the installed app's. Known before Tauri starts, for the lock and the log.
fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("NEMOS_DATA").filter(|v| !v.is_empty()) {
        return Some(dir.into());
    }
    let base = dirs::data_dir()?;
    Some(if cfg!(windows) {
        base.join("Nemos")
    } else if cfg!(target_os = "macos") {
        base.join("Nemos").join("data")
    } else {
        base.join("nemos").join("data")
    })
}

/// `Nemos --mcp`: another AI app reads the meetings through stdin/stdout, with no window, tray nor
/// port, whether Nemos runs or not. No Tauri app exists yet, so `dirs` gives the folder Tauri would.
fn serve_mcp() {
    let Some(data) = data_dir() else {
        eprintln!("Nemos MCP : dossier de données introuvable");
        std::process::exit(1);
    };
    eprintln!("Nemos MCP : lecture seule de {}", data.display());
    nemos_core::mcp_server::run_stdio(&data);
}

/// 1.61.0 wrote its data next to the program: a first installation of that version gets it back.
/// Nothing is done when the data folder already holds settings.
fn adopt_misplaced_data(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.join("reglages.json").exists() || !from.join("reglages.json").exists() {
        return Ok(());
    }
    fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
        if !from.is_dir() {
            return std::fs::copy(from, to).map(|_| ());
        }
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            copy(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    }
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let path = e?.path();
        let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("");
        let name = path.file_name().and_then(|x| x.to_str()).unwrap_or("");
        let data = if path.is_dir() {
            !matches!(name, "_up_" | "node" | "public")
        } else {
            matches!(ext, "json" | "txt" | "log" | "jsonl" | "md")
        };
        // the settings go last: they mark the copy as done
        if data && name != "reglages.json" && !to.join(name).exists() {
            copy(&path, &to.join(name))?;
        }
    }
    copy(&from.join("reglages.json"), &to.join("reglages.json"))
}

/// Serves the API on the loopback, like `nemos-server` does, on a thread of its own.
fn start_server(paths: NemosPaths) {
    std::thread::spawn(move || {
        let log = |msg: String| wake_log(&paths.data_dir, &msg);
        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(e) => return log(format!("Serveur impossible à lancer : {e}")),
        };
        rt.block_on(async {
            let port = paths.port;
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            match tokio::net::TcpListener::bind(addr).await {
                Ok(listener) => {
                    let served = axum::serve(listener, nemos_http::router(paths.clone())).await;
                    log(format!("Serveur arrêté : {served:?}"));
                }
                Err(e) => log(format!("Port {port} indisponible : {e}")),
            }
        });
    });
}

/// A plain local request, before any runtime exists. None when nothing answers.
fn request(port: u16, head: &str, body: &str) -> Option<String> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    write!(
        s,
        "{head} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .ok()?;
    let mut out = String::new();
    s.read_to_string(&mut out).ok()?;
    Some(out)
}

/// The Node server of a version before 1.61 (#608) outlives its app when the app is replaced: it keeps
/// the port and has no window left to show, so the new app opened nothing (#658). Stop it, then start
/// normally. Without `lsof`, nothing is stopped.
#[cfg(unix)]
fn stop_old_node_server(port: u16) -> bool {
    let output = |program: &str, args: &[&str]| {
        std::process::Command::new(program)
            .args(args)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .unwrap_or_default()
    };
    let listening = format!("-iTCP:{port}");
    let pid = output("lsof", &["-nP", "-t", &listening, "-sTCP:LISTEN"]);
    // one process only, and the old server for sure: anything else is left alone
    if pid.parse::<u32>().is_err()
        || !is_old_node_server(&output("ps", &["-o", "command=", "-p", &pid]))
    {
        return false;
    }
    output("kill", &[&pid]);
    for _ in 0..50 {
        if TcpStream::connect(("127.0.0.1", port)).is_err() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// `ps` line of the old server: Node running server.js.
#[cfg(unix)]
fn is_old_node_server(command: &str) -> bool {
    let mut words = command.split_whitespace();
    let program = words.next().unwrap_or("");
    let node = Path::new(program)
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("node"));
    node && words.any(|w| w == "server.js" || w.ends_with("/server.js"))
}

/// Nemos already runs: it is asked to show itself, and this second copy has nothing to do.
fn already_running(port: u16, tray_only: bool) -> bool {
    if !request(port, "GET /api/status", "").is_some_and(|r| r.contains("\"version\"")) {
        return false;
    }
    #[cfg(unix)]
    if stop_old_node_server(port) {
        return false;
    }
    if !tray_only {
        request(port, "POST /api/hotkey", "{\"action\":\"show\"}");
    }
    true
}

/// The window's program has no console: without this, an error that ends Nemos leaves no trace.
fn log_panics(data: PathBuf) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        wake_log(&data, &format!("Erreur interne : {info}"));
        default(info);
    }));
}

/// Tells the user why this copy closes: the first one is stuck, and only they can end it.
fn say_stuck(data: &Path) {
    let folder = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.display().to_string()))
        .unwrap_or_default();
    let text = if ui::french(data) {
        format!("Nemos est déjà ouvert, mais il ne répond pas.\n\nTermine « Nemos » dans le gestionnaire des tâches (Moniteur d'activité sur Mac), puis rouvre-le.\n\nSi ça recommence, ton antivirus le bloque peut-être : ajoute une exception pour le dossier\n{folder}")
    } else {
        format!("Nemos is already open, but it does not answer.\n\nEnd \"Nemos\" in the task manager (Activity Monitor on a Mac), then open it again.\n\nIf it happens again, your antivirus may be blocking it: add an exception for the folder\n{folder}")
    };
    win::alert("Nemos", &text);
}

fn quit(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // a meeting being recorded writes its last piece first
        recorder::finish().await;
        nemos_core::local_engine::stop();
        app.exit(0);
    });
}

/// How long a second Nemos waits for the first one to answer or to end.
const PATIENCE: Duration = Duration::from_secs(15);

fn main() {
    if std::env::args().any(|a| a == "--mcp") {
        return serve_mcp();
    }
    // opened from the Dock, the app does not get the shell's PATH: `claude` or `npx` would look missing
    #[cfg(target_os = "macos")]
    nemos_core::mac_path::complete();
    let tray_only = std::env::args().any(|a| a == "--tray");
    let port = std::env::var("NEMOS_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .filter(|p| *p > 0)
        .unwrap_or(DEFAULT_PORT);
    let begin = Instant::now();
    let data = data_dir().expect("a data folder");
    let _ = std::fs::create_dir_all(&data);
    log_panics(data.clone());
    let pid = std::process::id();
    let log = |msg: &str| wake_log(&data, &format!("{msg} (processus {pid})"));
    let answers = || already_running(port, tray_only);
    // held until the end of main, so for the whole life of the app
    let _lock = match single::start(&data, port, tray_only, PATIENCE, answers) {
        single::Start::First(lock) => {
            if lock.is_none() {
                log("Verrou de démarrage impossible");
            }
            lock
        }
        single::Start::Running => return log("Nemos tourne déjà : deuxième lancement arrêté"),
        single::Start::Waited => {
            return log("Nemos ne répond pas encore : lancement de trop arrêté");
        }
        single::Start::Stuck(_waiting) => {
            log("Nemos est déjà ouvert mais ne répond pas : lancement arrêté");
            if !tray_only {
                say_stuck(&data);
            }
            return;
        }
    };
    log(&format!(
        "Démarrage de Nemos {}",
        nemos_core::version::version()
    ));
    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    let pressed = event.state() == ShortcutState::Pressed;
                    #[cfg(not(windows))]
                    if keys::event(shortcut, pressed) {
                        return;
                    }
                    if !pressed {
                        return;
                    }
                    if shortcut.key == Code::Escape {
                        // the emergency stop: the server tells the hands to let go
                        let data = app.state::<ui::Host>().data.clone();
                        nemos_core::local_tools::stop(&data, "raccourci");
                    } else {
                        ui::show_main(app);
                    }
                })
                .build(),
        )
        .on_window_event(ui::on_window_event)
        .setup(move |app| {
            std::env::set_var("NEMOS_PUBLIC", public_dir(app));
            if std::env::var_os("NEMOS_DATA").is_none_or(|v| v.is_empty()) {
                let dir = data.clone();
                std::fs::create_dir_all(&dir)?;
                if let Some(old) = std::env::current_exe()?.parent() {
                    if let Err(e) = adopt_misplaced_data(old, &dir) {
                        wake_log(&dir, &format!("Données de la 1.61.0 non reprises : {e}"));
                    }
                }
                std::env::set_var("NEMOS_DATA", dir);
            }
            let paths = NemosPaths::from_env();
            let data = paths.data_dir.clone();
            app.manage(ui::Host::new(port, data.clone()));
            start_server(paths);
            let handle = app.handle().clone();
            // the recorder stands in for the old Nemos.exe: it answers the server's commands
            recorder::spawn(handle.clone(), port);
            calls::spawn(handle.clone());

            // wait for the server to answer, then show the page
            let ready = (0..150).any(|_| {
                let up = TcpStream::connect(("127.0.0.1", port)).is_ok();
                if !up {
                    std::thread::sleep(Duration::from_millis(100));
                }
                up
            });
            let ms = begin.elapsed().as_millis();
            // the last line of a Nemos stuck on its webview
            ui::log(
                &handle,
                &if ready {
                    format!("Serveur prêt en {ms} ms, ouverture des fenêtres")
                } else {
                    format!("Le serveur ne répond pas après {ms} ms, ouverture des fenêtres")
                },
            );
            ui::build_main(&handle, !tray_only)?;
            ui::build_bubble(&handle)?;
            ui::watch(&handle);
            nemos_core::shortcuts::set_available(win::sees_windows());
            focus::start(&handle, data.clone());
            hotkeys::start(&handle, data);
            #[cfg(not(target_os = "linux"))]
            std::thread::spawn(|| {
                nemos_core::native_speech::set_languages(speech::languages());
                nemos_core::native_speech::set_ready(speech::available());
            });

            let l = |fr, en| ui::l(&handle, fr, en);
            let open = MenuItem::with_id(
                app,
                "open",
                l("Ouvrir Nemos", "Open Nemos"),
                true,
                None::<&str>,
            )?;
            let sphere = CheckMenuItem::with_id(
                app,
                "sphere",
                l("Afficher la petite sphère", "Show the small sphere"),
                true,
                ui::bubble_enabled(&handle),
                None::<&str>,
            )?;
            let caret = CheckMenuItem::with_id(
                app,
                "caret",
                l(
                    "Sphère près du curseur pendant la dictée",
                    "Sphere near the cursor while dictating",
                ),
                true,
                caret::enabled(&handle),
                None::<&str>,
            )?;
            let exit = MenuItem::with_id(
                app,
                "quit",
                l("Quitter Nemos", "Quit Nemos"),
                true,
                None::<&str>,
            )?;
            let menu = Menu::with_items(app, &[&open, &sphere, &caret, &exit])?;
            app.state::<ui::Host>().set_sphere_item(sphere);
            let mut tray = TrayIconBuilder::new()
                .tooltip("Nemos")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        ui::show_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            // the macOS update quits like the tray does, then reopens the new app (#651)
            let host = app.handle().clone();
            nemos_core::mac_update::set_quit(move || quit(&host));
            // the menus of the tray and of the sphere share these entries
            app.on_menu_event(|app, event| match event.id.as_ref() {
                "open" => ui::show_main(app),
                "assistant" => ui::start_assistant(app),
                "sphere" => ui::toggle_bubble(app),
                "caret" => caret::toggle(app),
                "quit" => quit(app),
                _ => {}
            });

            // Ctrl + Alt + J opens Nemos, Ctrl + Alt + Esc stops what it does on the computer
            for key in [Code::KeyJ, Code::Escape] {
                let keys = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), key);
                if let Err(e) = app.global_shortcut().register(keys) {
                    // taken by another program: Nemos works without it
                    ui::log(
                        &handle,
                        &format!("Raccourci Ctrl + Alt + {key} indisponible : {e}"),
                    );
                }
            }
            ui::log(
                &handle,
                &format!("Nemos ouvert en {} ms", begin.elapsed().as_millis()),
            );
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the Nemos host");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn only_the_old_node_server_is_stopped() {
        assert!(is_old_node_server(
            "/Applications/Old.app/Contents/Resources/node/node-arm64 server.js"
        ));
        assert!(is_old_node_server("node /opt/old/server.js --tray"));
        assert!(!is_old_node_server("/usr/bin/python3 server.js"));
        assert!(!is_old_node_server("node other.js"));
        assert!(!is_old_node_server(""));
    }

    #[test]
    fn data_left_next_to_the_program_is_taken_back_once() {
        let root = std::env::temp_dir().join(format!("nemos-adopt-{}", std::process::id()));
        let (from, to) = (root.join("app"), root.join("data"));
        std::fs::create_dir_all(from.join("reunions/a")).unwrap();
        std::fs::create_dir_all(from.join("node")).unwrap();
        std::fs::write(from.join("reunions/a/reunion.json"), "{}").unwrap();
        std::fs::write(from.join("MES_CLES.txt"), "k").unwrap();
        std::fs::write(from.join("Nemos.exe"), "MZ").unwrap();
        std::fs::write(from.join("reglages.json"), "1.61").unwrap();
        adopt_misplaced_data(&from, &to).unwrap();
        assert!(to.join("reunions/a/reunion.json").is_file());
        assert!(to.join("MES_CLES.txt").is_file());
        assert!(!to.join("node").exists() && !to.join("Nemos.exe").exists());
        // settings already there are never replaced
        std::fs::write(to.join("reglages.json"), "mine").unwrap();
        adopt_misplaced_data(&from, &to).unwrap();
        assert_eq!(
            std::fs::read_to_string(to.join("reglages.json")).unwrap(),
            "mine"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
