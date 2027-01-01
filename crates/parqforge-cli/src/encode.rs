//! Command-line format names and their file encoding defaults.
use clap::ValueEnum;
use parqforge_core::export::Format;

#[derive(Clone, Copy, Default, ValueEnum, PartialEq, Eq)]
pub(crate) enum RowFormat {
    #[default]
    #[value(alias = "text")]
    Table,
    Csv,
    Json,
    Jsonl,
}

impl RowFormat {
    pub(crate) fn structured(self) -> Option<Format> {
        match self {
            Self::Table => None,
            Self::Csv => Some(Format::Csv(Default::default())),
            Self::Json => Some(Format::Json { indent: false }),
            Self::Jsonl => Some(Format::JsonLines),
        }
    }
}
