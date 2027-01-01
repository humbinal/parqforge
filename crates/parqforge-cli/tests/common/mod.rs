use std::{
    fs,
    io::Read,
    path::Path,
    process::{Command, Output, Stdio},
    sync::Arc,
};

use arrow::{
    array::{ArrayRef, Int64Array},
    record_batch::RecordBatch,
};
use parquet::{arrow::ArrowWriter, file::properties::WriterProperties};
use serde_json::Value;

pub fn write_rows(path: &Path, fields: Vec<(&str, ArrayRef)>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let batch = RecordBatch::try_from_iter(fields).unwrap();
    let options = WriterProperties::builder()
        .set_max_row_group_row_count(Some(1))
        .build();
    write_batch(path, &batch, Some(options));
}

pub fn write_batch(path: &Path, batch: &RecordBatch, options: Option<WriterProperties>) {
    let mut writer =
        ArrowWriter::try_new(fs::File::create(path).unwrap(), batch.schema(), options).unwrap();
    writer.write(batch).unwrap();
    writer.close().unwrap();
}

fn command(command: &str, path: &Path, options: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pqx"));
    cmd.arg(command).arg(path).args(options);
    cmd
}

pub fn pqx(cmd: &str, path: impl AsRef<Path>, options: &[&str]) -> Output {
    command(cmd, path.as_ref(), options).output().unwrap()
}

#[track_caller]
pub fn close_pipe(cmd: &str, path: &Path, options: &[&str], bytes: usize) {
    let mut child = command(cmd, path, options)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdout.take().unwrap();
    pipe.read_exact(&mut vec![0; bytes]).unwrap();
    drop(pipe);
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success() && result.stderr.is_empty(),
        "{cmd} {options:?}: {result:?}"
    );
}

#[track_caller]
pub fn text(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

pub fn json_lines(output: Output) -> Vec<Value> {
    text(output)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

pub fn write_ids(path: &Path, ids: &[i64]) {
    write_rows(path, vec![("id", Arc::new(Int64Array::from(ids.to_vec())))]);
}
