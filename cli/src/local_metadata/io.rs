//! Local regular-file reads and atomic no-replace output for diagnostics.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

use crate::error::{CliError, Result};

pub(super) struct ReadInput {
    pub bytes: Vec<u8>,
    pub name: String,
}

pub(super) enum ReadFailure {
    Io(String),
    Limit { actual: usize },
}

pub(super) fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

pub(super) fn read_limited(path: &Path, max: usize) -> std::result::Result<ReadInput, ReadFailure> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        ReadFailure::Io(format!(
            "cannot inspect {}: {}",
            display_name(path),
            error.kind()
        ))
    })?;
    if metadata.file_type().is_symlink() {
        return Err(ReadFailure::Io(format!(
            "{} is a symbolic link; link traversal is not accepted",
            display_name(path)
        )));
    }
    if !metadata.is_file() {
        return Err(ReadFailure::Io(format!(
            "{} is not a regular file",
            display_name(path)
        )));
    }
    let length = usize::try_from(metadata.len()).unwrap_or(usize::MAX);
    if length > max {
        return Err(ReadFailure::Limit { actual: length });
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let file = options.open(path).map_err(|error| {
        ReadFailure::Io(format!(
            "cannot open {}: {}",
            display_name(path),
            error.kind()
        ))
    })?;
    let opened = file.metadata().map_err(|error| {
        ReadFailure::Io(format!(
            "cannot verify {}: {}",
            display_name(path),
            error.kind()
        ))
    })?;
    if !opened.is_file() {
        return Err(ReadFailure::Io(format!(
            "{} ceased to be a regular file",
            display_name(path)
        )));
    }
    let limit = u64::try_from(max.saturating_add(1)).unwrap_or(u64::MAX);
    let mut bytes = Vec::with_capacity(length.min(max).saturating_add(1));
    file.take(limit).read_to_end(&mut bytes).map_err(|error| {
        ReadFailure::Io(format!(
            "cannot read {}: {}",
            display_name(path),
            error.kind()
        ))
    })?;
    if bytes.len() > max {
        return Err(ReadFailure::Limit {
            actual: bytes.len(),
        });
    }
    Ok(ReadInput {
        bytes,
        name: display_name(path),
    })
}

pub(super) fn write_stdout(bytes: &[u8]) -> Result<()> {
    let mut stdout = io::stdout().lock();
    stdout.write_all(bytes).map_err(io_error)?;
    stdout.flush().map_err(io_error)
}

pub(super) fn write_stderr(bytes: &[u8]) {
    let mut stderr = io::stderr().lock();
    let _ = stderr.write_all(bytes);
    let _ = stderr.flush();
}

/// Write to a new path atomically and without replacing an existing file.
/// The final target must not exist and must not be the input in any form.
pub(super) fn write_new(path: &Path, bytes: &[u8], input: Option<&Path>) -> Result<()> {
    if path.file_name().is_none() {
        return Err(CliError::usage("--out must name a file"));
    }
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(CliError::io(format!(
                "refusing to write through symbolic link {}",
                path.display()
            )));
        }
        Ok(_) => {
            return Err(CliError::io(format!(
                "refusing to replace existing file {}",
                path.display()
            )));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(CliError::io(format!(
                "cannot inspect output {}: {error}",
                path.display()
            )));
        }
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).map_err(|error| {
        CliError::io(format!(
            "output directory is not accessible: {}",
            error.kind()
        ))
    })?;
    let target = parent.join(
        path.file_name()
            .ok_or_else(|| CliError::usage("--out must name a file"))?,
    );
    if let Some(input) = input
        && let Ok(input) = fs::canonicalize(input)
        && input == target
    {
        return Err(CliError::io(
            "refusing to write diagnostics over the diagnostic input",
        ));
    }
    let mut temporary = tempfile::Builder::new()
        .prefix(".melodee-metadata-")
        .tempfile_in(&parent)
        .map_err(|error| CliError::io(format!("cannot create output: {}", error.kind())))?;
    temporary
        .write_all(bytes)
        .and_then(|()| temporary.flush())
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| CliError::io(format!("cannot write output: {}", error.kind())))?;
    temporary.persist_noclobber(&target).map_err(|error| {
        if error.error.kind() == io::ErrorKind::AlreadyExists {
            CliError::io(format!(
                "refusing to replace existing file {}",
                target.display()
            ))
        } else {
            CliError::io(format!("cannot finalize output: {}", error.error.kind()))
        }
    })?;
    Ok(())
}

fn io_error(error: io::Error) -> CliError {
    if error.kind() == io::ErrorKind::BrokenPipe {
        CliError::broken_pipe()
    } else {
        CliError::io(format!("cannot write output: {}", error.kind()))
    }
}
