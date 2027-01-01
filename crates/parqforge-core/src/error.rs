use std::path::PathBuf;

/// core 层统一错误类型。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("cannot read Parquet file {path}: {source}")]
    Parquet {
        path: PathBuf,
        #[source]
        source: parquet::errors::ParquetError,
    },

    #[error(transparent)]
    Arrow(#[from] arrow::error::ArrowError),

    #[error("path not found: {0}")]
    NotFound(PathBuf),

    #[error("no .parquet files found under {0}")]
    EmptyDataset(PathBuf),

    #[error("inconsistent partitioning: {0}")]
    InconsistentPartitioning(String),

    #[error("incompatible dataset schema in {path}: {reason}")]
    DatasetSchema { path: PathBuf, reason: String },

    #[error("invalid column selection: {0}")]
    ColumnSelection(String),
}

pub type Result<T> = std::result::Result<T, Error>;
