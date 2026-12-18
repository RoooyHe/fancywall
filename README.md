# 云南花事 · Makepad 2 技术验证项目

这是一个独立 PoC，用于验证 Makepad 2（Splash / `script_mod!`）能否承担云南花卉数字相框的跨平台展示层。

## 初版验证范围

- Makepad 2 应用启动与 Splash UI 结构
- 花卉主视觉区域、植物图鉴信息布局
- 三种展示模式的交互切换（切换右侧内容，不伪造市场成交数据）
- 底部模式按钮使用显式前景色、背景色、悬停态和按下态，避免浅色背景上的默认白字不可读
- 本地图片资源加载
- 后续接入 WebAssembly 与 E-Ink 位图导出的架构预留

初版使用演示数据验证界面。当前使用方式见下方 v0.6 章节。

## Makepad 版本说明

本项目针对 Makepad 2.0 的开发线编写，使用 `script_mod!` / Splash，不使用 Makepad 1.x 的 `live_design!`。

依赖固定在已验证的 Makepad Git revision，构建时使用仓库中的 `Cargo.lock`。

## 环境要求

- Rust stable toolchain
- Cargo
- Makepad 所需的系统图形依赖
- 首次构建需要访问 GitHub 拉取 Makepad 依赖

## 运行

```bash
cargo check
cargo run
```

开发热重载：

```bash
cargo run -- --hot
```

## WebAssembly 验证（第二步再做）

Makepad 官方仓库当前提供 `cargo-makepad` 工具。建议先让 Native 版本跑通，再按官方当前 README 安装 WASM toolchain 并执行对应的 `cargo makepad wasm` 命令。

不要在 Native 尚未通过前同时排查 WASM 问题。

## 目录

```text
src/main.rs                         Makepad 2 应用入口、事件路由与控件适配
src/domain.rs                       UI 无关的 DisplayScene 领域模型
src/presentation.rs                 DisplayScene → SceneViewModel 映射
assets/flowers/                     本地测试图片
crates/flower-data/src/lib.rs       内置演示花卉数据
docs/TECHNICAL-VALIDATION.md        验收目标与实验顺序
docs/ARCHITECTURE.md                PoC 架构边界
```

## 初版验证顺序

1. 在本机执行 `cargo check`，确认当前 Makepad `dev` 分支依赖可解析。
2. 修复可能的 API 演进差异，提交 `Cargo.lock`。
3. 验证本地 PNG 在 Native 窗口中正确显示。
4. 验证三个模式按钮会同步更新右侧图鉴信息与状态。
5. 再做响应式布局、WASM 与 E-Ink 导出。

## 免责声明

PoC 中的花期、地区和花卉描述仅用于 UI 演示。正式使用前应从植物志、植物园或其他可追溯来源核实。


## v0.3：展示场景领域模型

新增 `src/domain.rs`，包含 `DisplayMode`、`DisplayScene`、事实项、内容状态、来源归属和基础校验。该模块不依赖 Makepad，可先独立测试：

```bash
cargo test
```

注意：当前 UI 点击回调仍使用 PoC 级直接更新控件方式；v0.3 先固定领域数据契约，下一步再完成经过当前 Makepad 2 API 验证的 UI bridge。


## v0.4：Makepad UI Bridge

本版将三个模式按钮的点击处理移到 Rust `MatchEvent::handle_actions`：

1. 通过命名控件 ID 识别按钮点击。
2. 将点击转换为 `DisplayMode`。
3. 由 `DisplayScene::demo(mode)` 构造场景并执行 `validate()`。
4. `presentation::SceneViewModel` 将领域场景映射为 UI 展示字段。
5. Makepad Adapter 通过 Label 控件的 `set_text` 更新右侧信息和图片说明。

Splash 中不再保存三套模式的业务文案回调。领域层与展示映射层均不依赖 Makepad。

### v0.4 验收

```bash
cargo test
cargo check
cargo run
```

依次点击「四季花历 / 昨日花市 / 今日花鉴」，确认标题、学名/副标题、两条事实、描述、状态和图片说明同步变化。市场模式必须显示暂无可核验成交数据。

当前环境未提供 Rust/Cargo，故该版本尚未完成实际编译与运行验收。Makepad 2 `dev` 分支 API 变化较快；如 `WidgetRef::button/label` 或 `clicked/set_text` 签名有变化，应以锁定的 Makepad revision 为准修正。


## v0.5：领域记录、场景服务与 E-Ink 图像预处理

- `src/flower.rs`：Flower、BloomPeriod、FlowerImage 和数据校验。
- `src/service.rs`：FlowerRepository 抽象与 SceneService；Makepad 点击事件通过服务构造 DisplayScene。
- `src/eink.rs`：独立 CPU 图像管线，输出四级灰度 PNG 可用的 GrayImage。
- `docs/SCENE-SERVICE.md`、`docs/EINK-PIPELINE.md`：边界和限制。

执行 `cargo test` 验证领域服务和像素量化。当前环境未提供 Rust/Cargo，因此本包仍需在本机完成编译验证。E-Ink 当前仅处理主视觉图像，不代表完整页面渲染或硬件驱动已完成。

## v0.6 多渲染器验证

Makepad 窗口和 E-Ink PNG 使用同一个 SQLite 花卉存储、场景服务和展示字段。保留三个展示模式，昨日花市显示数据不可用。窗口宽度低于 680 个布局单位时，主视觉与信息改为纵向排列，内容区可滚动。

```powershell
cargo run --locked
cargo run --locked --no-default-features --bin export-eink -- seasonal seasonal.png
cargo run --locked --no-default-features --bin export-eink -- market market.png
cargo run --locked --no-default-features --bin export-eink -- botanical botanical.png
```

导出为 800×480 PNG，使用 0、85、170、255 四级灰度，包含主视觉、标题、学名或副标题、事实项、描述和状态。Windows 默认读取系统的微软雅黑。可在输出路径之后指定支持中文的 TrueType 字体路径。几个命令应在同一工作目录运行，首次运行会把原来的滇山茶示例存入当前目录的 `flowers.sqlite3`。可用 `FLOWER_DB` 指定其他数据库路径。

- `flower_store` 提供 SQLite 读写。首次写入的示例在重开数据库时会保留用户后续保存的记录。
- `flower_render` 提供共同的场景字段和宽度布局规则。
- `eink_renderer` 在 CPU 上合成页面。
- `makepad_adapter` 更新 Native 控件，按窗宽调整布局。
- `asset_manager` 按本地路径缓存 PNG 和解码结果。图片的来源、许可证及商业使用许可随场景传递。演示允许预览授权未知的素材。商业读取接口要求明确授权。默认素材为项目占位插画，可通过记录中的路径和 `FLOWER_ASSET_ROOT` 使用其他本地 PNG。

本版本验证范围为 Native 与位图文件。实体电子墨水屏和屏幕刷新控制留待硬件验证。

## v0.7 · Cargo Workspace 与当季内容编排

`crates/flower-domain` 定义花卉、花期和 `DisplayScene`，`flower-data` 提供本地演示数据，`flower-store` 负责 SQLite，`flower-content` 负责内容选择，`flower-render` 提供素材与共享布局，`flower-eink` 合成灰阶 PNG。根包保留 Makepad 窗口和导出命令。Makepad 固定在 v0.6 验证过的 Git revision。

四季花历默认用北京时间的月份查找当地花期。可选环境变量 `FLOWER_MONTH`（1–12）、`FLOWER_REGION`（如昆明、大理）适用于窗口和导出。今日花鉴应用地区过滤，允许查看非当季条目。多个结果按记录 ID 排序，`FLOWER_SLOT` 从 0 开始循环选取。无匹配时显示筛选条件和空状态。

```powershell
$env:FLOWER_MONTH = "3"
$env:FLOWER_REGION = "昆明"
$env:FLOWER_SLOT = "1"
cargo run --locked --no-default-features --bin export-eink -- seasonal march-kunming.png
cargo run --locked
```

继续使用原有 `FLOWER_DB` 和 SQLite 文件。已有山茶记录保留，首次启动 v0.7 时补入一条杜鹃演示记录。杜鹃条目目前没有图片。上述月份和地区是演示数据。

本轮覆盖 M2 的花期筛选与场景编排。已具备 M3 的 CPU 位图输出。实机推屏、WASM/HTTP 和市场数据接入分别在后续里程碑验收。


EPD0426A02 的黑白与四灰阶文件及校准图命令见 [首刷准备](docs/EPD0426A02.md)。

## 当季图版与模拟花市

树莓派原型和 Native 窗口的默认当季页使用同一套图版编排。图版优先呈现插画，Native 页左下角保留地区与数据状态，展示模式在 Salvo 后台切换。有效的 E-Ink 图版无文字。没有可用图片时，Native 显示空状态，E-Ink 使用可用的中文字体提示。

- 默认以北京时间月份和昆明为条件，可用 `FLOWER_MONTH`、`FLOWER_REGION` 覆盖。SQLite 中花期覆盖当月、分布包含所选地区且有插画的条目才能入画。
- 首版模拟数据仅覆盖昆明。模拟销量从高到低决定名次，同分按记录 ID 排序，最多展示 18 株。名次决定图版内的尺寸与位置。Native 每两秒检查，图版内容与顺序一致时复用上一次画面。
- 默认两组模拟销量按北京时间的日期交替。设置 `FLOWER_MOCK_SNAPSHOT` 为 `1` 或 `2` 可固定复现，为 `0` 可只用花期和地区。模拟数据没有连接真实花市。
- 三幅项目生成插画仅供演示，花期和地区为样例数据。详情导出改用 `seasonal-detail`，其中 `FLOWER_SLOT` 仍可选择单条记录。

```powershell
$env:FLOWER_REGION = "昆明"
$env:FLOWER_MONTH = "12"
$env:FLOWER_MOCK_SNAPSHOT = "1"
cargo run --locked --no-default-features --bin export-eink -- seasonal plate.png
cargo run --locked
```

## Salvo 管理后台

在项目目录执行下方命令，然后打开 [相框设置](http://127.0.0.1:8765/admin)。

```powershell
cargo run --locked --no-default-features --features admin --bin flower-admin
```

后台可切换当季图版、昨日花市和今日花鉴，并设置地区、月份及模拟销量。昨日花市展示本地模拟销量排名，今日花鉴展示单株插画。保存后可预览当前模式。设置与花卉数据保存在同一个 SQLite 文件。若使用 `FLOWER_DB`，后台、Makepad 和导出命令需指向同一文件。Makepad 约每两秒检查后台设置，导出命令读取地区、月份和模拟销量，输出模式仍由命令参数指定。

`FLOWER_REGION`、`FLOWER_MONTH` 和 `FLOWER_MOCK_SNAPSHOT` 优先于数据库设置。后台只监听本机回环地址。部署到树莓派时，可通过 SSH 端口转发打开管理页面。

### 花卉数据与素材

新的数据库会导入 19 条演示花卉，其中 16 条为昆明 12 月的排列样例。选「昆明 / 12 月 / 当季图版」可看到 18 种花同时入画。演示花期和分布未经植物学核验。插画统一放在 `assets/flowers/`，数据库保存相对路径。

启动新版时，旧版 `flowers.record` 会在 SQLite 事务中迁移到 `flowers`、`flower_regions` 和 `flower_images`。已有花卉与相框设置会保留。迁移后请使用新版相框、后台和导出程序访问该数据库。

### 横版与竖版构图

相框根据窗口宽高重新排布花卉。布局保留纸边，并按花卉实际透明轮廓留缝。彩色预览带轻微纸纹，E-Ink 保持 800×480 四灰阶输出。

```powershell
cargo run --locked --no-default-features --bin export-eink -- preview-portrait target/flower-frame-portrait.png
cargo run --locked --no-default-features --bin export-eink -- preview target/flower-frame-landscape.png
```

后台的「构图方式」可在平铺与插花之间切换，独立于当季图版、昨日花市和今日花鉴。插花模式从当前入选花卉中取前九种，按后排高枝、中层主花和前排花冠分层排列，在青花瓷瓶口汇拢。旧配置默认平铺。Makepad、后台预览和当季 E-Ink 导出读取同一项构图设置。

### 相框刷新状态

Makepad 每两秒检查一次配置和花卉，但只有画布尺寸、构图或可见花卉发生变化才更换画面。同一排序下的销量变化、插花里第七种及之后的变化均不重绘。读取或渲染失败时，相框保留本次运行中上一次成功的画面并继续重试。

「花卉资料与入画诊断」列出当前生效的地区、月份、模式和构图，以及各花卉的入选顺序或未入选原因。点击花名可编辑花期、分布、资料来源、图片路径与授权状态。图片引用使用相对于 `assets` 目录的 PNG 路径，入选素材无法加载时会标出对应文件。

管理页预览下方显示最近一次成功刷新时间与最新更新错误。时间和错误记录由相框写入 SQLite，管理页与相框应使用同一个 `FLOWER_DB`。管理页预览反映当前配置，刷新时间来自实际运行的相框。
