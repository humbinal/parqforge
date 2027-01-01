<p align="center">
  <img src="assets/parqforge-logo.png" alt="ParqForge" width="128">
</p>

<h1 align="center">ParqForge</h1>

<p align="center">在本地查看 Parquet 文件和 Hive 分区数据集。</p>

<p align="center">
  <a href="https://github.com/humbinal/parqforge/releases/latest"><img src="https://img.shields.io/github/v/release/humbinal/parqforge?style=flat-square" alt="Release"></a>
  <img src="https://img.shields.io/badge/Rust-CLI%20%2B%20Desktop-orange?style=flat-square" alt="Rust CLI and Desktop">
  <a href="../LICENSE"><img src="https://img.shields.io/badge/License-Apache_2.0-blue?style=flat-square" alt="Apache-2.0"></a>
</p>

[English](../README.md) · [使用指南](USAGE.zh-CN.md) · [更新日志](CHANGELOG.md) · [开发与发布](DEVELOPMENT.md) · [路线图](ROADMAP.md)

- **ParqForge Desktop** 是 Windows 桌面查看器，可浏览分区、查找记录、查看字段和元数据，支持导出 CSV、JSON 和 JSONL。
- **`pqx`** 是 Windows、Linux 和 macOS 命令行工具，可检查字段一致性、预览首尾、随机采样，或导出 CSV、JSON 和 JSONL。

两者都以只读方式打开 Parquet 文件。

## 下载与安装

[下载最新稳定版](https://github.com/humbinal/parqforge/releases/latest) · [所有版本](https://github.com/humbinal/parqforge/releases)

| 平台 | x86_64 | ARM64 | 说明 |
| --- | :---: | :---: | --- |
| Windows 安装版 | [MSI](https://github.com/humbinal/parqforge/releases/download/v0.2.0/ParqForge-v0.2.0-windows-x86_64.msi) | [MSI](https://github.com/humbinal/parqforge/releases/download/v0.2.0/ParqForge-v0.2.0-windows-aarch64.msi) | 含桌面版和 `pqx`。双击打开 `.parquet` 文件，从右键菜单打开文件夹 |
| Windows 便携版 | [ZIP](https://github.com/humbinal/parqforge/releases/download/v0.2.0/ParqForge-v0.2.0-windows-x86_64.zip) | [ZIP](https://github.com/humbinal/parqforge/releases/download/v0.2.0/ParqForge-v0.2.0-windows-aarch64.zip) | 含桌面版和 `pqx`。解压即用，无需安装 |
| Linux GNU | [tar.gz](https://github.com/humbinal/parqforge/releases/download/v0.2.0/parqforge-cli-v0.2.0-linux-x86_64-gnu.tar.gz) | [tar.gz](https://github.com/humbinal/parqforge/releases/download/v0.2.0/parqforge-cli-v0.2.0-linux-aarch64-gnu.tar.gz) | 仅含 `pqx`。需要 glibc 2.17 或更高版本 |
| Linux musl | [tar.gz](https://github.com/humbinal/parqforge/releases/download/v0.2.0/parqforge-cli-v0.2.0-linux-x86_64-musl.tar.gz) | [tar.gz](https://github.com/humbinal/parqforge/releases/download/v0.2.0/parqforge-cli-v0.2.0-linux-aarch64-musl.tar.gz) | 仅含 `pqx`。静态链接，无需 glibc |
| macOS | [Intel](https://github.com/humbinal/parqforge/releases/download/v0.2.0/parqforge-cli-v0.2.0-macos-x86_64.tar.gz) | [Apple Silicon](https://github.com/humbinal/parqforge/releases/download/v0.2.0/parqforge-cli-v0.2.0-macos-aarch64.tar.gz) | 仅含 `pqx` |

下载后可用 Linux 的 `sha256sum` 或 PowerShell 的 `Get-FileHash` 计算 SHA-256，与 [SHA256SUMS.txt](https://github.com/humbinal/parqforge/releases/download/v0.2.0/SHA256SUMS.txt) 中的同名条目比对。

### Windows

**MSI**　安装程序会创建开始菜单快捷方式，并将 `pqx` 加入系统 `PATH`。若双击 `.parquet` 文件时打开了其他程序，可将 ParqForge 设为默认应用。Windows 11 下，右键单击文件夹，选择「显示更多选项 → 使用 ParqForge 打开」。新开一个终端，运行 `pqx --version` 验证。

**便携 ZIP**　解压到任意目录，双击 `ParqForge.exe`。在解压目录打开 PowerShell，运行 `.\bin\pqx.exe --version`。使用下文命令时，将 `pqx` 替换为 `.\bin\pqx.exe`，或自行将 `bin` 目录加入 `PATH`。

如需通过 WinGet 安装，可运行 `winget install --id humbinal.ParqForge -e`。

若启动时提示缺少 `VCRUNTIME140.dll`，请参阅 [Visual C++ 运行库安装说明](USAGE.zh-CN.md#常见问题)。

### Linux

用 `uname -m` 查看架构。`x86_64` 选 x86_64，`aarch64` 选 ARM64。在下载目录执行以下命令，将 GNU 版 `pqx` 安装到 `/usr/local/bin/`。使用 musl 版时，将文件名中的 `gnu` 替换为 `musl`。

```sh
tar -xzf "parqforge-cli-v0.2.0-linux-$(uname -m)-gnu.tar.gz" pqx
sudo install -Dm755 pqx /usr/local/bin/pqx
pqx --version
```

没有管理员权限时，可直接运行 `./pqx --help`。

### macOS

在下载目录解压后即可运行。Intel 机型将 `aarch64` 替换为 `x86_64`。

```sh
tar -xzf parqforge-cli-v0.2.0-macos-aarch64.tar.gz pqx
./pqx --version
```

## 快速开始

下载 [城市天气示例（ZIP，109 KB）](assets/city_weather.zip) 并解压。参照[使用指南](USAGE.zh-CN.md)浏览分区，查看一座城市的逐小时气温。

**桌面版**　将文件或分区目录拖入窗口。打开目录时默认预览首个文件，点击左侧「全部数据」切换到整个数据集。按 `Ctrl+F` 查找当前页，双击单元格查看完整值。按 `Ctrl+E` [导出所选数据或整个数据集](USAGE.zh-CN.md#桌面版导出)。

**命令行**　在 `city_weather` 的上级目录运行以下命令。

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

**注意导出范围**　`cat -n 5` 预览首尾各 5 行，`--sample 100` 随机选取最多 100 行。`cat -o data.csv` 默认导出全部行，Shell 重定向全量输出需加 `--all`。

查看完整[使用指南](USAGE.zh-CN.md)，了解如何选择列、快速预览大目录、检查分区、复制筛选结果和启用命令补全。

## 反馈与支持

欢迎[反馈问题或建议](https://github.com/humbinal/parqforge/issues)。报告问题时请附上版本、操作系统和最小复现步骤，避免上传敏感数据。

<details>
<summary>赞助 ParqForge</summary>

自愿赞助用于项目维护、测试与文档改进。

<a href="https://ko-fi.com/humbinal"><img src="assets/ko-fi-logo.png" alt="Ko-fi" width="160"></a>

| 微信支付 | 支付宝 |
| --- | --- |
| <img src="assets/wechat-pay-qr.png" alt="WeChat Pay" width="200"> | <img src="assets/alipay-qr.png" alt="Alipay" width="200"> |

</details>

[Apache-2.0](../LICENSE)
