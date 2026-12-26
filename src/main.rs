#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod components;
mod models;
mod motion;
mod screens;
mod theme;

use app::AurexApp;
use components::sidebar::Screen;
use iced::{Size, window};

fn load_window_icon() -> Option<window::Icon> {
    let bytes = include_bytes!("../assets/brand/aurex-icon-256.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    window::icon::from_rgba(img.into_raw(), w, h).ok()
}

fn parse_args() -> (Screen, bool, Size) {
    let args: Vec<String> = std::env::args().collect();
    let mut screen = Screen::Dashboard;
    let mut explicit_screen = false;
    let mut force_splash = false;
    let mut size = Size::new(1440.0, 900.0);

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screen" if i + 1 < args.len() => {
                if let Some(s) = Screen::from_arg(&args[i + 1]) {
                    screen = s;
                    explicit_screen = true;
                }
                i += 2;
            }
            "--splash" => {
                force_splash = true;
                i += 1;
            }
            "--size" if i + 1 < args.len() => {
                if let Some((w, h)) = args[i + 1].split_once('x')
                    && let (Ok(wf), Ok(hf)) = (w.parse::<f32>(), h.parse::<f32>())
                {
                    size = Size::new(wf.max(960.0), hf.max(640.0));
                }
                i += 2;
            }
            _ => {
                i += 1;
            }
        }
    }

    let show_splash = force_splash || !explicit_screen;
    (screen, show_splash, size)
}

pub fn main() -> iced::Result {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
    if std::env::args().any(|arg| arg == "--preview-test-cleanup") {
        let db = match aurex::db::Database::open_default() {
            Ok(db) => db,
            Err(error) => {
                eprintln!("Could not open AUREX database: {error}");
                return Ok(());
            }
        };
        match db.list_local_test_downloads() {
            Ok(candidates) => {
                for item in &candidates {
                    println!(
                        "({}, {}, {}, {})",
                        item.id.unwrap_or_default(),
                        item.name,
                        item.status,
                        item.url
                    );
                }
                println!("Total: {}", candidates.len());
            }
            Err(error) => eprintln!("Could not list cleanup candidates: {error}"),
        }
        return Ok(());
    }
    if std::env::var_os("ICED_BACKEND").is_some() {
        // Record that the backend was explicitly overridden by environment variable.
        unsafe { std::env::set_var("AUREX_BACKEND_ENV_OVERRIDE", "1") };
    } else {
        let rendering = aurex::db::Database::open_default()
            .ok()
            .and_then(|db| db.get_setting::<String>("rendering_engine").ok().flatten())
            .unwrap_or_else(|| "auto".to_string());
        if rendering == "tiny-skia" {
            // Environment configuration happens at the single-threaded start of main.
            unsafe { std::env::set_var("ICED_BACKEND", "tiny-skia") };
        } else if rendering == "wgpu" {
            // Environment configuration happens at the single-threaded start of main.
            unsafe { std::env::set_var("ICED_BACKEND", "wgpu") };
        }
    }
    let data_dir = std::env::var_os("AUREX_DATA_DIR").filter(|value| !value.is_empty());
    let lock_path = data_dir
        .map(|dir| std::path::PathBuf::from(dir).join("aurex.lock"))
        .or_else(|| {
            directories::ProjectDirs::from("com", "aurex", "AUREX")
                .map(|dirs| dirs.data_local_dir().join("aurex.lock"))
        })
        .unwrap_or_else(|| std::env::temp_dir().join("aurex.lock"));
    let _guard = match aurex::desktop::SingleInstanceGuard::try_acquire(&lock_path) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                let req = aurex::native_host::HostRequest {
                    id: "activate".into(),
                    command: "show".into(),
                    payload: serde_json::json!({}),
                };
                let _ = rt.block_on(async {
                    tokio::time::timeout(
                        std::time::Duration::from_millis(1500),
                        aurex::ipc::send_request(&aurex::ipc::default_pipe_name(), &req),
                    )
                    .await
                });
            }
            return Ok(());
        }
        Err(error) => {
            eprintln!("Could not acquire the AUREX instance lock: {error}");
            return Ok(());
        }
    };
    let (initial_screen, show_splash, win_size) = parse_args();
    let icon = load_window_icon();

    iced::application(
        move || AurexApp::new(initial_screen, show_splash),
        AurexApp::update,
        AurexApp::view,
    )
    .title(|_state: &AurexApp| "AUREX — Beyond Downloading.".to_string())
    .theme(|_state: &AurexApp| theme::aurex_theme())
    .default_font(theme::typography::FONT_UI)
    .subscription(AurexApp::subscription)
    .window(window::Settings {
        size: win_size,
        min_size: Some(Size::new(1024.0, 680.0)),
        icon,
        transparent: false,
        exit_on_close_request: false,
        ..window::Settings::default()
    })
    .run()
}
