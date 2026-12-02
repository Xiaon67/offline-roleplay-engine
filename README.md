# Offline Roleplay Engine

A local-first desktop roleplay engine powered by **Rust**, **Tauri v2**, **Vue 3**, **SQLite WAL**, and **hierarchical Letta (MemGPT) memory**, built to run cleanly with local OpenAI-compatible LLM servers (LM Studio, Ollama, koboldcpp, llama.cpp).

---

## Key Architecture & Capabilities

1. **Letta-Style 3-Tier Memory Architecture**
   - **Core Memory (Working Context):** Live in-RAM persona & human working blocks (mood, scene location, posture, attire/garment FSM slots, valence/arousal/tension, trust score `-100..+100`, intimacy stage, known secrets, active promises).
   - **Recall Memory (SQLite WAL):** Full conversation tree supporting swipe variants, turn rollbacks, and timeline branching (`branch_session`) with snapshot/memory continuity.
   - **Archival Memory (Vector RAG + Dreaming Cycle):** In-process `bge-small-en-v1.5` embeddings (`fastembed` on CPU) with Ebbinghaus stability-modulated decay, duplicate merging, and predicate supersession.
2. **Dual-Stream FSM Parser (`<thought>...</thought>`)**
   - Byte-level UTF-8-safe streaming state machine in Rust routes internal reasoning to the Tactical Inspector drawer while streaming clean prose to the chat workspace.
   - Extracts `STATE_PATCH`, `MEMORY_OP`, and `@ATTIRE` telemetry directly from the primary generation pass without requiring a second LLM round-trip.
3. **World Info / Lorebook Engine**
   - Aho-Corasick + regex-enabled keyword activation, recursive scanning, selective logic (`and_any`, `and_all`, `not_any`, `not_all`), insertion positioning, and token budget enforcement.
4. **Deterministic Wardrobe & Visual Synthesis**
   - Clause-scoped garment slot tracking (`Worn`, `Displaced`, `Removed`) across turns plus optional multimodal VLM / lore-based visual dossier synthesis.
5. **Single-Writer SQLite Actor & Pooled Reads**
   - Dedicated OS writer thread (`HighPrioDbWrite` / `LowPrioDbWrite`) paired with an `r2d2_sqlite` WAL connection pool, integrity checks, and atomic `VACUUM INTO` backups.

---

## Quick Start

### 1. Prerequisites
- **Rust** (stable toolchain) & **Cargo**
- **Node.js** 18+ & **npm**
- A local OpenAI-compatible LLM server:
  - **LM Studio**: `http://127.0.0.1:1234/v1`
  - **Ollama**: `http://127.0.0.1:11434/v1`
  - **koboldcpp / llama.cpp**: `http://127.0.0.1:5001/v1` or `http://127.0.0.1:8080/v1`

### 2. Build Frontend & Run
```bash
cd ui
npm install
npm run build
cd ../src-tauri
cargo test
cargo run
```

On Windows, you can also use the included PowerShell scripts:
- `run_tests.ps1` — runs the full Rust unit/integration test suite
- `build_all.ps1` — builds `offline-roleplay-engine.exe` and refreshes the desktop shortcut
- `start.ps1` / `start.bat` — launches LM Studio (if configured) and **Offline Roleplay Engine**

### 3. Importing Character Cards & Lorebooks
- Supports local **TavernCard V2/V3 PNG** (`tEXt` / `zTXt` / `iTXt` chunks), **JSON** character cards, **SillyTavern-format Lorebook JSON**, and direct `.png`/`.json` card URLs (`import_card_from_url`).
- You can also create and edit characters and user personas directly inside the UI.

---

## License

Released under the [MIT License](LICENSE).
