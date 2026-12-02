#![windows_subsystem = "windows"]

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

fn cleanup_stale_locks() {
    #[cfg(target_os = "windows")]
    {
        let my_pid = std::process::id();
        // Forcefully kill any other lingering offline-roleplay-engine instances and their child webview processes
        // to prevent WebView2 HRESULT 0x800700AA ("The requested resource is in use.")
        let _ = std::process::Command::new("taskkill")
            .args([
                "/F",
                "/T",
                "/FI",
                &format!("PID ne {}", my_pid),
                "/IM",
                "offline-roleplay-engine.exe",
            ])
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .output();

        // Brief yield for OS file handle release
        std::thread::sleep(std::time::Duration::from_millis(60));

        // Remove stale EBWebView LOCK files
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let base_eb = std::path::PathBuf::from(&local_app_data)
                .join("com.offlineroleplay.engine")
                .join("EBWebView");

            let _ = std::fs::remove_file(base_eb.join("Default").join("LOCK"));
            let _ = std::fs::remove_file(base_eb.join("LOCK"));
        }
    }
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "Unknown panic payload".to_string()
        };
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        let msg = format!("PANIC at {}: {}\n", location, payload);
        let log_path = std::env::temp_dir().join("offline_roleplay_engine_panic.log");
        let _ = std::fs::write(log_path, msg);
    }));

    cleanup_stale_locks();
    offline_roleplay_engine_lib::run();
}
