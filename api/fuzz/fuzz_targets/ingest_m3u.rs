//! `parse_m3u`: M3U playlists in a release directory.
#![no_main]

use libfuzzer_sys::fuzz_target;
use melodee_api::ingest::source::parse_m3u;

fuzz_target!(|data: &str| {
    let _ = parse_m3u(data);
});
