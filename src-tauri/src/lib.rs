pub mod cards;
pub mod commands;
pub mod inference;
pub mod lorebook;
pub mod memory;
pub mod personas;
pub mod storage;
pub mod stream;

use commands::*;
use inference::InferenceClient;
use memory::types::CoreMemoryState;
use memory::worker::MemoryWorker;
use storage::db::{Database, DbPool, PooledConn};
use storage::writer_actor::{DbWriterActor, HighPrioDbWrite};

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tauri::Manager;
use tokio::sync::{mpsc, watch};

pub struct AppEngineState {
    pub core_memory_rx: watch::Receiver<Arc<CoreMemoryState>>,
    pub core_memory_tx: watch::Sender<Arc<CoreMemoryState>>,
    pub high_prio_db_tx: mpsc::Sender<HighPrioDbWrite>,
    pub memory_worker_tx: mpsc::Sender<memory::worker::MemoryWorkerJob>,
    pub inference_client: Arc<InferenceClient>,
    pub db_path: PathBuf,
    pub db_pool: DbPool,
    pub is_generating: Arc<AtomicBool>,
    pub pre_stream_aborted: Arc<AtomicBool>,
}

impl AppEngineState {
    /// Borrow a pooled SQLite WAL connection with consistent error formatting.
    pub fn get_conn(&self) -> Result<PooledConn, String> {
        self.db_pool
            .get()
            .map_err(|e| format!("DB pool connection error: {}", e))
    }
}

fn resolve_data_dir() -> PathBuf {
    let cwd_data = PathBuf::from("data");
    if cwd_data.is_dir() {
        return cwd_data;
    }
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let exe_data = exe_dir.join("data");
            if exe_data.is_dir() {
                return exe_data;
            }
            // If running from target/.../debug, walk up to repo root if data/ exists there
            let mut cursor = Some(exe_dir);
            for _ in 0..4 {
                if let Some(dir) = cursor {
                    let candidate = dir.join("data");
                    if candidate.is_dir() {
                        return candidate;
                    }
                    cursor = dir.parent();
                }
            }
        }
    }
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local_app_data)
            .join("com.offlineroleplay.engine")
            .join("data");
    }
    cwd_data
}

fn append_stage(data_dir: &std::path::Path, s: &str) {
    use std::io::Write;
    let log_path = data_dir.join("run_stage.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(f, "{}", s);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_dir = resolve_data_dir();
    let _ = fs::create_dir_all(&data_dir);
    append_stage(&data_dir, "run() entered");
    // Initialize background Tokio multi-thread runtime so tokio::spawn never panics
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to initialize Tokio runtime");

    let _guard = rt.enter();
    append_stage(&data_dir, "tokio runtime started");

    let db_path = data_dir.join("offline_roleplay_engine.db");

    // 1. Initialize SQLite WAL pool (runs integrity check, migrations, and rolling backup once)
    let db_pool = Database::create_pool(&db_path)
        .expect("Failed to initialize SQLite connection pool");
    let shutdown_pool = db_pool.clone();
    append_stage(&data_dir, "SQLite DbPool initialized");

    // 2. Spawn Single-Writer SQLite Actor
    let (high_prio_tx, low_prio_tx) = DbWriterActor::spawn(db_path.clone());
    append_stage(&data_dir, "DbWriterActor spawned");

    // 3. Initialize Watch channel for Core Memory State
    let initial_core = Arc::new(CoreMemoryState::default());
    let (core_tx, core_rx) = watch::channel(initial_core);

    // 4. Spawn Background Memory Evolution Worker
    let (worker_tx, worker_rx) = mpsc::channel(256);
    MemoryWorker::spawn(worker_rx, core_tx.clone(), low_prio_tx);
    append_stage(&data_dir, "MemoryWorker spawned");

    // 5. Default to LM Studio (Port 1234) with gemma-4-26b-a4b-abliterated
    let inference_client = Arc::new(InferenceClient::new(
        "http://127.0.0.1:1234/v1",
        "gemma-4-26b-a4b-abliterated",
    ));

    let state = AppEngineState {
        core_memory_rx: core_rx,
        core_memory_tx: core_tx,
        high_prio_db_tx: high_prio_tx,
        memory_worker_tx: worker_tx,
        inference_client,
        db_path,
        db_pool,
        is_generating: Arc::new(AtomicBool::new(false)),
        pre_stream_aborted: Arc::new(AtomicBool::new(false)),
    };
    append_stage(&data_dir, "Starting tauri::Builder::run()");
    let stage_dir_win = data_dir.clone();
    let stage_dir_setup = data_dir.clone();
    let stage_dir_run = data_dir.clone();

    let app = tauri::Builder::default()
        .on_window_event(move |window, event| {
            if matches!(
                event,
                tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed
            ) {
                append_stage(&stage_dir_win, &format!("Window event on {:?}: {:?}", window.label(), event));
            }
        })
        .setup(move |app| {
            append_stage(&stage_dir_setup, "Tauri .setup() hook executed successfully!");
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.center();
                let _ = win.show();
                let _ = win.set_focus();
                append_stage(&stage_dir_setup, "Main window explicitly shown, unminimized and focused!");
            } else {
                append_stage(&stage_dir_setup, "Warning: main webview window not found in setup hook");
            }
            Ok(())
        })
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            import_character_card,
            import_card_from_url,
            import_character_from_json,
            get_saved_characters,
            load_character_by_id,
            delete_character,
            get_current_core_memory,
            send_chat_turn,
            get_runner_status,
            set_runner_config,
            get_character_sessions,
            create_new_session,
            load_session_messages,
            rename_session,
            delete_session,
            edit_message,
            delete_message,
            branch_session,
            stop_generation,
            update_character_details,
            get_lorebooks,
            get_lorebook_entries,
            save_lorebook,
            delete_lorebook,
            save_lorebook_entry,
            delete_lorebook_entry,
            attach_lorebook_to_character,
            detach_lorebook_from_character,
            get_character_lorebooks,
            import_lorebook_json,
            test_lorebook_activation,
            rollback_session_to_turn,
            generate_swipe_turn,
            get_user_personas,
            get_persona_by_id,
            save_user_persona,
            delete_user_persona,
            set_default_persona,
            bind_persona_to_character,
            unbind_persona_from_character,
            get_character_bound_persona,
            resolve_active_persona,
            set_session_persona,
            cmd_run_visual_scanner,
            get_character_visual_model
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(move |_app_handle, event| {
            match &event {
                tauri::RunEvent::Exit => {
                    if let Ok(conn) = shutdown_pool.get() {
                        let _ = Database::wal_checkpoint(&conn);
                    }
                    append_stage(&stage_dir_run, "Tauri event: Exit");
                }
                tauri::RunEvent::ExitRequested { code, .. } => {
                    append_stage(&stage_dir_run, &format!("Tauri event: ExitRequested code={:?}", code));
                }
                _ => {}
            }
        });
}
