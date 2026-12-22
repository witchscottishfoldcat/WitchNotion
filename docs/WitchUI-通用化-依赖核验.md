# WitchUI 通用化 · 依赖核验记录

基线为 WitchUI 0.3 的 `68ff212`。此次只读取项目、上游文档和已有缓存，未给 WitchUI 添加依赖。表内为候选配置，版本取自本地可用缓存，未宣称为最新版本。

## 如何理解数量

- Rust / Cargo 1.100.1，目标 `aarch64-apple-darwin`。每个候选使用一个临时空包，分别执行 `cargo tree --offline --target aarch64-apple-darwin --edges normal --prefix none --format '{p}' --no-dedupe`。按名称与版本去重，排除临时空包，包含直接候选自身。仅统计普通依赖边，不计构建和开发依赖。
- 当前项目的 `cargo tree --offline --locked -e normal` 仅列出本地 witchui-core 0.1.0 和 unicode-segmentation 1.14.0。以上两者没有纳入下面各候选的临时空包。将多个候选放在一起会出现依赖合并或 feature 合并，不能简单相加。
- 这些是**依赖图计数**。它们不能推出编译时间、最终二进制体积、CPU 占用或进程内存。没有对候选进行功能集成或运行时测速。Windows 应独立生成依赖图。wgpu 30.0.2 默认特性在本机离线解析缺少 dlib 0.5.3，故不列数量。
- macOS 和 Windows 平台 API 不在 Cargo 统计中。许可证列来自本地 Cargo 清单，仅覆盖直接候选。正式引入时要复核锁定版本及所有传递依赖、字体、示例资源和再分发材料。

| 临时 Cargo 依赖行 | 普通包数 | 候选许可证 |
|---|---:|---|
| `kurbo = "=0.13.1"` | 4 | MIT 或 Apache-2.0 |
| `slotmap = "=1.1.1"` | 1 | Zlib |
| `taffy = "=0.16.1"` | 4 | MIT |
| `taffy = {version="=0.16.1", default-features=false, features=["std","flexbox","grid"]}` | 2 | MIT |
| `tiny-skia = {version="=0.12.0",default-features=false,features=["std","simd"]}` | 8 | BSD-3-Clause |
| `resvg = {version="=0.46.0",default-features=false}` | 34 | MIT 或 Apache-2.0 |
| `resvg = {version="=0.49.0",default-features=false}` | 32 | MIT 或 Apache-2.0 |
| `image = {version="=0.25.10",default-features=false,features=["png","jpeg"]}` | 18 | MIT 或 Apache-2.0 |
| `accesskit = "=0.25.2"` | 2 | MIT 或 Apache-2.0 |
| `parley = "=0.12.0"` | 56 | MIT 或 Apache-2.0 |

## 影响选型的三条结论

1. 工程已有编辑器锁定 resvg 0.46.0、usvg 0.46.0、kurbo 0.13.1 和 tiny-skia 0.11.4。若图标与软件测试后端同时进入同一个二进制，应按实际依赖图统一 tiny-skia 主次版本。两个独立应用分别编译时无需锁步升级。
2. 精简 Taffy 不开启内置树。可以把布局运算放在自有节点上，代价是必须实现测量、缓存和失效逻辑。先把同一页面用两个配置跑通，对比维护成本和实测开销，不能仅依靠包数选型。
3. AccessKit 的这一项仅是数据模型，未包含 macOS 和 Windows 适配器。resvg 关闭默认特性时的包数也不覆盖系统字体、完整 SVG 文字和内嵌光栅图片需求。

## 本次解析明细

### kurbo

`arrayvec v0.7.9`、`kurbo v0.13.1`、`polycool v0.4.0`、`smallvec v1.16.6`

### slotmap

`slotmap v1.1.1`

### taffy-full

`rustc-hash v2.1.5`、`slotmap v1.1.1`、`smallvec v1.16.6`、`taffy v0.16.1`

### taffy-low

`smallvec v1.16.6`、`taffy v0.16.1`

### tiny-skia-CPU

`arrayref v0.3.9`、`arrayvec v0.7.9`、`bytemuck v1.25.2`、`cfg-if v1.0.5`、`log v0.4.35`、`strict-num v0.1.1`、`tiny-skia v0.12.0`、`tiny-skia-path v0.12.0`

### resvg-046

`adler2 v2.0.1`、`arrayref v0.3.9`、`arrayvec v0.7.9`、`base64 v0.22.1`、`bitflags v1.3.2`、`bytemuck v1.25.2`、`cfg-if v1.0.5`、`crc32fast v1.5.6`、`data-url v0.3.2`、`fdeflate v0.3.7`、`flate2 v1.1.11`、`float-cmp v0.9.0`、`imagesize v0.14.0`、`kurbo v0.13.1`、`log v0.4.35`、`memchr v2.8.4`、`miniz_oxide v0.8.9`、`miniz_oxide v0.9.1`、`pico-args v0.5.0`、`png v0.17.16`、`polycool v0.4.0`、`resvg v0.46.0`、`rgb v0.8.53`、`roxmltree v0.21.3`、`simd-adler32 v0.3.10`、`simplecss v0.2.2`、`siphasher v1.0.5`、`smallvec v1.16.6`、`strict-num v0.1.1`、`svgtypes v0.16.2`、`tiny-skia v0.11.4`、`tiny-skia-path v0.11.4`、`usvg v0.46.0`、`xmlwriter v0.1.0`

### resvg-049

`adler2 v2.0.1`、`arrayref v0.3.9`、`arrayvec v0.7.9`、`bitflags v2.13.2`、`bytemuck v1.25.2`、`cfg-if v1.0.5`、`crc32fast v1.5.6`、`data-url v0.3.2`、`fdeflate v0.3.7`、`flate2 v1.1.11`、`float-cmp v0.9.0`、`imagesize v0.15.0`、`kurbo v0.13.1`、`log v0.4.35`、`memchr v2.8.4`、`miniz_oxide v0.8.9`、`miniz_oxide v0.9.1`、`pico-args v0.5.0`、`png v0.18.1`、`polycool v0.4.0`、`resvg v0.49.0`、`rgb v0.8.53`、`roxmltree v0.21.3`、`simd-adler32 v0.3.10`、`simplecss v0.2.2`、`siphasher v1.0.5`、`smallvec v1.16.6`、`strict-num v0.1.1`、`svgtypes v0.16.2`、`tiny-skia v0.12.0`、`tiny-skia-path v0.12.0`、`usvg v0.49.0`

### image-png-jpeg

`adler2 v2.0.1`、`bitflags v2.13.2`、`bytemuck v1.25.2`、`byteorder-lite v0.1.0`、`cfg-if v1.0.5`、`crc32fast v1.5.6`、`fdeflate v0.3.7`、`flate2 v1.1.11`、`image v0.25.10`、`miniz_oxide v0.8.9`、`miniz_oxide v0.9.1`、`moxcms v0.8.2`、`num-traits v0.2.19`、`png v0.18.1`、`pxfm v0.2.2`、`simd-adler32 v0.3.10`、`zune-core v0.5.5`、`zune-jpeg v0.5.17`

### accesskit-schema

`accesskit v0.25.2`、`uuid v1.29.3`

### parley

`bitflags v2.13.2`、`bytemuck v1.25.2`、`bytemuck_derive v1.12.1 (proc-macro)`、`displaydoc v0.2.7 (proc-macro)`、`foldhash v0.2.0`、`font-types v0.12.7`、`fontique v0.12.0`、`harfrust v0.12.0`、`hashbrown v0.17.2`、`icu_collections v2.4.0`、`icu_locale_core v2.4.0`、`icu_locale_fallback v2.4.0`、`icu_locale_fallback_data v2.4.0`、`icu_normalizer v2.4.0`、`icu_normalizer_data v2.4.0`、`icu_properties v2.4.0`、`icu_properties_data v2.4.0`、`icu_provider v2.4.0`、`icu_segmenter v2.4.0`、`icu_segmenter_data v2.4.0`、`libc v0.2.191`、`linebender_resource_handle v0.1.1`、`litemap v0.8.3`、`memmap2 v0.9.12`、`objc2 v0.6.5`、`objc2-core-foundation v0.3.2`、`objc2-core-text v0.3.2`、`objc2-encode v4.1.0`、`objc2-foundation v0.3.2`、`once_cell v1.21.4`、`parlance v0.1.2`、`parley v0.12.0`、`parley_data v0.12.0`、`parley_emoji v0.12.0`、`parley_engine v0.12.0`、`potential_utf v0.1.6`、`proc-macro2 v1.0.107`、`quote v1.0.47`、`read-fonts v0.41.0`、`skrifa v0.44.0`、`smallvec v1.16.6`、`stable_deref_trait v1.2.1`、`syn v3.0.10`、`synstructure v0.14.0`、`tinystr v0.8.5`、`unicode-ident v1.0.27`、`utf8_iter v1.1.0`、`utf_types v1.0.0`、`writeable v0.6.4`、`yoke v0.8.4`、`yoke-derive v0.8.4 (proc-macro)`、`zerofrom v0.1.8`、`zerofrom-derive v0.1.8 (proc-macro)`、`zerotrie v0.2.5`、`zerovec v0.11.9`、`zerovec-derive v0.11.7 (proc-macro)`
