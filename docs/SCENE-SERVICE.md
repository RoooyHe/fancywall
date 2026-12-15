# v0.5 SceneService

`Flower` 是花卉领域记录，包含花期、地区、描述、来源和图片资源引用。当前 DemoFlowerRepository 只提供项目占位数据，状态仍是 Demo，不能视为植物学事实。

`SceneService` 将 DisplayMode + Repository 转换为 DisplayScene。Makepad 不直接读取 JSON 或拼装业务文案。后续接 SQLite/公开数据源时，只需实现 FlowerRepository，并在服务层定义数据新鲜度和核验策略。

## 图片授权

FlowerImage 独立记录 asset_id、相对路径、来源、许可证和商业使用许可。`commercial_use_allowed = None` 表示未知，不等于允许商业使用。
