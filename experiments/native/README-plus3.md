# WitchNotion Native Plus 3

[macOS 应用](../../dist/WitchNotion%20Native%20Plus%203.app) · [Windows x64](../../dist/WitchNotion%20Native%20Plus%203.exe) · [原始数据及截图](../../docs/Native-Plus-3-验证.zip) · [上一版记录](README-plus2.md)

这是独立的本地原型，保留 Native Plus 2、CG Compact 和原 10,000 块体验文档。**关闭窗口会丢弃修改。** 不依赖 GPUI、gpdoc、WebView 或系统编辑控件。继续使用平台原生文字排版和现有开源解析库。

## 新增交互

| 场景 | 用法 |
|---|---|
| 行内与块级公式 | 正文段落中输入 `$$x^2$$`，可以和中文及其他行内公式混排。点击表达式进入源码编辑。单独一段输入 `$$$x^2$$$` 转成块级公式。与 CG 相同，使用 LaTeX 和 STIX Two Math。 |
| 混合子块 | ⌘Enter（Windows 用 Ctrl+Enter）添加子块，空子块可用 / 插入表格、分栏、代码、列表、图片或其他类型。⌘] 及 ⌘[ 增减层级，普通段落也可用 Tab 与 Shift+Tab。折叠父块可隐藏后代，拖动同级父块时连同子树移动。 |
| 快捷输入 | 行首输入一至六个 # 加空格、> 加空格、- 加空格、1. 加空格、[x] 加空格或代码围栏加语言和空格。三个连字符创建分隔线。正文支持双星号粗体、单星号斜体、双波浪线删除线、双等号高亮和行内代码。Shift+Enter 插入软换行。 |
| 选区和链接 | 双击普通文本按词选取，双击链接打开。macOS 还支持三击文本单元。保留 ⌘K / Ctrl+K 设置网址、按住主修饰键点击网址、跨块选择、框选和表格矩形选区。只允许交互打开 HTTP(S) 目标。 |
| 剪贴板 | 优先使用应用片段，另支持 HTML、RTF 和纯文本。HTML 导入识别常见内联样式、链接、标题、嵌套列表、表格及引用。解析时不执行脚本或下载远端图片。Windows 补了 CF_HTML 与基础 Unicode RTF 解析，遇到不支持的二进制或编码回退到纯文本。 |

[行内公式](../../target/native/rev3/shots/inline-flow.png) · [嵌套表格](../../target/native/rev3/shots/nested.png) · [HTML 粘贴](../../target/native/rev3/shots/html.png) · [表格合并](../../target/native/rev3/shots/merge.png)

## 与 CG 的对照和限制

核查了 CG 的 [公式规则](../../vendor/gpdoc/plugins/mathematics/src/lib.rs)、[编辑视图](../../vendor/gpdoc/crates/gpdoc/src/view.rs)、[块视图样式](../../src/block_views.rs) 和 [斜杠命令](../../src/completion.rs)。调整了代码字体、引用边距与边线、任务框颜色和表格工具条的间距。行内公式以源码 UTF-16 位置和图文片段映射，选区进入公式时允许直接修改源码。原型的顶层块数包含嵌套新建的独立块，表格单元与列表子行仍归所属块。

仍不能声称所有功能和像素都相同。复杂混排与换行、选区、窗口装饰和菜单受两套布局实现影响。嵌套支持文档层级的复合块，单个表格单元与分栏内部仍主要编辑富文本。HTML 和 RTF 面向常用内容，不能保证任意 CSS、合并表格、外部媒体与办公文档无损往返。Windows 通过 x64 GUI 交叉编译和 PE 头检查，未在实机执行，也未验证真实输入法候选窗或辅助功能全覆盖。

## 实现与计量

- [文档](src/model.rs) 和 [存储](src/store.rs) 通过连续层级范围处理折叠、移动和撤销，避免为折叠子树常驻创建所有编辑对象。[行内排版](src/ui.rs) 以单元内原始 UTF-16 偏移命中。代码仍按整块解析，按逻辑行测量和绘制，跨行样式变化可传播到任意行。
- [macOS 绘制](mac/main.m) 复用位图上下文，以两代有界缓存保留可见文字。只有文本、字体和所有样式字节一致才复用。图层持有的像素在最后一次释放后才进入空闲池，上限 512 KiB。初版省内存但累计 CPU 时间上涨的记录保留在归档 prior-trial。
- [应用配置](mac/build.sh) 通过 [Apple 的 LSEnvironment](https://developer.apple.com/library/archive/documentation/General/Reference/InfoPlistKeyReference/Articles/LaunchServicesKeys.html) 为本应用设置 `MallocSpaceEfficient=1`。这是 [Apple libmalloc 的实现选项](https://github.com/apple-oss-distributions/libmalloc/blob/main/src/malloc.c)，没有修改系统或其他应用的设置。命令行直接启动二进制不会自动继承 Info.plist，探针读取该包配置，另有 Launch Services 实际启动复核。不同 macOS 版本不保证相同收益。
- 测试时使用不抢键盘焦点的真实窗口，绘制光标，每次输入和滚动都验证收到新的绘制。早期一次前台探针收到外部按键并导致首块长度变化，已剔除失败轮次，保留脱敏诊断。为公平比较，上一版采用 Plus 2 编译时的 Rust 静态库与原 macOS 源码，只应用相同的测试窗口策略，未替换已安装的旧版。与上一轮前台报告不能直接相减。
- Apple Silicon macOS 1×，1040 × 817。每个版本每个场景 3 次新进程，按三种配置轮换执行。每轮 150 次中文输入、80 次 208 点滚动，核对 10,000 块和全部编辑结果。常规为 1、5000、10000、1000、1，混合首尾改为 11，代码为 11、5009、9969、1009、11。内存按 macOS 生命周期物理内存高水位计，单位为十进制 MB。CPU 以一个核心满载 100% 计，编辑阶段含定位等待。输入 P95 计至绘制和图层提交返回，不含候选窗、系统合成队列和显示器扫描。
- 像素校验另开 WN_VERIFY 与 WN_STEPS，保存回读与全帧参考缓冲，不计入正常性能组。它们验证新版局部更新与全帧重绘逐字节一致，不能证明 CG 与本版像素相同。25 MB 是此环境下的工作负载目标，不包括截图和逐帧对照工具。高分屏、全屏、长时间积累大历史、大量外部图片或整篇富文本剪贴板都可能额外占用内存。
## 最终版与上一版

箭头左侧为 Native Plus 2，右侧为 Native Plus 3。每项为三次新进程中位数，最高值按各场景的最坏一轮记录。

| 场景 | 空闲 MB | 编辑后 MB | 峰值 MB | 最高 MB | 编辑 CPU | 滚动 CPU | 输入至绘制 P95 ms | 滚动 P95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 常规 | 19.79 → 14.45 | 22.23 → 16.12 | 25.18 → 18.88 | 25.22 → 18.88 | 14.61% → 13.49% | 22.68% → 30.12% | 1.72 → 1.70 | 4.40 → 4.55 |
| 混合代码 | 19.96 → 14.44 | 22.50 → 16.20 | 25.35 → 19.07 | 25.38 → 19.07 | 15.79% → 14.52% | 26.71% → 27.26% | 1.58 → 1.43 | 4.42 → 4.12 |
| 纯代码 | 19.92 → 14.52 | 22.12 → 16.75 | 25.04 → 19.02 | 25.12 → 21.74 | 15.32% → 12.58% | 32.60% → 30.50% | 1.51 → 1.12 | 4.88 → 4.76 |

### 分配器对照

| 同一新版程序 | 常规峰值中位数 MB | 混合峰值中位数 MB | 代码峰值中位数 MB | 各轮最高 MB |
|---|---:|---:|---:|---:|
| 默认分配器设置 | 26.17 | 26.05 | 25.71 | 26.33 |
| 应用包设置 | 18.88 | 19.07 | 19.02 | 21.74 |


9 轮编辑 CPU 时间合计 2401.18 → 2186.54 ms，降低 8.9%。滚动 2248.76 → 2383.73 ms，增加 6.0%。两者共 4649.94 → 4570.26 ms，降低约 1.7%。滚动占用在常规与混合组上升，纯代码组下降。样本小，综合 CPU 的差异低于轮间波动，不能断言任何负载都会省 CPU。新版与旧版每轮输入至绘制 P95 的中位数为 1.42 与 1.53 ms。仅计算同步处理回调返回的 P95 中位数从 0.035 变为 0.039 ms，不代表绘制完成时间。

同一二进制使用不同分配器设置时，内存变化远大于两版代码使用默认设置时的差别。新版默认设置仍超过 25 MB，不能把全部节省归因于新绘制代码。第一轮加入节省空间模式、第二轮加入像素池后，累计 CPU 时间分别曾比当轮对照增加约 5.5% 和 2.7%，中间结果保存在验证包 prior-trial 目录中。最终版本额外缓存了常用中文字体回退和示例图片的缩放结果。

25 项 Rust 测试和 30 项 macOS 窗口检查通过，包括隔离剪贴板读写、公式、嵌套子表格、撤销与整篇验证。30 项检查未启用逐帧回读时的峰值为 19.84 MB。Windows 的基础 Unicode RTF 导入含共享解析器测试，更多复杂目标回落到纯文本。新增 macOS 初始化设置的行为需在其他系统版本上分别复核。

使用系统启动服务直接启动同一应用的代码组，全文验证结束峰值 18.99 MB。长滚动使用相同代码输入，分别向下和向上各 1,100 步、每步 600 点，超过边界时钳制。折返偏移量 487,699 点，最终为 0，全文校验通过，峰值 19.73 MB，结束时 17.99 MB。另有三次独立回读合计 711 帧通过。启动正常可编辑窗口时的三次空闲采样均为 13.56 MiB（约 14.22 MB），同期 RSS 90.16 MiB。RSS 还包含进程映射的文件和共享页，25 MB 目标沿用物理占用口径。

## 本机复现

准备 Rust 1.100.1、Python 3 和 macOS Command Line Tools。Windows x64 额外使用 Zig 0.14.1 和 Rust GNU 目标。从 experiments/native 执行，命令会启动不会取走键盘焦点的测试窗口并覆盖对应的本地测试日志。

```sh
export CARGO_TARGET_DIR="$PWD/../../target/native/rust"
cargo test --locked --release
cargo clippy --locked --release --all-targets -- -D warnings
mac/build.sh
python3 -B bench.py
mac/long-scroll.sh
for group in 0 1 2; do
    MallocSpaceEfficient=1 WN_PROBE=$group WN_VERIFY=1 "$CARGO_TARGET_DIR/../witch-native"
done
rustup target add x86_64-pc-windows-gnu
windows/cross.sh
```

对照脚本还需要上一版基准源文件。项目本机已留在 target/native/rev3/baseline，验证包也包含这一目录。以下脚本在独立目录中重建旧版基准。对照的原始测量使用上一版保留的 Rust Release 库重新链接，旧版 macOS 窗口只应用 [测试焦点隔离](mac/isolate.py)。

```sh
mac/reference.sh
WN_REFERENCE="$PWD/../../target/native/rev3/previous" python3 -B compare.py
```

数据位于 target/native/rev3/paired，previous 是旧版，plus 是新版随包配置，default_alloc 是新版去掉分配器设置的对照。归档中 previous.m、旧版源码和逐轮日志可供复查。Windows 有 [PowerShell 构建脚本](windows/build.ps1) 和 `--self-test` 桌面入口，本轮没有 Windows 实机结果。
