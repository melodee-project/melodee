//! Dynamic-playlist import documents (ADR-0023): arbitrary JSON in, no SQL out.
#![no_main]

use libfuzzer_sys::fuzz_target;
use melodee_api::playlist::import::parse_document;

fuzz_target!(|data: &[u8]| {
    if let Ok(value) = serde_json::from_slice::<serde_json::Value>(data) {
        // ADR-0023: uploaded documents are data, never executed; parsing and
        // planning must reject anything else without panicking.
        let _ = parse_document(&value, None);
    }
});
