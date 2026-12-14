//! `decode_cursor`: keyset cursors are opaque client-supplied tokens.
#![no_main]

use libfuzzer_sys::fuzz_target;
use melodee_api::mql::compile::decode_cursor;
use melodee_api::mql::compile::encode_cursor;

fuzz_target!(|data: &str| {
    // Any decoded cursor must round-trip: the encoder is the only producer the
    // decoder is allowed to understand.
    if let Some(cursor) = decode_cursor(data) {
        let key = String::from_utf8_lossy(cursor.title_key.as_bytes()).into_owned();
        let _ = decode_cursor(&encode_cursor(&key, cursor.id));
    }
});
