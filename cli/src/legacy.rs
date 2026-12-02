//! Bounded, read-only structural inspection. No manifest checksum or semantic
//! validation claim; use `legacy verify` for schema-1 integrity verification.

use crate::{
    error::{CliError, Result},
    io::{decode_json, read_file},
    legacy_package::{DATA_MEMBERS, LINE_LIMIT, MANIFEST, Package, ROW_LIMIT},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

pub fn ndjson(data: &[u8]) -> Result<usize> {
    let mut count = 0;
    for (index, line) in data.split(|byte| *byte == b'\n').enumerate() {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if line.len() > LINE_LIMIT || count >= ROW_LIMIT {
            return Err(CliError::input(
                "NDJSON row or count exceeds inspection limit",
            ));
        }
        let row: Value = decode_json(line)
            .map_err(|_| CliError::input(format!("invalid NDJSON row {}", index + 1)))?;
        if !row.is_object() {
            return Err(CliError::input(format!(
                "NDJSON row {} must be an object",
                index + 1
            )));
        }
        count += 1;
    }
    Ok(count)
}

fn json_count(data: &[u8]) -> Result<usize> {
    let value: Value = decode_json(data)?;
    match value {
        Value::Object(_) => Ok(1),
        Value::Array(rows) if rows.len() <= ROW_LIMIT && rows.iter().all(Value::is_object) => {
            Ok(rows.len())
        }
        _ => Err(CliError::input(
            "JSON inspection expects an object or a bounded array of objects",
        )),
    }
}

fn archive(path: &Path) -> Result<Value> {
    let mut package = Package::open(path)?;
    if !package.has_manifest() {
        return Err(CliError::input("manifest.json missing from archive"));
    }
    let mut rows = BTreeMap::new();
    for name in std::iter::once(MANIFEST).chain(DATA_MEMBERS.iter().copied()) {
        if !package.present(name) {
            continue;
        }
        let data = package.read(name)?;
        let count = if name == MANIFEST {
            let manifest: Value = decode_json(&data)?;
            if !manifest.is_object() {
                return Err(CliError::input("manifest must be a JSON object"));
            }
            1
        } else {
            ndjson(&data)?
        };
        rows.insert(name, count);
    }
    let missing: Vec<_> = package.missing();
    Ok(json!({
        "format": "legacy_zip_structural_inspection",
        "archive_layout": package.layout(),
        "member_rows": rows,
        "missing_known_members": missing,
        "expanded_bytes": package.expanded_bytes(),
        "account_file_present": package.present("users.ndjson"),
        "credentials_imported": false,
        "manifest_checksums_verified": false,
        "manifest_row_counts_verified": false,
        "source_schema_verified": false,
        "resolution": "not_performed",
        "server_mutated": false
    }))
}

pub fn inspect(path: &Path) -> Result<Value> {
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if ext == "zip" {
        return archive(path);
    }
    let data = read_file(path, crate::legacy_package::FILE_LIMIT)?;
    let count = match ext.as_str() {
        "json" => json_count(&data)?,
        "ndjson" | "jsonl" => ndjson(&data)?,
        _ => {
            return Err(CliError::input(
                "expected .json, .ndjson, .jsonl or a flat or single-root legacy .zip package",
            ));
        }
    };
    Ok(json!({
        "format": ext,
        "row_count": count,
        "bytes": data.len(),
        "valid_structure": true,
        "source_schema_verified": false,
        "resolution": "not_performed",
        "server_mutated": false
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rows_are_objects_and_secrets_are_not_echoed() {
        assert_eq!(ndjson(b"{\"secret\":\"private\"}\n\n{}\n").unwrap(), 2);
        let error = ndjson(b"{\"secret\":\"private\"}\n\"do-not-echo\"").unwrap_err();
        assert!(!error.message.contains("do-not-echo"));
    }
}
