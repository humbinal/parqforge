# ParqForge 开发与发布

[English README](../README.md) · [中文首页](README.zh-CN.md) · [使用指南](USAGE.zh-CN.md) · [更新日志](CHANGELOG.md) · [路线图](ROADMAP.md)

## 从源码构建

在仓库根目录执行以下命令。建议使用稳定版 Rust，桌面端要求 Rust 1.100 或更高版本。Windows 使用 MSVC 工具链和 Visual Studio 的 C++ 桌面开发工具。

```sh
cargo build --locked
cargo run --locked -p parqforge-cli -- --help
cargo run --locked -p parqforge-desktop
```

默认构建 `parqforge-core` 和 `parqforge-cli`，生成 `target/debug/pqx`（Windows 为 `pqx.exe`）。桌面端单独构建，在 Windows 上生成 `target/debug/ParqForge.exe`。可在桌面启动命令末尾追加 `-- "path/to/dataset"` 直接打开数据。

## 代码导航

Core 管理文件发现、Parquet 读取和字段语义。CLI 与桌面端各自决定读取范围、交互和展示方式。两端共享数据读取、结构化导出与安全写入能力，分别维护终端格式化和桌面表格渲染。

| 改动目标 | 入口 |
| --- | --- |
| 文件发现、分区和一致性检查 | [source.rs](../crates/parqforge-core/src/source.rs) · [source/preview.rs](../crates/parqforge-core/src/source/preview.rs) · [check.rs](../crates/parqforge-core/src/check.rs) |
| 行范围、列对齐和投影 | [reader.rs](../crates/parqforge-core/src/reader.rs) · [scan.rs](../crates/parqforge-core/src/reader/scan.rs) · [alignment.rs](../crates/parqforge-core/src/reader/alignment.rs) · [projection.rs](../crates/parqforge-core/src/reader/projection.rs) |
| 字段语义和元数据 | [schema.rs](../crates/parqforge-core/src/schema.rs) · [type_name.rs](../crates/parqforge-core/src/type_name.rs) |
| CLI 参数、命令分派和预览策略 | [args.rs](../crates/parqforge-cli/src/args.rs) · [main.rs](../crates/parqforge-cli/src/main.rs) · [preview.rs](../crates/parqforge-cli/src/preview.rs) |
| CLI 元数据、表格和导出 | [metadata.rs](../crates/parqforge-cli/src/metadata.rs) · [table.rs](../crates/parqforge-cli/src/table.rs) · [encode.rs](../crates/parqforge-cli/src/encode.rs) · [output.rs](../crates/parqforge-cli/src/output.rs) |
| 结构化导出与目标文件保护 | [core/export/](../crates/parqforge-core/src/export/) · [桌面导出对话框与任务](../crates/parqforge-desktop/src/app/export/) |
| 桌面启动、窗口路由和偏好 | [main.rs](../crates/parqforge-desktop/src/main.rs) · [activation.rs](../crates/parqforge-desktop/src/activation.rs) · [windows.rs](../crates/parqforge-desktop/src/windows.rs) · [config.rs](../crates/parqforge-desktop/src/config.rs) |
| 数据加载、预览范围和分区树 | [app/source.rs](../crates/parqforge-desktop/src/app/source.rs) · [document.rs](../crates/parqforge-desktop/src/app/document.rs) · [sidebar.rs](../crates/parqforge-desktop/src/app/sidebar.rs) |
| 桌面布局、页签和状态栏 | [shell.rs](../crates/parqforge-desktop/src/app/shell.rs) · [workspace.rs](../crates/parqforge-desktop/src/app/workspace.rs) · [header.rs](../crates/parqforge-desktop/src/app/header.rs) · [metadata.rs](../crates/parqforge-desktop/src/app/metadata.rs) |
| 表格、查找和检查器 | [table.rs](../crates/parqforge-desktop/src/app/table.rs) · [table/](../crates/parqforge-desktop/src/app/table/) · [preview.rs](../crates/parqforge-desktop/src/app/preview.rs) · [search.rs](../crates/parqforge-desktop/src/app/search.rs) · [inspector.rs](../crates/parqforge-desktop/src/app/inspector.rs) |
| 中英文界面文案 | [locales/app.yaml](../crates/parqforge-desktop/locales/app.yaml) |

### 修改读取逻辑时

- 目录按文件路径排序。以首文件为字段参考，按名称对齐各文件的列，检查类型及可空性，再按输出顺序组装数据列和分区列。即使相邻两列类型相同，也不能按位置直接拼接。
- `Scan` 按批次提供数据及来源路径。尾读先用文件尾元数据定位起点，只有起始文件需要从中间读取。首尾重叠时由 CLI 改为一次顺序读取。随机采样用 `index_rows` 建立全局行号边界，再按递增位置读取。
- `open_preview` 只供按需预览，返回的文件集合可能不完整。全量导出使用 `open`。`check` 在目录发现时检查分区键，随后比较字段与逻辑类型。`tree` 只需要文件清单。
- 目录元数据的行数、行组数、文件数按选定范围汇总。字段来自该范围的首文件，压缩和编码取其首个行组对应的叶子列。完整 `inspect` JSON 用 `storage_scope: "first_row_group"` 标明统计范围。

### 修改 CLI 时

参数、帮助和 Shell 补全共用 clap 定义。`preview.rs` 决定行范围和计数策略，`encode.rs` 将命令行格式映射到共享编码器，`output.rs` 处理标准输出、文件写入及回执。

数据输出与诊断信息分流。下游提前关闭管道时停止读取，其他读写错误继续上报。保存文件时先写入同目录临时文件，刷新成功后再替换目标。Unix 数据文件使用私有权限，补全脚本使用 `0644`，新建目录使用受 umask 限制的 `0755`。

### 修改桌面端时

Windows 的重复启动请求转发到同一登录会话中的应用进程。每个窗口独立管理文档、分页和选择。加载计时器与后台结果都校验请求编号，切换文件、翻页或关闭文档后，旧请求不得更新当前页面。

数据表与字段表各自持有 GPUI Kit 的 `TableState`。`table/render.rs` 实现 `TableDelegate`，`table/selection.rs` 从实时选区区分单格、矩形区域和整行。状态栏、检查器、菜单和复制共用这一判断。拖动选区时只计算范围，避免反复格式化长值。

`table/sort.rs` 生成行排列索引。`table/clipboard.rs` 将可见行映射到原始记录，`table/encode.rs` 负责按列范围输出，跳过第 0 列行号。数据页的 JSON 先投影 Arrow 列，保留原始类型与空值。整行和选区复制在编码成功后才写入剪贴板，输出上限为 64 MiB。表格预览可以缩略，查找、单格检查和复制使用完整值。

### 修改导出逻辑时

`parqforge_core::export` 接收 Arrow 批次、源路径和编码选项。CSV、JSON、JSONL 共用字段值校验。两端通过 `export::save` 在目标目录创建临时文件，写入并刷新成功后再发布。终端表格、标准输出、退出码和完成回执由 CLI 管理。

桌面端 `export/model.rs` 固定打开对话框时的可见行序和选区。当前页和选区通过 `Cells::project` 投影原始 Arrow 批次，跨页导出通过 `Scan` 分批读取。切换到整个数据集时仅查询代表文件的字段，避免为了显示进度而扫描所有文件。后台任务在批次间、写入时和发布前检查取消信号。格式及高级选项只在成功后保存。

## 字段类型显示规范

桌面端与 `pqx inspect` 共用 `field_type_name`。关键字小写，字段名保留原样。嵌套类型用尖括号，逗号后保留一个空格。需要转义的结构字段名用反引号包裹，内部反引号写两次。

| 类型 | 示例 |
| --- | --- |
| 布尔、整数、浮点数 | `bool`、`int8` 至 `int64`、`uint8` 至 `uint64`、`float16`、`float32`、`float64` |
| 定点小数 | `decimal(18, 4)`，依次为精度和小数位数 |
| 字符串与字节 | `string`、`bytes`、`bytes(16)`。括号表示固定字节数，`list<uint8>` 表示整数列表 |
| 日期和时间 | `date`、`time(ms)`、`time(us, utc)`、`duration(ns)`、`interval` |
| 时间戳 | `timestamp(us, local)`、`timestamp(us, utc)`、`timestamp(us, tz=Asia/Shanghai)`、`timestamp(us, tz=+06:00)` |
| 复合类型 | `list<list<float64>>`、`fixed_list<float32, 3>`、`map<string, int64>`、`struct<lat: float64, lon: float64>` |
| 其他逻辑类型 | `enum`、`uuid`、`json`、`bson`、`variant`、`geometry`、`geography`、`null` |

优先保留 Parquet 逻辑注解的语义，兼容旧式 `ConvertedType`。Arrow 提供实际解码类型及嵌套结构。字符串偏移宽度、视图布局、字典索引等存储细节不进入显示名。分区列统一为 `string`。

时间单位为 `s`、`ms`、`us` 或 `ns`。Parquet 的 UTC 标志表示是否为确定时刻。若 Arrow 还保留了具体时区，显示 `tz=` 和原标识。仅有 UTC 语义时显示 `utc`，无时区的本地时间显示 `local`。旧式 `INT96` 在没有具体显示时区时只标单位，例如 `timestamp(ns)`。

`inspect --format json` 将显示名放在 `columns[].type`，原始 Arrow 类型放在 `arrow_type`。`physical_type` 和 `logical_type` 记录可获得的顶层物理类型及逻辑注解，缺失时为 `null`。

## 测试与检查

仅开发 Core 和 CLI 时，在仓库根目录运行以下命令。

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --no-deps -- -D warnings
cargo test --locked
```

[CLI 集成测试](../crates/parqforge-cli/tests/) 使用临时 Parquet 文件和实际的 `pqx` 子进程。`cli_contract.rs` 覆盖参数、退出码和输出约定。`preview_and_check.rs` 覆盖预览和行序，并引入 `check` 与 `exports` 测试模块。可用 `cargo test --locked -p parqforge-cli --test preview_and_check exports::` 单独验证导出。

涉及桌面端或共享读取逻辑时，在具备图形会话的 Windows 环境运行以下检查。

```sh
cargo clippy --locked --workspace --all-targets --no-deps -- -D warnings
cargo test --locked --workspace --all-targets
cargo test --locked -p parqforge-desktop --features gui-driver --test gui_driver -- --ignored --test-threads=1
```

[Driver 测试](../crates/parqforge-desktop/tests/gui_driver.rs) 启动独立窗口，使用临时数据，跳过用户设置和单实例转发。测试会读写系统剪贴板，请串行运行。普通构建默认关闭 Driver。

[桌面导出测试](../crates/parqforge-desktop/tests/gui_driver/export.rs) 检查实际保存的文件内容，覆盖字段投影、筛选排序、分区字段、跨页读取、CSV 编码、目标文件保护和取消。另有英文深色界面的小窗口测试。单独运行时，在上述 Driver 命令末尾加 `export::`。

运行 `cargo test --locked --workspace --bins -- --ignored --nocapture` 可单独测量 5 万分区的索引构建和 10 万行的 TSV、CSV、JSON 编码耗时。编码计时不含读取 Parquet 文件和写入系统剪贴板。

性能分析可用 `cargo run --locked -p parqforge-desktop --features gui-profiler`，按 `Ctrl+Shift+F12` 切换性能浮层。对比读取性能时应固定数据集、列选择和行范围，分别记录首行延迟、总耗时和峰值内存。

## 构建与发布

1. 核对 [Cargo.toml](../Cargo.toml) 的工作区版本、内部依赖版本、`Cargo.lock` 和文档中的版本及下载文件名。在[更新日志](CHANGELOG.md)中说明用户可见的变化及迁移要求。完成上述检查，确认新增源码、测试和文档均已纳入版本控制。
2. 使用默认功能构建发布包。不要启用 `gui-driver`、`gui-driver-release`、`gui-profiler` 或 `--all-features`。Windows 本地与 CI 共用[打包脚本](../packaging/windows/package.ps1)。准备 PowerShell 7.3 或更高版本、Windows SDK 和 WiX Toolset 3.14（`candle`、`light`），在仓库根目录运行以下命令。

   ```powershell
   cargo install cargo-wix --version 0.3.9 --locked
   ./packaging/windows/package.ps1 -Architecture x86_64
   ```

   在 x64 主机上交叉构建 ARM64 时，还需安装 Visual Studio 的 MSVC ARM64 构建工具和 Clang。确保 `clang-cl.exe` 可用，供 `aws-lc-sys` 编译 ARM64 汇编。GPUI Fast 使用主机上的 Windows SDK 编译着色器，如需指定编译器，可将 `GPUI_FXC_PATH` 设为 x64 版 `fxc.exe` 的完整路径。

   ```powershell
   rustup target add aarch64-pc-windows-msvc
   cargo check --locked --target aarch64-pc-windows-msvc -p parqforge-desktop -p parqforge-cli
   ./packaging/windows/package.ps1 -Architecture aarch64
   ```

本地 Windows 产物位于 `target/dist/`。打包脚本检查两个程序的架构、MSI 平台及产品版本。

### GitHub Actions

[发布工作流](../.github/workflows/release.yml) 从工作区读取统一版本号。两个入口都先运行格式检查、Clippy 和工作区测试，再并行构建八个目标。

| 入口 | 结果 |
| --- | --- |
| 在 **Actions → release → Run workflow** 选择分支或标签 | 只生成并验证构建产物，不创建标签或 Release。手动入口需要先将工作流合入默认分支 |
| 推送与工作区版本一致的 `vX.Y.Z` 标签 | 重新构建，全部验证通过后创建 GitHub Release 草稿，等待人工发布 |

在运行详情的 **Artifacts** 中下载 `ParqForge-vX.Y.Z`。解压后应有以下 10 个包及 `SHA256SUMS.txt`。

| 平台 | 架构 | 产物 |
| --- | --- | --- |
| Windows | x64、ARM64 | 各一份 MSI 和 ZIP，含 `ParqForge.exe` 与 `bin/pqx.exe` |
| Linux | x86_64、aarch64 | 各一份 GNU 和 musl 的 CLI 压缩包，检查 [glibc 2.17 基线](../Cross.toml)或静态链接 |
| macOS | Intel、Apple Silicon | 各一份 CLI 压缩包 |

[汇总脚本](../packaging/verify_release.py) 按构建目标核对文件名、数量、归档内容和可执行文件架构，再生成校验清单。缺件、重复放置或多余文件都会使验证失败。在解压目录可运行 `sha256sum --check SHA256SUMS.txt`。

发布前核对草稿中的版本、附件和[更新日志](CHANGELOG.md)，补全中英文发布说明，再手动点击 **Publish release**。同名草稿或正式版已存在时，工作流会停止并保留现有内容。若上传中断，先检查草稿和附件，再决定是否删除未发布的草稿并重试。

仅当仓库变量 `ENABLE_WINGET=true` 且已配置 `WINGET_TOKEN` 时，才应启用 [WinGet 提交](../.github/workflows/winget.yml)。该工作流在稳定版正式发布后运行，跳过预发布版本。检查提交的清单是否包含两种 Windows 架构和对应的运行库依赖。

### crates.io

`parqforge-core` 和 `parqforge-cli` 与 GitHub Release 使用相同的版本号，不带 `v` 前缀。桌面版通过 GitHub 分发。发布前在干净的工作区联合检查两个 crate，Cargo 会用本次打包的 Core 验证 CLI。

```sh
cargo publish --locked --dry-run --registry crates-io -p parqforge-core -p parqforge-cli
```

确认 GitHub Release 中的文件名与 CLI 的 `package.metadata.binstall` 配置一致后，在同一提交上去掉 `--dry-run` 执行正式发布。Cargo 会先发布 Core，再发布依赖它的 CLI。若只有 Core 发布成功，确认该版本在 crates.io 可用后，单独重试 CLI。
