//! Resolve the requested rows once, then share discovery, projection and output.
use anyhow::Result;
use arrow::datatypes::Schema;
use parqforge_core as core;

use crate::{
    args::{self, PreviewOptions},
    encode::RowFormat,
    table::Layout,
};

enum Request {
    Head { number: usize, offset: usize },
    Tail { number: usize, no_count: bool },
    Ends { number: usize, no_count: bool },
    Sample(usize),
    All,
}

pub(crate) fn cat(
    options: PreviewOptions,
    number: Option<usize>,
    all: bool,
    no_count: bool,
    sample: Option<usize>,
) -> Result<()> {
    let full = all || (options.destination().is_some() && number.is_none() && sample.is_none());
    if full && options.fast {
        args::usage(
            "cat",
            "--fast requires -n N when saving a two-ended preview",
        );
    }
    if full && no_count {
        args::usage(
            "cat",
            "--no-count requires a two-ended preview (use -n N with -o FILE)",
        );
    }
    let format = options.row_format("cat")?;
    let request = if full {
        Request::All
    } else if let Some(amount) = sample {
        Request::Sample(amount)
    } else {
        let number = number.unwrap_or(if format == RowFormat::Table { 5 } else { 20 });
        Request::Ends { number, no_count }
    };
    execute(options, format, request)
}

pub(crate) fn head(options: PreviewOptions, number: usize, offset: usize) -> Result<()> {
    let format = options.row_format("head")?;
    execute(options, format, Request::Head { number, offset })
}

pub(crate) fn tail(options: PreviewOptions, number: usize, no_count: bool) -> Result<()> {
    let format = options.row_format("tail")?;
    execute(options, format, Request::Tail { number, no_count })
}

fn execute(options: PreviewOptions, format: RowFormat, request: Request) -> Result<()> {
    let path = &options.path;
    let (source, known) = match (options.fast, &request) {
        (true, Request::Head { number, offset }) => {
            core::open_preview(path, offset.saturating_add(*number), 0)?
        }
        (true, Request::Tail { number, .. }) => core::open_preview(path, 0, *number)?,
        (true, Request::Ends { number, .. }) => core::open_preview(path, *number, *number)?,
        _ => (core::open(path)?, None),
    };
    if let core::DataSource::Dataset(ds) = &source
        && let Some(first) = ds.files.first()
    {
        core::validate_partition_keys(&ds.partition_cols, &first.path)?;
    }
    let mut scan = core::Scan::new(&source, options.columns())?;
    let schema = scan.schema().clone();
    let output = Rows {
        options: &options,
        format,
        schema: &schema,
    };
    match request {
        Request::Head { number, offset } => {
            return output.write(scan.batches(number, offset), Layout::Head { offset });
        }
        Request::Tail { number, no_count } => {
            let total = if options.fast {
                known
            } else if no_count || format != RowFormat::Table {
                scan.known_rows()
            } else {
                scan.count_until(usize::MAX)?
            };
            let (len, batches) = scan.end_batches(0, number)?;
            let total = total.or_else(|| (len < number).then_some(len));
            return output.write(batches, Layout::Tail { total, len });
        }
        Request::Sample(amount) => {
            let total = scan.index_rows()?;
            if amount < total {
                // Sample global positions, then read them in file order.
                let mut indices =
                    rand::seq::index::sample(&mut rand::rng(), total, amount).into_vec();
                indices.sort_unstable();
                return output.write(
                    scan.selected_batches(&indices)?,
                    Layout::Sample {
                        indices: &indices,
                        total,
                    },
                );
            }
        }
        Request::Ends { number, no_count } => {
            let both = number.saturating_mul(2);
            let total = if options.fast {
                known
            } else {
                scan.count_until(if no_count { both } else { usize::MAX })?
            };
            if total.is_none_or(|rows| rows > both) {
                let (_, batches) = scan.end_batches(number, number)?;
                return output.write(
                    batches,
                    Layout::Ends {
                        total,
                        split: number,
                    },
                );
            }
        }
        Request::All => {}
    }
    // Overlapping ends and oversized samples both reduce to one ordered pass.
    output.write(scan.batches(usize::MAX, 0), Layout::All)
}

struct Rows<'a> {
    options: &'a PreviewOptions,
    format: RowFormat,
    schema: &'a Schema,
}

impl Rows<'_> {
    fn write<'a>(
        &self,
        batches: impl Iterator<Item = core::Result<core::ScanBatch<'a>>>,
        layout: Layout<'_>,
    ) -> Result<()> {
        let Self {
            options,
            format,
            schema,
        } = *self;
        let path = options.destination();
        crate::output::write(path, options.force, |out| {
            core::validate_fields(schema.fields(), &options.path)?;
            let rows = if let Some(encoding) = format.structured() {
                encoding.write(out, schema, batches.map(|b| Ok(b?)))?
            } else {
                let mut rows = 0;
                let counted = batches.map(|item| {
                    let batch = item?.batch;
                    rows += batch.num_rows();
                    Ok(batch)
                });
                crate::table::write(
                    out,
                    schema,
                    counted,
                    options.max_colwidth.get(),
                    layout,
                    path.is_none(),
                )?;
                rows
            };
            Ok(crate::output::Summary::Data {
                rows,
                columns: schema.fields().len(),
            })
        })
    }
}
