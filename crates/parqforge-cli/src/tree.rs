use crate::format::{cell, format_bytes};
use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use parqforge_core as core;
use std::{collections::BTreeMap, fs, io::Write, path::Path, time::SystemTime};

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

pub(crate) fn show(path: &Path, out: &mut dyn Write) -> Result<()> {
    let paths = core::parquet_paths(path)?;
    if paths.len() == 1 && paths[0] == path {
        let entry = tree_file(path)?;
        writeln!(
            out,
            "{}  {}",
            cell(path.display(), usize::MAX)?,
            format_tree_file(&entry)
        )?;
        return Ok(());
    }
    let mut root = TreeDir::default();
    for file in &paths {
        add_tree_file(&mut root, file.strip_prefix(path)?, tree_file(file)?);
    }
    let label = path.to_string_lossy();
    let suffix = if label.ends_with(std::path::is_separator) {
        ""
    } else {
        "/"
    };
    writeln!(out, "{}{suffix}", cell(&label, usize::MAX)?)?;
    render_tree_dir(&root, "", out)?;
    writeln!(
        out,
        "{} {}",
        paths.len(),
        if paths.len() == 1 { "file" } else { "files" }
    )?;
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

fn render_tree_dir(dir: &TreeDir, prefix: &str, out: &mut dyn Write) -> Result<()> {
    let total = dir.dirs.len() + dir.files.len();
    let mut index = 0;

    for (name, child) in &dir.dirs {
        index += 1;
        let last = index == total;
        writeln!(
            out,
            "{}{} {}/",
            prefix,
            if last { "└──" } else { "├──" },
            cell(name, usize::MAX)?
        )?;
        let child_prefix = format!("{}{}", prefix, if last { "    " } else { "│   " });
        render_tree_dir(child, &child_prefix, out)?;
    }

    // parquet_paths already supplies files in path order.
    for file in &dir.files {
        index += 1;
        writeln!(
            out,
            "{}{} {}  {}",
            prefix,
            if index == total {
                "└──"
            } else {
                "├──"
            },
            cell(&file.name, usize::MAX)?,
            format_tree_file(file)
        )?;
    }
    Ok(())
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
