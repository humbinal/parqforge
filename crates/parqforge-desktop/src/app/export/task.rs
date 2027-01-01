//! Background work. No GPUI types or rendered strings cross the file boundary.
use super::{Field, Scope, Snapshot};
use crate::config::{Delimiter, ExportPreferences, FileFormat};
use anyhow::{Result, ensure};
use parqforge_core::{
    self as core,
    export::{self, CsvOptions, Format},
};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

impl FileFormat {
    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Jsonl => "jsonl",
        }
    }

    pub(super) fn accepts(self, path: &Path) -> bool {
        path.extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| {
                ext.eq_ignore_ascii_case(self.extension())
                    || (self == Self::Jsonl && ext.eq_ignore_ascii_case("ndjson"))
            })
    }
}

impl From<ExportPreferences> for Format {
    fn from(p: ExportPreferences) -> Self {
        match p.format {
            FileFormat::Csv => Self::Csv(CsvOptions {
                bom: p.bom,
                header: p.header,
                delimiter: match p.delimiter {
                    Delimiter::Comma => b',',
                    Delimiter::Tab => b'\t',
                    Delimiter::Semicolon => b';',
                },
            }),
            FileFormat::Json => Self::Json { indent: p.indent },
            FileFormat::Jsonl => Self::JsonLines,
        }
    }
}

#[derive(Default)]
pub(super) struct Progress {
    pub rows: AtomicUsize,
    pub bytes: AtomicU64,
    pub cancelled: AtomicBool,
}

impl Progress {
    fn check(&self) -> Result<()> {
        ensure!(!self.cancelled.load(Relaxed), "export cancelled");
        Ok(())
    }
}

struct Sink<'a> {
    out: &'a mut std::fs::File,
    progress: &'a Progress,
}

impl Write for Sink<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.progress.cancelled.load(Relaxed) {
            return Err(io::Error::other("export cancelled"));
        }
        let n = self.out.write(data)?;
        self.progress.bytes.fetch_add(n as u64, Relaxed);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

pub(super) struct Job {
    pub data: Arc<Snapshot>,
    pub scope: Scope,
    pub fields: Vec<Field>,
    pub path: PathBuf,
    pub options: ExportPreferences,
    pub replace: bool,
}

pub(super) struct Receipt {
    pub path: PathBuf,
    pub rows: usize,
    pub columns: usize,
    pub size: u64,
    pub elapsed: Duration,
}

impl Job {
    pub fn run(self, progress: &Progress) -> Result<Receipt> {
        let start = Instant::now();
        ensure!(!self.fields.is_empty(), "no fields selected");
        ensure!(
            self.options.format.accepts(&self.path),
            "invalid export extension"
        );
        if self.replace
            && self.path.exists()
            && matches!(self.data.pages.source, core::DataSource::File(_))
        {
            ensure!(
                self.path.canonicalize()? != self.data.path().canonicalize()?,
                "cannot replace the input file"
            );
        }
        progress.check()?;
        let (rows, size) = export::save(&self.path, self.replace, |file| {
            let mut out = io::BufWriter::new(Sink {
                out: file,
                progress,
            });
            let rows = self.stream(&mut out, progress)?;
            out.flush()?;
            progress.check()?;
            Ok(rows)
        })?;
        Ok(Receipt {
            path: self.path,
            rows,
            columns: self.fields.len(),
            size,
            elapsed: start.elapsed(),
        })
    }

    fn stream(&self, out: &mut dyn Write, progress: &Progress) -> Result<usize> {
        let data = &self.data;
        let format = Format::from(self.options);
        if let Some(rows) = data.page_rows(self.scope) {
            let batch = data
                .cells
                .batch
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("missing preview"))?;
            let columns: Vec<_> = self.fields.iter().map(|f| f.index).collect();
            let schema = batch.schema.project(&columns)?;
            core::validate_fields(schema.fields(), &data.root)?;
            let chunks = data.cells.project(rows.iter().copied(), &columns)?;
            let batches = chunks.map(|item| {
                progress.check()?;
                let batch = item?;
                progress.rows.fetch_add(batch.num_rows(), Relaxed);
                Ok(core::ScanBatch {
                    path: data.path(),
                    batch,
                })
            });
            return format.write(out, &schema, batches);
        }
        let all;
        let source = if self.scope == Scope::Dataset && data.current != Scope::Dataset {
            all = data.dataset();
            &all
        } else {
            &data.pages.source
        };
        if let core::DataSource::Dataset(ds) = source {
            core::validate_partition_keys(&ds.partition_cols, &ds.root)?;
        }
        let columns = self
            .fields
            .iter()
            .map(|f| f.name.clone())
            .collect::<Vec<_>>();
        let mut scan = core::Scan::new(source, &columns)?;
        let schema = scan.schema().clone();
        core::validate_fields(schema.fields(), data.path())?;
        let batches = scan.batches(usize::MAX, 0).map(|item| {
            progress.check()?;
            let item = item?;
            progress.rows.fetch_add(item.batch.num_rows(), Relaxed);
            Ok(item)
        });
        format.write(out, &schema, batches)
    }
}
