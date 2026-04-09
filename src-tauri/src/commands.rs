use crate::errors::PtyError;
use crate::pty_manager::{PtyManager, TerminalDebugInfo, TerminalOutput};
#[allow(unused_imports)]
use tauri::{ipc::Channel, AppHandle, State};

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[tauri::command]
pub fn create_terminal(
    app_handle: AppHandle,
    state: State<'_, PtyManager>,
    terminal_id: String,
    cwd: Option<String>,
    cols: u16,
    rows: u16,
    on_output: Channel<TerminalOutput>,
) -> Result<(), PtyError> {
    state.create_terminal(&app_handle, terminal_id, cwd, cols, rows, on_output)
}

#[tauri::command]
pub fn write_terminal(
    state: State<'_, PtyManager>,
    terminal_id: String,
    data: String,
) -> Result<(), PtyError> {
    state.write_terminal(&terminal_id, data.as_bytes())
}

#[tauri::command]
pub fn resize_terminal(
    state: State<'_, PtyManager>,
    terminal_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), PtyError> {
    state.resize_terminal(&terminal_id, cols, rows)
}

#[tauri::command]
pub fn close_terminal(
    state: State<'_, PtyManager>,
    terminal_id: String,
) -> Result<(), PtyError> {
    state.close_terminal(&terminal_id)
}

#[tauri::command]
pub fn get_terminal_cwd(
    state: State<'_, PtyManager>,
    terminal_id: String,
) -> Result<Option<String>, PtyError> {
    state.get_terminal_cwd(&terminal_id)
}

#[tauri::command]
pub fn get_terminal_debug_info(
    state: State<'_, PtyManager>,
    terminal_id: String,
) -> Result<TerminalDebugInfo, PtyError> {
    state.get_terminal_debug_info(&terminal_id)
}

#[tauri::command]
pub fn warm_pool(
    app_handle: AppHandle,
    state: State<'_, PtyManager>,
    count: usize,
) -> Result<(), PtyError> {
    state.warm_pool(&app_handle, count)
}

#[tauri::command]
pub fn refresh_pool(
    app_handle: AppHandle,
    state: State<'_, PtyManager>,
) -> Result<(), PtyError> {
    state.refresh_pool(&app_handle)
}

#[tauri::command]
pub fn show_font_panel(
    app_handle: AppHandle,
    family: String,
    size: f64,
    weight: String,
) -> Result<(), PtyError> {
    #[cfg(target_os = "macos")]
    {
        crate::font_panel::show(app_handle, &family, size, &weight)?;
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app_handle, family, size, weight);
    }
    Ok(())
}

#[tauri::command]
pub fn hide_font_panel() -> Result<(), PtyError> {
    #[cfg(target_os = "macos")]
    {
        crate::font_panel::hide()?;
    }
    Ok(())
}

#[tauri::command]
pub fn get_foreground_command_line(
    state: State<'_, PtyManager>,
    terminal_id: String,
) -> Result<Option<String>, PtyError> {
    state.get_foreground_command_line(&terminal_id)
}

// -- Claude session status commands --

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaudeStatus {
    pub status: String,
    pub timestamp: Option<u64>,
}

#[tauri::command]
pub fn read_claude_statuses() -> Result<HashMap<String, ClaudeStatus>, PtyError> {
    let home = std::env::var_os("HOME")
        .ok_or_else(|| PtyError::from("HOME not set".to_string()))?;
    let status_dir = Path::new(&home).join(".dispatcher/claude-status");

    let mut result = HashMap::new();
    if !status_dir.exists() {
        return Ok(result);
    }

    if let Ok(entries) = fs::read_dir(&status_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map_or(false, |e| e == "json") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if let Ok(content) = fs::read_to_string(&path) {
                        if let Ok(status) = serde_json::from_str::<ClaudeStatus>(&content) {
                            result.insert(stem.to_string(), status);
                        }
                    }
                }
            }
        }
    }

    Ok(result)
}

const HOOK_SCRIPT: &str = include_str!("../hooks/claude-stop.sh");

#[tauri::command]
pub fn install_claude_hook() -> Result<bool, PtyError> {
    let home = std::env::var_os("HOME")
        .ok_or_else(|| PtyError::from("HOME not set".to_string()))?;
    let home = Path::new(&home);

    // Write hook script
    let hooks_dir = home.join(".dispatcher/hooks");
    fs::create_dir_all(&hooks_dir).map_err(PtyError::from)?;
    let script_path = hooks_dir.join("claude-stop.sh");
    fs::write(&script_path, HOOK_SCRIPT).map_err(PtyError::from)?;

    // Make executable
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755));
    }

    // Read/update ~/.claude/settings.json
    let settings_path = home.join(".claude/settings.json");
    let mut settings: serde_json::Value = if settings_path.exists() {
        let content = fs::read_to_string(&settings_path).map_err(PtyError::from)?;
        serde_json::from_str(&content)
            .map_err(|e| PtyError::from(format!("Failed to parse settings.json: {}", e)))?
    } else {
        serde_json::json!({})
    };

    let hook_command = format!("bash {}", script_path.display());

    // Check if our hook already exists
    let hooks = settings
        .as_object_mut()
        .ok_or_else(|| PtyError::from("settings.json is not an object".to_string()))?
        .entry("hooks")
        .or_insert_with(|| serde_json::json!({}));

    let stop_hooks = hooks
        .as_object_mut()
        .ok_or_else(|| PtyError::from("hooks is not an object".to_string()))?
        .entry("Stop")
        .or_insert_with(|| serde_json::json!([]));

    let stop_arr = stop_hooks
        .as_array_mut()
        .ok_or_else(|| PtyError::from("hooks.Stop is not an array".to_string()))?;

    // Check if already installed
    let already_installed = stop_arr.iter().any(|entry| {
        entry
            .get("hooks")
            .and_then(|h| h.as_array())
            .map_or(false, |hooks| {
                hooks.iter().any(|h| {
                    h.get("command")
                        .and_then(|c| c.as_str())
                        .map_or(false, |c| c.contains(".dispatcher/hooks/claude-stop.sh"))
                })
            })
    });

    if already_installed {
        return Ok(false);
    }

    // Add our hook
    stop_arr.push(serde_json::json!({
        "matcher": "",
        "hooks": [{
            "type": "command",
            "command": hook_command,
            "timeout": 10
        }]
    }));

    let output = serde_json::to_string_pretty(&settings)
        .map_err(|e| PtyError::from(format!("Failed to serialize settings: {}", e)))?;
    fs::write(&settings_path, output).map_err(PtyError::from)?;

    Ok(true)
}
