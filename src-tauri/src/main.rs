#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod actions;
mod config;
mod fullscreen;
mod launcher;
mod native;
mod pc_info;
mod system;
use config::Config;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{Emitter, Manager};

struct State {
    config: Mutex<Config>,
    snapshot: Mutex<system::Snapshot>,
    path: PathBuf,
    error: Mutex<Option<String>>,
    stop: AtomicBool,
}
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Bootstrap {
    config: Config,
    snapshot: system::Snapshot,
    config_path: String,
    error: Option<String>,
}
fn report(app: &tauri::AppHandle, message: String) {
    eprintln!("{message}");
    let state = app.state::<State>();
    *state.error.lock().unwrap() = Some(message.clone());
    let _ = app.emit("config-error", &message);
}
#[tauri::command]
fn bootstrap(state: tauri::State<State>) -> Bootstrap {
    Bootstrap {
        config: state.config.lock().unwrap().clone(),
        snapshot: state.snapshot.lock().unwrap().clone(),
        config_path: state.path.display().to_string(),
        error: state.error.lock().unwrap().clone(),
    }
}
fn apply_config(app: &tauri::AppHandle, config: Config) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Err(error) = native::apply(&handle, &config) {
            report(&handle, error);
            return;
        }
        *handle.state::<State>().error.lock().unwrap() = None;
        let _ = handle.emit("config-changed", &config);
    });
}
#[tauri::command]
fn save_config(
    app: tauri::AppHandle,
    state: tauri::State<State>,
    config: Config,
) -> Result<(), String> {
    config.validate()?;
    {
        let mut current = state.config.lock().unwrap();
        config::write(&state.path, &config)?;
        *current = config.clone();
    }
    apply_config(&app, config);
    Ok(())
}
#[tauri::command]
fn toggle_controls(app: tauri::AppHandle) -> Result<(), String> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if let Err(error) = native::toggle_controls(&handle) {
            report(&handle, error);
        }
    })
    .map_err(|e| e.to_string())
}
#[tauri::command]
fn close_controls(app: tauri::AppHandle) {
    let _ = app.run_on_main_thread(native::hide_controls);
}
#[tauri::command]
fn toggle_menu(app: tauri::AppHandle) -> Result<(), String> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if let Err(e) = native::toggle_menu(&handle) {
            report(&handle, e);
        }
    })
    .map_err(|e| e.to_string())
}
#[tauri::command]
fn close_menu(app: tauri::AppHandle) {
    let _ = app.run_on_main_thread(native::hide_menu);
}
#[tauri::command]
fn show_about(app: tauri::AppHandle) -> Result<(), String> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if let Err(e) = native::show_about(&handle) {
            report(&handle, e);
        }
    })
    .map_err(|e| e.to_string())
}
#[tauri::command]
fn close_about(app: tauri::AppHandle) {
    let _ = app.run_on_main_thread(native::hide_about);
}
#[tauri::command]
fn drag_about(window: tauri::WebviewWindow) -> Result<(), String> {
    if window.label() != "about" {
        return Err("Недопустимое окно".into());
    }
    window.start_dragging().map_err(|e| e.to_string())
}
#[tauri::command]
async fn get_pc_info() -> Result<pc_info::PcInfo, String> {
    tauri::async_runtime::spawn_blocking(pc_info::read)
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn system_action(
    state: tauri::State<'_, State>,
    action: String,
    confirmed: bool,
) -> Result<(), String> {
    let path = state.path.clone();
    tauri::async_runtime::spawn_blocking(move || actions::execute(&action, confirmed, &path))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn toggle_mute() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(system::toggle_mute)
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn switch_desktop(index: usize) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || system::switch_desktop(index))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
fn open_config(state: tauri::State<State>) -> Result<(), String> {
    actions::open_config(&state.path)
}
#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0);
}
#[tauri::command]
fn launcher_query(
    index: tauri::State<launcher::Index>,
    query: String,
) -> Result<launcher::Results, String> {
    launcher::search(&index, &query)
}
#[tauri::command]
async fn launcher_activate(
    app: tauri::AppHandle,
    query: String,
    id: String,
    confirmed: bool,
) -> Result<(), String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        launcher::activate(&handle, &query, &id, confirmed)
    })
    .await
    .map_err(|e| e.to_string())??;
    app.run_on_main_thread(native::hide_launcher)
        .map_err(|e| e.to_string())
}
#[tauri::command]
fn close_launcher(app: tauri::AppHandle) {
    let _ = app.run_on_main_thread(native::hide_launcher);
}
fn worker(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let _com = system::Com::init().ok();
        let mut sampler = system::Sampler::new();
        let state = app.state::<State>();
        let mut observed = std::fs::read(&state.path).unwrap_or_default();
        while !state.stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(500));

            if let Ok(bytes) = std::fs::read(&state.path) {
                if bytes != observed {
                    observed = bytes.clone();
                    match Config::parse(&bytes) {
                        Ok(config) => {
                            let mut current = state.config.lock().unwrap();
                            if *current != config {
                                *current = config.clone();
                                drop(current);
                                apply_config(&app, config);
                            } else {
                                drop(current);
                                *state.error.lock().unwrap() = None;
                                let _ = app.emit("config-changed", &config);
                            }
                        }
                        Err(error) => report(&app, format!("config.json: {error}")),
                    }
                }
            }
            let snapshot = sampler.sample(native::handles(&app));
            *state.snapshot.lock().unwrap() = snapshot.clone();
            let _ = app.emit("system-updated", snapshot);
            let _ = app.run_on_main_thread(|| {
                if let Err(error) = native::refresh_visibility() {
                    eprintln!("Fullscreen visibility: {error}");
                }
            });
        }
    });
}
fn main() {
    if std::env::args().any(|arg| arg == "--diagnostics") {
        let _com = system::Com::init().expect("COM initialization");
        let mut sampler = system::Sampler::new();
        std::thread::sleep(Duration::from_millis(500));
        println!(
            "{}",
            serde_json::to_string_pretty(&sampler.sample([0, 0])).unwrap()
        );
        return;
    }
    let path = config::path();
    let mut error = None;
    let config = match std::fs::read(&path) {
        Ok(bytes) => Config::parse(&bytes).unwrap_or_else(|e| {
            error = Some(e);
            Config::default()
        }),
        Err(e) => {
            let c = Config::default();
            if e.kind() == std::io::ErrorKind::NotFound {
                if let Err(e) = config::write(&path, &c) {
                    error = Some(e);
                }
            } else {
                error = Some(e.to_string());
            }
            c
        }
    };
    let app = tauri::Builder::default()
        .manage(launcher::Index::default())
        .manage(State {
            config: Mutex::new(config),
            snapshot: Mutex::new(system::Snapshot::default()),
            path,
            error: Mutex::new(error),
            stop: AtomicBool::new(false),
        })
        .invoke_handler(tauri::generate_handler![
            launcher_query,
            launcher_activate,
            close_launcher,
            bootstrap,
            save_config,
            toggle_controls,
            close_controls,
            toggle_menu,
            close_menu,
            show_about,
            close_about,
            drag_about,
            get_pc_info,
            system_action,
            toggle_mute,
            switch_desktop,
            open_config,
            quit
        ])
        .setup(|app| {
            native::init(app.handle()).map_err(std::io::Error::other)?;
            let c = app.state::<State>().config.lock().unwrap().clone();
            if let Err(error) = native::apply(app.handle(), &c) {
                report(app.handle(), error);
            }
            launcher::start(app.handle().clone());
            worker(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "launcher" {
                match event {
                    tauri::WindowEvent::Focused(false) => native::launcher_focus_lost(),
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        native::hide_launcher();
                    }
                    _ => {}
                }
            }
            if window.label() == "controls" {
                match event {
                    tauri::WindowEvent::Focused(false) => {
                        native::hide_controls();
                    }
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        native::hide_controls();
                    }
                    _ => {}
                }
            }
            if window.label() == "menu" {
                match event {
                    tauri::WindowEvent::Focused(false) => native::hide_menu(),
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        native::hide_menu();
                    }
                    _ => {}
                }
            }
            if window.label() == "about" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    native::hide_about();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("Failed to start norail");
    app.run(|app, event| {
        if matches!(
            event,
            tauri::RunEvent::Exit | tauri::RunEvent::ExitRequested { .. }
        ) {
            app.state::<State>().stop.store(true, Ordering::Relaxed);
            native::cleanup();
        }
    });
}
