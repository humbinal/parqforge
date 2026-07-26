//! ParqForge CLI: a compact Parquet toolkit for files and partitioned datasets.
//!
//! Designed for quick terminal output, piping, and redirection.
//!
//! Commands: inspect, tree, head, tail, cat, and completions.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use clap::{CommandFactory, Parser, Subcommand, ValueEnum, ValueHint};
use clap_complete::{generate, shells::Shell};
use comfy_table::{
    Cell, ContentArrangement, Table,
    TableComponent::{HeaderLines, MiddleHeaderIntersections},
    presets::ASCII_FULL_CONDENSED,
};
use parqforge_core as core;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Parser)]
#[command(
    name = "pqx",
    version,
    about = "ParqForge Parquet toolkit for files and datasets"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, Default, ValueEnum)]
enum InspectFormat {
    #[default]
    Text,
    Json,
}

#[derive(Subcommand)]
enum Command {
    /// Inspect schema and dataset metadata
    Inspect {
        #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath, help = "Parquet file or dataset")]
        path: PathBuf,
        #[arg(
            long,
            value_enum,
            default_value_t = InspectFormat::Text,
            help = "Output format"
        )]
        format: InspectFormat,
    },
    /// Show Parquet files as a directory tree
    Tree {
        #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath, help = "Parquet file or dataset")]
        path: PathBuf,
    },
    /// Preview the first N rows
    Head {
        #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath, help = "Parquet file or dataset")]
        path: PathBuf,
        #[arg(
            short = 'n',
            long = "number",
            default_value_t = 10,
            help = "Number of rows"
        )]
        number: usize,
        #[arg(
            long = "max-colwidth",
            default_value_t = 50,
            help = "Maximum column width"
        )]
        max_colwidth: usize,
    },
    /// Preview the last N rows
    Tail {
        #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath, help = "Parquet file or dataset")]
        path: PathBuf,
        #[arg(
            short = 'n',
            long = "number",
            default_value_t = 10,
            help = "Number of rows"
        )]
        number: usize,
        #[arg(
            long = "max-colwidth",
            default_value_t = 50,
            help = "Maximum column width"
        )]
        max_colwidth: usize,
    },
    /// Preview the first and last rows
    Cat {
        #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath, help = "Parquet file or dataset")]
        path: PathBuf,
        #[arg(
            short = 'n',
            long = "number",
            default_value_t = 20,
            help = "Rows from each end"
        )]
        number: usize,
        /// Print all rows without truncation
        #[arg(long, help = "Print all rows")]
        all: bool,
        #[arg(
            long = "max-colwidth",
            default_value_t = 50,
            help = "Maximum column width"
        )]
        max_colwidth: usize,
    },
    /// Generate shell completions
    Completions {
        /// Shell to generate completions for
        #[arg(value_enum)]
        shell: Shell,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Completions { shell } => {
            let mut command = Cli::command();
            generate(shell, &mut command, "pqx", &mut std::io::stdout());
            Ok(())
        }
        Command::Inspect { path, format } => cmd_inspect(&path, format),
        Command::Tree { path } => cmd_tree(&path),
        Command::Head {
            path,
            number,
            max_colwidth,
        } => cmd_slice(&path, number, false, max_colwidth),
        Command::Tail {
            path,
            number,
            max_colwidth,
        } => cmd_slice(&path, number, true, max_colwidth),
        Command::Cat {
            path,
            number,
            all,
            max_colwidth,
        } => cmd_cat(&path, number, all, max_colwidth),
    }
}

// ---------- 数据展示（pandas 风格折行 + 省略）----------

fn display_width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// 按显示宽度截断字符串，超出以 `…` 结尾（CJK 按双宽计算）。
fn truncate_display(s: &str, max: usize) -> String {
    if display_width(s) <= max {
        return s.to_string();
    }
    let budget = max.saturating_sub(1).max(1);
    let mut out = String::new();
    let mut w = 0;
    for ch in s.chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if w + cw > budget {
            break;
        }
        out.push(ch);
        w += cw;
    }
    out.push('…');
    out
}

fn term_width() -> usize {
    terminal_size::terminal_size()
        .map(|(w, _)| w.0 as usize)
        .filter(|w| *w > 0)
        .unwrap_or(120)
}

/// 统一的 ASCII 表格样式：表头独立分隔，数据区无横线。
fn styled_table(arrangement: ContentArrangement) -> Table {
    let mut table = Table::new();
    table
        .load_preset(ASCII_FULL_CONDENSED)
        .set_style(HeaderLines, '-')
        .set_style(MiddleHeaderIntersections, '+')
        .set_content_arrangement(arrangement);
    table
}

/// 表格输出：单元格省略；列超宽时折成多块，每块带行号列。
///
/// `index_labels[i]` 与 `rows[i]` 一一对应（行号 / `…`）。
fn print_wrapped(
    headers: &[String],
    index_labels: &[String],
    rows: &[Vec<String>],
    max_colwidth: usize,
) {
    let ncol = headers.len();
    if ncol == 0 {
        println!("(no columns)");
        return;
    }

    // 省略化表头与单元格。
    let htr: Vec<String> = headers
        .iter()
        .map(|h| truncate_display(h, max_colwidth))
        .collect();
    let rtr: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            r.iter()
                .map(|c| truncate_display(c, max_colwidth))
                .collect()
        })
        .collect();

    // 每列显示宽度 = 表头与各单元格的最大显示宽度。
    let mut colw = vec![0usize; ncol];
    for (j, w) in colw.iter_mut().enumerate() {
        *w = display_width(&htr[j]);
        for r in &rtr {
            if let Some(c) = r.get(j) {
                *w = (*w).max(display_width(c));
            }
        }
    }

    let idx_header = "#".to_string();
    let idxw = index_labels
        .iter()
        .map(|s| display_width(s))
        .chain(std::iter::once(display_width(&idx_header)))
        .max()
        .unwrap_or(1);

    // 每列的边框与内边距约占 3 个字符，左侧边框另占 1 个字符。
    const OVER: usize = 3;
    let tw = term_width();
    let idx_cost = idxw + OVER;

    // 贪心打包列到多个块，每块保证至少一列。
    let mut j = 0;
    while j < ncol {
        let mut block = Vec::new();
        let mut used = idx_cost + 1;
        while j < ncol {
            let cost = colw[j] + OVER;
            if !block.is_empty() && used + cost > tw {
                break;
            }
            block.push(j);
            used += cost;
            j += 1;
        }

        let mut table = styled_table(ContentArrangement::Disabled);
        let mut header_cells = vec![Cell::new(&idx_header)];
        header_cells.extend(block.iter().map(|&c| Cell::new(&htr[c])));
        table.set_header(header_cells);
        for (i, r) in rtr.iter().enumerate() {
            let mut row = vec![index_labels[i].clone()];
            row.extend(block.iter().map(|&c| r.get(c).cloned().unwrap_or_default()));
            table.add_row(row);
        }
        println!("{table}");
        if j < ncol {
            println!();
        }
    }
}

// ---------- 子命令 ----------

fn cmd_slice(path: &PathBuf, n: usize, tail: bool, max_colwidth: usize) -> Result<()> {
    let src = core::open(path)?;
    let batch = if tail {
        core::read_tail(&src, n)?
    } else {
        core::read_head(&src, n)?
    };
    let rows = core::batches_to_rows(&batch.batches)?;

    // Row numbers are 1-based; tail uses the rows' positions in the full input.
    let index_labels: Vec<String> = if tail {
        let total = core::row_count(&src)?;
        let start = total.saturating_sub(rows.len());
        (0..rows.len())
            .map(|i| (start + i + 1).to_string())
            .collect()
    } else {
        (0..rows.len()).map(|i| (i + 1).to_string()).collect()
    };

    print_wrapped(&batch.column_names(), &index_labels, &rows, max_colwidth);
    Ok(())
}

fn cmd_cat(path: &PathBuf, n: usize, all: bool, max_colwidth: usize) -> Result<()> {
    let src = core::open(path)?;
    let total = core::row_count(&src)?;

    let names;
    let mut index_labels: Vec<String> = Vec::new();
    let mut rows: Vec<Vec<String>>;

    if all || total <= n * 2 {
        let batch = core::read_head(&src, total.max(1))?;
        names = batch.column_names();
        rows = core::batches_to_rows(&batch.batches)?;
        index_labels.extend((0..rows.len()).map(|i| (i + 1).to_string()));
    } else {
        let head = core::read_head(&src, n)?;
        let tail = core::read_tail(&src, n)?;
        names = head.column_names();
        rows = core::batches_to_rows(&head.batches)?;
        index_labels.extend((0..rows.len()).map(|i| (i + 1).to_string()));

        // 省略行。
        rows.push(vec!["…".to_string(); names.len()]);
        index_labels.push("…".to_string());

        let tail_rows = core::batches_to_rows(&tail.batches)?;
        let start = total.saturating_sub(tail_rows.len());
        index_labels.extend((0..tail_rows.len()).map(|i| (start + i + 1).to_string()));
        rows.extend(tail_rows);
    }

    print_wrapped(&names, &index_labels, &rows, max_colwidth);
    println!("[{} rows x {} columns]", total, names.len());
    Ok(())
}

fn inspect_json(info: &core::SchemaInfo) -> serde_json::Value {
    let columns: Vec<_> = info
        .columns
        .iter()
        .map(|column| {
            serde_json::json!({
                "name": column.name,
                "type": column.arrow_type,
                "nullable": column.nullable,
                "kind": if column.is_partition { "partition" } else { "data" },
                "compression": column.compression,
                "encodings": column.encodings,
            })
        })
        .collect();

    serde_json::json!({
        "columns": columns,
        "rows": info.num_rows,
        "row_groups": info.num_row_groups,
        "files": info.num_files,
        "partition_columns": info.partition_cols,
    })
}

fn cmd_inspect(path: &PathBuf, format: InspectFormat) -> Result<()> {
    let src = core::open(path)?;
    let info = core::schema_info(&src)?;

    if matches!(format, InspectFormat::Json) {
        println!("{}", serde_json::to_string_pretty(&inspect_json(&info))?);
        return Ok(());
    }

    let mut t = styled_table(ContentArrangement::Dynamic);
    t.set_header(
        [
            "column",
            "type",
            "nullable",
            "kind",
            "compression",
            "encodings",
        ]
        .map(Cell::new),
    );
    for c in &info.columns {
        t.add_row(vec![
            c.name.clone(),
            c.arrow_type.clone(),
            c.nullable.to_string(),
            if c.is_partition { "partition" } else { "data" }.to_string(),
            c.compression.clone().unwrap_or_default(),
            c.encodings.clone().unwrap_or_default(),
        ]);
    }
    println!("{t}");
    println!(
        "rows: {}  row_groups: {}  files: {}  partitions: [{}]",
        info.num_rows,
        info.num_row_groups,
        info.num_files,
        info.partition_cols.join(", ")
    );
    Ok(())
}

#[derive(Default)]
struct TreeDir {
    dirs: BTreeMap<String, TreeDir>,
    files: Vec<TreeFile>,
}

struct TreeFile {
    name: String,
    size: u64,
    created: Option<SystemTime>,
}

fn cmd_tree(path: &PathBuf) -> Result<()> {
    match core::open(path)? {
        core::DataSource::File(file) => {
            let entry = tree_file(&file)?;
            println!("{}  {}", file.display(), format_tree_file(&entry));
        }
        core::DataSource::Dataset(dataset) => {
            let mut root = TreeDir::default();
            for file in &dataset.files {
                let relative = file
                    .path
                    .strip_prefix(&dataset.root)
                    .unwrap_or(file.path.as_path());
                let entry = tree_file(&file.path)?;
                add_tree_file(&mut root, relative, entry);
            }

            println!("{}/", dataset.root.display());
            render_tree_dir(&root, "");
            println!("{} files", dataset.files.len());
        }
    }
    Ok(())
}

fn tree_file(path: &Path) -> Result<TreeFile> {
    let metadata =
        fs::metadata(path).with_context(|| format!("read metadata for {}", path.display()))?;
    Ok(TreeFile {
        name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string()),
        size: metadata.len(),
        created: metadata.created().ok(),
    })
}

fn add_tree_file(mut root: &mut TreeDir, relative: &Path, file: TreeFile) {
    let mut components = relative
        .components()
        .filter_map(|component| match component {
            std::path::Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        });
    let Some(mut name) = components.next() else {
        return;
    };

    for next in components {
        let dir = root.dirs.entry(name).or_default();
        root = dir;
        name = next;
    }
    root.files.push(file);
}

fn render_tree_dir(dir: &TreeDir, prefix: &str) {
    let total = dir.dirs.len() + dir.files.len();
    let mut index = 0;

    for (name, child) in &dir.dirs {
        index += 1;
        let last = index == total;
        println!("{}{} {}/", prefix, if last { "└──" } else { "├──" }, name);
        let child_prefix = format!("{}{}", prefix, if last { "    " } else { "│   " });
        render_tree_dir(child, &child_prefix);
    }

    let mut files: Vec<&TreeFile> = dir.files.iter().collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    for file in files {
        index += 1;
        println!(
            "{}{} {}  {}",
            prefix,
            if index == total {
                "└──"
            } else {
                "├──"
            },
            file.name,
            format_tree_file(file)
        );
    }
}

fn format_tree_file(file: &TreeFile) -> String {
    let created = file
        .created
        .map(|time| {
            DateTime::<Local>::from(time)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "unknown time".to_string());
    format!("{}  {}", format_bytes(file.size), created)
}

fn format_bytes(size: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = size as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", size, UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspect_json_maps_schema_metadata() {
        let info = core::SchemaInfo {
            columns: vec![
                core::ColumnInfo {
                    name: "id".to_string(),
                    arrow_type: "Int64".to_string(),
                    nullable: false,
                    is_partition: false,
                    compression: Some("ZSTD".to_string()),
                    encodings: Some("PLAIN".to_string()),
                },
                core::ColumnInfo {
                    name: "region".to_string(),
                    arrow_type: "Utf8".to_string(),
                    nullable: true,
                    is_partition: true,
                    compression: None,
                    encodings: None,
                },
            ],
            num_rows: 42,
            num_row_groups: 2,
            num_files: 3,
            partition_cols: vec!["region".to_string()],
        };

        assert_eq!(
            inspect_json(&info),
            serde_json::json!({
                "columns": [
                    {
                        "name": "id",
                        "type": "Int64",
                        "nullable": false,
                        "kind": "data",
                        "compression": "ZSTD",
                        "encodings": "PLAIN",
                    },
                    {
                        "name": "region",
                        "type": "Utf8",
                        "nullable": true,
                        "kind": "partition",
                        "compression": null,
                        "encodings": null,
                    },
                ],
                "rows": 42,
                "row_groups": 2,
                "files": 3,
                "partition_columns": ["region"],
            })
        );
    }
}
