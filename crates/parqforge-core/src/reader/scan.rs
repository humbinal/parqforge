//! A short-lived scan shares schema, projection and endpoint readers across requests.
//! Only requested files are decoded. Directory discovery belongs to the source.
use std::path::Path;

use arrow::{datatypes::SchemaRef, record_batch::RecordBatch};

use parquet::arrow::arrow_reader::RowSelection;

use super::{
    Batch, FileReader,
    alignment::{column_indices, full_schema},
    column_order, count_file, dataset_schema_error, file_rows, head_file, open_builder,
    parquet_error,
    projection::{FileProjection, Selection},
    tail_file,
};
use crate::{DataSource, Error, Result};

enum FileRows<'a> {
    Head { limit: usize, offset: &'a mut usize },
    Tail(usize),
    Selected(RowSelection),
}

/// A decoded batch and its source, for diagnostics in streaming consumers.
pub struct ScanBatch<'a> {
    pub path: &'a Path,
    pub batch: RecordBatch,
}

/// The starting position of a forward pass. Only the first suffix file
/// needs a tail read. All later files start at row zero.
enum Start<'s> {
    Sequential {
        offset: usize,
        first_tail: Option<usize>,
    },
    Positions(&'s [usize]),
}

struct Pass<'s> {
    file: usize,
    remaining: usize,
    start: Start<'s>,
}

impl<'s> Pass<'s> {
    fn head(limit: usize, offset: usize) -> Self {
        Self {
            file: 0,
            remaining: limit,
            start: Start::Sequential {
                offset,
                first_tail: None,
            },
        }
    }

    fn next_file(&mut self, ends: &[usize], file_count: usize) -> Option<(usize, FileRows<'_>)> {
        if self.file >= file_count {
            return None;
        }
        let index = self.file;
        match &mut self.start {
            Start::Sequential { offset, first_tail } => {
                self.file += 1;
                let rows = match first_tail.take() {
                    Some(take) => FileRows::Tail(take),
                    None => FileRows::Head {
                        limit: self.remaining,
                        offset,
                    },
                };
                Some((index, rows))
            }
            Start::Positions(pending) => {
                // File ends are exclusive. Skip empty and unselected files without opening them.
                let first = *pending.first()?;
                let index = if ends[index] > first {
                    index
                } else {
                    index + ends[index..].partition_point(|&end| end <= first)
                };
                self.file = index + 1;
                let end = ends[index];
                let begin = if index == 0 { 0 } else { ends[index - 1] };
                let take = pending.partition_point(|&row| row < end);
                let (here, later) = pending.split_at(take);
                *pending = later;
                let ranges = here.iter().map(|&row| (row - begin)..(row - begin + 1));
                let selection = RowSelection::from_consecutive_ranges(ranges, end - begin);
                Some((index, FileRows::Selected(selection)))
            }
        }
    }
}

/// Reuses endpoint metadata while streaming one source in path order.
pub struct Scan<'a> {
    source: &'a DataSource,
    reference: SchemaRef,
    schema: SchemaRef,
    selection: Option<Selection>,
    first: Option<FileReader>,
    last: Option<FileReader>,
    first_rows: usize,
    ends: Vec<usize>,
}

impl<'a> Scan<'a> {
    pub fn new(source: &'a DataSource, columns: &[String]) -> Result<Self> {
        let path = match source {
            DataSource::File(path) => path,
            DataSource::Dataset(ds) => {
                &ds.files
                    .first()
                    .ok_or_else(|| Error::EmptyDataset(ds.root.clone()))?
                    .path
            }
        };
        let first = open_builder(path)?;
        let reference = first.schema().clone();
        let full = match source {
            DataSource::File(_) => reference.clone(),
            DataSource::Dataset(ds) => {
                let indices = column_indices(&reference, path)?;
                if let Some(name) = ds
                    .partition_cols
                    .iter()
                    .find(|name| indices.contains_key(name.as_str()))
                {
                    return Err(dataset_schema_error(
                        path,
                        format!("column {name:?} conflicts with a partition column"),
                    ));
                }
                full_schema(&reference, &ds.partition_cols)
            }
        };
        let selection = Selection::new(&full, reference.fields().len(), columns)?;
        let schema = selection.as_ref().map_or(full, |s| s.schema.clone());
        Ok(Self {
            source,
            reference,
            schema,
            selection,
            first_rows: file_rows(&first),
            ends: Vec::new(),
            first: Some(first),
            last: None,
        })
    }

    pub fn schema(&self) -> &SchemaRef {
        &self.schema
    }

    fn file_count(&self) -> usize {
        match self.source {
            DataSource::File(_) => 1,
            DataSource::Dataset(ds) => ds.files.len(),
        }
    }

    /// Total available from the first footer, with no extra reads.
    pub fn known_rows(&self) -> Option<usize> {
        (self.file_count() == 1).then_some(self.first_rows)
    }

    fn last_rows(&mut self, path: &Path) -> Result<usize> {
        let reader = match &mut self.last {
            Some(reader) => reader,
            None => self.last.insert(open_builder(path)?),
        };
        Ok(file_rows(reader))
    }

    /// Return an exact count, or None once more than `limit` rows are known
    /// and other files remain. Use usize::MAX for an unconditional count.
    pub fn count_until(&mut self, limit: usize) -> Result<Option<usize>> {
        let mut total = self.first_rows;
        if let DataSource::Dataset(ds) = self.source
            && let Some((last, middle)) = ds.files[1..].split_last()
        {
            if total > limit {
                return Ok(None);
            }
            total += self.last_rows(&last.path)?;
            for file in middle {
                if total > limit {
                    return Ok(None);
                }
                total += count_file(&file.path)?;
            }
        }
        Ok(Some(total))
    }

    /// Index global row offsets once, without decoding the data pages.
    pub fn index_rows(&mut self) -> Result<usize> {
        if let Some(&total) = self.ends.last() {
            return Ok(total);
        }
        let mut total = self.first_rows;
        let mut ends = vec![total];
        if let DataSource::Dataset(ds) = self.source {
            for file in &ds.files[1..] {
                total = total
                    .checked_add(count_file(&file.path)?)
                    .ok_or_else(|| dataset_schema_error(&file.path, "row count overflow".into()))?;
                ends.push(total);
            }
        }
        self.ends = ends;
        Ok(total)
    }

    /// Stream strictly increasing zero-based global row positions in file order.
    pub fn selected_batches<'s>(
        &'s mut self,
        indices: &'s [usize],
    ) -> Result<impl Iterator<Item = Result<ScanBatch<'a>>> + 's> {
        let total = self.index_rows()?;
        if indices.last().is_some_and(|&i| i >= total) || indices.windows(2).any(|p| p[0] >= p[1]) {
            return Err(Error::Arrow(
                arrow::error::ArrowError::InvalidArgumentError(
                    "row indices must be strictly increasing and within bounds".into(),
                ),
            ));
        }
        Ok(self.forward([Pass {
            file: 0,
            remaining: indices.len(),
            start: Start::Positions(indices),
        }]))
    }

    /// Stream a forward range. Dropping the iterator stops further file opens.
    pub fn batches(
        &mut self,
        limit: usize,
        offset: usize,
    ) -> impl Iterator<Item = Result<ScanBatch<'a>>> + '_ {
        self.forward([Pass::head(limit, offset)])
    }

    /// A regular read has one pass, a two-ended preview has at most two.
    /// Dropping the iterator or hitting an error must prevent further opens.
    fn forward<'s>(
        &'s mut self,
        passes: impl IntoIterator<Item = Pass<'s>> + 's,
    ) -> impl Iterator<Item = Result<ScanBatch<'a>>> + 's {
        let mut passes = passes.into_iter().filter(|pass| pass.remaining > 0);
        let mut active = passes.next();
        let mut current = None;
        std::iter::from_fn(move || {
            loop {
                let pass = active.as_mut()?;
                if pass.remaining == 0 {
                    active = passes.next();
                    current = None;
                    continue;
                }
                if let Some(batch) = current.as_mut().and_then(Iterator::next) {
                    let batch: Result<ScanBatch<'a>> = batch;
                    match &batch {
                        Ok(item) => pass.remaining -= item.batch.num_rows(),
                        Err(_) => active = None,
                    }
                    return Some(batch);
                }
                drop(current.take());
                let (index, range) = pass.next_file(&self.ends, self.file_count())?;
                match self.file_batches(index, range) {
                    Ok(reader) => current = reader,
                    Err(error) => {
                        active = None;
                        return Some(Err(error));
                    }
                }
            }
        })
    }

    pub fn head(&mut self, n: usize, offset: usize) -> Result<Batch> {
        let batches = self
            .batches(n, offset)
            .map(|b| b.map(|b| b.batch))
            .collect::<Result<_>>()?;
        Ok(Batch {
            schema: self.schema.clone(),
            batches,
        })
    }

    /// Locate the suffix using footers only. Decode once, in forward order, so
    /// the caller can write each batch immediately. The prefix must not overlap.
    pub fn end_batches(
        &mut self,
        head: usize,
        tail: usize,
    ) -> Result<(usize, impl Iterator<Item = Result<ScanBatch<'a>>> + '_)> {
        let mut first = self.file_count();
        let mut len = 0;
        let mut first_take = 0;
        while first > 0 && len < tail {
            first -= 1;
            let rows = match self.source {
                DataSource::Dataset(ds) if first > 0 => {
                    let path = &ds.files[first].path;
                    if first + 1 == ds.files.len() {
                        self.last_rows(path)?
                    } else {
                        count_file(path)?
                    }
                }
                _ => self.first_rows,
            };
            // Only this many rows belong to the first suffix file. All
            // subsequent files are read from their beginning.
            first_take = rows.min(tail - len);
            len += first_take;
        }
        let suffix = Pass {
            file: first,
            remaining: len,
            start: Start::Sequential {
                offset: 0,
                first_tail: Some(first_take),
            },
        };
        Ok((len, self.forward([Pass::head(head, 0), suffix])))
    }

    pub fn tail(&mut self, n: usize) -> Result<Batch> {
        let schema = self.schema.clone();
        let (_, stream) = self.end_batches(0, n)?;
        let batches = stream.map(|b| b.map(|b| b.batch)).collect::<Result<_>>()?;
        Ok(Batch { schema, batches })
    }

    fn take_reader(&mut self, index: usize, path: &Path) -> Result<FileReader> {
        let cached = if index == 0 {
            self.first.take()
        } else if index + 1 == self.file_count() {
            self.last.take()
        } else {
            None
        };
        cached.map_or_else(|| open_builder(path), Ok)
    }

    fn file_batches(
        &mut self,
        index: usize,
        mut range: FileRows<'_>,
    ) -> Result<Option<impl Iterator<Item = Result<ScanBatch<'a>>> + use<'a>>> {
        let (path, partitions) = match self.source {
            DataSource::File(path) => (path, None),
            DataSource::Dataset(ds) => {
                let file = &ds.files[index];
                (&file.path, Some(&file.partition_values))
            }
        };
        let builder = self.take_reader(index, path)?;
        let rows = file_rows(&builder);
        if let FileRows::Head { offset, .. } = &mut range
            && **offset > 0
            && **offset >= rows
        {
            **offset -= rows;
            return Ok(None);
        }
        let order = if index == 0 {
            None
        } else {
            column_order(&self.reference, builder.schema(), path)?
        };
        if rows == 0 {
            return Ok(None);
        }
        let (builder, projection) = match &self.selection {
            Some(selection) => {
                let (builder, projection) = selection.prepare(builder, order.as_deref());
                (builder, Some(projection))
            }
            None => {
                let projection = partitions.map(|_| {
                    FileProjection::all(
                        self.schema.clone(),
                        self.reference.fields().len(),
                        order.as_deref(),
                    )
                });
                (builder, projection)
            }
        };
        let reader = match range {
            FileRows::Head { limit, offset } => {
                head_file(builder, limit.min(rows - *offset), std::mem::take(offset))
            }
            FileRows::Tail(limit) => tail_file(builder, limit.min(rows)),
            FileRows::Selected(selection) => builder
                .with_batch_size(super::BATCH_SIZE)
                .with_row_selection(selection)
                .build(),
        }
        .map_err(|err| parquet_error(path, err))?;
        let values = partitions.map_or(&[][..], Vec::as_slice);
        Ok(Some(reader.map(move |batch| {
            let batch = batch.map_err(|err| parquet_error(path, err.into()))?;
            let batch = match &projection {
                Some(projection) => projection.apply(&batch, values)?,
                None => batch,
            };
            Ok(ScanBatch { path, batch })
        })))
    }
}
