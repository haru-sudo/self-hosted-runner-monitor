// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod settings;
mod tray;

use runner_monitor_core::{Collector, CollectorOptions, Snapshot};
use settings::{Settings, SettingsInput, SettingsView};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent, Wry};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

const TRAY_ID: &str = "main";
const MINIMIZED_ARG: &str = "--minimized";

struct AppState {
    settings: Mutex<Settings>,
    settings_path: PathBuf,
    snapshot: Mutex<Option<Snapshot>>,
    /// Set to true and notified to make the poller run immediately.
    wake: Arc<(Mutex<bool>, Condvar)>,
}

impl AppState {
    fn wake_now(&self) {
        let (lock, cv) = &*self.wake;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
}

// ---------------------------------------------------------------- commands

#[tauri::command]
fn get_snapshot(state: State<'_, AppState>) -> Option<Snapshot> {
    state.snapshot.lock().unwrap().clone()
}

fn settings_view(app: &AppHandle, state: &AppState) -> SettingsView {
    let s = state.settings.lock().unwrap().clone();
    SettingsView {
        runner_dirs: s.runner_dirs.clone(),
        auto_discover: s.auto_discover,
        has_token: !s.github_token.is_empty(),
        token_from_env: s.github_token.is_empty() && settings::env_token().is_some(),
        poll_interval_secs: s.poll_interval_secs,
        history_len: s.history_len,
        notify_job_start: s.notify_job_start,
        notify_job_finish: s.notify_job_finish,
        notify_offline: s.notify_offline,
        language: s.language.clone(),
        resolved_language: s.lang().into(),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        settings_path: state.settings_path.to_string_lossy().into(),
        version: env!("CARGO_PKG_VERSION").into(),
    }
}

#[tauri::command]
fn get_settings(app: AppHandle, state: State<'_, AppState>) -> SettingsView {
    settings_view(&app, &state)
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    input: SettingsInput,
) -> Result<SettingsView, String> {
    let new = {
        let mut cur = state.settings.lock().unwrap();
        let next = Settings {
            runner_dirs: input.runner_dirs,
            auto_discover: input.auto_discover,
            github_token: input
                .github_token
                .unwrap_or_else(|| cur.github_token.clone()),
            poll_interval_secs: input.poll_interval_secs,
            history_len: input.history_len,
            notify_job_start: input.notify_job_start,
            notify_job_finish: input.notify_job_finish,
            notify_offline: input.notify_offline,
            language: input.language,
        }
        .sanitized();
        next.save(&state.settings_path)?;
        *cur = next.clone();
        next
    };
    let al = app.autolaunch();
    let enabled = al.is_enabled().unwrap_or(false);
    if input.autostart != enabled {
        let r = if input.autostart {
            al.enable()
        } else {
            al.disable()
        };
        r.map_err(|e| format!("autostart: {e}"))?;
    }
    rebuild_tray_menu(&app, new.lang());
    state.wake_now();
    Ok(settings_view(&app, &state))
}

#[tauri::command]
fn refresh(state: State<'_, AppState>) {
    state.wake_now();
}

#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("only http(s) links can be opened".into());
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

/// Opens a runner directory (or its `_diag` folder) in the file manager.
/// Only directories of runners currently shown are allowed.
#[tauri::command]
fn open_runner_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    diag: bool,
) -> Result<(), String> {
    let dir = state
        .snapshot
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|s| s.runners.iter().find(|r| r.id == id).map(|r| r.dir.clone()))
        .ok_or("unknown runner")?;
    let mut p = PathBuf::from(dir);
    if diag {
        p.push("_diag");
    }
    app.opener()
        .open_path(p.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- window / tray

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn tray_menu(app: &AppHandle, lang: &str) -> tauri::Result<Menu<Wry>> {
    let t = tray::texts(lang);
    let open = MenuItem::with_id(app, "open", t.open, true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", t.refresh, true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", t.quit, true, None::<&str>)?;
    Menu::with_items(app, &[&open, &refresh, &sep, &quit])
}

fn rebuild_tray_menu(app: &AppHandle, lang: &str) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(TRAY_ID), tray_menu(app, lang)) {
        let _ = tray.set_menu(Some(menu));
    }
}

fn setup_tray(app: &AppHandle, lang: &str) -> tauri::Result<()> {
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(tray::icon(tray::Overall::None))
        .tooltip("Runner Monitor")
        .menu(&tray_menu(app, lang)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "refresh" => app.state::<AppState>().wake_now(),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

// ---------------------------------------------------------------- polling

fn spawn_poller(app: AppHandle) {
    std::thread::spawn(move || {
        let mut collector = Collector::new();
        let mut prev: Option<Snapshot> = None;
        let mut prev_overall = None;
        loop {
            let state = app.state::<AppState>();
            let settings = state.settings.lock().unwrap().clone();
            let opts = CollectorOptions {
                runner_dirs: settings.runner_paths(),
                auto_discover: settings.auto_discover,
                github_token: settings.effective_token(),
                history_len: settings.history_len,
            };
            let snap = collector.collect(&opts);
            let t = tray::texts(settings.lang());

            if let Some(p) = &prev {
                let prefs = tray::NotifyPrefs {
                    start: settings.notify_job_start,
                    finish: settings.notify_job_finish,
                    offline: settings.notify_offline,
                };
                for n in tray::diff(p, &snap, &prefs, &t) {
                    let _ = app
                        .notification()
                        .builder()
                        .title(n.title)
                        .body(n.body)
                        .show();
                }
            }
            if let Some(tray_icon) = app.tray_by_id(TRAY_ID) {
                let o = tray::overall(&snap);
                if prev_overall != Some(o) {
                    let _ = tray_icon.set_icon(Some(tray::icon(o)));
                    prev_overall = Some(o);
                }
                let _ = tray_icon.set_tooltip(Some(tray::tooltip(&snap, &t)));
            }
            *state.snapshot.lock().unwrap() = Some(snap.clone());
            let _ = app.emit("snapshot", &snap);
            prev = Some(snap);

            let (lock, cv) = &*state.wake;
            let guard = lock.lock().unwrap();
            let (mut woke, _) = cv
                .wait_timeout_while(
                    guard,
                    Duration::from_secs(settings.poll_interval_secs),
                    |w| !*w,
                )
                .unwrap();
            *woke = false;
        }
    });
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main(app)
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![MINIMIZED_ARG]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let settings_path = app.path().app_config_dir()?.join("settings.json");
            let settings = Settings::load(&settings_path);
            let lang = settings.lang();
            app.manage(AppState {
                settings: Mutex::new(settings),
                settings_path,
                snapshot: Mutex::new(None),
                wake: Arc::new((Mutex::new(false), Condvar::new())),
            });
            setup_tray(app.handle(), lang)?;
            if !std::env::args().any(|a| a == MINIMIZED_ARG) {
                show_main(app.handle());
            }
            spawn_poller(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps the app in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            get_settings,
            save_settings,
            refresh,
            open_url,
            open_runner_dir
        ])
        .build(tauri::generate_context!())
        .expect("error while building the application");

    app.run(|app, event| {
        #[cfg(target_os = "macos")]
        if let RunEvent::Reopen { .. } = event {
            show_main(app);
        }
        // Keep running in the tray when the last window is hidden.
        if let RunEvent::ExitRequested {
            code: None, api, ..
        } = &event
        {
            api.prevent_exit();
        }
        let _ = app;
    });
}
