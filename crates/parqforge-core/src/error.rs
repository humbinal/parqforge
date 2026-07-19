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

    #[error(transparent)]
    Parquet(#[from] parquet::errors::ParquetError),

    #[error(transparent)]
    Arrow(#[from] arrow::error::ArrowError),

    #[error("path not found: {0}")]
    NotFound(PathBuf),

    #[error("no .parquet files found under {0}")]
    EmptyDataset(PathBuf),

    #[error("inconsistent partitioning: {0}")]
    InconsistentPartitioning(String),
}

pub type Result<T> = std::result::Result<T, Error>;
