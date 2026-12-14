//! Genre tag normalisation: free-text tags from arbitrary files.
#![no_main]

use libfuzzer_sys::fuzz_target;
use melodee_api::genres::canonical_for_tag;
use melodee_api::genres::canonical_names_for_observed;
use melodee_api::genres::normalize_key;

fuzz_target!(|data: &str| {
    let _ = normalize_key(data);
    let _ = canonical_for_tag(data);
    let _ = canonical_names_for_observed(data);
});
