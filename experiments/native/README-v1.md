# WitchNotion Native · 自研 UI 与编辑器第一阶段

[macOS 应用](../../dist/WitchNotion%20Native.app) · [Windows x64](../../dist/WitchNotion%20Native.exe) · [基准数据和截图](../../docs/Native-双平台原型验证.zip) · [上一版对照](../coregraphics-compact/README.md)

**这是体验文档，关闭窗口会丢弃修改。** 应用与 CG Compact 分开，未改变旧项目和旧版应用。共享代码使用原项目的[万块生成器](../../src/fixture.rs)和[示例图片](../../src/session-plan.png)。不依赖 GPUI、gpdoc、WebView 或现成编辑控件。依赖清单见 Cargo.lock，运行时用 serde_json 解码数据，unicode-segmentation 识别字素，构建时用 png 解码示例图。

## 操作

- 顶部可跳到开头、第 1,000、第 5,000 块和末尾。向下滚动到第 11 块可以试写 Rust 代码。在空段落输入 /，通过鼠标或上下键和回车选块。Esc 取消。点击任务方框或折叠三角，拖动左侧手柄调整块顺序。
- 可用鼠标在一个文本单元内选择，方向键移动，Shift 加左右键扩选。段落回车拆分、行首退格合并。代码块内回车换行，表格内 Tab 切换单元格。macOS 用 ⌘，Windows 用 Ctrl，配合 B、I 设置粗斜体，Z 撤销，Shift 加 Z 重做，C、X、V 操作纯文本剪贴板。
- 页脚显示当前视口首块和排版数量。macOS 另显示最近编辑至绘制耗时与绘制时读取的内存，不持续轮询。内存单位是十进制 MB。

## 双平台设计

| 模块 | 职责 |
|---|---|
| [Rust 文档](src/model.rs) | 自研块、单元、样式区间、UTF-16 与 UTF-8 映射、字素编辑、128 步撤销重做。未改动且能原样引用的字符串借用只读输入，发生编辑时获得独立内容。树状数组定位滚动位置，单个高度修正和查找均为 O(log n)，结构变更当前重建索引。 |
| [Rust 界面](src/ui.rs) | 定义工具栏、块布局、可见范围、富文本绘制指令、基础 Rust 词法着色、菜单、点击区域和拖动目标。 |
| [跨平台接口](native.h) | 系统同步返回测量高度、命中位置、光标矩形。布局坐标使用逻辑单位，文本位置使用当前单元内 UTF-16 偏移。借用指针仅在回调期间有效。每个编辑器由所属窗口线程驱动。 |
| [macOS](mac/main.m) | AppKit 单视图，接入 [NSTextInputClient](https://developer.apple.com/documentation/appkit/nstextinputclient)，通过 [Core Text 行命中](https://developer.apple.com/documentation/coretext/ctlinegetstringindexforposition(_:_:)) 定位字符。上限 96 项的排版缓存，Core Graphics 位图按实际比例提交 CALayer。 |
| [Windows](windows/main.cpp) | Win32 消息循环，Direct2D 软件绘制，[DirectWrite 命中](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-idwritetextlayout-hittestpoint)，[IME 组合消息](https://learn.microsoft.com/en-us/windows/win32/intl/wm-ime-composition)，候选窗位置、剪贴板和每显示器 DPI。 |

## 实测

Apple Silicon macOS，1×，绘制区 1040 × 817。以下内存为进程 phys_footprint 及其生命周期峰值，不以 RSS 判定。每个场景 3 次全新进程，场景轮换顺序。每次等待首屏稳定后定位 5 次，每处输入 30 次“测”，再滚动 80 次，每次 208 点。每一步都断言执行了绘制。最后独立重新解析并逐块核对全部 10,000 个块、单元文字、样式和状态。汇总为各轮中位数，末列为各轮最高值。

| 场景 | 空闲 MB | 编辑后 MB | 滚动后 MB | 峰值 MB | 最坏峰值 MB |
|---|---:|---:|---:|---:|---:|
| 常规 | 28.80 | 33.62 | 33.24 | 38.62 | 38.93 |
| 混合代码 | 28.84 | 30.85 | 31.75 | 38.86 | 38.90 |
| 纯代码 | 28.54 | 30.57 | 31.56 | 38.77 | 38.86 |

| 场景 | 编辑 CPU 毫秒 | 滚动 CPU 毫秒 | 编辑 / 滚动占用 | 输入处理 P95 毫秒 | 输入至位图提交 P95 毫秒 |
|---|---:|---:|---:|---:|---:|
| 常规 | 541.49 | 347.51 | 31.57% / 39.05% | 0.526 | 4.050 |
| 混合代码 | 526.68 | 276.17 | 30.57% / 30.83% | 0.655 | 3.920 |
| 纯代码 | 470.42 | 296.38 | 27.10% / 32.59% | 0.693 | 3.482 |

- 常规定位顺序为 1、5000、10000、1000、1。混合代码将首尾改成 11。纯代码为 11、5009、9969、1009、11，文档仍包含 313 个代码块及全部混合内容。CPU 占用以单核满载 100% 计算，编辑阶段含定位。间隔目标 10 毫秒，系统实际调度有波动。样本较少，纯代码单轮编辑 CPU 时间范围 290 至 519 毫秒。
- 上轮 CG Compact 同文档纯代码编辑后 41.58 MB，滚动结束时峰值中位数 44.75 MB。新版分别低约 26% 和 13%。新旧两版比较截至滚动结束，旧版额外导出 JSON，新版逐块校验。旧版以 GPUI 下一帧回调计时，新版从系统文本提交入口计至同步绘制及图层内容更新返回，未计入显示器扫描、合成器排队与真人选词。功能覆盖、调度方式也有差异，CPU 和延迟只作方向性参考。
- 探索阶段单轮纯代码峰值依次为默认视图 103.29 MB、整帧位图 38.65 MB、增加文字缓存 39.18 MB、条带提交 41.76 MB、LZ4 40.06 MB。后两者引入了额外缓冲，压缩方案还增加 CPU 时间。最终采用整帧位图、排版缓存和只读文字复用。每个 1× 原始整帧约 3.4 MB，在 2× 会增至约 13.6 MB，下一轮应优先验证 2× 下的内存，再评估局部工作区。
- Rust 7 项测试、macOS 原生窗口 8 项检查通过，包括模拟预编辑、中文与表情提交、撤销、选区、表格命中、单元切换、跳转和斜杠菜单。Windows 已交叉编译为 PE32+ GUI x64，未在 Windows 桌面实际运行。不能据 macOS 数字推断 Windows 性能。
- 同原型相比，尚缺跨块选区、复杂嵌套编辑、多语言完整语法解析、外部图片导入、通用表格增删行列、持久化及完整辅助功能。当前图片只展示内置样例，表格针对三列设计，方向键按逻辑行移动，预编辑和选择范围限于当前单元。字体、换行和布局与 CG Compact 有差异。未验收高分屏、超长单块、真实输入法候选窗或长时间运行。不能将内存结果当作完整替换版的上限。

## 复现

在本目录用 Rust 1.100.1、macOS Command Line Tools 和 Python 3 运行。基准会逐次打开临时窗口并写入 target/native/results。

```sh
export CARGO_TARGET_DIR="$PWD/../../target/native/rust"
cargo test --release --locked
cargo clippy --locked --release --all-targets -- -D warnings
mac/build.sh
python3 bench.py
```

Windows x64 交叉编译使用 Zig 0.14.1 与 Rust GNU 目标。Windows 宿主亦提供 [PowerShell 构建脚本](windows/build.ps1)，该脚本尚未在本机执行。

```sh
rustup target add x86_64-pc-windows-gnu
windows/cross.sh
```

Windows 桌面运行以下命令可检查首帧、跳转、150 次代码输入、80 次滚动和历史往返。进程退出码 0 表示通过，1 至 3 表示初始化失败，10 至 13 表示窗口、绘制或定位异常，14 至 15 表示文档校验失败。

```powershell
Start-Process -FilePath '..\..\dist\WitchNotion Native.exe' -ArgumentList '--self-test' -Wait -PassThru | Select-Object ExitCode
```
