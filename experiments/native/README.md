# WitchNotion Native Plus 4

## 当前构建使用 WitchUI

[框架](../../WitchUI/README.md) · [第一阶段验收](../../docs/WitchUI-第一阶段.md) · [macOS](../../dist/WitchNotion%20WitchUI.app) · [Windows](../../dist/WitchNotion%20WitchUI.exe)

在本目录运行 `bash mac/build.sh` 或 `bash windows/cross.sh`。Windows 本机可运行 windows/build.ps1。输出名称已改为 WitchNotion WitchUI，保留原 Plus 4 安装包作基线。框架与本目录需保持当前相对路径。运行 `python3 -B compare_witchui.py` 可对比两个版本。下方为接入前的历史记录，旧脚本和版本名按该时点保留。

## 原版 Native Plus 4 记录

[macOS 应用](../../dist/WitchNotion%20Native%20Plus%204.app) · [Windows x64](../../dist/WitchNotion%20Native%20Plus%204.exe) · [数据、截图与校验记录](../../docs/Native-Plus-4-验证.zip) · [上一版](README-plus3.md)

保留原 Native Plus 3、CG Compact 和相同的 10,000 块示例。**应用仍在内存中编辑，退出会丢弃本轮修改。** 共享 UI 和编辑模型使用 Rust，不引入 GPUI、WebView 或 gpdoc 运行时。

## 可以直接试用的变化

- 表格或分栏单元格右下角出现 ↗ 时点击，或者在单元内按 ⌘Shift+Enter / Ctrl+Shift+Enter，展开为独立块编辑区域。在空单元内输入 / 也能进入。可以在其中创建任务、表格、分栏、代码、公式和图片。Esc 或左上角返回上一层，保留嵌套结构，外层撤销可回退这次修改。
- 外层展示带样式的摘要。与 CG 的原位块编辑仍有不同，尤其是深层表格、图片与公式。摘要呈现文本、任务状态和标记，完整编辑在展开区域进行。原文档中的 ⌘Enter / Ctrl+Enter 仍然创建文档层级的子块。
- 横向拖动分栏分隔线调整比例，表格恢复 CG 的边框与表头颜色。复制粘贴 HTML 表格会处理 rowspan、colspan 以及单元内的子块。表格沿用最多 12 列的原型限制。不支持任意 CSS、脚本执行或远程资源加载。
- 拖动右侧滚动条可以快速定位。表格入口与调整列宽的命中区分开。保留链接、提及、行内公式、格式浮动栏、Markdown 输入规则和 128 步历史等功能。

## 优化方法

1. [共享视口](src/ui.rs) 单独发送滚动条绘制命令。[macOS 后端](mac/main.m) 将它放在独立图层，正文移动时按绘制命令和坐标比较，仅在确认内容相同且像素对齐时移动原图层。滚出边缘的图层可裁切保留。没有缩小窗口、关闭高亮或跳过输入帧。
2. 重复使用字体和颜色对象。短文本先按字体实际宽度判断能否单行显示，需要折行时仍经过 Core Text 断行器。用户输入和可见区域的样式继续参与缓存键。
3. [构建期](build.rs) 产生块索引、UTF-8 只读池及 UTF-16 样式范围，[滚动时](src/store.rs) 只解码新露出的块。独立的 JSON 源仍用于逐块核验。普通无样式输入使用局部字符串替换。
4. [语法着色](src/syntax.rs) 对 Rust 采用 Tree-sitter，其他语言仍使用 Syntect，延续原颜色方案。测试逐项比对了原始文档中 313 个 Rust 代码块的着色结果。编辑后的异常语法和所有语言没有作全量等价验证。
5. 应用配置保留 MallocSpaceEfficient，增加 MallocMaxMagazines=1 和 MallocNanoZone=0，分别缩减分配区数量和调整小对象分配路径。配置只在新版 macOS 应用内生效，未改系统设置。相关选项依赖 [Apple libmalloc 的实现](https://github.com/apple-oss-distributions/libmalloc/blob/main/src/malloc.c)，不同机器和系统版本可能有不同表现。直接运行可执行文件的测试脚本读取各自 Info.plist 的设置，另用系统启动服务检查应用包。

## 性能验收口径

Apple Silicon macOS，原生 1×，编辑绘制区域 1040 × 817。相同的 10,000 个混合内容块，非抢焦点真实窗口。每个场景每版 3 个新进程，顺序交替。每轮定位 5 次，每处输入 30 次“测”，再滚动 80 步，每步 208 点。常规定位为 1、5000、10000、1000、1，混合代码组首尾换成 11，纯代码组为 11、5009、9969、1009、11。

进程峰值为 macOS 生命周期物理内存高水位至全文校验结束，单位十进制 MB。RSS 另含文件映射等内容。CPU 以进程 CPU 时间除以阶段墙钟时间估计，单核满载为 100%。输入 P95 计至绘制与图层提交返回，不含真实输入法候选窗和屏幕扫描。每个动作都检查发生绘制，末尾对整篇文档核对。

## 同机复测

左侧为 Native Plus 3，右侧为 Native Plus 4。每项是 3 轮新进程的中位数，最高峰值取各组最坏一轮。

| 场景 | 空闲 MB | 最高峰值 MB | 编辑 CPU | 滚动 CPU | 输入 P95 ms | 滚动 P95 ms |
|---|---:|---:|---:|---:|---:|---:|
| 常规 | 14.78 → 12.73 | 23.00 → 18.06 | 15.61% → 9.75% | 27.48% → 17.13% | 1.63 → 1.21 | 4.30 → 2.63 |
| 混合代码 | 14.55 → 12.57 | 19.15 → 16.06 | 15.42% → 7.21% | 26.05% → 10.83% | 1.66 → 1.17 | 3.84 → 1.91 |
| 纯代码 | 14.55 → 12.81 | 23.04 → 15.98 | 14.52% → 7.32% | 26.82% → 10.80% | 1.56 → 1.06 | 3.90 → 2.04 |

9 轮编辑 CPU 时间合计 2015.68 → 1205.41 ms，降约 40.2%。滚动 CPU 时间合计 1802.66 → 1071.30 ms，降约 40.6%。同一场景的不同进程间波动较大，三个样本的中位数不代表每次都能获得相同加速。常规、混合、纯代码的滚动 P95 均降低。

### 滚动和输入交错

[交错探针](mac/interleaved.py) 分别链接两版原有的 Release 库，保留各自原生输入和绘制实现。每次代码输入前先交替上下滚动 64 点，要求先完成一次绘制，再计输入和下一次绘制。每版 3 轮，每轮 150 对操作，最后仍执行 80 次连续滚动和全文验证。

| 中位数 | Plus 3 | Plus 4 |
|---|---:|---:|
| 输入 P95 ms | 1.2307 | 0.9876 |
| 滚动 P95 ms | 1.9570 | 1.5856 |
| 交错阶段 CPU 时间 ms | 395.99 | 335.70 |
| 各轮最高峰值 MB | 19.45 | 16.78 |

### 内存边界与功能验证

41 项 macOS 窗口检查包含全文取字、富文本、公式、合并、嵌套、分栏、撤销和滚动条定位，正常模式峰值为 16.39 MB。通过系统启动服务打开的独立代码探针峰值为 16.32 MB。Rust 29 项测试与严格 Clippy 通过。另开 WN_VERIFY 的 3 组检查共 711 帧，逐字节比较图层实际内容与本版整帧重绘。截图和校验缓冲本身需要额外内存，独立运行，未纳入用户负载统计。检查通过不代表和 CG 每个像素相同。

长距离测试在纯代码输入 150 次后，以每步 600 点向下再向上共滚动 2,200 次。Plus 3 对照跑了 1 轮，峰值 25.0850 MB。Plus 4 跑了 3 轮，峰值分别是 19.9896、19.2687、18.3348 MB，均到达底部并回到偏移 0，全文校验通过。归档中的 long.log 是 distance/plus1.log 的副本。早期调参阶段超过 20 MB 的记录保存在 prior-trial 目录。

通过 Finder 同样的系统启动方式另开日常窗口，启动后 4 次外部采样的物理占用为 16.02 MiB（16.80 MB），当时峰值 16.20 MiB（16.99 MB），RSS 为 86.08 至 86.25 MiB。外部采样文件 live.csv 使用 MiB。此处前台窗口与自动测试的窗口激活状态不同，不能直接拿探针空闲值当作实际使用值。

**20 MB 的目标仅在本机以上指定操作的物理占用口径下达到，余量约 10 KB。** 没有设置内存硬上限。高分屏、大窗口、大图片、复杂粘贴和长时间自由编辑仍可能超过目标。Windows x64 已交叉编译并检查 PE 架构及 GUI 子系统，尚未实机验证 Windows 的样式、输入法及性能。CG 的原位嵌套编辑、复杂 Office HTML 的无损往返和平台字体细节仍有差距。

## 复测

在本仓库 experiments/native 目录运行以下命令。对比脚本使用 dist 下保留的两个应用包。交错探针还使用 target/native/rev4/base 中的上版源码和同级 previous.a，后者可以通过 WN_PREVIOUS_LIB 指定。Windows 构建需要 Zig 在 PATH 中或设置 ZIG 为其路径。

```bash
export CARGO_TARGET_DIR="$PWD/../../target/native/rust"
cargo test --release --locked
cargo clippy --release --locked --all-targets -- -D warnings
mac/build.sh
python3 -B compare.py
mac/long-scroll.sh
python3 -B mac/interleaved.py
rustup target add x86_64-pc-windows-gnu
windows/cross.sh
```
