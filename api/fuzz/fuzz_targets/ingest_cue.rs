//! `parse_cue`: CUE sheets found beside a single-image rip (ADR-0088).
#![no_main]

use libfuzzer_sys::fuzz_target;
use melodee_api::ingest::source::parse_cue;

fuzz_target!(|data: &str| {
    // Any outcome is acceptable; a panic, hang or unbounded allocation is not.
    let _ = parse_cue(data);
});
