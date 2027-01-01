<p align="center">
  <img src="docs/assets/parqforge-logo.png" alt="ParqForge" width="128">
</p>

<h1 align="center">ParqForge</h1>

<p align="center">Explore Parquet files and Hive-partitioned datasets locally.</p>

<p align="center">
  <a href="https://github.com/humbinal/parqforge/releases/latest"><img src="https://img.shields.io/github/v/release/humbinal/parqforge?style=flat-square" alt="Release"></a>
  <img src="https://img.shields.io/badge/Rust-CLI%20%2B%20Desktop-orange?style=flat-square" alt="Rust CLI and Desktop">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-Apache_2.0-blue?style=flat-square" alt="Apache-2.0"></a>
</p>

[简体中文](docs/README.zh-CN.md) · [User guide](docs/USAGE.md) · [Changelog](docs/CHANGELOG.md) · [Development (中文)](docs/DEVELOPMENT.md) · [Roadmap (中文)](docs/ROADMAP.md)

- **ParqForge Desktop** for Windows lets you browse partitions, find records, inspect fields and export CSV, JSON or JSONL.
- **`pqx`** runs on Windows, Linux and macOS. Check schemas, preview rows, draw a random sample or export CSV, JSON and JSONL.

Both tools open Parquet files read-only.

## Download and install

[Download the latest stable release](https://github.com/humbinal/parqforge/releases/latest) · [All releases](https://github.com/humbinal/parqforge/releases)

| Platform | x86_64 | ARM64 | Notes |
| --- | :---: | :---: | --- |
| Windows installer | [MSI](https://github.com/humbinal/parqforge/releases/download/v0.2.0/ParqForge-v0.2.0-windows-x86_64.msi) | [MSI](https://github.com/humbinal/parqforge/releases/download/v0.2.0/ParqForge-v0.2.0-windows-aarch64.msi) | Includes Desktop and `pqx`. Double-click `.parquet` files or open folders from the right-click menu. |
| Windows portable | [ZIP](https://github.com/humbinal/parqforge/releases/download/v0.2.0/ParqForge-v0.2.0-windows-x86_64.zip) | [ZIP](https://github.com/humbinal/parqforge/releases/download/v0.2.0/ParqForge-v0.2.0-windows-aarch64.zip) | Includes Desktop and `pqx`. Extract and run without installing. |
| Linux GNU | [tar.gz](https://github.com/humbinal/parqforge/releases/download/v0.2.0/parqforge-cli-v0.2.0-linux-x86_64-gnu.tar.gz) | [tar.gz](https://github.com/humbinal/parqforge/releases/download/v0.2.0/parqforge-cli-v0.2.0-linux-aarch64-gnu.tar.gz) | CLI only. Requires glibc 2.17 or later. |
| Linux musl | [tar.gz](https://github.com/humbinal/parqforge/releases/download/v0.2.0/parqforge-cli-v0.2.0-linux-x86_64-musl.tar.gz) | [tar.gz](https://github.com/humbinal/parqforge/releases/download/v0.2.0/parqforge-cli-v0.2.0-linux-aarch64-musl.tar.gz) | CLI only. Statically linked. No glibc required. |
| macOS | [Intel](https://github.com/humbinal/parqforge/releases/download/v0.2.0/parqforge-cli-v0.2.0-macos-x86_64.tar.gz) | [Apple Silicon](https://github.com/humbinal/parqforge/releases/download/v0.2.0/parqforge-cli-v0.2.0-macos-aarch64.tar.gz) | CLI only. |

Run `sha256sum` on Linux or `Get-FileHash` in PowerShell and compare the result with [SHA256SUMS.txt](https://github.com/humbinal/parqforge/releases/download/v0.2.0/SHA256SUMS.txt). Match the exact filename.

### Windows

**MSI** — The installer creates a Start menu shortcut and adds `pqx` to the system `PATH`. If `.parquet` files open in another app, set ParqForge as the default. On Windows 11, right-click a folder and choose **Show more options → Open with ParqForge**. Open a new terminal and run `pqx --version`.

**Portable ZIP** — Extract the entire archive and launch `ParqForge.exe`. In PowerShell, run `.\bin\pqx.exe --version` from the extracted folder. Substitute `.\bin\pqx.exe` for `pqx` in the examples or add the extracted `bin` directory to `PATH`.

To install with WinGet, run `winget install --id humbinal.ParqForge -e`.

If Windows reports that `VCRUNTIME140.dll` is missing, follow the [Visual C++ runtime instructions](docs/USAGE.md#troubleshooting).

### Linux

Run `uname -m` to check your architecture. Choose x86_64 for `x86_64` or ARM64 for `aarch64`. From the download directory, install the GNU build in `/usr/local/bin/`. For the musl build, replace `gnu` with `musl` in the filename.

```sh
tar -xzf "parqforge-cli-v0.2.0-linux-$(uname -m)-gnu.tar.gz" pqx
sudo install -Dm755 pqx /usr/local/bin/pqx
pqx --version
```

Without administrator access, run `./pqx --help` from the extracted directory.

### macOS

Extract and run the CLI from your download directory. On Intel Macs, replace `aarch64` with `x86_64`.

```sh
tar -xzf parqforge-cli-v0.2.0-macos-aarch64.tar.gz pqx
./pqx --version
```

## Quick start

Download the [city weather sample (ZIP, 109 KB)](docs/assets/city_weather.zip) and extract it. Follow the [user guide](docs/USAGE.md) to browse partitions and view hourly temperatures for a city.

**Desktop** — Drop a file or folder into the window. A folder opens on its first file. Choose **All data** to browse the entire dataset. Press `Ctrl+F` to search the current page or double-click a cell to see its full value. Use [File → Export data](docs/USAGE.md#export-from-the-desktop) (`Ctrl+E`) to save a selection or a whole dataset.

**CLI** — Run these commands from the directory containing `city_weather`.

```sh
pqx inspect city_weather/
pqx head city_weather/ -n 10
pqx tree city_weather/
pqx check city_weather/
pqx cat city_weather/ -n 5
pqx cat city_weather/ --sample 100 -o sample.jsonl
pqx cat city_weather/ -o data.csv
pqx --help
```

**Export scope** — `cat -n 5` shows five rows from each end. `--sample 100` picks up to 100 random rows. `cat -o data.csv` exports every row by default. For a full stream through a pipe or shell redirect, add `--all`.

See the full [user guide](docs/USAGE.md) for column selection, fast previews, partition checks, copying filtered rows and shell completions.

## Feedback and support

[Report a problem or suggest a feature](https://github.com/humbinal/parqforge/issues). Include your version, operating system and steps to reproduce. Please omit sensitive data.

<details>
<summary>Support ParqForge</summary>

Optional donations support maintenance, testing and documentation.

<a href="https://ko-fi.com/humbinal"><img src="docs/assets/ko-fi-logo.png" alt="Ko-fi" width="160"></a>

| WeChat Pay | Alipay |
| --- | --- |
| <img src="docs/assets/wechat-pay-qr.png" alt="WeChat Pay" width="200"> | <img src="docs/assets/alipay-qr.png" alt="Alipay" width="200"> |

</details>

[Apache-2.0](LICENSE)
