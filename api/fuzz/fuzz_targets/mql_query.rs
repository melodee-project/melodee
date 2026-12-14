//! MQL text → `Program` → SQL plan: a parsed query must plan without panicking.
#![no_main]

use libfuzzer_sys::fuzz_target;
use melodee_api::mql::compile::decode_cursor;
use melodee_api::mql::compile::plan_sql;
use melodee_api::mql::parser::parse;

fuzz_target!(|data: &str| {
    if let Ok(program) = parse(data) {
        let _ = plan_sql(&program, None, 50);
        // A cursor is attacker-controlled input too; only a decoded one is used.
        if let Some(cursor) = decode_cursor(data) {
            let _ = plan_sql(&program, Some(&cursor), 50);
        }
    }
});
