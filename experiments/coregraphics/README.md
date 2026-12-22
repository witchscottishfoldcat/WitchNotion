# WitchNotion CG · macOS 交互实验

[打开独立体验版](../../dist/WitchNotion%20CG.app) · [测试证据](../../docs/CG-交互验证.zip)

与 Metal 版使用不同的包标识。文档在进程内编辑，关闭即重置。可跳到第 5,000 块和末尾编辑，回到开头检查修改，选中文字加粗，在空段落输入 `/table` 插入表格。可在块左侧拖动手柄。系统剪贴板里的文字和图片、输入法的组合文本、查找光标位置继续走 gpdoc 的原有输入路径。

## 实现

保留 GPUI 的 macOS 窗口、Core Text 排版、字形、事件和 gpdoc 的完整文档模型。macOS 平台层将场景中的字形遮罩、图片、背景、描边、下划线与阴影在 CPU 合成，以 CGImage 交给 CALayer。每 32 个设备像素为一条水平区域。逐缓冲记录各区域的绘制命令，只重绘发生变化的区域。系统释放图片后才复用像素内存。图片交给系统时保持窗口的原生像素尺寸。

沿用内存实验中的分批加载、单块差量历史与样式共享。原特性和项目主程序保持独立。构建脚本从本地 Cargo 缓存复制 gpui_platform_macos 0.3.0 并只修改工作副本。维护时修改本目录的 renderer.rs 和补丁。target/c-interactive 是可再生工作目录。

## 复测

从项目根目录执行以下命令，需要 macOS、Rust、Python 3 和 Command Line Tools。

```sh
experiments/coregraphics/build.sh test
experiments/coregraphics/build.sh
cd target/c-interactive
mkdir -p results
cp ../../experiments/coregraphics/check.sha256 results/
cargo build --locked --release --features probe
cp target/release/witch-cg CG
python3 ../../experiments/coregraphics/measure.py CG:chunk:a CG:chunk:b CG:chunk:c
cargo build --locked --release --features probe,pixels
cp target/release/witch-cg checked
VERIFY_PAINT=1 TRACE=1 SHOT=results/new python3 ../../experiments/coregraphics/measure.py checked:chunk:verify
```

测量模式只在临时窗口中运行，自动退出。每轮 150 次中文插入，80 次滚动。输入用 gpdoc 原生输入接口模拟，计至下一帧回调，不等同于真实键盘和输入法端到端延迟。状态栏的“编辑绘制”从编辑通知计到排版结果提交，口径不同。VERIFY_PAINT 额外计算完整帧逐字节校对，性能统计不包含该轮运行。

## 本机结果与限制

Apple Silicon，1040 × 817，1×。三轮独立 Release 进程，各指标取三轮中位数。对照用前轮 A 的同一份混合文档、相同动作和数据校验，非同时运行。

| 指标 | Metal 对照 | CG 可交互版 |
|---|---:|---:|
| 初始空闲 | 98.41 MiB | 67.33 MiB |
| 编辑后 | 95.19 MiB | 69.24 MiB |
| 滚动后 | 96.50 MiB | 69.67 MiB |
| 进程峰值 | 100.66 MiB | 73.38 MiB |
| 编辑阶段累计 CPU | 2440 ms | 2749 ms |
| 滚动阶段累计 CPU | 1119 ms | 1323 ms |
| 输入响应 P95 | 18.52 ms | 22.05 ms |
| 滚动响应 P95 | 18.29 ms | 20.69 ms |

6 项测试覆盖单文档历史、中文预编辑模拟、跨区选择复制、拖拽、命令菜单、图片与 Unicode、128 步撤销重做。未用系统拼音输入法手动核对候选窗。独立校验轮的 251 帧局部与完整绘制一致。和 Metal 对照时，排除动态状态栏后，五处取样中有四处差异在 94 至 1,039 像素之间。第 1,000 块的纵向定位相差 13 像素，导致整幅差异明显。尚未通过逐像素验收。

这套绘制代码只覆盖当前体验文档的实际场景。阴影、圆角、采样和抗锯齿有近似处理。任意矢量路径、渐变、旋转精灵、视频及原生子视图等不属于已支持的通用绘制能力。主压力测试中没有记录未处理的场景批次。未验证 2×、Windows、长时间大量粘贴图片的缓存占用。与此前 59 MiB 的定点绘制实验相比，此版本保留了完整输入与界面开销，仍未达到 50 MiB 或 20 ms 输入 P95 目标。
