//! Encode projected batches without collecting a full result set.
use anyhow::{Context, Result, ensure};
use arrow::{
    datatypes::Schema,
    json::writer::{
        EncoderOptions, JsonArray, JsonFormat, LineDelimited, NullableEncoder, WriterBuilder,
        make_encoder,
    },
    record_batch::RecordBatch,
    util::display::{ArrayFormatter, FormatOptions},
};
use std::{fs, io::Write, path::Path};

mod validate;

#[derive(Clone, Copy)]
pub struct CsvOptions {
    pub delimiter: u8,
    pub header: bool,
    pub bom: bool,
}

impl Default for CsvOptions {
    fn default() -> Self {
        Self {
            delimiter: b',',
            header: true,
            bom: false,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Format {
    Csv(CsvOptions),
    Json { indent: bool },
    JsonLines,
}

impl Format {
    /// Validate and encode one batch at a time, reporting errors in output row order.
    pub fn write<'a>(
        self,
        out: &mut dyn Write,
        schema: &Schema,
        batches: impl Iterator<Item = Result<crate::ScanBatch<'a>>>,
    ) -> Result<usize> {
        let mut rows = 0;
        let checked = batches.map(|item| {
            let crate::ScanBatch { path, batch } = item?;
            ensure!(
                schema.fields() == batch.schema_ref().fields(),
                "unexpected columns while exporting {}",
                path.display()
            );
            validate::batch(&batch, !matches!(self, Self::Csv(_)), rows)
                .with_context(|| format!("cannot export {}", path.display()))?;
            rows += batch.num_rows();
            Ok(batch)
        });
        match self {
            Self::Csv(options) => write_csv(out, schema, checked, options),
            Self::Json { indent: false } => write_json::<JsonArray>(out, checked),
            Self::Json { indent: true } => write_json::<IndentedRows>(out, checked),
            Self::JsonLines => write_json::<LineDelimited>(out, checked),
        }?;
        Ok(rows)
    }
}

// Only insert whitespace between complete records. Numeric literals and nested
// values keep Arrow's exact representation, without a round trip through f64.
#[derive(Default, Debug)]
struct IndentedRows;

impl JsonFormat for IndentedRows {
    fn start_stream<W: Write>(&self, out: &mut W) -> arrow::error::Result<()> {
        Ok(out.write_all(b"[")?)
    }

    fn start_row<W: Write>(&self, out: &mut W, first: bool) -> arrow::error::Result<()> {
        Ok(out.write_all(if first { b"\n  " } else { b",\n  " })?)
    }

    fn end_stream<W: Write>(&self, out: &mut W) -> arrow::error::Result<()> {
        Ok(out.write_all(b"\n]")?)
    }
}

enum CsvField<'a> {
    Scalar(ArrayFormatter<'a>),
    Nested(NullableEncoder<'a>),
}

fn write_csv(
    out: &mut dyn Write,
    schema: &Schema,
    batches: impl Iterator<Item = Result<RecordBatch>>,
    csv: CsvOptions,
) -> Result<()> {
    if csv.bom {
        out.write_all(b"\xef\xbb\xbf")?;
    }
    let mut writer = csv::WriterBuilder::new()
        .delimiter(csv.delimiter)
        .from_writer(out);
    if csv.header {
        writer.write_record(schema.fields().iter().map(|f| f.name()))?;
    }
    let options = FormatOptions::default().with_null("");
    let json = EncoderOptions::default().with_explicit_nulls(true);
    let mut text = String::new();
    let mut encoded = Vec::new();
    for batch in batches {
        let batch = batch?;
        let mut fields = schema
            .fields()
            .iter()
            .zip(batch.columns())
            .map(|(field, column)| -> Result<_> {
                Ok(if field.data_type().is_nested() {
                    CsvField::Nested(make_encoder(field, column.as_ref(), &json)?)
                } else {
                    CsvField::Scalar(ArrayFormatter::try_new(column, &options)?)
                })
            })
            .collect::<Result<Vec<_>>>()?;
        for row in 0..batch.num_rows() {
            for field in &mut fields {
                match field {
                    CsvField::Scalar(formatter) => {
                        text.clear();
                        formatter.value(row).write(&mut text)?;
                        writer.write_field(&text)?;
                    }
                    CsvField::Nested(encoder) => {
                        encoded.clear();
                        if !encoder.is_null(row) {
                            encoder.encode(row, &mut encoded);
                        }
                        writer.write_field(&encoded)?;
                    }
                }
            }
            writer.write_record(None::<&str>)?;
        }
        writer.flush()?;
    }
    writer.flush()?;
    Ok(())
}

fn write_json<F: JsonFormat>(
    out: &mut dyn Write,
    batches: impl Iterator<Item = Result<RecordBatch>>,
) -> Result<()> {
    let mut writer = WriterBuilder::new()
        .with_explicit_nulls(true)
        .build::<_, F>(out);
    for batch in batches {
        writer.write(&batch?)?;
        writer.get_mut().flush()?;
    }
    writer.finish()?;
    Ok(())
}

/// Stage in the destination directory. Only publish a fully written file.
/// Without replacement, a file created concurrently also prevents publication.
pub fn save<T>(
    path: &Path,
    replace: bool,
    emit: impl FnOnce(&mut fs::File) -> Result<T>,
) -> Result<(T, u64)> {
    let path = std::path::absolute(path)?;
    let dir = path.parent().context("expected an output directory")?;
    ensure!(
        !path.is_dir(),
        "expected a file, found directory {}",
        path.display()
    );
    ensure!(
        replace || !path.try_exists()?,
        "{} already exists",
        path.display()
    );
    let mut dirs = fs::DirBuilder::new();
    dirs.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        dirs.mode(0o755);
    }
    dirs.create(dir)
        .with_context(|| format!("cannot create directory {}", dir.display()))?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)
        .with_context(|| format!("cannot create temporary file in {}", dir.display()))?;
    let value =
        emit(temp.as_file_mut()).with_context(|| format!("cannot write {}", path.display()))?;
    let size = temp.as_file().metadata()?.len();
    if replace {
        temp.persist(&path)
    } else {
        temp.persist_noclobber(&path)
    }
    .with_context(|| format!("cannot save {}", path.display()))?;
    Ok((value, size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ScanBatch;
    use arrow::array::{ArrayRef, Int64Array, StringArray};
    use std::sync::Arc;

    fn encode(format: Format, count: usize) -> String {
        let input = RecordBatch::try_from_iter([
            ("n", Arc::new(Int64Array::from(vec![i64::MAX])) as ArrayRef),
            ("s", Arc::new(StringArray::from(vec!["a\tb"])) as ArrayRef),
        ])
        .unwrap();
        let mut bytes = Vec::new();
        let batches = (0..count).map(|_| {
            Ok(ScanBatch {
                path: Path::new("example.parquet"),
                batch: input.clone(),
            })
        });
        assert_eq!(
            format
                .write(&mut bytes, input.schema_ref(), batches)
                .unwrap(),
            count
        );
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn csv_header_and_bom_are_independent_and_written_only_once() {
        let format = Format::Csv(CsvOptions {
            delimiter: b'\t',
            header: true,
            bom: true,
        });
        let row = format!("{}\t\"a\tb\"\n", i64::MAX);
        assert_eq!(encode(format, 2), format!("\u{feff}n\ts\n{row}{row}"));
        assert_eq!(encode(format, 0), "\u{feff}n\ts\n");
        assert_eq!(
            encode(
                Format::Csv(CsvOptions {
                    header: false,
                    ..Default::default()
                }),
                1
            ),
            format!("{},a\tb\n", i64::MAX)
        );
    }

    #[test]
    fn indented_json_keeps_integer_precision_across_batches() {
        let format = Format::Json { indent: true };
        let row = r#"{"n":9223372036854775807,"s":"a\tb"}"#;
        assert_eq!(encode(format, 2), format!("[\n  {row},\n  {row}\n]"));
        assert_eq!(encode(format, 0), "[\n]");
    }
}
