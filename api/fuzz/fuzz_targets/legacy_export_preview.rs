//! Legacy listener-state exports: `LegacyExport` JSON → `legacy_import::preview`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use melodee_api::legacy_import::LegacyExport;
use melodee_api::legacy_import::preview;

fuzz_target!(|data: &[u8]| {
    if let Ok(export) = serde_json::from_slice::<LegacyExport>(data) {
        let _ = preview(&export);
    }
});
