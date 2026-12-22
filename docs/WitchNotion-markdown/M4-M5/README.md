# WitchNotion Vault · M4 与 M5 本地试用

[macOS 应用](../../../dist/WitchNotion%20Vault.app) · [Windows x64 包](../../../dist/WitchNotion-Vault-Windows-x64.zip) · [上版同步说明](../M2-M3/README.md) · [设计稿](../README.md)

## 三分钟体验

1. macOS 打开 WitchNotion Vault。Windows 解压后用 Start.cmd 带入示例。首次启动创建独立工作空间，含引导页、植物园示例和两篇实际落盘的混合 Markdown 文档。没有迁移或改写现有用户库。
2. 选择「02 · 周末的植物园」。在分栏中编辑文字或改变表格列宽。等右下角显示「已同步到 MD」，点击该状态打开同步文件夹。
3. 外部编辑普通 Markdown，或保留高级区段的围栏、摘要和行号，仅改其中一个未加样式的单元格文字。返回应用核对。编辑经过高亮、页内链接或结构边界时会提示冲突，不能保证任意外部改写都能自动合并。
4. 选左下角「备份与恢复 → 创建完整备份」。看到成功提示后改动页面，再选刚才的备份并确认恢复。恢复后的活动目录会改变，请从应用重新打开同步文件夹。原来在其他编辑器中打开的路径仍指向旧版。
5. 想回退时选择「恢复前备份」。跨工作空间时，将单个 .wnbackup 文件复制到「打开备份文件夹」显示的位置，重新进入面板并恢复。备份包含明文笔记和历史版本，妥善保存，只导入可信来源。

![高级结构示例](garden.png)

![备份面板](history.png)

## 保存与恢复约定

- SQLite 继续存储完整原生结构、附件原图、页面树、索引来源、同步基线和待办。普通 Markdown 沿用保留源码片段、重解析校验、后台发布及故障重放。无需高级结构的原始文档不会因同步被自动插入块标记。
- 标准 Markdown 无法准确还原的分栏、合并表格、嵌套单元格、折叠层级、公式、颜色、高亮和内部链接，使用带 wn1 标识及内容摘要的围栏展示可读文本。多单元格按顺序编号，换行在单元格内转义。原生记录先写入 Notes/.witchnotion/blocks，再发布正文，旧版本仍可定位到旧记录。外部编辑器会把这些区域渲染成代码块，单独复制 .md 不能还原高级排版。导出带有扩展的副本也要携带对应的 .witchnotion 和 assets。
- 重新读取时核对扩展摘要、版本和块结构。可以可靠对齐的单元格文字修改会保留宽度、合并关系和样式。样式前的文字变更按 UTF-16 长度调整范围。遇到撤掉标记、顺序变化、跨越注解或无法保真解析时保护本机原文。扩展文件缺失时可从完整本机结构重新生成，已损坏的同名文件不会直接覆盖。
- Notes/.witchnotion/catalog.json 保存已发布页面的树、图标、封面、位置、文件摘要、按区间编码的块身份和媒体引用。现有页面整数 ID 和块链接沿用。目录重建适合索引与正文一致的副本，只覆盖已同步页面，不能替代含回收站、未发布修改、偏好和冲突历史的完整备份。搜索索引按需重新生成。
- 完整包采用 WNPK0001 格式。清单记录数据库修订、页面数、相对路径、文件长度、各文件和清单的 SHA-256。写入时将同步发布与数据库任务串行化，取数据库一致快照，分块收集 Notes、SyncHistory 和 preferences.json，复核清单、内容和文件集后再原子发布。无效路径、链接、文件写入中断和校验失败会终止操作。内容摘要用于发现损坏，不提供加密或来源认证。
- 恢复先写入全新的 generation 目录，校验数据库、外键、页面树、块、图片和偏好，生成恢复前备份，最后更新 CURRENT。中断前尚未切换的目录不会在下次启动时被自动采用。保留旧目录有磁盘成本。自动完整备份按工作空间重开触发，保留最近七份每日备份，手动备份与恢复前备份单独保留。首次新建工作空间可立即手动备份。
- 试用版默认根目录为 macOS 的 `~/Library/Application Support/WitchNotion Vault` 和 Windows 的 `%LOCALAPPDATA%\WitchNotion Vault`。共享 Backups 位于根目录。工作空间可能包含未发布版本，请不要单独删除数据库、隐藏目录或同步历史。

## 离线迁移

以下命令在仓库根目录运行。目标必须是尚不存在的新目录，迁移前应关闭源工作空间。页面 ID 在工作空间内有效，工具不合并两个库。选择一种来源，示例路径须替换为自己的路径。

```bash
editor="$PWD/dist/WitchNotion Vault.app/Contents/MacOS/editor"
"$editor" --migrate-workspace "/path/to/old-workspace" "/path/to/migrated"
"$editor" --restore-backup "/path/to/snapshot.wnbackup" "/path/to/restored"
"$editor" --rebuild-notes "/path/to/Notes" "/path/to/rebuilt"
WITCHNOTION_HOME="/path/to/restored" "$editor"
```

[实际恢复记录](restore.log)中三条路径均在新目录完成，核对高级结构、内部链接、五万块文件和数据库完整性。另用 M1 与 M3 程序各自创建真实的独立测试库，迁移前后原库文件摘要相同，含 BOM、CRLF、中文、加粗和 emoji 的导出字节一致。

## 测试边界

[测试记录](tests.log) · [同步窗口](sync-window.log) · [备份窗口](uitest) · [修改后](modified.png) · [恢复后](final.png)

macOS 上 93 项默认测试和 2 项显式集成测试通过。另一个旧式对照数据生成器未运行。覆盖真实 Vim、中文输入法、同段冲突、连续 100 次原子替换、缺失扩展、目录重建、历史回滚、附件、偏好、损坏包和异常相对路径。保留原有数据库限额、写锁及交换后中断测试。10,000 / 50,000 块的外部保存到模型更新时间各抽测一次，分别约 384 / 482 ms，本机编辑至文件出现预期长度约 865 / 911 ms，包含防抖和约 20 ms 的轮询粒度，随后核对全部字节。没有实际拔电、写满系统卷或测试所有第三方编辑器。

通过 Clippy 严格检查，旧 local 与 markdown 配置通过 cargo check。macOS 已本地签名并做原生窗口测试。Windows x64 完成交叉编译和 ZIP 校验，尚无真机性能、窗口操作或跨系统互换备份验收结果。

## 性能对照

[初轮探索](first.csv) · [三轮交替短测](final-short.csv) · [首轮长滚动](final-long.csv) · [M3 与 M5 长滚动对照](compare-long.csv)

同一台 Apple Silicon Mac 上使用原生 Release 测试窗口、相同分辨率和渲染模式，M3 为改动前保存的测试二进制。每轮使用全新的临时工作空间，加载相同落盘混合文档，执行 90 次输入与退格、180 次滚动、跳转、修改、关闭和重开。每轮都验证原件未改动，输出的 Markdown 和预期文件逐字节一致。

同步版在保留现有度量缓存容量的同时允许同组内缓存四条记录。1× 纯文本视口分片从 80 点调到 96 点，图片和高倍率仍使用原网格。复用首字墨迹边界和小型颜色缓存。同步线程在文件系统回声未改变状态时跳过唤醒，显式核对仍会返回结果。没有更改 WitchUI SDK。

| 文档 | 版本 | 空闲 MB | 峰值 MB | 180 步 CPU ms | 输入 P95 ms | 滚动 P95 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 10,000 | M3 | 17.48 | 18.58 | 309.53 | 0.203 | 2.251 |
| 10,000 | M5 | 17.56 | 18.71 | 300.59 | 0.301 | 2.154 |
| 50,000 | M3 | 17.16 | 18.35 | 302.72 | 0.332 | 2.029 |
| 50,000 | M5 | 17.06 | 18.33 | 302.81 | 0.257 | 2.050 |

表中为三轮各指标的中位数。内存指 macOS 的 physical footprint，十进制 MB。跳转时取进程截至当时的历史峰值，不含关窗收尾和完整备份恢复的峰值。CPU 为进程在滚动段的累计时间。输入统计原生窗口插入或退格到 displayIfNeeded 调用结束，未测物理键盘到屏幕出帧。万块的滚动 CPU 约降 2.9%，输入 P95 增加 0.098 ms。五万块的滚动 CPU 基本持平，输入 P95 减少约 0.074 ms。初轮探索出现过 20.40 MB 的短测峰值，重复测量有波动，两种规模的指标没有全面改善。

首轮每篇 1,800 步的长滚动峰值分别为 23.15 和 23.61 MB。另一次双样本进程观测中，滚动第 3、15、27 秒默认堆已分配量约为 11.3、11.3、11.4 MiB，CG Raster Data 虚拟区约为 2.52、2.31、2.20 MiB。这组采样不足以确定启动至长滚动之间的全部增长原因，不能承诺稳定在 20 MB 以内。

最终构建又与 M3 交替执行一轮长滚动。10,000 块的峰值从 22.86 MB 到 22.84 MB，50,000 块从 23.58 MB 到 23.43 MB。滚动段累计 CPU 时间分别从 1.82 秒到 0.94 秒、从 2.34 秒到 2.58 秒。五万块这轮增加约 10.3%。同一版本多轮间也有明显波动，不宜将一次变化视为稳定收益。旧版同期也超过 20 MB。短测与首轮长测后调整了恢复路径分隔符、出错重试和嵌套文本处理，交替长测及窗口验收使用了最后的构建。

## 复现

使用原仓库的 Rust、Skia、macOS 原生工具链和 Windows Zig 交叉工具链。下列命令从 experiments/native 执行，WN_MD_BASELINE 指向保留的 M3 测试程序，同目录需有运行依赖。

```bash
export WN_SYNC=1
bash markdown/build.sh test
cargo test --release --locked --features mdsync --lib
WN_SYNC_FIXTURES="$PWD/../../target/wn-sync/samples" cargo test --release --locked --features mdsync --lib synced:: -- --ignored --test-threads=1 --nocapture
WN_MD_BASELINE="$PWD/../../target/wn-plus/before" ROUNDS=3 python3 markdown/bench.py
WN_MD_BASELINE="$PWD/../../target/wn-plus/before" ROUNDS=1 python3 markdown/bench.py --long
bash markdown/build.sh app
bash markdown/windows.sh
```
