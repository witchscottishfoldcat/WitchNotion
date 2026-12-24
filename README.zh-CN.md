# WitchNotion

[English](README.md) · [下载安装](https://github.com/witchscottishfoldcat/WitchNotion/releases/latest) · [安装与校验说明](docs/releases/v0.6.0.md)

WitchNotion 是基于 Rust 和 WitchUI 的本地优先块编辑器，支持 macOS 和 Windows。无需账号即可编辑笔记、搜索和备份。按 `/` 插入块，拖动手柄调整顺序，选中文字可使用浮动工具栏。页面支持图标、封面、分栏、图片、嵌套列表、表格、公式和块链接。

![WitchNotion 编辑器](docs/screenshots/garden-journal.png)

## 工作空间与恢复

- 按 ⌘N 或 Ctrl+N 新建页面。按 ⌘P 或 Ctrl+P 搜索全部笔记。设置中的「减少动态效果」可关闭交互动画。
- 右下角显示「已同步到 MD」后，点击状态并打开同步文件夹。可以直接修改里面的 UTF-8 Markdown 文件，也可以放入已有文件。工具栏的「导入 MD」只创建副本。
- 外部编辑发生冲突时可选择「两份都保留」。不要删除高级格式的围栏标记。迁移已同步的页面时需保留整个 `Notes` 目录，包括 `assets` 和隐藏的 `.witchnotion`。
- 「备份与恢复」创建的 `.wnbackup` 包还包含本机未同步内容、历史版本、回收站和设置。恢复时会先校验，在新目录中打开副本，保留原工作空间。备份包含明文笔记，请妥善保管。
- 「设置 → 关于与更新」支持检查发布版本，启动时检查默认关闭。请在备份并退出后安装更新。
- 默认目录为 macOS 的 `~/Library/Application Support/WitchNotion Vault` 和 Windows 的 `%LOCALAPPDATA%\WitchNotion Vault`。恢复后请从同步面板打开当前活动目录。

## 构建与验证

正式版已移至仓库根目录，默认启用本地存储、Markdown 同步和动效。使用稳定版 Rust，并安装 Xcode Command Line Tools 或 MSVC C++ Build Tools 与 Windows SDK。

首次获取源码时，请用 `git clone --recurse-submodules https://github.com/witchscottishfoldcat/WitchNotion.git`。已有仓库可直接进入根目录运行以下命令。

```sh
git submodule update --init --recursive
cargo run --release --locked
cargo test --release --locked --lib
```

macOS 使用 `bash packaging/macos.sh` 生成 DMG，Windows 使用 `pwsh -File packaging/windows.ps1` 生成安装程序。安装包输出到 `dist/`。如需隔离测试，请在启动前将 `WITCHNOTION_HOME` 设为新的空目录。

[构建指南](BUILDING.md) 包含完整依赖、双平台构建、安装验证和大文档回归命令。[GitHub Actions](https://github.com/witchscottishfoldcat/WitchNotion/actions/workflows/native.yml) 会在两个平台分别构建和测试。日常下载请使用 [Releases](https://github.com/witchscottishfoldcat/WitchNotion/releases/latest)。

## 目录

| 位置 | 内容 |
| --- | --- |
| [src](src) | 编辑模型、布局、文本输入、渲染与单元测试 |
| [src/local](src/local) | 页面树、搜索、SQLite、自动保存、同步、备份和更新 |
| [src/markdown](src/markdown) | Markdown 解析、原文保留与导出校验 |
| [platform](platform) | macOS 和 Windows 的系统接口与平台渲染适配 |
| [assets](assets) | 应用图标、内置图片和首次运行的示例文档 |
| [packaging](packaging) | 正式版安装包构建 |
| [tools](tools) | 命令行往返测试、原生窗口测试、基准和交叉编译 |
| [WitchUI](WitchUI) | 固定版本的独立 UI 框架子模块 |
| [docs](docs) | [基准数据](docs/benchmarks/README.md)、截图和发行说明 |
| [licenses](licenses) | 第三方资源及依赖许可 |
