//! Command grammar and option validation shared by execution and shell completion.
use crate::encode::RowFormat;
use anyhow::{Result, ensure};
use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum, ValueHint};
use clap_complete::shells::Shell;
use std::{
    num::NonZeroUsize,
    path::{Path, PathBuf},
};

#[derive(Parser)]
#[command(
    name = "pqx",
    version,
    about = "ParqForge Parquet toolkit for files and datasets"
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Clone, Copy, Default, ValueEnum)]
pub(crate) enum InspectFormat {
    #[default]
    #[value(alias = "table")]
    Text,
    Json,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Inspect fields and metadata. Storage details describe the first row group
    Inspect {
        #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath, help = "Parquet file or dataset")]
        path: PathBuf,
        #[arg(
            long,
            value_enum,
            default_value_t = InspectFormat::Text,
            help = "Output format (table is an alias for text)"
        )]
        format: InspectFormat,
        #[arg(long, help = "Show fields without row counts or storage details")]
        schema_only: bool,
    },
    /// Check metadata, Arrow schemas, logical types and partition layout without reading data pages
    Check {
        #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath, help = "Parquet file or dataset")]
        path: PathBuf,
        #[arg(
            long,
            default_value_t = 20,
            help = "Limit metadata issue details (0 for summary only). Layout conflicts always stop discovery"
        )]
        max_issues: usize,
    },
    /// List .parquet paths without checking schemas or partition layout
    Tree {
        #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath, help = "Parquet file or dataset")]
        path: PathBuf,
    },
    /// Preview the first N rows
    Head {
        #[arg(
            short = 'n',
            long = "number",
            default_value_t = 10,
            help = "Number of rows"
        )]
        number: usize,
        #[arg(
            long,
            default_value_t = 0,
            help = "Rows to skip from the start, in file path order for a directory"
        )]
        offset: usize,
        #[command(flatten)]
        options: PreviewOptions,
    },
    /// Preview the last N rows
    Tail {
        #[arg(
            short = 'n',
            long = "number",
            default_value_t = 10,
            help = "Number of rows"
        )]
        number: usize,
        #[arg(
            long,
            help = "Skip counts for table row labels (structured tails already skip counts)"
        )]
        no_count: bool,
        #[command(flatten)]
        options: PreviewOptions,
    },
    /// Preview both ends on stdout (including redirects). Save all rows with -o FILE
    #[command(
        after_help = "Use --all for a full stdout stream. With -o FILE, use -n for both ends or --sample for random rows. --fast requires -n when saving."
    )]
    Cat {
        #[arg(
            short = 'n',
            long = "number",
            help = "Rows from each end (default: 5 for table, 20 for CSV/JSON/JSONL)"
        )]
        number: Option<usize>,
        #[arg(
            long,
            conflicts_with_all = ["number", "sample", "fast", "no_count"],
            help = "Stream every row to stdout (already the default for -o FILE)"
        )]
        all: bool,
        #[arg(
            long,
            value_name = "N",
            conflicts_with_all = ["number", "no_count", "fast"],
            help = "Sample up to N distinct rows uniformly across the dataset, in source order"
        )]
        sample: Option<NonZeroUsize>,
        #[arg(
            long,
            help = "Skip counts for two-ended previews. Unknown tail labels count back from -1"
        )]
        no_count: bool,
        #[command(flatten)]
        options: PreviewOptions,
    },
    /// Generate shell completions
    Completions {
        /// Shell to generate completions for
        #[arg(value_enum)]
        shell: Shell,
        #[arg(short = 'o', long, value_name = "DIR", value_hint = ValueHint::DirPath,
              help = "Write the shell's completion file in DIR (- for stdout)")]
        output_dir: Option<PathBuf>,
        #[arg(
            long,
            requires = "output_dir",
            help = "Replace an existing completion file"
        )]
        force: bool,
    },
}

/// Keep semantic argument errors on the same exit code and usage path as clap.
pub(crate) fn usage(cmd: &str, error: impl std::fmt::Display) -> ! {
    let mut root = Cli::command();
    root.build();
    root.find_subcommand_mut(cmd)
        .expect("known command")
        .error(clap::error::ErrorKind::ArgumentConflict, error.to_string())
        .exit()
}

#[derive(Args)]
pub(crate) struct PreviewOptions {
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath, help = "Parquet file or dataset")]
    pub path: PathBuf,
    #[arg(
        long,
        help = "Discover only preview paths. Skip full counts and validation of unvisited partitions"
    )]
    pub fast: bool,
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "LIST",
        value_parser = parse_column,
        help = "Comma-separated top-level or partition columns in output order (e.g. id,region)"
    )]
    columns: Vec<String>,
    #[arg(
        long = "column",
        value_name = "NAME",
        conflicts_with = "columns",
        help = "Select one exact name, including commas or spaces. Repeat for multiple columns"
    )]
    literal: Vec<String>,
    #[arg(
        long,
        value_enum,
        help = "Infer from FILE or use table on stdout (text is an alias for table)"
    )]
    format: Option<RowFormat>,
    #[arg(short = 'o', long, value_name = "FILE", value_hint = ValueHint::FilePath,
          help = "Save to .csv, .json, .jsonl, .ndjson or .txt (- for stdout)")]
    output: Option<PathBuf>,
    #[arg(
        long,
        requires = "output",
        help = "Replace an existing output file after successful export"
    )]
    pub force: bool,
    #[arg(
        long,
        default_value = "30",
        help = "Maximum column width in table output only"
    )]
    pub max_colwidth: NonZeroUsize,
}

fn parse_column(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("empty column name. Use --column for exact names".into());
    }
    Ok(name.to_owned())
}

impl PreviewOptions {
    pub fn columns(&self) -> &[String] {
        if self.literal.is_empty() {
            &self.columns
        } else {
            &self.literal
        }
    }

    pub fn destination(&self) -> Option<&Path> {
        self.output
            .as_deref()
            .filter(|path| *path != Path::new("-"))
    }

    pub fn row_format(&self, command: &str) -> Result<RowFormat> {
        let Some(path) = self.destination() else {
            if self.force {
                usage(command, "--force requires an output file, not stdout");
            }
            return Ok(self.format.unwrap_or_default());
        };
        let extension = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if extension == "parquet" {
            usage(command, "cannot export text as a Parquet file");
        }
        if self.force && path.try_exists()? {
            ensure!(
                self.path.canonicalize()? != path.canonicalize()?,
                "cannot overwrite input {}",
                path.display()
            );
        }
        if let Some(format) = self.format {
            return Ok(format);
        }
        match extension.as_str() {
            "csv" => Ok(RowFormat::Csv),
            "json" => Ok(RowFormat::Json),
            "jsonl" | "ndjson" => Ok(RowFormat::Jsonl),
            "txt" => Ok(RowFormat::Table),
            _ => usage(
                command,
                format!(
                    "cannot infer format for {} (specify --format)",
                    path.display()
                ),
            ),
        }
    }
}
