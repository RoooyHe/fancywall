# UI Bridge（v0.4）

## 数据流

```text
Button action
    ↓
MatchEvent::handle_actions
    ↓
DisplayMode
    ↓
DisplayScene::demo + validate
    ↓
SceneViewModel::from(&DisplayScene)
    ↓
Makepad Label::set_text
```

## 模块职责

- `domain.rs`：模式、场景、事实、状态、来源归属与领域校验。
- `presentation.rs`：把领域对象映射成固定的展示字段；不引用 Makepad。
- `main.rs`：识别 UI Action，并将展示模型写入 Label。

## 设计约束

1. Splash DSL 只定义布局、样式和控件，不再复制各模式的业务文案。
2. 点击事件只选择 `DisplayMode`，不直接拼装业务文本。
3. UI Adapter 不判断市场数据是否存在；它只展示 `DisplayScene` 的状态。
4. 领域层和展示映射层必须可在不启动 Makepad 的情况下单元测试。
5. 目前 `DisplayScene::demo` 仍是演示 Fixture，不是生产数据仓库或数据源。

## 后续演进

下一步将 `DisplayScene::demo` 替换为内容服务的 `build_scene(mode, context)`，并为 `DisplayScene` 增加图像资源引用（资源 ID / 本地 URI / 版权归属），随后实现同一场景到 E-Ink 位图 Renderer 的映射。
