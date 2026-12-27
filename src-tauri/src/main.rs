#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use editor_core::{ascii, languages, markdown, plot, runner};
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;

/// Режим трея выключен по умолчанию: закрытое окно завершает программу.
struct TrayMode(AtomicBool);

#[derive(Serialize)]
struct LanguageInfo {
    id: String,
    name: String,
    ext: String,
    project: bool,
}

#[derive(Serialize)]
struct RunOutput {
    output: String,
    success: bool,
    timed_out: bool,
}

#[derive(Serialize)]
struct Opened {
    path: String,
    content: String,
}

fn text<E: ToString>(e: E) -> String {
    e.to_string()
}

fn config_file(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(text)?;
    fs::create_dir_all(&dir).map_err(text)?;
    Ok(dir.join(name))
}

fn language_list(app: &AppHandle) -> Vec<languages::Language> {
    let custom = config_file(app, "languages.conf")
        .ok()
        .and_then(|p| fs::read_to_string(p).ok());
    languages::all(&custom.unwrap_or_default())
}

#[tauri::command]
fn list_languages(app: AppHandle) -> Vec<LanguageInfo> {
    language_list(&app)
        .into_iter()
        .map(|l| LanguageInfo {
            id: l.id,
            name: l.name,
            ext: l.ext,
            project: l.project,
        })
        .collect()
}

#[tauri::command]
fn add_language(app: AppHandle, line: String) -> Result<(), String> {
    if line.contains('\n') || languages::parse_custom(&line).is_none() {
        return Err("Формат: id|название|расширение|сборка|запуск".into());
    }
    let path = config_file(&app, "languages.conf")?;
    let mut all = fs::read_to_string(&path).unwrap_or_default();
    all += &line;
    all.push('\n');
    fs::write(path, all).map_err(text)
}

#[tauri::command]
async fn run_code(
    app: AppHandle,
    language: String,
    source: String,
    project_dir: Option<String>,
) -> Result<RunOutput, String> {
    let lang = language_list(&app)
        .into_iter()
        .find(|l| l.id == language)
        .ok_or("Неизвестный язык")?;
    tauri::async_runtime::spawn_blocking(move || {
        let dir = project_dir.map(PathBuf::from);
        runner::run(&lang, &source, dir.as_deref(), Duration::from_secs(60)).map(|r| RunOutput {
            output: r.output,
            success: r.success,
            timed_out: r.timed_out,
        })
    })
    .await
    .map_err(text)?
}

#[tauri::command]
async fn open_file(app: AppHandle) -> Result<Option<Opened>, String> {
    let Some(picked) = app.dialog().file().blocking_pick_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(text)?;
    let content = fs::read_to_string(&path).map_err(text)?;
    Ok(Some(Opened {
        path: path.display().to_string(),
        content,
    }))
}

#[tauri::command]
async fn save_file(
    app: AppHandle,
    path: Option<String>,
    name: String,
    content: String,
) -> Result<Option<String>, String> {
    let path = match path {
        Some(p) => PathBuf::from(p),
        None => match app.dialog().file().set_file_name(name).blocking_save_file() {
            Some(p) => p.into_path().map_err(text)?,
            None => return Ok(None),
        },
    };
    fs::write(&path, content).map_err(text)?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
fn render_markdown(source: String) -> String {
    markdown::render(&source)
}

#[tauri::command]
fn draw_plot(spec: String) -> Result<String, String> {
    plot::render(&spec)
}

#[tauri::command]
fn ascii_art(gray: Vec<u8>, width: usize, height: usize, columns: usize) -> Result<String, String> {
    ascii::convert(&gray, width, height, columns)
}

#[tauri::command]
fn get_tray(state: State<TrayMode>) -> bool {
    state.0.load(Ordering::Relaxed)
}

#[tauri::command]
fn set_tray(app: AppHandle, state: State<TrayMode>, enabled: bool) -> Result<(), String> {
    fs::write(config_file(&app, "tray")?, if enabled { "1" } else { "0" }).map_err(text)?;
    state.0.store(enabled, Ordering::Relaxed);
    if let Some(tray) = app.tray_by_id("main") {
        tray.set_visible(enabled).map_err(text)?;
    }
    Ok(())
}

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        // Повторный запуск показывает уже загруженное окно из трея.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show(app)
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle();
            let enabled = config_file(handle, "tray")
                .ok()
                .and_then(|p| fs::read_to_string(p).ok())
                .as_deref()
                == Some("1");
            app.manage(TrayMode(AtomicBool::new(enabled)));
            let open = MenuItem::with_id(app, "open", "Открыть", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Выйти", true, None::<&str>)?;
            let mut tray = TrayIconBuilder::with_id("main")
                .menu(&Menu::with_items(app, &[&open, &quit])?)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show(app),
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?.set_visible(enabled)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.state::<TrayMode>().0.load(Ordering::Relaxed) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_languages,
            add_language,
            run_code,
            open_file,
            save_file,
            render_markdown,
            draw_plot,
            ascii_art,
            get_tray,
            set_tray
        ])
        .run(tauri::generate_context!())
        .expect("не удалось запустить приложение");
}
