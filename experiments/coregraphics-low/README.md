# WitchNotion CG Lite

[打开本地体验版](../../dist/WitchNotion%20CG%20Lite.app) · [复测证据](../../docs/CG-Lite-性能与画面对照.zip)

这是独立的 macOS 实验版。与原版 CG 共用同一份示例生成器，应用包和构建目录分开。**文档仍只在内存中编辑，退出丢弃本轮修改。** 侧边栏、持久化和数据库不在本轮范围内。

## 测量结论

本机 Apple Silicon、原生 1×、1040 × 817 绘制区域。每组为三轮新进程 Release，表中为各轮对应数值的中位数。原版用上个 CG 版本的原生测试程序复跑。每轮等待首屏稳定，依次定位第 1、5000、10000、1000、1 块，分别输入 30 个中文字符，最后滚动 80 步。代码压力组把首尾两次定位改成第 11 个代码块。各组保留 128 步撤销和完整 10,000 块，编辑后验证全文。常规和代码压力组使用各自独立的文档校验值。

| 指标 | 原 CG 常规 | CG Lite 常规 | CG Lite 含代码修改 |
|---|---:|---:|---:|
| 首帧 ms | 254.1 | 168.5 | 171.9 |
| 初始空闲 MiB | 67.25 | 42.11 | 42.41 |
| 编辑后 MiB | 68.97 | 45.77 | 54.20 |
| 滚动后 MiB | 70.28 | 47.25 | 51.00 |
| 进程峰值 MiB | 73.66 | 49.20 | 56.67 |
| 编辑 CPU 时间 ms | 2,753 | 761 | 787 |
| 滚动 CPU 时间 ms | 1,317 | 467 | 452 |
| 编辑 CPU 平均占用（单核 100%） | 88.4% | 40.9% | 41.9% |
| 滚动 CPU 平均占用（单核 100%） | 97.9% | 58.4% | 56.5% |
| 输入 P95 ms | 20.00 | 10.01 | 10.00 |
| 滚动 P95 ms | 21.36 | 10.00 | 10.00 |

内存为 macOS 进程物理占用。按十进制换算，50 MB 约等于 47.68 MiB。Lite 常规组的编辑后与滚动后读数均小于 50 MB，三次峰值为 48.751、49.314、49.204 MiB，超过十进制 50 MB。代码修改会加载实时语法解析器。三次编辑后读数为 54.204、55.970、52.030 MiB。不能承诺任意内容、不同缩放或长时间使用都在 50 MB 以内。

CPU 时间取进程 CPU 时钟差，占用按 CPU 时间除以该阶段实际耗时估算。编辑阶段含定位与等待。压力脚本连续派发输入和滚动，远高于普通手动操作频率。延迟计到下一帧回调，未包含中文候选窗、人手输入或硬件扫描时间。峰值测到滚动结束，排除后续导出校验文件。当前样本不代表 2×、全屏、大量不同图片或 Windows。

## 关键改动

- 之前空段落提示逐个查询全篇几何信息。现在在完整测量模式下直接遍历当前已排版的块，其他模式保留原有查询。状态栏数据不变时跳过额外刷新。
- 在构建时对相同内容节点生成索引，重复节点以不可变引用复用，修改时各自独立。缓存初始代码的语法标记，仅在语言和源码完全一致时使用。修改后交给 Syntect 实时处理，正则引擎使用 Oniguruma。不同语言的所有边界语法尚未逐一验收。实际用户笔记的重复率和高亮缓存命中率可能更低。
- 每次只使用一块 32 设备像素高的工作区，更新变化的图层。仅剔除与纯白底色完全相同的空白，使用 macOS 的 LZ4 无损压缩。不可压缩时回退到原始字节。不调整字号、窗口、采样精度和预排版范围。
- 保留 CG 原型的适用范围，通用矢量路径、复杂变换和视频未补齐。重复数据和缓存是此示例的真实优势，但其他文档的占用需要另测。

## 验证和复现

八项应用测试通过。覆盖同内容块独立修改、示例序列化、代码高亮与变化后回退、中文预编辑模拟、跨块复制与滚动、块排序、斜杠菜单和表格、图片与 Unicode、128 步撤销重做。真实输入法候选窗未手动验收。

初版缩小预排版范围后出现定位差异，最终恢复了原范围。与历史截图比对时第 1,000 块出现过 13 像素纵向差异。本轮相同环境新进程各取五处图像，排除动态状态栏后非状态栏区域差异均为零。启用 VERIFY_PAINT 的独立检查会重新读取 CGDataProvider 的真实内容，恢复空白边距，再与完整重绘逐字节比较。这类检查本身需要额外内存，不参与计时。调试阶段一次第 11 块定位校验失败，原因未确定。最终三轮代码压力组均通过，早期失败记录单列。

在项目根目录使用 Rust、Command Line Tools 和 Python 3。构建只在 target/cg-low 内修改依赖副本。没有启用 probe 的打包程序不会自动退出。

```sh
experiments/coregraphics-low/build.sh test
experiments/coregraphics-low/build.sh
cd target/cg-low
mkdir -p results
cp ../../experiments/coregraphics-low/check.sha256 results/
cargo build --release --locked --features probe
cp target/release/witch-cg lite
python3 ../../experiments/coregraphics-low/measure.py lite:chunk:1 lite:chunk:2 lite:chunk:3
cargo build --release --locked --features code-probe
mkdir -p code-run/results
cp target/release/witch-cg code-run/code
(cd code-run && python3 ../../../experiments/coregraphics-low/measure.py code:chunk:1 code:chunk:2 code:chunk:3)
```

代码压力组的 SHA-256 单独记录。视觉比对用 probe,pixels 特性，运行时设置 VERIFY_PAINT=1 和 SHOT 前缀。附带的 diffs.swift 对比 old 和 new 两组内置样例截图。
