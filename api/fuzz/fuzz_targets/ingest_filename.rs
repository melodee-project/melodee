//! `infer_filename`: "NN - Title" guesses from arbitrary file names.
#![no_main]

use libfuzzer_sys::fuzz_target;
use melodee_api::ingest::source::infer_filename;

fuzz_target!(|data: &str| {
    let _ = infer_filename(data);
});
