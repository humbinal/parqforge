//! Destination handling, file publication and downstream pipe closure.
use std::{
    io::{self, Write},
    path::Path,
};

#[cfg(unix)]
use anyhow::Context;
use anyhow::{Result, ensure};

pub(crate) enum Summary {
    Completion,
    Data { rows: usize, columns: usize },
}

/// Keep stdout streamable. For files publish only after the last successful flush.
pub(crate) fn write(
    path: Option<&Path>,
    force: bool,
    emit: impl FnOnce(&mut dyn Write) -> Result<Summary>,
) -> Result<()> {
    let Some(path) = path else {
        return stdout(|out| emit(out).map(|_| ()));
    };
    let path = std::path::absolute(path)?;
    ensure!(
        force || !path.try_exists()?,
        "{} already exists (use --force to replace it)",
        path.display()
    );
    let (summary, size) = parqforge_core::export::save(&path, force, |file| {
        let summary = buffered(file, emit)?;
        // Shell scripts are public, sourced files. Keep data exports private.
        #[cfg(unix)]
        if matches!(summary, Summary::Completion) {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o644))
                .with_context(|| format!("cannot set permissions for {}", path.display()))?;
        }
        Ok(summary)
    })?;
    let details = match summary {
        Summary::Completion => String::new(),
        Summary::Data { rows, columns } => format!("Rows: {rows}  Columns: {columns}  "),
    };
    eprintln!(
        "File: {}\n{details}Size: {}",
        path.display(),
        crate::format::format_bytes(size)
    );
    Ok(())
}

fn buffered<T>(sink: &mut dyn Write, emit: impl FnOnce(&mut dyn Write) -> Result<T>) -> Result<T> {
    let mut out = io::BufWriter::new(sink);
    let value = emit(&mut out)?;
    out.flush()?;
    Ok(value)
}

// CSV hides I/O errors behind ErrorKind, while Arrow preserves the source.
// Treat a closed output pipe as success without swallowing input failures.
pub(crate) fn stdout(emit: impl FnOnce(&mut dyn Write) -> Result<()>) -> Result<()> {
    let result = buffered(&mut io::stdout().lock(), emit);
    let Err(err) = result else { return Ok(()) };
    let io_error = if let Some(csv) = err.downcast_ref::<csv::Error>() {
        match csv.kind() {
            csv::ErrorKind::Io(e) => Some(e),
            _ => None,
        }
    } else if let Some(arrow::error::ArrowError::IoError(_, e)) = err.downcast_ref() {
        Some(e)
    } else {
        err.downcast_ref::<io::Error>()
    };
    if io_error.is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) {
        Ok(())
    } else {
        Err(err)
    }
}
