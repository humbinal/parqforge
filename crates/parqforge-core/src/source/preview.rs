//! Sorted, two-ended discovery for explicitly partial previews only.
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};

use super::{DataSource, dataset, entries, entry_path, partitioned_file, source_metadata};
use crate::{Error, Result, reader::count_file};

struct Frontier(VecDeque<(PathBuf, bool)>);

impl Frontier {
    // Replace a directory in place by its sorted children. Both ends consume
    // the same frontier, so they can never return a file twice.
    fn next(&mut self, back: bool) -> Result<Option<PathBuf>> {
        while let Some((path, is_dir)) = if back {
            self.0.pop_back()
        } else {
            self.0.pop_front()
        } {
            if !is_dir {
                return Ok(Some(path));
            }
            let mut children = Vec::new();
            for entry in entries(&path)? {
                if let Some(child) = entry_path(&path, entry)? {
                    children.push(child);
                }
            }
            children.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            if back {
                self.0.extend(children);
            } else {
                for child in children.into_iter().rev() {
                    self.0.push_front(child);
                }
            }
        }
        Ok(None)
    }
}

/// Discover enough files for a prefix and/or suffix, always keeping the first
/// file as the schema reference. The total is exact only on exhaustion.
/// The returned source can omit middle files and must not be used for export.
pub fn open_preview(path: &Path, head: usize, tail: usize) -> Result<(DataSource, Option<usize>)> {
    let info = source_metadata(path)?;
    if info.is_file() {
        return Ok((DataSource::File(path.to_owned()), Some(count_file(path)?)));
    }
    if !info.is_dir() {
        return Err(Error::NotFound(path.to_owned()));
    }
    let mut cursor = Frontier(VecDeque::from([(path.to_owned(), true)]));
    let mut prefix = Vec::new();
    let mut suffix = Vec::new();
    let mut rows = 0usize;
    while prefix.is_empty() || rows < head {
        let Some(file) = cursor.next(false)? else {
            break;
        };
        rows = rows.saturating_add(count_file(&file)?);
        prefix.push(partitioned_file(path, file));
    }
    if prefix.is_empty() {
        return Err(Error::EmptyDataset(path.to_owned()));
    }

    let mut from_end = 0usize;
    // If both ends fit exactly, look for one more row before inserting a gap.
    while from_end < tail || (head > 0 && tail > 0 && rows <= head.saturating_add(tail)) {
        let Some(file) = cursor.next(true)? else {
            break;
        };
        let len = count_file(&file)?;
        from_end = from_end.saturating_add(len);
        rows = rows.saturating_add(len);
        suffix.push(partitioned_file(path, file));
    }
    prefix.extend(suffix.into_iter().rev());
    let total = cursor.0.is_empty().then_some(rows);
    Ok((DataSource::Dataset(dataset(path, prefix)?), total))
}
