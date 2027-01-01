# ParqForge 0.2.0 user guide

[Download and install](../README.md) · [简体中文](USAGE.zh-CN.md) · [Sample data](#sample-data) · [Desktop](#desktop) · [CLI](#cli) · [Export data](#export-data) · [Shell completions](#shell-completions) · [Troubleshooting](#troubleshooting)

| Task | Desktop | CLI |
| --- | --- | --- |
| Explore an unfamiliar directory | Open a partition folder and browse the tree | `pqx tree city_weather/` |
| See types, compression and row counts | **Schema** and **Metadata** | `pqx inspect city_weather/` |
| Compare schemas across files | — | `pqx check city_weather/` |
| Preview a few records | Double-click a cell in **Data** for its full value | `pqx cat city_weather/ -n 3` |
| Sample records across all dates | — | `pqx cat city_weather/ --sample 100 -o sample.jsonl` |
| Export data | **File → Export data…** | `pqx cat city_weather/ -o all.csv` |

## Sample data

[Download the city weather sample (ZIP, 109 KB)](assets/city_weather.zip). Extract it and open the `city_weather` folder containing the `date=…` directories. This **synthetic dataset** covers 56 cities over 16 days, with 896 rows in 48 Parquet files partitioned by date and region. Each file uses Zstd compression.

Temperatures are in °C and `rh_pct` is relative humidity in percent. The `rain` field (`bool`) is true for light rain or showers. The `sunrise` field (`time(ms)`) gives the simulated local sunrise time.

Run the CLI examples from the parent of `city_weather`. To try your own data, substitute your file or dataset path.

```text
city_weather/
├── date=2026-06-01/
│   ├── region=Asia/forecast.parquet
│   ├── region=Europe/forecast.parquet
│   └── region=Oceania/forecast.parquet
├── date=2026-06-02/
│   └── …
└── …
```

Directories can also be unpartitioned. In the Hive layout above, reading the dataset adds two string columns, `date` and `region`, from the paths. Opening a single file shows just the fields stored in it. Reads follow file path order and preserve row order within each file.

## Desktop

![ParqForge Desktop showing weather partitions, the data grid and the Cell Inspector](assets/parqforge-desktop.jpg)

**Try it** — Press `Ctrl+Shift+O` and open the extracted `city_weather` folder. The first file contains the Asia forecast for June 1. Double-click the `hourly_temp_c` cell for Beijing in row 9. The Cell Inspector shows all 24 hourly temperatures and the field type `list<float32>`.

The screenshot uses **Compact** spacing. If the app opens in Chinese, press `Ctrl+,` and select **English** under **语言**.

### Open a file or change the preview

Use **File → Open file** (`Ctrl+O`), **Open partition folder** (`Ctrl+Shift+O`), or drop a file or folder into the window. Opening another file in an occupied window creates a new window. Reopening the same path from File Explorer activates its existing window. `Ctrl+W` closes the current file or dataset and returns to the welcome screen. **File → Close window** closes that window.

**From File Explorer (MSI only)** — Right-click the `city_weather` folder or open it and right-click an empty area. On Windows 11, choose **Show more options**, then **Open with ParqForge**. The command appears for any regular folder. ParqForge looks for Parquet files only after you choose the command.

A directory opens on the first file with only its branch expanded. Try these actions with the example above.

| Sidebar action | Preview |
| --- | --- |
| Click `forecast.parquet` | Just that file (32 rows for Asia on June 1) |
| Click the label `date=2026-06-01` | All three regions for that date (56 rows) |
| Click **All data** | All 48 files (896 rows) |
| Click an arrow, expand or collapse all, or filter relative paths | The preview and its selection marker stay in place |

In the partition tree, use `↑` / `↓` to move, `Home` / `End` to jump to the first or last visible node, and `←` / `→` to collapse or expand branches. Press `Enter` to load the focused node. Hold `Ctrl` or `Shift` while clicking files to select multiple paths without changing the preview.

With the tree focused, `Ctrl+C` copies the selected visible files' full paths in tree order, one per line. Right-click to copy relative paths or open a file in a new window. Hover over a path at the top of the window to copy it.

On Windows, press `F10` or tap `Alt` to focus the menu bar. Use the arrow keys and `Enter` to choose a command or `Esc` to leave. Use `Tab` and `Shift+Tab` to move between controls. In the top toolbar, `Home` and `End` focus the first and last available buttons.

### Read data, schema and metadata

- **Data** loads up to 100,000 rows per page. The status bar shows load time, row range, column count, size and selection details. Use the page controls to move through the data.
- **Schema** lists field names, display types, nullability, source and encodings. Right-click to copy a cell, row or JSON object. **Copy all** includes headers and excludes row numbers.
- **Metadata** shows rows, columns, row groups and size for the selected scope. A partition or the entire dataset also shows its file count. Use **Copy summary** to share these details.

The grid shortens long values for display. Double-click a cell in **Data** or **Schema**, or click **Inspector**, to see the full value and copy part of the text. **View original types** shows the Arrow type, Parquet physical type and logical annotation. For a rectangular selection, the inspector shows its dimensions, row range and fields. For whole rows, it shows the row count.

Use the density button beside the tabs to switch between compact and comfortable spacing. Drag the inner edge of either side panel to resize it.

### Find, sort and copy

**Find, sorting, selection and copying operate on the current page**, even under **All data**. To save across pages, [export a file, partition or dataset](#export-from-the-desktop).

1. Press `Ctrl+F` to filter rows. Choose **Match case**, **Whole word** or **Match entire cell** as needed. Search covers full values. Use `Enter` and `Shift+Enter` to move between matching rows. `Esc` closes the search and keeps your position. Right-click a cell to find matching values.
2. Click a column's sort icon to cycle through descending, ascending and original order. Shift-click another sort icon to add a key. Numbers indicate priority. Drag a column boundary to resize it. Right-click a header to freeze columns through that field, unfreeze, fit the width or copy the name or type. Narrow windows temporarily freeze fewer columns.
3. Click a row number to select the row. Hold `Ctrl` to toggle rows or `Shift` to select a range. Sorting keeps the same records selected. Copies follow display order and exclude row numbers.

| With the grid focused | Action |
| --- | --- |
| `Ctrl+A` | Select all visible rows on this page |
| `Esc` or click `#` in the top-left corner | Clear the selected cell, range, or rows in the current table |
| Drag across cells, `Shift`-click or press `Shift` + arrow keys | Select or extend a rectangular range |
| `Ctrl+C` | Copy the full cell value, or copy a range or whole rows as tab-separated text |
| `Ctrl+Shift+C` | Copy the range or rows with headers. For a single cell, copy its entire row with headers |
| Right-click inside the selection or press `Shift+F10` | Keep the selection and copy the range or rows as CSV with headers or a JSON array |
| `Home` / `End` | Move to the first / last column of the row |
| `Ctrl+Home` / `Ctrl+End` | Move to the first / last cell in the preview |

In the sample, drag from `city` in the first row to `country` in the second. Press `Ctrl+Shift+C` to copy just those two headers and the rows for Shanghai and Tokyo. If a range or row copy exceeds 64 MiB, the clipboard stays unchanged. Select a smaller range or press `Ctrl+E` to export.

### Export from the desktop

Choose **File → Export data…** (`Ctrl+E`) from any tab to export data records. In **Data**, you can also right-click selected rows or a range and choose the corresponding export command.

| Scope | What gets saved |
| --- | --- |
| Current file, current partition, entire dataset | All pages in source order, ignoring page filters and sorting. Partition and dataset exports include columns from the partition paths |
| Current page, matches on this page | Visible records on this page in display order, including the current filter and sort |
| Selected rows, selected range | Just the selected rows or rectangle in display order, excluding row numbers |

The default is the active row or range selection on **Data**, then filtered page matches, then the current file, partition or dataset. A single cell does not narrow the export. A folder opens on its first file. Choose **Entire dataset** to include every file.

1. Choose a scope and format. Open **Columns** to search and select fields. Select all, clear and invert apply to the search results. Choose **Apply** to keep your selection. Choose **Cancel**, click × in the upper right, or press `Esc` to discard column changes and return to the export settings. Check your columns again after changing scope.
2. CSV defaults to UTF-8 without a BOM, with a header and comma separators. To help Excel detect the encoding, enable **UTF-8 with BOM** under **Advanced options**. You can also omit the header or use tabs or semicolons. JSON produces an array with optional indentation between records. JSONL writes one object per line. See [file formats](#export-data).
3. Enter a full path or click **Browse…**. Check the row and column summary, then click **Export**. Confirm before replacing a file. The app remembers the format and advanced options after a successful export.

The app writes in batches in the background, keeping full values without the clipboard size limit. When the total is unknown, progress shows rows processed and bytes written. Cancellation or failure discards the temporary file and leaves the destination untouched. On success, check the row and column counts, file size and elapsed time or choose **Show in folder**.

For example, open `city_weather`, press `Ctrl+E` and choose **Entire dataset**. The export includes 896 rows and 11 columns, including `date` and `region` from the partition paths. **Current file** starts with 32 rows and 9 columns.

### Preferences and updates

Use **Edit → Settings** (`Ctrl+,`) to choose English or Chinese, a theme, an accent color and compact or comfortable spacing. All windows share appearance settings. Searches, sorting, selections and side panels are independent. Windows stores preferences, position, size and maximized state in `%APPDATA%\ParqForge\config.toml`. Files do not reopen on startup.

Under **Help → About ParqForge**, select **Check for updates** to look up the latest stable release on GitHub and open its download page.

## CLI

Check your version with `pqx --version`. Run `pqx --help` to list commands or `pqx cat --help` for one command's options.

### Explore a dataset and check its schema

```sh
pqx tree city_weather/
pqx inspect city_weather/date=2026-06-01/region=Asia/forecast.parquet
pqx inspect city_weather/ --schema-only --format json
pqx check city_weather/ --max-issues 5
```

- `tree` recursively lists files with a case-insensitive `.parquet` extension, their sizes and creation times when available. It reads filesystem information only, so you can explore a directory with mixed layouts.
- `inspect` prints text by default (`--format text`, alias `table`) and accepts `--format json`. For a directory, rows, row groups and files are totals. Fields come from the **first file in path order** plus partition columns. Compression and encodings describe that file's first row group. `--schema-only` keeps fields and file count while omitting row counts, row groups and storage details.
- `check` verifies metadata readability, field names, Arrow types, nullability, Parquet logical types and partition layout. It aligns columns by name, allowing differences in column order. It skips data pages, so a successful check cannot guarantee that all values will decode.

Run `check` on **one dataset root**. Repeated partition keys or differences in key names, count or order stop discovery immediately. Separate datasets with identical layouts may still look like one dataset. By default, `check` prints the first 20 metadata issues. `--max-issues 0` requests a summary only. This limit applies to the report, leaving the scan scope and layout errors unchanged.

In `inspect --format json`, `columns[].type` uses the same display names as Desktop, including `string`, `bytes(16)`, `list<float64>` and `timestamp(us, tz=Asia/Shanghai)`. The fields `arrow_type`, `physical_type` and `logical_type` preserve the Arrow type, Parquet physical type and logical annotation. For directories, `schema_source` gives the representative file's relative path and `schema_scope` is `first_file`.

### Preview, choose columns and sample

This command shows the first and last records in the weather dataset. The `#` column is the one-based row number. Both `date` and `region` come from partition paths.

```sh
pqx cat city_weather/ -n 1 --columns city,date,region
```

```text
+-----+--------------+------------+---------+
| #   | city         | date       | region  |
+-----+--------------+------------+---------+
| 1   | Shanghai     | 2026-06-01 | Asia    |
| …   | …            | …          | …       |
| 896 | Christchurch | 2026-06-16 | Oceania |
+-----+--------------+------------+---------+
[2 of 896 rows shown x 3 columns]
```

To see the same Beijing record as in the [desktop screenshot](#desktop), skip eight rows and request one. JSON preserves the full list of hourly readings.

```sh
pqx head city_weather/ --offset 8 -n 1 --columns city,low_c,high_c,hourly_temp_c --format json
```

Try these combinations for other previews.

```sh
pqx head city_weather/ --offset 100 -n 10 --columns city,date,region
pqx tail city_weather/date=2026-06-01/region=Asia/forecast.parquet -n 20 --max-colwidth 60
pqx cat city_weather/ -n 3 --fast
pqx cat city_weather/ --sample 100 --format jsonl
```

| Command | Terminal or pipe | With `-o FILE` |
| --- | --- | --- |
| `head` / `tail` | First / last 10 rows | Same 10 rows |
| `cat` | 5 rows from each end for a table, 20 from each end for CSV, JSON or JSONL | **Every row, no row cap** |
| `cat -n N` | N from each end, with overlap shown once | Same |
| `cat --sample N` | Up to N rows, sampled uniformly without replacement and returned in source order | Same |

- `-n` is short for `--number`. `head --offset N` skips N rows across files. `--columns` takes a comma-separated list of top-level or partition columns in output order and trims surrounding whitespace. For literal names with commas or outer spaces, use repeated options such as `--column "x,y" --column " region"` instead. The two forms are mutually exclusive.
- `--sample N` requires a positive N and reads all file counts. It conflicts with `-n`, `--all`, `--fast` and `--no-count`.
- **Preview a large directory quickly.** Add `--fast` to `head`, `tail` or `cat` to discover branches on demand using the first file as the schema reference. This skips full counting and can miss errors in unvisited partitions. `cat --fast -o FILE` requires `-n`.
- **List all files but skip unnecessary counting.** Use `--no-count` with `tail` or a two-ended `cat` preview. Structured `tail` output already skips full counting. When the total is unknown, table labels count back from `-1` for the last row and `-2` for the previous row. `cat --no-count -o FILE` also requires `-n`.

## Export data

```sh
pqx cat city_weather/ --columns city,region,high_c -o exports/rows.csv
pqx head city_weather/ -n 50 --output exports/first.json
pqx cat city_weather/ --sample 100 -o exports/sample.jsonl
pqx cat city_weather/ -n 2 -o exports/ends.txt
pqx cat city_weather/ --all --format jsonl > rows.jsonl
```

`head`, `tail` and `cat` accept `-o FILE` or `--output FILE`. The extension selects the format unless you specify `--format`. The destination cannot have a `.parquet` extension. Missing parent directories are created automatically. Existing files require `--force` and are replaced only after a successful write. A receipt on stderr gives the absolute path, actual row and column counts and file size.

**Pipes and shell redirects (`>`) still use stdout**, as does `-o -`. Use `cat --all` for a full stream on stdout. A failed redirect may leave a partial file. Use `-o FILE` to protect an existing destination.

| Format | Saved content |
| --- | --- |
| `table` or `text` (`.txt`) | Columns default to 30 terminal cells. Adjust with `--max-colwidth`. Files include row labels and repeated block headers but omit the gap marker and summary. |
| `csv` (`.csv`) | One header row. Nulls and empty strings can both appear as empty fields. Lists, structs and maps are encoded as JSON inside a CSV field. |
| `json` (`.json`) | An array of objects with explicit `null` values. |
| `jsonl` (`.jsonl`, `.ndjson`) | One JSON object per line with explicit `null` values. |

CSV, JSON and JSONL preserve long values and omit row labels, gap markers and summaries. JSON, including nested JSON in CSV, rejects non-finite floats, duplicate map keys and non-string map keys. Scalar CSV floats can retain non-finite values. Failed temporal conversions and duplicate fields stop exports. Row numbers in conversion errors are one-based positions in the output.

## Shell completions

`pqx completions <shell>` prints the script to stdout by default. `-o -` does the same. To save it, pass a **directory** to `-o` or `--output-dir`. `pqx` creates missing directories and reports the full file path and size on stderr. It leaves your shell configuration unchanged. After upgrading `pqx`, repeat the install command with `--force` to replace an existing script.

### Bash on Linux

Install [bash-completion](https://github.com/scop/bash-completion#faq) if needed. Use `sudo apt install bash-completion` on Ubuntu or `sudo dnf install bash-completion` on RHEL and related distributions.

**For all users**, both families use the same directory. This example assumes you installed `pqx` in `/usr/local/bin` as shown in the [Linux instructions](../README.md#linux).

```sh
sudo /usr/local/bin/pqx completions bash -o /usr/share/bash-completion/completions
```

**For your account only**, use this command instead. It requires no administrator privileges.

```bash
pqx completions bash -o "${XDG_DATA_HOME:-$HOME/.local/share}/bash-completion/completions"
```

Either command writes `pqx.bash`. Open a new Bash session, type `pqx ca` and press `Tab` to complete `cat`. To enable completion for just the current session without saving a file, run `source <(pqx completions bash)`.

### Other shells

| Shell | Save the script | How to load it |
| --- | --- | --- |
| Zsh | `pqx completions zsh -o ~/.zsh/completions` | Add `fpath=(~/.zsh/completions $fpath)` to `~/.zshrc` before `compinit` so Zsh finds `_pqx`. If needed, initialize completion with `autoload -Uz compinit && compinit`. |
| Fish | `pqx completions fish -o ~/.config/fish/completions` | Fish loads `pqx.fish` on demand. If you set `XDG_CONFIG_HOME`, use its `fish/completions` subdirectory. |
| PowerShell | `pqx completions powershell --output-dir ./completions` | Run `. ./completions/_pqx.ps1` from the same directory. To load it at startup, add the same command with an absolute path to `$PROFILE`. |
| Elvish | `pqx completions elvish -o ~/.config/elvish/lib` | With the default configuration, add `use pqx` to `~/.config/elvish/rc.elv` to load `pqx.elv`. |

For the current PowerShell session only, run the following command.

```powershell
pqx completions powershell | Out-String | Invoke-Expression
```

## Troubleshooting

### Windows cannot find VCRUNTIME140.dll

If `ParqForge.exe` or `pqx.exe` reports that `VCRUNTIME140.dll` is missing, install or repair the [Microsoft Visual C++ v14 Redistributable](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist). This applies to both the MSI and the portable ZIP.

1. Download the installer that matches your **ParqForge package**. Choose [x64](https://aka.ms/vc14/vc_redist.x64.exe) for `windows-x86_64` or [ARM64](https://aka.ms/vc14/vc_redist.arm64.exe) for `windows-aarch64`.
2. Run the installer and choose **Install** or **Repair**. Restart Windows if prompted.
3. Reopen ParqForge or run `pqx --version` in a new terminal. For the portable ZIP, run `.\bin\pqx.exe --version` from the extracted folder.

### Data and command-line questions

- **Why does the directory have extra columns?** Directory reads add partition columns from the paths. Their names must be distinct from fields stored in the files.
- **Why did a preview succeed but an export fail?** The preview may have skipped the affected file or data page. Run `pqx check city_weather/`, then use the path and field in the export error to narrow down the cause.
- **How should scripts detect success?** Exit code `0` means success, including a pipe closed early by its reader. `1` indicates a read, check or write failure. `2` indicates invalid arguments. Check the exit code even when stderr contains text, since successful saves also use stderr for receipts.
