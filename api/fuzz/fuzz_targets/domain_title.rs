//! Domain text: featured-artist extraction (ADR-0087) and search keys.
#![no_main]

use libfuzzer_sys::fuzz_target;
use melodee_domain::credit::parse_title_features;
use melodee_domain::text::search_key;

fuzz_target!(|data: &str| {
    let _ = parse_title_features(data);
    let _ = search_key(data);
});
