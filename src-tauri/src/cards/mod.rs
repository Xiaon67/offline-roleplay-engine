pub mod enricher;
pub mod json_salvage;
pub mod native_ingestor;
pub mod parser;
pub mod types;
pub mod visual_synthesizer;

pub use enricher::{enrich_character_card, extract_appearance, extract_clothing};
pub use json_salvage::{parse_or_salvage_visual_dossier, repair_truncated_json, SalvagedVisualDossier};
pub use native_ingestor::{NativeCardIngestor, NormalizedCharacterCard};
pub use parser::{parse_character_card_bytes, parse_character_card_json_str};
pub use types::{CharacterCardData, CharacterLorebook, LorebookEntry, TavernCardV2Wrapper};
pub use visual_synthesizer::{
    persist_visual_dossier, CharacterVisualContext, SynthesisMode, VisualDossierPayload,
    VisualScanRequest, VisualScanResult, VisualSynthesizer,
};
