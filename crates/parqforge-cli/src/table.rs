use std::{collections::HashMap, io::Write};

use anyhow::Result;
use arrow::{
    array::Array,
    datatypes::Schema,
    record_batch::RecordBatch,
    util::display::{ArrayFormatter, FormatOptions},
};
use comfy_table::{Cell, ContentArrangement, LineStyle, Table, presets::ASCII_FULL_CONDENSED};

use unicode_width::UnicodeWidthStr;

use crate::format::cell;

const PAGE_ROWS: usize = 256;

pub(crate) fn styled_table(arrangement: ContentArrangement) -> Table {
    let mut table = Table::new();
    table
        .load_style(ASCII_FULL_CONDENSED.header_separator(LineStyle::new('+', '-', '+', '+')))
        .set_content_arrangement(arrangement);
    table
}

pub(crate) enum Layout<'a> {
    Sample { indices: &'a [usize], total: usize },
    Head { offset: usize },
    Tail { total: Option<usize>, len: usize },
    Ends { total: Option<usize>, split: usize },
    All,
}

impl Layout<'_> {
    fn label(&self, index: usize) -> String {
        let (total, remaining) = match *self {
            Self::Sample { indices, .. } => return (indices[index] + 1).to_string(),
            Self::Head { offset } => return (offset + index + 1).to_string(),
            Self::Tail { total, len } => (total, len - index),
            Self::Ends { total, split } if index >= split => (total, split - (index - split)),
            Self::Ends { .. } | Self::All => return (index + 1).to_string(),
        };
        match total {
            Some(end) => (end - remaining + 1).to_string(),
            None => format!("-{remaining}"),
        }
    }
}

pub(crate) fn write(
    out: &mut dyn Write,
    schema: &Schema,
    batches: impl Iterator<Item = Result<RecordBatch>>,
    width: usize,
    layout: Layout<'_>,
    stdout: bool,
) -> Result<()> {
    let terminal = terminal_size::terminal_size()
        .map(|(w, _)| w.0 as usize)
        .filter(|&w| w > 0)
        .unwrap_or(120);
    let mut headers = schema
        .fields()
        .iter()
        .map(|field| cell(field.name(), width))
        .collect::<Result<Vec<_>, _>>()?;
    // Keep clipped headings distinguishable, even with a shared long prefix.
    let mut frequency = HashMap::new();
    for name in &headers {
        *frequency.entry(name.clone()).or_insert(0) += 1;
    }
    for (index, name) in headers.iter_mut().enumerate() {
        if frequency[name] > 1 || name == "#" || name.is_empty() {
            let suffix = format!("#{}", index + 1);
            *name = if width <= suffix.len() {
                cell(index + 1, width)?
            } else {
                format!("{}{suffix}", cell(&*name, width - suffix.len())?)
            };
        }
    }
    let options = FormatOptions::default().with_null("null");
    let quoted = options.clone().with_quoted_strings(true);
    let mut page = Vec::new();
    let mut count = 0;
    for batch in batches {
        let batch = batch?;
        let fields = batch
            .columns()
            .iter()
            .map(|array| {
                ArrayFormatter::try_new(
                    array,
                    if array.data_type().is_nested() {
                        &quoted
                    } else {
                        &options
                    },
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        for i in 0..batch.num_rows() {
            if stdout && matches!(layout, Layout::Ends { split, .. } if count == split) {
                page.push(vec!["…".into(); headers.len() + 1]);
            }
            let mut row = Vec::with_capacity(fields.len() + 1);
            row.push(layout.label(count));
            for (field, array) in fields.iter().zip(batch.columns()) {
                let value = cell(field.value(i), width)?;
                if (value.is_empty() || value == "null")
                    && array.is_valid(i)
                    && array.data_type().is_string()
                {
                    row.push(cell(format_args!("{value:?}"), width)?);
                } else {
                    row.push(value);
                }
            }
            page.push(row);
            count += 1;
            if page.len() >= PAGE_ROWS {
                write_page(out, &headers, &page, terminal)?;
                out.flush()?;
                page.clear();
            }
        }
    }
    if !page.is_empty() || count == 0 {
        write_page(out, &headers, &page, terminal)?;
    }
    if stdout {
        let cols = headers.len();
        let unit = |n| if n == 1 { "row" } else { "rows" };
        let column = if cols == 1 { "column" } else { "columns" };
        let rows = match layout {
            Layout::Sample { total, .. } => format!("{count} {} sampled from {total}", unit(count)),
            Layout::Ends {
                total: Some(total), ..
            } => format!("{count} of {total} {} shown", unit(total)),
            Layout::Ends { total: None, .. } => format!("{count} {} shown", unit(count)),
            Layout::All => format!("{count} {}", unit(count)),
            _ => return Ok(()),
        };
        writeln!(out, "[{rows} x {cols} {column}]")?;
    }
    Ok(())
}

// Pack columns into terminal-width blocks, repeating the row label in each.
fn write_page(
    out: &mut dyn Write,
    headers: &[String],
    rows: &[Vec<String>],
    terminal: usize,
) -> Result<()> {
    if headers.is_empty() {
        writeln!(out, "(no columns)")?;
        return Ok(());
    }
    let mut widths: Vec<_> = headers.iter().map(|h| h.width()).collect();
    let mut label_width = 1;
    for row in rows {
        label_width = label_width.max(row[0].width());
        for (width, value) in widths.iter_mut().zip(&row[1..]) {
            *width = (*width).max(value.width());
        }
    }
    let mut start = 0;
    while start < headers.len() {
        let mut used = label_width + 4;
        let mut end = start;
        while end < headers.len() {
            let cost = widths[end] + 3;
            if end > start && used + cost > terminal {
                break;
            }
            used += cost;
            end += 1;
        }
        let mut table = styled_table(ContentArrangement::Disabled);
        table.set_header(
            std::iter::once(Cell::new("#")).chain(headers[start..end].iter().map(Cell::new)),
        );
        for row in rows {
            table.add_row(std::iter::once(&row[0]).chain(&row[start + 1..=end]));
        }
        if start > 0 {
            writeln!(out)?;
        }
        writeln!(out, "{table}")?;
        start = end;
    }
    Ok(())
}
