<p align="center">
  <img src="docs/assets/parqforge-logo.png" alt="ParqForge logo" width="180">
</p>

<h1 align="center">ParqForge</h1>

<p align="center">Parquet tools for quick inspection, preview, and dataset navigation.</p>

<p align="center">
  <a href="https://github.com/humbinal/parqforge/releases"><img src="https://img.shields.io/github/v/release/humbinal/parqforge?include_prereleases&style=flat-square" alt="Release"></a>
  <img src="https://img.shields.io/badge/Language-Rust-orange?style=flat-square" alt="Rust">
  <img src="https://img.shields.io/badge/GUI-GPUI-blueviolet?style=flat-square" alt="GUI: GPUI">
  <a href="https://parquet.apache.org/"><img src="https://img.shields.io/badge/Apache%20Parquet-Data%20Format-50ABF1?style=flat-square&logo=apacheparquet&logoColor=white" alt="Apache Parquet"></a>
  <a href="https://arrow.apache.org/"><img src="https://img.shields.io/badge/Apache%20Arrow-Columnar%20Data-2A5CAA?style=flat-square&logo=apachearrow&logoColor=white" alt="Apache Arrow"></a>
  <img src="https://img.shields.io/badge/License-Apache_2.0-blue?style=flat-square" alt="License: Apache 2.0">
</p>

[中文文档](docs/README.zh-CN.md)

ParqForge is a local-first toolkit for exploring individual Parquet files and Hive-partitioned datasets. It includes a
script-friendly CLI and a Windows-first desktop viewer.

## Highlights

- Inspect schema and file metadata: columns, types, nullability, compression, encodings, row groups, rows, and
  partitions.
- Browse a dataset as a tree with Parquet file names, sizes, and creation times.
- Preview data with `head`, `tail`, and `cat`, with 1-based row numbers.
- Work with a single `.parquet` file or a `key=value/` partitioned directory.
- Generate completions for Bash, Zsh, Fish, PowerShell, and Elvish.
- Open files and datasets in the ParqForge Desktop viewer on Windows.
- Read-only by design: the current release does not modify your Parquet data.

## Install

### CLI

Install the prebuilt CLI with [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall):

```sh
cargo binstall parqforge-cli
```

Alternatively, download a platform archive from the [Releases](https://github.com/humbinal/parqforge/releases) page and
add `pqx` to your `PATH`. Linux releases provide both variants:

- `*-linux-*-musl.tar.gz` (recommended): statically linked and does not require a particular glibc version.
- `*-linux-*-gnu.tar.gz`: dynamically linked GNU build; requires glibc 2.17 or newer.

### Desktop viewer for Windows

Install with WinGet:

```powershell
winget install humbinal.ParqForge
```

You can also download the MSI installer or the portable Windows bundle from
the [Releases](https://github.com/humbinal/parqforge/releases) page. The MSI installs both `ParqForge.exe` and
`pqx.exe`, adds `pqx` to the machine `PATH`, registers `.parquet` file associations, and creates a Start Menu shortcut.

## Quick start

```sh
# Inspect schema and dataset metadata
pqx inspect data.parquet

# Browse a partitioned dataset
pqx tree dataset/

# Preview rows
pqx head data.parquet -n 20
pqx tail data.parquet -n 20
pqx cat data.parquet -n 5
```

Every command accepts `--help`. To see all commands or the options for one command:

```sh
pqx --help
pqx inspect --help
pqx tree --help
```

## CLI reference

| Command                   | Purpose                                |
|---------------------------|----------------------------------------|
| `pqx inspect <path>`      | Show schema and dataset metadata       |
| `pqx tree <path>`         | Show Parquet files as a directory tree |
| `pqx head <path>`         | Preview the first rows                 |
| `pqx tail <path>`         | Preview the last rows                  |
| `pqx cat <path>`          | Preview the first and last rows        |
| `pqx completions <shell>` | Generate a shell completion script     |

The `<path>` argument can be a single Parquet file or a Hive-partitioned directory such as `date=2026-07-19/region=us/`.

## Shell completions

Generate a script for your shell and load it according to your shell's conventions:

```sh
pqx completions bash
pqx completions zsh
pqx completions fish
pqx completions powershell
pqx completions elvish
```

For a temporary Bash setup:

```sh
source <(pqx completions bash)
```

For a temporary PowerShell setup:

```powershell
pqx completions powershell | Out-String | Invoke-Expression
```

`pqx` prints the completion script and does not modify your shell configuration automatically.

## Documentation

- [中文文档](docs/README.zh-CN.md)
- [Project roadmap](docs/ROADMAP.md)
- [Development and release guide](docs/DEVELOPMENT.md)

## Support ParqForge

If ParqForge is useful to you, you can support its continued development. Donations are optional and help with
maintenance, documentation, testing, and future improvements.

<a href="https://ko-fi.com/humbinal"><img src="docs/assets/ko-fi-logo.png" alt="Support ParqForge on Ko-fi" width="240"></a>

For payments in China, scan the corresponding QR code:

| WeChat Pay                                                                     |
|--------------------------------------------------------------------------------|
| Scan with WeChat to buy the author a coffee. ☕                                |
| <img src="docs/assets/wechat-pay-qr.png" alt="WeChat Pay QR code" width="280"> |

| Alipay                                                                 |
|------------------------------------------------------------------------|
| Scan with Alipay to buy the author a coffee. ☕                        |
| <img src="docs/assets/alipay-qr.png" alt="Alipay QR code" width="280"> |

## License

Apache-2.0. See [LICENSE](LICENSE).
