# WitchNotion 中文渲染对照实验

[交互对照页和性能数据](../../../../docs/WitchNotion-render-lab/index.html) · [macOS 实验版](../../../../dist/WitchNotion%20Render%20Lab.app)

这是一个独立的 macOS 实验宿主，默认打开 D 和行首校正。用底栏或 ⌘1–⌘4 切换模式。⌘G 切换参考线，⌘L 切换行首校正。默认数据目录为 `~/Library/Application Support/WitchNotion Render Lab`。仅开发者指定 `WITCHNOTION_HOME` 时覆盖。实验模式与校正选项只保留在内存。原应用和 WitchUI SDK 不需安装 Skia。

## 控制变量

中文正文固定使用 PingFang SC Regular，16 点，24 点行高。加粗用 Semibold。保留相同的中英文混排、原有等宽代码、编辑器选区与输入法处理。页头、侧栏和工具栏只用来操作，未参与字形对比。4 个模式都使用 Core Text 的断行和 UTF-16 命中结果。校正只在绘制时轻微左移留白过宽的首个汉字，不改正文内容和字符前进宽度。

| 模式 | 绘制与缓存 |
| --- | --- |
| A | Core Text，复用 56 点分片 |
| B | Core Text，直接在单张可见正文位图上重绘，版本号为 0，跳过分片复用。系统窗口仍由 Core Animation 合成 |
| C | 共享换行结果，使用 TextKit 1 的 NSTextStorage、NSLayoutManager 和 NSTextContainer 逐行布局绘制。继续复用分片 |
| D | Core Text 提供字形与位置。Skia CPU 光栅化苹方字形并直接写入分片的 BGRA 像素。字体缓存上限设为 384 KiB。非苹方、复杂方向字形及不兼容位图回退 Core Text |

Skia 使用 [SkiaSharp 原生 macOS 库](https://www.nuget.org/packages/SkiaSharp.NativeAssets.macOS/3.119.1) 的 C 接口，未引入 .NET、浏览器进程或 Chromium 的排版引擎。构建时校验固定版本包的 SHA-256，并把许可证和第三方声明放入应用 Resources/licenses。原生宿主副本在 target/wn-render 中生成。

## 复测

在 experiments/native 目录使用项目的 macOS Rust、Python 与 Apple Clang 工具链。像素脚本需要本机 1190 × 785 的 1× 测试窗口和 Chromium headless shell。可设置 `CHROME_HEADLESS_SHELL` 指向本机可执行文件，或使用 Playwright 已缓存的版本。实际体验应用无需 Chromium。

```sh
mac/render-lab/build.sh test
bash mac/render-lab/check.sh
python3 mac/type-lab/bench.py --render
python3 mac/type-lab/bench.py --render --long
python3 mac/type-lab/bench.py --render --long --reverse
mac/render-lab/build.sh app
open "../../dist/WitchNotion Render Lab.app"
```

- 111 个首字使用固定后缀，关闭、开启校正分别截图。仅比较首个字框以外的像素是否受调整影响。像素命中比例不代表主观审美评分。
- 浏览器样张取 Chromium 159 的第一个苹方列，比较后缀 13 个中文字符和标点，每行取 208 × 18 像素绿色通道的绝对差均值。允许搜索 ±3 像素垂直位移，实际最佳位移均为 0。后缀在各行重复，不能将其视作 111 份独立文本。未测量真实 Notion 客户端。
- 像素检查覆盖重复行、29 点滚动和回滚，排除光标闪烁及滚动条。1× 和 2× 离屏测试覆盖软换行、换段、混合字重、光标与选区命中。中文输入法通过原生接口模拟预编辑、取消、替换与重开，不含真实选词延迟。未在物理 2× 屏幕或 Windows 上实测。
- CSV 模式从 0 到 3 对应 A 至 D。短测按四种顺序轮换。长测对 A、D 正反序各跑一次。每次新建进程与临时工作空间，计时不截图，内存采用进程截至跳转后的物理占用峰值。不同模式在同一进程内切换时可能额外保留字体与布局缓存。
