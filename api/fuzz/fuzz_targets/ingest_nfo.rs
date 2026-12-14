//! `parse_nfo`: NFO metadata sidecars in a release directory.
#![no_main]

use libfuzzer_sys::fuzz_target;
use melodee_api::ingest::source::parse_nfo;

fuzz_target!(|data: &str| {
    let _ = parse_nfo(data);
});
