use crate::memory::types::{CoreMemoryState, EpisodicMemoryRecord};
use crate::storage::db::Database;
use rusqlite::Connection;
use std::thread;
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

pub enum HighPrioDbWrite {
    InsertTurn {
        message_id: Uuid,
        session_id: Uuid,
        parent_id: Option<Uuid>,
        role: String,
        thought_raw: Option<String>,
        dialogue_text: String,
        turn_index: u32,
        swipe_index: u32,
        ack: oneshot::Sender<Result<(), String>>,
    },
    SaveCoreMemory {
        session_id: Uuid,
        state: CoreMemoryState,
        message_id: Uuid,
        ack: oneshot::Sender<Result<(), String>>,
    },
    Flush {
        ack: oneshot::Sender<()>,
    },
}

pub enum LowPrioDbWrite {
    UpsertEpisodicMemories {
        records: Vec<EpisodicMemoryRecord>,
    },
    ArchiveMemory {
        id: Uuid,
    },
    MarkSuperseded {
        older_id: Uuid,
        newer_id: Uuid,
    },
    SaveCoreMemory {
        session_id: Uuid,
        state: CoreMemoryState,
        message_id: Uuid,
    },
}

pub struct DbWriterActor;

impl DbWriterActor {
    /// Spawn the dedicated single-writer OS thread owning the read-write rusqlite::Connection
    pub fn spawn<P: AsRef<std::path::Path> + Send + 'static>(
        db_path: P,
    ) -> (
        mpsc::Sender<HighPrioDbWrite>,
        mpsc::Sender<LowPrioDbWrite>,
    ) {
        let (high_tx, mut high_rx) = mpsc::channel::<HighPrioDbWrite>(128);
        let (low_tx, mut low_rx) = mpsc::channel::<LowPrioDbWrite>(512);

        thread::Builder::new()
            .name("sqlite-writer".to_string())
            .spawn(move || {
                let conn = match Database::init_connection(db_path) {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("[sqlite-writer] Failed to initialize database: {}", e);
                        return;
                    }
                };

                let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                    Ok(r) => r,
                    Err(e) => {
                        eprintln!("[sqlite-writer] Failed to build local runtime: {}", e);
                        return;
                    }
                };

                rt.block_on(async move {
                    loop {
                        tokio::select! {
                            biased;

                            Some(cmd) = high_rx.recv() => {
                                Self::handle_high_prio(&conn, cmd);
                            }

                            Some(cmd) = low_rx.recv() => {
                                Self::handle_low_prio(&conn, cmd);
                            }

                            else => break,
                        }
                    }
                });
            })
            .expect("Failed to spawn sqlite-writer thread");

        (high_tx, low_tx)
    }

    fn save_core_memory_sync(
        conn: &Connection,
        session_id: Uuid,
        state: &CoreMemoryState,
        message_id: Uuid,
    ) -> Result<(), String> {
        Database::ensure_session(conn, session_id, "Character", &state.user_name)
            .map_err(|e| e.to_string())?;
        let snap_id = Uuid::new_v4();
        Database::save_core_memory_snapshot(conn, snap_id, state, message_id)
            .map_err(|e| e.to_string())
    }

    fn handle_high_prio(conn: &Connection, cmd: HighPrioDbWrite) {
        match cmd {
            HighPrioDbWrite::InsertTurn {
                message_id,
                session_id,
                parent_id,
                role,
                thought_raw,
                dialogue_text,
                turn_index,
                swipe_index,
                ack,
            } => {
                let res = Database::insert_message(
                    conn,
                    message_id,
                    session_id,
                    parent_id,
                    &role,
                    thought_raw.as_deref(),
                    &dialogue_text,
                    turn_index,
                    swipe_index,
                )
                .map_err(|e| e.to_string());
                let _ = ack.send(res);
            }
            HighPrioDbWrite::SaveCoreMemory {
                session_id,
                state,
                message_id,
                ack,
            } => {
                let res = Self::save_core_memory_sync(conn, session_id, &state, message_id);
                let _ = ack.send(res);
            }
            HighPrioDbWrite::Flush { ack } => {
                let _ = ack.send(());
            }
        }
    }

    fn handle_low_prio(conn: &Connection, cmd: LowPrioDbWrite) {
        match cmd {
            LowPrioDbWrite::UpsertEpisodicMemories { records } => {
                if records.is_empty() {
                    return;
                }
                match conn.unchecked_transaction() {
                    Ok(tx) => {
                        for rec in &records {
                            if let Err(e) = Database::ensure_session(&tx, rec.session_id, "Character", "User") {
                                log::error!("[sqlite-writer] ensure_session failed in batch upsert: {}", e);
                                return;
                            }
                            if let Err(e) = Database::upsert_episodic_memory(&tx, rec) {
                                log::error!("[sqlite-writer] upsert_episodic_memory failed: {}", e);
                                return;
                            }
                        }
                        if let Err(e) = tx.commit() {
                            log::error!("[sqlite-writer] commit failed for episodic batch: {}", e);
                        }
                    }
                    Err(e) => {
                        log::error!("[sqlite-writer] Failed to start transaction: {}", e);
                    }
                }
            }
            LowPrioDbWrite::ArchiveMemory { id } => {
                if let Err(e) = conn.execute(
                    "UPDATE episodic_memories SET is_archived = 1 WHERE id = ?1;",
                    [id.to_string()],
                ) {
                    log::error!("[sqlite-writer] ArchiveMemory failed for {}: {}", id, e);
                }
            }
            LowPrioDbWrite::MarkSuperseded { older_id, newer_id } => {
                if let Err(e) = conn.execute(
                    "UPDATE episodic_memories SET supersession_factor = 0.15, superseded_by = ?1 WHERE id = ?2;",
                    [newer_id.to_string(), older_id.to_string()],
                ) {
                    log::error!("[sqlite-writer] MarkSuperseded failed for {} -> {}: {}", older_id, newer_id, e);
                }
            }
            LowPrioDbWrite::SaveCoreMemory {
                session_id,
                state,
                message_id,
            } => {
                if let Err(e) = Self::save_core_memory_sync(conn, session_id, &state, message_id) {
                    log::error!("[sqlite-writer] LowPrio SaveCoreMemory failed: {}", e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::types::MemoryCategory;

    #[tokio::test]
    async fn test_writer_actor_high_and_low_prio_persistence() {
        let dir = std::env::temp_dir().join(format!("ore_writer_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("writer.db");

        // Ensure schema is initialized before spawning actor
        let _ = Database::init_connection(&db_path).unwrap();
        let (high_tx, low_tx) = DbWriterActor::spawn(db_path.clone());

        let sess_id = Uuid::new_v4();
        let msg1 = Uuid::new_v4();
        let ep_old = Uuid::new_v4();
        let ep_new = Uuid::new_v4();

        let (ack_tx, ack_rx) = oneshot::channel();
        high_tx
            .send(HighPrioDbWrite::InsertTurn {
                message_id: msg1,
                session_id: sess_id,
                parent_id: None,
                role: "user".to_string(),
                thought_raw: None,
                dialogue_text: "Hello world".to_string(),
                turn_index: 1,
                swipe_index: 0,
                ack: ack_tx,
            })
            .await
            .unwrap();
        ack_rx.await.unwrap().unwrap();

        let mut core = CoreMemoryState::default();
        core.session_id = sess_id;
        core.turn_index = 1;
        core.current_mood = "Focused".to_string();

        let (snap_tx, snap_rx) = oneshot::channel();
        high_tx
            .send(HighPrioDbWrite::SaveCoreMemory {
                session_id: sess_id,
                state: core,
                message_id: msg1,
                ack: snap_tx,
            })
            .await
            .unwrap();
        snap_rx.await.unwrap().unwrap();

        low_tx
            .send(LowPrioDbWrite::UpsertEpisodicMemories {
                records: vec![
                    EpisodicMemoryRecord {
                        id: ep_old,
                        session_id: sess_id,
                        category: MemoryCategory::Episodic,
                        summary_text: "Old fact".to_string(),
                        subject_predicate_tag: "fact".to_string(),
                        embedding: vec![0.2; 384],
                        created_at_turn: 1,
                        last_recalled_turn: 1,
                        recall_count: 0,
                        emotional_arousal: 0.4,
                        supersession_factor: 1.0,
                        superseded_by: None,
                        is_archived: false,
                        created_at: 1000,
                    },
                    EpisodicMemoryRecord {
                        id: ep_new,
                        session_id: sess_id,
                        category: MemoryCategory::Milestone,
                        summary_text: "New milestone".to_string(),
                        subject_predicate_tag: "fact".to_string(),
                        embedding: vec![0.3; 384],
                        created_at_turn: 2,
                        last_recalled_turn: 2,
                        recall_count: 0,
                        emotional_arousal: 0.8,
                        supersession_factor: 1.0,
                        superseded_by: None,
                        is_archived: false,
                        created_at: 2000,
                    },
                ],
            })
            .await
            .unwrap();

        low_tx
            .send(LowPrioDbWrite::MarkSuperseded {
                older_id: ep_old,
                newer_id: ep_new,
            })
            .await
            .unwrap();

        let (flush_tx, flush_rx) = oneshot::channel();
        high_tx.send(HighPrioDbWrite::Flush { ack: flush_tx }).await.unwrap();
        flush_rx.await.unwrap();

        // Drain low-prio queue briefly after high-prio flush
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let read_conn = Database::init_connection(&db_path).unwrap();
        let msgs = Database::load_session_messages(&read_conn, &sess_id.to_string()).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].dialogue, "Hello world");

        let snap = Database::get_latest_core_memory_snapshot(&read_conn, &sess_id.to_string())
            .unwrap()
            .unwrap();
        assert_eq!(snap.current_mood, "Focused");

        let eps = Database::load_active_episodic_memories(&read_conn, sess_id).unwrap();
        assert_eq!(eps.len(), 2);
        let old_rec = eps.iter().find(|r| r.id == ep_old).unwrap();
        assert!((old_rec.supersession_factor - 0.15).abs() < 1e-4);
        assert_eq!(old_rec.superseded_by, Some(ep_new));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
