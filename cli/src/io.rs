use crate::error::{CliError, Result};
use std::{fs, io::Read, path::Path};

pub fn open_regular(path: &Path, limit: u64) -> Result<fs::File> {
    let metadata = fs::metadata(path).map_err(|_| CliError::io("cannot access input file"))?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(CliError::input(
            "input must be a regular file within the size limit",
        ));
    }
    let file = fs::File::open(path).map_err(|_| CliError::io("cannot open input file"))?;
    let metadata = file
        .metadata()
        .map_err(|_| CliError::io("cannot inspect opened file"))?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(CliError::input(
            "opened input is not a bounded regular file",
        ));
    }
    Ok(file)
}

pub fn read_limit(reader: impl Read, limit: u64) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|_| CliError::io("could not read bounded input"))?;
    if data.len() as u64 > limit {
        return Err(CliError::input("input exceeds size limit"));
    }
    Ok(data)
}

pub fn read_file(path: &Path, limit: u64) -> Result<Vec<u8>> {
    read_limit(open_regular(path, limit)?, limit)
}

pub fn decode_json<T: serde::de::DeserializeOwned>(data: &[u8]) -> Result<T> {
    // Do not include raw field names/values or serde's source excerpt in diagnostics.
    serde_json::from_slice(data).map_err(|err| {
        CliError::input(format!(
            "invalid or unsupported JSON (line {}, column {})",
            err.line(),
            err.column()
        ))
    })
}
