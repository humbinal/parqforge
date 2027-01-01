# ParqForge 0.2.0 使用指南

[下载与安装](README.zh-CN.md) · [English](USAGE.md) · [示例数据](#示例数据) · [桌面版](#桌面版) · [命令行](#命令行) · [导出数据](#导出数据) · [Shell 补全](#shell-补全) · [常见问题](#常见问题)

| 我想做什么 | 桌面版 | 命令行 |
| --- | --- | --- |
| 了解一个陌生目录 | 打开分区目录，浏览左侧树 | `pqx tree city_weather/` |
| 确认字段类型、压缩和行数 | 「字段」和「元数据」 | `pqx inspect city_weather/` |
| 检查多个文件的字段是否一致 | — | `pqx check city_weather/` |
| 快速看几行 | 「数据」页，双击单元格读完整值 | `pqx cat city_weather/ -n 3` |
| 从所有日期分区随机取样 | — | `pqx cat city_weather/ --sample 100 -o sample.jsonl` |
| 导出数据 | 「文件 → 导出数据…」 | `pqx cat city_weather/ -o all.csv` |

## 示例数据

[下载城市天气示例（ZIP，109 KB）](assets/city_weather.zip)。解压后打开包含 `date=…` 子目录的 `city_weather` 文件夹。示例包含 56 个城市连续 16 天的 **模拟数据**，按日期和地区分成 48 个 Parquet 文件，共 896 行。每个文件均采用 Zstd 压缩。

温度单位为摄氏度，`rh_pct` 表示相对湿度百分比。`rain`（`bool`）表示是否有雨，小雨或阵雨时为 `true`。`sunrise`（`time(ms)`）表示模拟的当地日出时间。

命令行示例从 `city_weather` 的上级目录运行。使用自己的数据时，替换对应的文件或目录路径即可。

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

目录可以没有分区。对于上面的 Hive 分区布局，读取整个目录时会从路径提取 `date` 和 `region` 两个字符串列。直接打开单个文件时只读取文件内的字段。数据按文件路径排序，文件内部保持原始行序。

## 桌面版

![ParqForge 桌面版展示城市天气分区、数据表和右侧单元格检查器](assets/parqforge-desktop.zh-CN.jpg)

**试一试**　按 `Ctrl+Shift+O` 打开解压后的 `city_weather` 目录，默认显示 6 月 1 日亚洲分区的预报。双击第 9 行北京（Beijing）的 `hourly_temp_c` 单元格，右侧检查器会显示全天 24 个气温值和字段类型 `list<float32>`。图中使用「紧凑」模式。

### 打开和切换数据

从「文件」菜单打开文件（`Ctrl+O`）或分区目录（`Ctrl+Shift+O`），也可以将一个文件或目录拖入窗口。在已有内容的窗口里打开其他文件会新建窗口。从资源管理器再次打开相同路径时，会激活对应窗口。`Ctrl+W` 关闭当前文件或整个数据集，返回欢迎页。「文件 → 关闭窗口」关闭该窗口。

**从资源管理器打开（仅限 MSI 安装版）**　右键单击 `city_weather` 文件夹，或进入该目录后右键单击空白处，选择「使用 ParqForge 打开」。Windows 11 下先选择「显示更多选项」。所有普通文件夹都提供该命令，只有点击后才会查找 Parquet 文件。

打开目录后，默认预览首个文件，只展开通往它的分支。下表以示例目录说明各项操作。

| 左侧操作 | 右侧预览范围 |
| --- | --- |
| 单击 `forecast.parquet` | 该文件（6 月 1 日亚洲分区共 32 行） |
| 单击 `date=2026-06-01` 的文字 | 当天所有三个地区，共 56 行 |
| 单击「全部数据」 | 全部 48 个文件，共 896 行 |
| 单击箭头、展开全部、折叠全部或筛选相对路径 | 当前预览和选中标记保持不变 |

在分区树中，用 `↑` / `↓` 移动焦点，`Home` / `End` 跳到首尾节点，`←` / `→` 折叠或展开分支。按 `Enter` 才会加载当前节点。按住 `Ctrl` 或 `Shift` 单击文件可多选，预览范围不变。

树获得焦点时，`Ctrl+C` 按显示顺序复制所选可见文件的完整路径，每行一个。右键可复制相对路径或在新窗口打开文件。悬停在顶部路径上也可复制路径。

在 Windows 上，按 `F10` 或单独按 `Alt` 进入菜单栏，用方向键和 `Enter` 操作，按 `Esc` 退出。`Tab` 和 `Shift+Tab` 在控件间移动焦点。顶部工具栏获得焦点时，`Home` / `End` 跳到首个或末个可用按钮。

### 查看数据、字段和元数据

- **数据** 每页最多 100,000 行。底部状态栏显示读取耗时、行数范围、列数、文件大小和选择信息。用页码切换预览。
- **字段** 查看字段名、显示类型、可空性、来源和编码。右键复制单元格、整行或行 JSON。「复制全部」包含表头，排除界面行号。
- **元数据** 查看当前范围的行数、列数、行组数和大小。选中分区或全部数据时还会显示文件数。「复制摘要」适合粘贴到问题报告中。

长值在表格里缩略显示。在「数据」或「字段」页双击单元格，或点击「检查器」，即可查看完整值并选取部分文本复制。通过类型旁的详情按钮查看 Arrow 类型、Parquet 物理类型和逻辑注解。框选多格时，检查器显示选区大小、行号范围和涉及的字段。选中整行时，检查器显示选中行数。

点击页签右侧的密度按钮可切换紧凑与舒适模式。拖动分区栏或检查器的内侧边缘可调整宽度。

### 查找、排序和复制

**查找、排序、全选和复制只作用于当前页。** 查看整个数据集时也按页操作。要跨页保存，请在[导出数据](#桌面版导出)中选择文件、分区或整个数据集。

1. 按 `Ctrl+F` 输入文字，表格只显示匹配行。可选区分大小写、全词或整格匹配。查找覆盖完整值。`Enter` 和 `Shift+Enter` 在匹配行间跳转，`Esc` 退出查找并保留定位。右键单元格可查找相同值。
2. 点击列头排序图标，在降序、升序和原始顺序间切换。按住 `Shift` 点击其他列可追加排序键，数字表示优先级。拖动列边界可调宽度。右键表头可固定到此列、取消固定、自动调整列宽、复制列名或类型。窗口变窄时会临时减少固定列数。
3. 单击行号选中整行。按住 `Ctrl` 增减行，`Shift` 连选。排序后选择跟随原记录，复制按当前显示顺序进行，不含行号。

| 表格获得焦点时 | 操作 |
| --- | --- |
| `Ctrl+A` | 全选当前页可见行 |
| `Esc` 或单击表格左上角的 `#` | 清除当前表格的单元格、区域或整行选择 |
| 拖拽单元格、`Shift` + 单击或 `Shift` + 方向键 | 选择或扩展矩形区域 |
| `Ctrl+C` | 复制单元格完整值，或将所选区域、整行复制为制表符分隔文本 |
| `Ctrl+Shift+C` | 连同列名复制所选区域或整行。只选一格时复制所在整行 |
| 选区内右键或 `Shift+F10` | 保留选区，可将所选区域或整行复制为带列名的 CSV 或 JSON 数组 |
| `Home` / `End` | 跳到当前行首列 / 末列 |
| `Ctrl+Home` / `Ctrl+End` | 跳到当前预览首个 / 末个单元格 |

例如，在示例数据中从第一行的 `city` 拖到第二行的 `country`，按 `Ctrl+Shift+C` 即可复制这两列的列名及上海、东京两行数据。复制整行或区域时，若输出超过 64 MiB，应用会提示缩小选区或按 `Ctrl+E` 导出，并保留剪贴板原内容。

### 桌面版导出

在任一页签选择「文件 → 导出数据…」（`Ctrl+E`）可导出数据记录。在「数据」页选中多格或整行后，也可右键直接导出选区。

| 导出范围 | 保存内容 |
| --- | --- |
| 当前文件、当前分区、整个数据集 | 按源数据顺序导出全部行，跨页读取，忽略当前页的查找和排序。分区和数据集包含目录中的分区字段 |
| 当前页、当前页匹配结果 | 按表格显示顺序导出本页可见记录，保留当前查找和排序的结果 |
| 所选行、所选区域 | 只导出选中的行或矩形区域，保留显示顺序，不包含行号 |

默认优先导出「数据」页的整行或多格选区，其次是当前页匹配结果，否则使用正在预览的文件、分区或全部数据。单击一个单元格不会将导出限制为一格。打开目录时默认预览首个文件，若要保存目录下所有文件，请选择「整个数据集」。

1. 选择范围和格式。点击「导出字段」可搜索、勾选字段。全选、全不选和反选只作用于搜索结果。点击「确定」应用选择。点击「取消」、右上角的 × 或按 `Esc`，会放弃本次字段改动并返回导出设置。切换范围后请重新确认字段。
2. CSV 默认带列名、逗号分隔，使用不带 BOM 的 UTF-8。如需帮助 Excel 识别编码，可在「高级选项」中勾选「UTF-8 带 BOM」。也可关闭列名，或改用制表符、分号。JSON 输出对象数组，可按记录换行缩进。JSONL 每行一个对象。详见[格式说明](#导出数据)。
3. 输入完整保存路径或点击「浏览…」，确认底部的行列范围后点击「导出」。已有文件需确认替换。导出成功后会记住格式和高级选项。

导出在后台分批执行，完整保留长值，不受剪贴板大小限制。未预先统计总行数时，进度区显示已处理行数和写入大小。取消或失败会清理临时文件并保留原目标文件。完成后可查看行列数、文件大小、耗时并打开所在目录。

例如，打开 `city_weather`，按 `Ctrl+E` 并选择「整个数据集」，导出结果包含 896 行、11 列，其中 `date` 和 `region` 来自分区路径。选择「当前文件」则默认导出 32 行、9 列。

### 个性化和更新

「编辑 → 设置」（`Ctrl+,`）可切换中英文、主题、强调色和紧凑或舒适密度。各窗口共享外观设置，查找、排序、选择和面板状态相互独立。Windows 偏好设置及窗口位置、尺寸和最大化状态保存在 `%APPDATA%\ParqForge\config.toml`。再次启动时不会自动重开文件。

在「帮助 → 关于 ParqForge」中选择「检查更新」，可查询 GitHub 最新稳定版本并打开下载页。

## 命令行

运行 `pqx --version` 确认版本，`pqx --help` 列出命令，`pqx cat --help` 查看单个命令的选项。

### 先看目录和字段

```sh
pqx tree city_weather/
pqx inspect city_weather/date=2026-06-01/region=Asia/forecast.parquet
pqx inspect city_weather/ --schema-only --format json
pqx check city_weather/ --max-issues 5
```

- `tree` 递归列出扩展名为 `.parquet` 的文件，忽略大小写，显示大小和可用的创建时间。它只访问文件系统，即使分区布局混杂也可以先查看目录。
- `inspect` 默认输出文本（`--format text`，别名 `table`），也支持 `--format json`。对目录，行数、行组数和文件数是整个目录的总计。字段取路径顺序中的**首个文件**，再追加分区列，压缩与编码来自该文件的首个行组。`--schema-only` 保留文件数和字段信息，省去行数、行组数和存储细节。
- `check` 检查元数据能否读取、字段名、Arrow 类型、可空性、Parquet 逻辑类型和分区布局。它按名称对齐列，允许文件间列顺序不同。它不解码数据页，成功也不能证明所有值均可读取。

检查时请指定**一个数据集的根目录**。分区键重复，或不同文件的分区键名称、数量、顺序不一致时，`check` 立即停止目录发现。同一布局下的多个数据集仍可能被视为一个。元数据问题默认显示前 20 条，`--max-issues 0` 只显示汇总。此选项不限制扫描范围，也不隐藏分区布局错误。

`inspect --format json` 的 `columns[].type` 与桌面版使用相同的[字段类型名](DEVELOPMENT.md#字段类型显示规范)，例如 `string`、`bytes(16)`、`list<float64>`、`timestamp(us, tz=Asia/Shanghai)`。`arrow_type`、`physical_type`、`logical_type` 分别保留 Arrow 类型、Parquet 物理类型和逻辑注解。目录的 `schema_source` 指明代表文件的相对路径，`schema_scope` 为 `first_file`。

### 预览、选列和采样

下面的命令从天气数据集中取首尾各一行。左侧 `#` 是从 1 开始的数据行号，`date` 和 `region` 来自分区路径。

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

要查看[桌面版截图](#桌面版)中的北京记录，可以跳过前 8 行，读取第 9 行。JSON 输出会保留完整的逐小时气温列表。

```sh
pqx head city_weather/ --offset 8 -n 1 --columns city,low_c,high_c,hourly_temp_c --format json
```

跳过前 100 行、放宽列宽或在大目录中采样时，可以这样写。

```sh
pqx head city_weather/ --offset 100 -n 10 --columns city,date,region
pqx tail city_weather/date=2026-06-01/region=Asia/forecast.parquet -n 20 --max-colwidth 60
pqx cat city_weather/ -n 3 --fast
pqx cat city_weather/ --sample 100 --format jsonl
```

| 命令 | 默认写到终端或管道 | 使用 `-o FILE` |
| --- | --- | --- |
| `head` / `tail` | 前 / 后 10 行 | 同样为 10 行 |
| `cat` | 表格取首尾各 5 行，CSV、JSON、JSONL 各 20 行 | **全部行，无行数上限** |
| `cat -n N` | 首尾各 N 行，重叠只输出一次 | 同左 |
| `cat --sample N` | 等概率、不放回抽取最多 N 行，按原始行序输出 | 同左 |

- `-n` 也可写作 `--number`。`head --offset N` 跨文件跳过前 N 行。`--columns` 接受以逗号分隔的顶层字段和分区列，按指定顺序输出，去掉名称两端空白。名称包含逗号或首尾空格时，改用可重复的 `--column "x,y" --column " region"`。两种写法互斥。
- `--sample N` 要求 N 为正数，需要读取所有文件的行数，不能与 `-n`、`--all`、`--fast` 或 `--no-count` 同用。
- **目录很大，只想看几行**　`head`、`tail` 和 `cat` 可加 `--fast`，按需发现分支，以首文件为字段参考。此模式跳过完整计数，可能漏过未访问分区的错误。`cat --fast -o FILE` 必须指定 `-n`。
- **只想跳过计数**　`tail` 和首尾预览的 `cat` 可加 `--no-count`。这仍会枚举整个目录，但可以少读部分文件的行数。`tail` 的结构化输出默认已跳过完整计数。总行数未知时，表格以 `-1` 表示最后一行，`-2` 表示倒数第二行。`cat --no-count -o FILE` 也需要 `-n`。

## 导出数据

```sh
pqx cat city_weather/ --columns city,region,high_c -o exports/rows.csv
pqx head city_weather/ -n 50 --output exports/first.json
pqx cat city_weather/ --sample 100 -o exports/sample.jsonl
pqx cat city_weather/ -n 2 -o exports/ends.txt
pqx cat city_weather/ --all --format jsonl > rows.jsonl
```

`head`、`tail`、`cat` 支持 `-o FILE` 或 `--output FILE`。扩展名决定格式，显式 `--format` 优先。导出目标不能使用 `.parquet` 扩展名。缺少的父目录会自动创建。已有文件需要 `--force`，成功写完后才替换。成功回执写入标准错误流，包含绝对路径、实际行数、列数和文件大小。

**`>` 和管道仍是标准输出**，与 `-o -` 相同。`cat` 需要 `--all` 才会全量输出到标准输出。中途失败时，重定向文件可能只包含部分数据。需要保留原文件时使用 `-o FILE`。

| 格式 | 保存规则 |
| --- | --- |
| `table` 或 `text`（`.txt`） | 列宽上限默认为 30 个半角字符宽度，可用 `--max-colwidth` 调整。保留行号和分块表头，保存时省略首尾间隔行和摘要 |
| `csv`（`.csv`） | 一行表头。空值和空字符串都可能显示为空字段。列表、结构体和映射写成单元格内的 JSON |
| `json`（`.json`） | 对象数组，保留显式 `null` |
| `jsonl`（`.jsonl`、`.ndjson`） | 每行一个 JSON 对象，保留显式 `null` |

CSV、JSON 和 JSONL 不截断长值，不添加行号、省略行或摘要。JSON（含 CSV 内的嵌套 JSON）拒绝非有限浮点数、重复映射键和非字符串映射键。CSV 普通浮点列可以保留非有限值。日期时间转换失败、重复字段等错误会终止导出。错误中的行号按输出顺序从 1 开始。

## Shell 补全

`pqx completions <shell>` 默认将脚本写到标准输出，指定 `-o -` 效果相同。保存脚本时，给 `-o` 或 `--output-dir` 传入**目录路径**。`pqx` 会自动创建缺少的目录，在标准错误流中显示完整文件路径和大小，不会修改 Shell 配置。升级 `pqx` 后，可在原安装命令末尾加上 `--force` 覆盖旧脚本。

### Linux 下的 Bash

如尚未安装 [bash-completion](https://github.com/scop/bash-completion#faq)，Ubuntu 使用 `sudo apt install bash-completion`，RHEL 及其衍生发行版使用 `sudo dnf install bash-completion`。

**所有用户生效**　两个系列的系统补全目录相同。按照 [Linux 安装说明](README.zh-CN.md#linux) 将 `pqx` 安装到 `/usr/local/bin` 后，运行以下命令。

```sh
sudo /usr/local/bin/pqx completions bash -o /usr/share/bash-completion/completions
```

**仅当前用户生效**　改用以下命令即可，无需管理员权限。

```bash
pqx completions bash -o "${XDG_DATA_HOME:-$HOME/.local/share}/bash-completion/completions"
```

两种方式都会生成 `pqx.bash`。新开一个 Bash 会话，输入 `pqx ca` 后按 `Tab`，应补全为 `pqx cat`。如果只想在当前会话中临时启用补全，可运行 `source <(pqx completions bash)`，无需保存脚本。

### 其他 Shell

| Shell | 保存脚本 | 加载方式 |
| --- | --- | --- |
| Zsh | `pqx completions zsh -o ~/.zsh/completions` | 在 `~/.zshrc` 中调用 `compinit` 之前加入 `fpath=(~/.zsh/completions $fpath)`，以便 Zsh 找到 `_pqx`。如尚未初始化补全，再加一行 `autoload -Uz compinit && compinit`。 |
| Fish | `pqx completions fish -o ~/.config/fish/completions` | Fish 会按需加载 `pqx.fish`。如果设置了 `XDG_CONFIG_HOME`，请使用该目录下的 `fish/completions`。 |
| PowerShell | `pqx completions powershell --output-dir ./completions` | 在相同目录运行 `. ./completions/_pqx.ps1`。如需启动时自动加载，将这条命令改用绝对路径后写入 `$PROFILE`。 |
| Elvish | `pqx completions elvish -o ~/.config/elvish/lib` | 使用默认配置时，在 `~/.config/elvish/rc.elv` 中加入 `use pqx`，即可加载 `pqx.elv`。 |

仅在当前 PowerShell 会话中启用补全，可直接运行以下命令。

```powershell
pqx completions powershell | Out-String | Invoke-Expression
```

## 常见问题

### Windows 提示找不到 VCRUNTIME140.dll

如果打开 `ParqForge.exe` 或运行 `pqx.exe` 时提示「由于找不到 VCRUNTIME140.dll，无法继续执行代码」，请安装或修复 [Microsoft Visual C++ v14 运行库](https://learn.microsoft.com/zh-cn/cpp/windows/latest-supported-vc-redist)。以下步骤适用于 MSI 安装版和 ZIP 便携版。

1. 按 **ParqForge 下载包**的架构选择微软官方安装程序。`windows-x86_64` 对应 [x64](https://aka.ms/vc14/vc_redist.x64.exe)，`windows-aarch64` 对应 [ARM64](https://aka.ms/vc14/vc_redist.arm64.exe)。
2. 运行安装程序，选择「安装」或「修复」。如果提示重启，请重启 Windows。
3. 重新打开 ParqForge，或在新终端运行 `pqx --version`。便携版请在解压目录运行 `.\bin\pqx.exe --version`。

### 数据和命令行问题

- **目录中的列比单文件多？** 目录读取会追加路径中的分区列。文件本身的字段不能与分区列重名。
- **为什么预览成功，完整导出却出错？** 预览可能没有读到出错的文件或数据页。先运行 `pqx check city_weather/`，再根据导出错误中的路径和字段缩小范围。
- **脚本如何判断成功？** 退出码 `0` 表示成功，包括下游提前关闭管道。`1` 表示读取、检查或写入失败。`2` 表示参数错误。保存文件时请同时检查退出码，标准错误流也用于正常回执。
