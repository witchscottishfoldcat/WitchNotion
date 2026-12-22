# WitchNotion 与 WitchUI 0.9 的集成示例

在本目录运行下列命令。需要 Rust 与对应系统的原生编译工具。macOS 打包脚本和 Windows 交叉编译脚本可分别运行 `mac/witchui.sh` 与 `windows/witchui.sh`。交叉编译需要 Zig 和 x86_64-pc-windows-gnu。Windows 本机可直接运行 Cargo 命令。

```sh
cargo run --release --locked --features host --bin editor
cargo test --release --locked --features host --lib
```

`src/host.rs` 使用 WitchUI 的标准窗口、输入法、辅助功能和分层绘制，文档由原有 Wn 引擎维护。一个窗口一个文档，互相独立。支持文字编辑、撤销重做、选区、表格、代码着色、任务和块跳转。窗口标题栏下可跳转到第 1,000、5,000 块及末尾。文档为示例数据，关闭后丢弃修改。接入窗口使用纯文本系统剪贴板，旧宿主的富文本导入、图片粘贴及外链打开仍留在旧版。

双平台辅助功能接口包含顶部跳转、可见块摘要和当前文本单元的选择范围。表格的多层结构和跨块原生文本选区尚未完整映射。正文可以用中文、日文及表情符号测试，实体输入法选词需按系统和语言单独验证。

macOS 测试可运行 `WUI_READ=1 WUI_STEPS=1800 WUI_JUMP=1 mac/witchui-probe.sh`。WUI_READ 触发系统辅助功能树查询。WUI_JUMP 执行中点、末尾及返回原位检查。WUI_SHOTS 可指定现有目录保存检查点，内存测量时清除此变量。

本版接入主工程与核心库 0.9.1，使用宿主 ABI 9。旧版窗口文件不能与新宿主混用。
