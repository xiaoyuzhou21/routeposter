//! routeposter desktop app — thin shell around the bundled routeposter CLI sidecar.
//! GUI collects input, runs CLI with argv array (no shell), shows output.
//! No network, no telemetry.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{DragDropEvent, Emitter, WindowEvent};
use tauri_plugin_dialog::DialogExt;

#[derive(Serialize)]
struct RunResult {
    stdout: String,
    stderr: String,
    exit_code: Option<i32>,
}

fn sidecar_name() -> &'static str {
    if cfg!(windows) {
        "routeposter.exe"
    } else {
        "routeposter"
    }
}
fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(p) = std::env::var("ROUTEPOSTER_BIN") {
        if !p.trim().is_empty() {
            out.push(PathBuf::from(p.trim()));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join(sidecar_name()));
            out.push(dir.join("binaries").join(sidecar_name()));
        }
        for a in exe.ancestors() {
            out.push(a.join("target").join("release").join(sidecar_name()));
        }
    }
    out.push(Path::new("../../target/release").join(sidecar_name()));
    out
}
fn resolve() -> Result<PathBuf, String> {
    let me = std::env::current_exe().ok();
    for c in candidates() {
        if !c.is_file() {
            continue;
        }
        if let (Some(me), Ok(canon)) = (&me, c.canonicalize()) {
            if let Ok(m) = me.canonicalize() {
                if canon == m {
                    continue;
                }
            }
        }
        return Ok(c);
    }
    Err("找不到打包的 routeposter 程序（sidecar）。如果你从源码构建，请先 cargo build --release 并按 app/README.md 放置 sidecar。".into())
}
#[tauri::command]
async fn run_cli(args: Vec<String>) -> Result<RunResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve()?;
        let o = Command::new(&bin)
            .args(&args)
            .output()
            .map_err(|e| format!("启动 {} 失败：{e}", bin.display()))?;
        Ok(RunResult {
            stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
            exit_code: o.status.code(),
        })
    })
    .await
    .map_err(|e| format!("任务中断：{e}"))?
}
#[tauri::command]
async fn pick_file(
    app: tauri::AppHandle,
    title: String,
    extensions: Vec<String>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut d = app.dialog().file().set_title(title);
        if !extensions.is_empty() {
            let refs: Vec<&str> = extensions.iter().map(|s| s.as_str()).collect();
            d = d.add_filter("文件", &refs);
        }
        match d.blocking_pick_file() {
            Some(tauri_plugin_dialog::FilePath::Path(p)) => {
                Ok(Some(p.to_string_lossy().into_owned()))
            }
            Some(tauri_plugin_dialog::FilePath::Url(u)) => {
                Err(format!("选到的是链接不是本地文件：{u}"))
            }
            None => Ok(None),
        }
    })
    .await
    .map_err(|e| format!("打开选文件窗口失败：{e}"))?
}
#[tauri::command]
async fn pick_folder(app: tauri::AppHandle, title: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        match app.dialog().file().set_title(title).blocking_pick_folder() {
            Some(tauri_plugin_dialog::FilePath::Path(p)) => {
                Ok(Some(p.to_string_lossy().into_owned()))
            }
            Some(tauri_plugin_dialog::FilePath::Url(u)) => {
                Err(format!("选到的是链接不是本地文件夹：{u}"))
            }
            None => Ok(None),
        }
    })
    .await
    .map_err(|e| format!("打开选文件夹窗口失败：{e}"))?
}
/// Read a generated preview/report file back for display (size-capped).
#[tauri::command]
fn read_text(path: String) -> Result<String, String> {
    let meta = std::fs::metadata(&path).map_err(|e| format!("读不到 {path}：{e}"))?;
    if meta.len() > 8 * 1024 * 1024 {
        return Err("文件太大，不在窗口里预览".into());
    }
    std::fs::read_to_string(&path).map_err(|e| format!("读不到 {path}：{e}"))
}
/// Write small text (e.g. params JSON) to a temp file, return its path.
#[tauri::command]
fn write_temp(name: String, content: String) -> Result<String, String> {
    let safe: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let dir = std::env::temp_dir().join("routeposter-app");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join(if safe.is_empty() {
        "params.json".into()
    } else {
        safe
    });
    std::fs::write(&p, content).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().into_owned())
}
/// ~/Downloads/routeposter (created), default output location.
#[tauri::command]
fn downloads_dir() -> Result<String, String> {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map_err(|_| "找不到用户主目录".to_string())?;
    let p = Path::new(&home).join("Downloads").join("routeposter");
    std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().into_owned())
}
fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            run_cli,
            pick_file,
            pick_folder,
            read_text,
            write_temp,
            downloads_dir
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(drag) = event {
                match drag {
                    DragDropEvent::Enter { .. } | DragDropEvent::Over { .. } => {
                        let _ = window.emit("routeposter://drag-state", true);
                    }
                    DragDropEvent::Leave => {
                        let _ = window.emit("routeposter://drag-state", false);
                    }
                    DragDropEvent::Drop { paths, .. } => {
                        let _ = window.emit("routeposter://drag-state", false);
                        let paths: Vec<String> = paths
                            .iter()
                            .map(|p| p.to_string_lossy().into_owned())
                            .collect();
                        if !paths.is_empty() {
                            let _ = window.emit("routeposter://file-dropped", paths);
                        }
                    }
                    _ => {}
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running routeposter app");
}
