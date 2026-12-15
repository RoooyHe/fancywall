# DisplayScene 契约（v0.3）

`src/domain.rs` 引入第一版 UI 无关的展示模型。它只使用 Rust 标准库，不依赖 Makepad、网络、数据库或图像 crate。

## 模型

- `DisplayMode`：四季花历、昨日花市、今日花鉴。
- `DisplayScene`：单次屏幕展示所需的完整内容。
- `SceneFact`：标签和值组成的事实项。
- `ContentStatus`：Demo / Available / Unavailable / Stale，避免把缺失数据伪装成正常数据。
- `Attribution`：来源名称、URL、许可和核验状态。

## 边界规则

1. 本模块不得引用 `makepad_widgets`、`WidgetRef`、`ScriptVm` 等 UI 类型。
2. 数据采集层负责来源抓取与规范化；领域层不发 HTTP 请求。
3. 内容编排层选择 `DisplayMode` 并构造 `DisplayScene`。
4. Makepad Adapter 将 scene 字段映射到 Label / Image / View。
5. E-Ink Renderer 消费同一个 scene，生成目标尺寸的 CPU 位图；不得依赖 Makepad GPU framebuffer。
6. `Unavailable` 和 `Stale` 必须在 UI 中显式呈现，不能用零值或旧数据冒充实时数据。
7. `verified=true` 的来源必须具备来源名称；正式数据还应补齐 URL、许可和核验记录。

## 当前集成状态

本版本先把领域契约、演示场景工厂和单元测试落地。现有 Splash 点击回调仍是 UI PoC 的展示适配代码，尚未改成从 Rust `DisplayScene` 自动驱动控件；下一步单独完成 Makepad 2 的 UI bridge，避免在未验证的跨 DSL 调用方式上引入不稳定代码。
