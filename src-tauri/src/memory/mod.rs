pub mod decay;
pub mod dreaming;
pub mod garment_engine;
pub mod schemas;
pub mod types;
pub mod wardrobe_fsm;
pub mod worker;

pub use decay::{
    calculate_effective_decay, calculate_rag_score, cosine_similarity, reinforce_recalled_memories,
    retrieve_top_memories, ScoredMemory,
};
pub use dreaming::{
    apply_state_patch, derive_intimacy_stage, execute_dreaming_consolidation, parse_all_memory_ops,
    parse_memory_op, parse_state_patch, ConsolidationResult,
};
pub use garment_engine::{
    BodyZone as GarmentBodyZone, DeterministicGarmentEngine, GarmentSlot as GarmentEngineSlot,
    GarmentState,
};
pub use schemas::{ArchivalEpisodeRecall, ContextFrame, MemoryBlock, Persona as MemoryPersona};
pub use types::{
    CoreMemoryState, EpisodicMemoryRecord, ExtractedMemoryOp, ExtractedStatePatch, MemoryCategory,
};
pub use wardrobe_fsm::{BodyZone, GarmentSlot, GarmentStatus, WardrobeMutationEngine};
pub use worker::{MemoryWorker, MemoryWorkerJob};
