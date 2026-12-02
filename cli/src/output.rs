use crate::error::{CliError, Result};
use clap::ValueEnum;
use serde_json::Value;
use std::io::{self, Write};

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
pub enum Output {
    #[default]
    Table,
    Json,
    Csv,
}

fn io_error(error: &std::io::Error) -> CliError {
    if error.kind() == std::io::ErrorKind::BrokenPipe {
        CliError::broken_pipe()
    } else {
        CliError::io("cannot write output")
    }
}

fn json_error(error: &serde_json::Error) -> CliError {
    if error.io_error_kind() == Some(std::io::ErrorKind::BrokenPipe) {
        CliError::broken_pipe()
    } else {
        CliError::io("cannot write JSON output")
    }
}

fn csv_error(error: &csv::Error) -> CliError {
    if let csv::ErrorKind::Io(io) = error.kind()
        && io.kind() == std::io::ErrorKind::BrokenPipe
    {
        CliError::broken_pipe()
    } else {
        CliError::io("cannot write CSV")
    }
}

fn cell(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

pub fn safe_text(text: &str) -> String {
    text.chars()
        .flat_map(|character| {
            if character.is_control()
                || matches!(character, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            {
                character.escape_default().collect::<Vec<_>>()
            } else {
                vec![character]
            }
        })
        .collect()
}

/// Flatten list/search reports into ordered records for table and CSV output.
/// JSON keeps the full nested contract response; table/CSV are intentionally a
/// human/diagnostic projection, not a lossless entity export.
fn records(value: &Value) -> Option<Vec<Vec<(String, String)>>> {
    let mut rows: Vec<Vec<(String, String)>> = Vec::new();
    if let Some(items) = value.as_array() {
        for item in items {
            let object = item.as_object()?;
            rows.push(
                object
                    .iter()
                    .map(|(key, value)| (key.clone(), cell(value)))
                    .collect(),
            );
        }
        return Some(rows);
    }
    if let Some(items) = value.get("items").and_then(Value::as_array) {
        for item in items {
            let object = item.as_object()?;
            rows.push(
                object
                    .iter()
                    .map(|(key, value)| (key.clone(), cell(value)))
                    .collect(),
            );
        }
        return Some(rows);
    }
    let search = ["artists", "releases", "tracks"]
        .iter()
        .any(|key| value.get(*key).is_some_and(Value::is_array));
    if !search {
        return None;
    }
    for (kind, key) in [
        ("artist", "artists"),
        ("release", "releases"),
        ("track", "tracks"),
    ] {
        for item in value
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let object = item.as_object()?;
            let mut row = vec![("type".to_owned(), kind.to_owned())];
            if let Some(id) = object.get("id") {
                row.push(("id".to_owned(), cell(id)));
            }
            if let Some(name) = object.get("name") {
                row.push(("name".to_owned(), cell(name)));
            }
            if let Some(title) = object.get("title") {
                row.push(("title".to_owned(), cell(title)));
            }
            for field in ["kind", "classification", "originalYear", "revision"] {
                if let Some(value) = object.get(field) {
                    row.push((field.to_owned(), cell(value)));
                }
            }
            if let Some(artist) = object.get("mainArtist").and_then(Value::as_object)
                && let Some(name) = artist.get("name")
            {
                row.push(("artist".to_owned(), cell(name)));
            }
            for field in ["durationMs", "favorite"] {
                if let Some(value) = object.get(field) {
                    row.push((field.to_owned(), cell(value)));
                }
            }
            rows.push(row);
        }
    }
    Some(rows)
}

fn columns(rows: &[Vec<(String, String)>]) -> Vec<String> {
    let mut columns: Vec<String> = Vec::new();
    for row in rows {
        for (column, _) in row {
            if !columns.contains(column) {
                columns.push(column.clone());
            }
        }
    }
    columns
}

fn row_value<'a>(row: &'a [(String, String)], column: &str) -> &'a str {
    row.iter()
        .find(|(name, _)| name == column)
        .map_or("", |(_, value)| value.as_str())
}

pub fn write(value: &Value, format: Output, out: &mut dyn Write) -> Result<()> {
    match format {
        Output::Json => {
            serde_json::to_writer_pretty(&mut *out, value).map_err(|error| json_error(&error))?;
            writeln!(out).map_err(|error| io_error(&error))?;
        }
        Output::Table | Output::Csv => {
            let fields = value.as_object();
            if matches!(format, Output::Csv) {
                let mut csv = csv::Writer::from_writer(&mut *out);
                if let Some(rows) = records(value) {
                    let headers = columns(&rows);
                    csv.write_record(headers.iter().map(String::as_str))
                        .map_err(|error| csv_error(&error))?;
                    for row in &rows {
                        csv.write_record(headers.iter().map(|column| row_value(row, column)))
                            .map_err(|error| csv_error(&error))?;
                    }
                } else if let Some(fields) = fields {
                    csv.write_record(["field", "value"])
                        .map_err(|error| csv_error(&error))?;
                    for (key, value) in fields {
                        csv.write_record([key.as_str(), cell(value).as_str()])
                            .map_err(|error| csv_error(&error))?;
                    }
                } else {
                    return Err(CliError::io("expected object or list report"));
                }
                csv.flush().map_err(|error| io_error(&error))?;
            } else if let Some(rows) = records(value) {
                if rows.is_empty() {
                    writeln!(out, "items                 0 (empty)")
                        .map_err(|error| io_error(&error))?;
                } else {
                    let headers = columns(&rows);
                    writeln!(
                        out,
                        "{}",
                        headers
                            .iter()
                            .map(|column| safe_text(column))
                            .collect::<Vec<_>>()
                            .join("\t")
                    )
                    .map_err(|error| io_error(&error))?;
                    for row in &rows {
                        writeln!(
                            out,
                            "{}",
                            headers
                                .iter()
                                .map(|column| safe_text(row_value(row, column)))
                                .collect::<Vec<_>>()
                                .join("\t")
                        )
                        .map_err(|error| io_error(&error))?;
                    }
                }
                if let Some(cursor) = value.get("next_cursor").and_then(Value::as_str) {
                    writeln!(out, "next_cursor           {cursor}")
                        .map_err(|error| io_error(&error))?;
                }
            } else if let Some(fields) = fields {
                for (key, value) in fields {
                    writeln!(out, "{:<22} {}", safe_text(key), safe_text(&cell(value)))
                        .map_err(|error| io_error(&error))?;
                }
            } else {
                return Err(CliError::io("expected object or list report"));
            }
        }
    }
    out.flush().map_err(|error| io_error(&error))
}

pub fn emit(value: &Value, format: Output) -> Result<()> {
    let stdout = io::stdout();
    let mut out = stdout.lock();
    write(value, format, &mut out)
}

pub fn emit_error(error: &CliError, format: Output) {
    if error.code == "BROKEN_PIPE" {
        return;
    }
    let mut stderr = io::stderr().lock();
    if matches!(format, Output::Json) {
        let _ = serde_json::to_writer(&mut stderr, error);
        let _ = writeln!(stderr);
    } else {
        let _ = writeln!(stderr, "{}: {}", error.code, safe_text(&error.message));
        if let Some(request_id) = &error.request_id {
            let _ = writeln!(stderr, "request-id: {}", safe_text(request_id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::safe_text;

    #[test]
    fn terminal_rendering_escapes_controls_and_bidi_overrides() {
        for input in [
            "a\u{1b}[31m",
            "line\nbreak",
            "del\u{7f}",
            "bidi\u{202e}",
            "isolate\u{2066}",
        ] {
            let safe = safe_text(input);
            assert!(
                !safe.chars().any(|character| character.is_control()
                    || matches!(character, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')),
                "{safe:?} still contains a control or bidi character"
            );
        }
        assert_eq!(
            safe_text("This is \"SPECIAL\" 夜の道"),
            "This is \"SPECIAL\" 夜の道"
        );
    }
}
