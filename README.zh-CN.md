# WitchNotion

[English](README.md) · 简体中文

WitchNotion 是基于 Rust 和 [WitchUI](https://github.com/witchscottishfoldcat/WitchUI) 的本地优先笔记应用。支持块编辑、页面树、全局搜索、Markdown 双向同步、原生高级格式、完整备份与交互动效。

[当前编辑器源码](experiments/native/src/local) · [同步与冲突](docs/WitchNotion-markdown/M2-M3/README.md) · [备份与迁移](docs/WitchNotion-markdown/M4-M5/README.md) · [动效体验](docs/WitchNotion-markdown/Motion/README.md)

![WitchNotion 原生编辑器](docs/WitchNotion-markdown/M4-M5/garden.png)

## 下载安装

[macOS Apple Silicon 版](https://github.com/witchscottishfoldcat/WitchNotion/releases/download/v0.6.0/WitchNotion-0.6.0-macOS-arm64.dmg) · [Windows x64 安装程序](https://github.com/witchscottishfoldcat/WitchNotion/releases/download/v0.6.0/WitchNotion-0.6.0-Windows-x64-Setup.exe) · [安装说明与校验](docs/releases/v0.6.0.md)

Mac 版使用临时签名，未经 Apple 公证。Windows 版未签名。请核对下载来源和校验值。可在「设置 → 关于与更新」检查新版，启动自动检查默认关闭。

## 获取与运行

使用子模块锁定 WitchUI 0.9.1 的对应提交。已克隆的仓库可以运行 `git submodule update --init --recursive` 补齐依赖。

```sh
git clone --recurse-submodules https://github.com/witchscottishfoldcat/WitchNotion.git
cd WitchNotion
cargo run --manifest-path experiments/native/Cargo.toml --release --locked --features mdsync --bin editor
```

使用当前稳定版 Rust 和目标平台的原生编译工具链。macOS 需要 Xcode Command Line Tools，Windows 原生构建需要 MSVC C++ 工具和 Windows SDK。当前应用的 Cargo 工作区在 `experiments/native`，仓库根目录保留早期 GPUI 原型。

## macOS 体验版

安装 Python 3 后，在仓库根目录执行以下命令。首次构建会下载并校验 SkiaSharp 的原生渲染库。Motion 使用独立的体验工作空间。

```sh
WN_SYNC=1 WN_MOTION_PREVIEW=1 bash experiments/native/markdown/build.sh app
open "dist/WitchNotion Motion.app"
```

## 测试与数据

```sh
cargo test --manifest-path experiments/native/Cargo.toml --release --locked --features mdsync --lib
```

Markdown 正文可用外部编辑器修改。高级格式依赖隐藏目录 `.witchnotion`，跨工作空间迁移请用应用内的「备份与恢复」。仓库包含源码、示例和验证记录。文档中指向 `dist/` 的路径由本地构建生成。旧版实验压缩包未纳入仓库。

## 历史版本与实验

### WitchNotion · 本地工作空间

启动 macOS 版（本地构建） · Windows x64（本地构建） · [使用、数据与测试说明](experiments/native/README-local.md)

该阶段基于 WitchUI 0.9.1，支持页面树、SQLite 存储、自动保存、图片、富文本剪贴板、页面引用、备份恢复和全局搜索。使用 `cargo run --manifest-path experiments/native/Cargo.toml --release --locked --features local --bin editor` 启动。下方是历史原型与框架实验记录。

## WitchUI 0.5 · 图层合成与图片特效

图层实验室（本地构建） · 曲线画布（本地构建） · [开发说明](https://github.com/witchscottishfoldcat/WitchUI/blob/05e0df462eccf6bf4884f9f779b02cb64f93c062/README.md) · [验收记录](docs/WitchUI-M2.md)

进入 WitchUI 后执行 `cargo run --locked --release --features studio --example studio`。图层实验室可加载本地 PNG、JPEG 或 SVG 图案。

## WitchUI 0.4 · 曲线画布

macOS 体验（本地构建） · Windows x64（本地构建） · [接口说明](https://github.com/witchscottishfoldcat/WitchUI/blob/05e0df462eccf6bf4884f9f779b02cb64f93c062/README.md) · [M0 / M1 验证记录](docs/WitchUI-M0-M1.md)

进入 WitchUI，运行 `cargo run --release --locked --features vector --example canvas`。画布支持滚轮缩放、自由平移、拖动节点、调整曲线和撤销重做。

## WitchUI 0.3 · 多窗口与渲染预算

任务工作台（本地构建） · Windows x64（本地构建） · [开发指南](https://github.com/witchscottishfoldcat/WitchUI/blob/05e0df462eccf6bf4884f9f779b02cb64f93c062/README.md) · [验收报告](docs/WitchUI-第三阶段.md)

⌘N 或 Ctrl+N 打开独立工作台，⌘W 或 Ctrl+W 关闭当前窗口。示例修改保存在各自窗口的内存中。

## WitchUI 0.2 · 通用布局与组件

[开发指南](https://github.com/witchscottishfoldcat/WitchUI/blob/05e0df462eccf6bf4884f9f779b02cb64f93c062/README.md) · 任务工作台（本地构建） · Windows x64（本地构建） · [验证报告](docs/WitchUI-第二阶段.md)

进入 WitchUI 运行 `cargo run --release --locked --example desk`。示例提供一万条内存任务，可通过搜索、筛选、新建、编辑和切换行高体验控件。退出时修改会丢弃。

## WitchUI 第一阶段

[独立框架与示例](https://github.com/witchscottishfoldcat/WitchUI/blob/05e0df462eccf6bf4884f9f779b02cb64f93c062/README.md) · [编辑器接入](experiments/native/README.md) · [性能验证](docs/WitchUI-第一阶段.md)

WitchUI 是独立 Cargo 工作区。进入 WitchUI 目录运行 `cargo run --release --example queue`，即可打开 10,000 行任务队列。编辑器继续使用专用宿主，和示例共用绘制协议、原生渲染器及行高索引。

## 早期 GPUI 原型

macOS 的本地体验版使用 Rust、GPUI 0.3 和 gpdoc 0.4，在一个窗口中打开 10,000 个可编辑的顶层内容块。列表内部的条目、表格行和单元格都属于外层块。此阶段只验证编辑器。**关闭窗口即丢弃修改，重新启动会恢复示例文档。**

## 体验

双击 WitchNotion.app（本地构建）。工具栏可以跳到开头、第 1,000 块、第 5,000 块和末尾。跳转按当前文档顺序计算，示例正文里的原始编号不会随拖动自动修改。

- 在空段落输入 `/` 打开块菜单，用方向键选择，回车插入。可用 `/table` 查找表格。图片命令插入内置流程图。可拖放本地图片或粘贴剪贴板图片，每次接受第一张，图片只保留在当前进程内。
- 选中文字后通过浮动菜单设置粗体、斜体等格式。将指针移到块左侧拖动手柄排序。按 ⌘Z 撤销，⇧⌘Z 重做。为避免长时间输入造成历史无限增长，单人体验版保留最近 128 个撤销事务。
- 页脚显示估算的首块位置、本帧参与排版的块数、最近一次文档变更通知到绘制的耗时及进程当前和峰值内存。耗时不包含输入法选词与硬件显示时间。macOS 内存取物理占用，单位为 MiB，约 800 毫秒刷新一次。

## 实现与范围

- [文档生成器](src/fixture.rs)构造中文段落、标题、富文本、清单、代码、引用、图片、折叠内容和普通表格。表格是编辑器的内容块，未接入多维数据库。
- [视口](vendor/gpdoc/crates/gpdoc/src/viewport.rs)用累计高度定位可见范围，预留上下缓冲，测量后修正滚动锚点。复合块不拆开。整篇使用同一文档与撤销链。只有附近块构造排版元素，全文、位置索引和部分格式数据仍在内存中。
- [文本映射](vendor/gpdoc/crates/gpdoc/src/buffer/projection.rs)针对单一无样式顶层文本修改更新偏移，复杂结构变化回退到重新投影。[输入与渲染](vendor/gpdoc/crates/gpdoc/src/layout/content.rs)保留全文坐标，以便光标、跨块选区和拖拽共享几何信息。
- 参考并改编 [gpdoc](https://github.com/hhhjin/gpdoc/tree/4302faccb799c774c186a2cadc0e4e061635eb2e) 的原生示例、插件、菜单、块视图及示例图。选用的源码在 vendor/gpdoc，包含本地改动和 [MIT 许可](vendor/gpdoc/LICENSE)。图标许可见 [assets/licenses](assets/licenses)。本阶段用 GPUI 本身的控件，尚未引入后续页面树和业务表格的组件库。
- 只在 Apple Silicon macOS 上构建。Windows、真实拼音输入法的候选窗定位、持续滚动的大型跨屏拖拽以及长时间编辑稳定性仍需验证。

## 构建与验证

使用支持 Rust 2024 的稳定工具链和 macOS Command Line Tools，开启 GPUI 的运行时着色器编译。可执行以下命令。

```sh
cargo test --release --locked -p witchnotion -- --test-threads=1
cargo run --release --locked -p witchnotion --features probe
./scripts/package-macos.sh
```

第二条命令在独立窗口自动完成 5 次定位和 150 次单字编辑，输出逐帧原始数据后自行退出。打包脚本不启用 probe，只做本地签名。第一次体验请直接打开 dist 中的应用。
