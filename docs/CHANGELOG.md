# ParqForge changelog

[User guide](USAGE.md) · [中文使用指南](USAGE.zh-CN.md) · [GitHub releases](https://github.com/humbinal/parqforge/releases)

## 0.2.0

### Upgrading from 0.1.x

- **Scripts using `pqx inspect --format json`** should read `columns[].arrow_type` for the original Arrow name, such as `Utf8`. The `type` field now uses the same names as Desktop, such as `string`, `bytes(16)` and `list<float64>`.
- **Terminal previews** now show five rows from each end for `pqx cat` in table mode, down from 20. The default maximum column width changed from 50 to 30. Use `pqx cat FILE -n 20 --max-colwidth 50` to restore the previous limits.
- **Rust callers** using `parqforge-core` should update to Arrow and Parquet 60, account for the new fields on `ColumnInfo` and `SchemaInfo`, and match `Error::Parquet { path, source }` instead of the tuple variant. The error enum also adds `DatasetSchema` and `ColumnSelection`.

### Windows desktop

- Open files and folders in separate windows. Restore window size, position and maximized state on the next launch.
- Browse a single file, a partition at any level or the entire dataset. Opening a folder starts on the first file and expands only its path.
- Select a range or whole rows, copy with `Ctrl+C` and double-click a cell to inspect its full value. Sort by multiple columns and pin columns while scrolling.
- Export a selection, the current page or the underlying data to CSV, JSON or JSONL with `Ctrl+E`. Choose columns and format options. CSV defaults to UTF-8 without a BOM.
- Install or run a portable build on x64 and ARM64. The MSI adds **Open with ParqForge** to the folder context menu.

### pqx

- Run `pqx check` to validate metadata, schemas and partition layouts without decoding data pages. Directory inspection now identifies the file used for the schema.
- Choose columns, skip rows with `head --offset`, sample with `cat --sample` and preview large directory trees with `--fast`.
- Save CSV, JSON or JSONL with `-o FILE`. By default, `cat -o FILE` exports every row. Use `--all` for a full stream through a pipe or shell redirect.
- Write shell completion scripts directly to a directory with `completions -o DIR`.

### Parquet reading

- Fixed previews that could show values under the wrong column when files stored fields in different orders. Columns now align by name.
- Added physical and logical type details and preserved Arrow time zone names and offsets when available.
- Recognize mixed-case Parquet extensions and include the affected path in Parquet read errors.

## [0.1.2](https://github.com/humbinal/parqforge/releases/tag/v0.1.2)

- Added JSON output to `pqx inspect` and made terminal tables more compact.

## [0.1.1](https://github.com/humbinal/parqforge/releases/tag/v0.1.1)

- Added Linux GNU builds targeting glibc 2.17 and statically linked musl builds for x86_64 and ARM64.

## [0.1.0](https://github.com/humbinal/parqforge/releases/tag/v0.1.0)

- Introduced the Windows desktop viewer and the cross-platform `pqx` CLI for Parquet files and Hive-partitioned datasets.
