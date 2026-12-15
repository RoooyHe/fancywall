# PoC 架构边界

## 初版结构

```text
Makepad 2 / Splash UI
        |
        v
Demo presentation state
        |
        v
本地演示图片与 JSON
```

初版刻意不引入 Tokio、Axum、SQLite、Serde、图像处理 crate 或市场数据连接器，避免 UI 框架验证被其他依赖干扰。

## 后续目标架构

```text
Flower Domain (Rust, UI-independent)
    ├── FlowerSpecies
    ├── BloomPeriod
    ├── MarketQuote
    └── DisplayScene

Flower Data
    ├── BotanicalSource
    ├── BloomSource
    └── MarketSource

Flower Content
    ├── SeasonalMode
    ├── MarketMode
    └── DailyFlowerMode

Render Adapters
    ├── Makepad Renderer (Native / WASM)
    └── E-Ink CPU Renderer (PNG / device framebuffer)
```

## 关键约束

1. Makepad 的 `WidgetRef`、Splash VM 类型不得进入领域层。
2. `DisplayScene` 是业务内容与设备渲染之间的稳定契约。
3. Web/Native 可以使用 Makepad 绘制；E-Ink 输出走独立 CPU 图像管线。
4. 市场价格、成交量、销量和搜索热度必须使用不同指标与单位。
5. 所有花卉图片记录来源和许可；演示占位图不得当作正式内容。
6. 花期是地区与海拔相关的区间，不应仅由月份做全国统一判断。


## 初版 UI 迭代边界

Makepad Splash 层暂时只承担模式切换与内容呈现。当前按钮事件直接更新具名 Label，适合 PoC；进入正式开发后，应把模式选择抽象成 `DisplayMode`，由 Rust 侧的 `DisplayScene` 统一生成内容，再通过 UI bridge 更新视图。不要让网络请求、数据清洗或植物学规则进入 `script_mod!`。
## v0.6 架构

```text
SqliteFlowerStore → SceneService → DisplayScene
                                    ├─ Frame / SceneViewModel + AssetManager → MakepadAdapter
                                    └─ Frame / SceneViewModel + AssetManager → E-Ink PNG
```

场景持有主视觉引用、内容来源和状态。Makepad 在窗口启动和模式切换时从场景服务读取内容，桌面布局按有效窗宽计算。PNG 导出使用同一个场景服务，并在固定的 800×480 画布内合成图片和文字。

SQLite 以花卉 ID 为主键，记录中持久化花期、分布、来源和图片许可。数据库首次打开时补入 `flower-data` 提供的演示记录。图片从素材目录按相对路径加载，缓存生命周期与渲染器进程一致，替换磁盘图片后应重新启动。

一个 Cargo 包内保留领域、存储、共享布局和渲染模块。E-Ink 命令可用 `--no-default-features` 独立构建，省去 Makepad 依赖。

## v0.7 Workspace

根包组合入口，业务依赖闭合在 Workspace 成员中。Makepad 保持为根包的可选依赖。

```text
flower-domain
  ↑ flower-data（本地演示来源）
  ↑ flower-store（SQLite，实现 FlowerRepository）
  ↑ flower-content（花期、地区、展示条目选择）
  ↑ flower-render（资源、展示字段及布局）
  ↑ flower-eink（CPU 位图合成，另依赖 flower-render）
```

Native 和导出入口解析相同的环境配置，并向内容层传入纯数据筛选条件。内容层按月份、地区和条目位置生成场景。旧版 JSON 记录会在启动时迁移。

- `flowers` 保存名称、花期、描述、状态与资料来源。
- `flower_regions` 保存一株花的地区列表及原顺序。
- `flower_images` 保存图片相对路径、来源、许可证和商业使用许可。
