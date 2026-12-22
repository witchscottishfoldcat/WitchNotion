# WitchNotion 中文排版实验 · macOS

[四组实测与原图](../../../../docs/WitchNotion-typography/index.html) · [独立应用](../../../../dist/WitchNotion%20Typography.app)

用底栏或 ⌘1–⌘4 切换，⌘G 显示正文左边界参考线。初始模式为 4。测试页可编辑，默认数据目录为 `~/Library/Application Support/WitchNotion Typography`。指定 `WITCHNOTION_HOME` 时仍会遵守该覆盖项。模式不会写入笔记。侧栏、页面大标题、工具、英文和等宽代码沿用原样。

1. 原版使用系统界面字体。在本机，汉字解析为 .PingFangUITextSC-Regular。
2. 显式指定 PingFang SC。对于匹配的汉字和中文标点禁用自动字距调整。
3. 显式指定 Source Han Sans CN。运行时按需加载 Regular 和 Bold。来自 [Adobe 官方仓库](https://github.com/adobe-fonts/source-han-sans/tree/release/SubsetOTF/CN)，随包保留 [OFL](https://github.com/adobe-fonts/source-han-sans/blob/release/LICENSE.txt)，无需系统安装。
4. 复用第 2 组的字形布局，按字形的左留白微调首个汉字。用字号的 1/16 加 0.15 个物理像素作为取整目标，仅在留白过大时左移，16 点正文在 1× 最多移动 2 像素。不会添加空格或调整整行坐标。行首空白、拉丁字母、标点、复合字符等不会触发行首移动。换字体可能改变自动换行，校正本身与第 2 组共用相同换行和选区几何。

## 在 experiments/native 目录复现

使用项目既有的 macOS Rust 和 Apple Clang 环境。第一次构建会在 target/wn-type 下下载并校验字体。脚本复制 WitchUI 0.9.1 的原生宿主并通过 WITCHUI_HARNESS 接入。原 SDK 及普通应用构建保持独立。

```sh
bash mac/type-lab/build.sh test
bash mac/type-lab/check.sh
python3 mac/type-lab/bench.py
python3 mac/type-lab/bench.py --long
bash mac/type-lab/build.sh app
open "../../dist/WitchNotion Typography.app"
```

像素读数来自 1190 × 785 的 1× 原生测试窗口，取每行最左边 RGB 三通道均小于 165 的像素。固定 16 点正文，首字之后放相同的中英混排内容。这个指标反映边缘位置，未直接衡量主观字形重心。2× 只做了 Core Graphics 离屏检查，覆盖富文本、软换行、硬换行、点击与光标。输入法使用 NSTextInputClient 模拟预编辑和替换，不涵盖候选窗实际选词。短测和长测使用独立的临时文档并关闭截图。实验只在 macOS 上运行，未改动 Windows 字体策略。
