//! `parse_sfv`: SFV checksum inventories in a release directory.
#![no_main]

use libfuzzer_sys::fuzz_target;
use melodee_api::ingest::source::parse_sfv;

fuzz_target!(|data: &str| {
    let _ = parse_sfv(data);
});
