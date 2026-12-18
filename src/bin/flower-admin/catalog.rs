use std::{fmt::Write, path::Path};

use super::{escape, frame_status, selected, storage_error};
use salvo::{http::StatusCode, prelude::*, writing::Redirect};
use yunnan_flower_frame_poc::{
    AppResult,
    asset_manager::AssetManager,
    domain::{Attribution, ContentStatus, DisplayMode},
    flower::{BloomPeriod, Flower, FlowerImage},
    flower_store::{SqliteFlowerStore, project_database},
    service::{FlowerRepository, PlateDecision, SceneService},
    settings::FrameSettings,
};

const STATES: [(ContentStatus, &str, &str); 4] = [
    (ContentStatus::Demo, "demo", "演示"),
    (ContentStatus::Available, "available", "可用"),
    (ContentStatus::Unavailable, "unavailable", "停用"),
    (ContentStatus::Stale, "stale", "待更新"),
];

#[handler]
pub async fn list(res: &mut Response) {
    match tokio::task::spawn_blocking(catalog_body).await {
        Ok(Ok(body)) => page(res, "花卉资料与入画诊断", "/admin", "相框设置", &body),
        _ => storage_error(res),
    }
}

fn catalog_body() -> AppResult<String> {
    let store = project_database()?;
    let settings = FrameSettings::from_store(&store)?;
    let mode = settings.mode();
    let runtime = frame_status(&store.frame_runtime()?);
    let (plate, mut entries) = settings.display_plan(&SceneService::new(store))?;
    entries.sort_by_key(|entry| match entry.decision {
        PlateDecision::Selected(rank) => rank,
        _ => usize::MAX,
    });
    let sales = if mode != DisplayMode::BotanicalNote && plate.region == "昆明" {
        settings.mock_sales()
    } else {
        &[]
    };
    let mut body = format!(
        "<p>当前选花条件 · {} · {} 月 · {} · {}</p><p>{} · 入选 {} / {} 种</p><p>{}</p>",
        escape(&plate.region),
        settings.selection().month,
        mode.label(),
        settings.layout.label(),
        if settings.daily {
            "每日一束花 · 按花期轮换"
        } else if sales.is_empty() {
            "当前无销量数据"
        } else if plate.mock_sales {
            "当前排序使用模拟销量"
        } else {
            "当前入选花卉无模拟销量"
        },
        plate.specimens.len(),
        entries.len(),
        escape(&runtime)
    );
    body.push_str("<ul class=\"catalog\">");
    let mut assets = AssetManager::default();
    for entry in entries {
        let flower = entry.flower;
        let mut decision = reason(entry.decision);
        if let PlateDecision::Selected(_) = entry.decision {
            if let Some(error) = flower
                .image
                .as_ref()
                .and_then(|image| assets.load(image).err())
            {
                let _ = write!(
                    decision,
                    "，无法读取 {}：{error}",
                    flower.image.as_ref().unwrap().relative_path
                );
            }
        }
        if let Some((_, quantity)) = sales.iter().find(|(id, _)| *id == flower.id) {
            let _ = write!(decision, " · 模拟销量 {quantity}");
        }
        let _ = write!(
            body,
            "<li><div><a href=\"/admin/flower?id={}\">{}</a><small>{} · {}</small></div><p>{}</p></li>",
            query_value(&flower.id),
            escape(&flower.common_name),
            flower.bloom_period.display_zh(),
            escape(&flower.distribution.join("、")),
            escape(&decision)
        );
    }
    body.push_str("</ul>");
    Ok(body)
}

fn reason(decision: PlateDecision) -> String {
    match decision {
        PlateDecision::Selected(rank) => return format!("入选第 {rank} 位"),
        PlateDecision::InvalidRecord => "资料不完整",
        PlateDecision::Unavailable => "记录已停用",
        PlateDecision::OutsideRegion => "当前地区不在分布范围内",
        PlateDecision::OutsideBloom => "当前月份不在花期内",
        PlateDecision::NoArtwork => "未配置图片",
        PlateDecision::NoMarketSales => "当前地区的销量快照无此花卉",
        PlateDecision::BeyondLayoutLimit => "超出当前构图或花艺风格的容量",
        PlateDecision::NotSelectedForNote => "本次花鉴轮次选中了其他花卉",
    }
    .into()
}

#[handler]
pub async fn edit(req: &Request, res: &mut Response) {
    let id = req.query::<String>("id").unwrap_or_default();
    match tokio::task::spawn_blocking(move || project_database()?.find_by_id(&id)).await {
        Ok(Ok(Some(flower))) => editor(
            res,
            &flower,
            if req.query::<u8>("saved") == Some(1) {
                "资料已保存。返回列表可查看更新后的入画结果。"
            } else {
                ""
            },
        ),
        Ok(Ok(None)) => not_found(res),
        _ => storage_error(res),
    }
}

#[handler]
pub async fn save(req: &mut Request, res: &mut Response) {
    if super::LAN.get().is_some() {
        req.set_secure_max_size(9 * 1024 * 1024);
    }
    let Ok(form) = req.form_data().await else {
        res.status_code(StatusCode::BAD_REQUEST);
        return;
    };
    let field = |key: &str| form.fields.get(key).map_or("", |value| value.trim());
    let upload = form
        .files
        .get("png")
        .filter(|f| super::LAN.get().is_some() && f.size() > 0);
    let path = format!(
        "assets/uploads/{}.png",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let (flower, message) = parse_edit(|key| {
        if key == "path" && upload.is_some() {
            path.as_str()
        } else {
            field(key)
        }
    });
    if !message.is_empty() {
        res.status_code(StatusCode::BAD_REQUEST);
        editor(res, &flower, message);
        return;
    }
    let id = flower.id.clone();
    let upload = upload.cloned();
    match tokio::task::spawn_blocking(move || {
        let store = project_database()?;
        let Some(file) = upload else {
            return save_existing(&store, flower);
        };
        if store.find_by_id(&flower.id)?.is_none() {
            return Ok(false);
        }
        if file.size() > 8 * 1024 * 1024 {
            return Err("PNG size limit".into());
        }
        let bytes = std::fs::read(file.path())?;
        let (w, h) =
            image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png)
                .into_dimensions()?;
        if w > 4096 || h > 4096 || w * h > 8_000_000 {
            return Err("PNG dimensions".into());
        }
        let pixels = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?;
        std::fs::create_dir_all("assets/uploads")?;
        let mut output = std::io::BufWriter::new(std::fs::File::create_new(&path)?);
        let result = (|| -> AppResult<bool> {
            pixels.write_to(&mut output, image::ImageFormat::Png)?;
            std::io::Write::flush(&mut output)?;
            save_existing(&store, flower)
        })();
        if !matches!(result, Ok(true)) {
            let _ = std::fs::remove_file(&path);
        }
        result
    })
    .await
    {
        Ok(Ok(true)) => res.render(Redirect::other(format!(
            "/admin/flower?id={}&saved=1",
            query_value(&id)
        ))),
        Ok(Ok(false)) => not_found(res),
        _ => storage_error(res),
    }
}

fn parse_edit<'a>(field: impl Fn(&str) -> &'a str) -> (Flower, &'static str) {
    let id = field("id").to_owned();
    let status = STATES
        .iter()
        .find(|(_, key, _)| *key == field("status"))
        .map(|entry| entry.0);
    let start_month = field("start").parse::<u8>().unwrap_or_default();
    let end_month = field("end").parse::<u8>().unwrap_or_default();
    let attribution = |prefix: &str| Attribution {
        source_name: optional(field(&format!("{prefix}_name"))),
        source_url: optional(field(&format!("{prefix}_url"))),
        license: optional(field(&format!("{prefix}_license"))),
        verified: field(&format!("{prefix}_verified")) == "yes",
    };
    let commercial = field("commercial");
    let commercial_use_allowed = match commercial {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    };
    let path = field("path");
    let flower = Flower {
        id: id.clone(),
        common_name: field("name").into(),
        scientific_name: field("scientific").into(),
        bloom_period: BloomPeriod {
            start_month,
            end_month,
        },
        distribution: field("regions")
            .split([',', '，', '、', '\n'])
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect(),
        description: field("description").into(),
        status: status.unwrap_or(ContentStatus::Demo),
        source: attribution("data"),
        image: optional(path).map(|relative_path| FlowerImage {
            asset_id: format!("admin/{id}"),
            relative_path,
            attribution: attribution("image"),
            commercial_use_allowed,
        }),
    };
    let message = if status.is_none() || !matches!(commercial, "" | "yes" | "no") {
        "请选择有效的记录状态和商业使用授权。"
    } else if flower.validate().is_err() {
        "请填写花名、学名、分布地区和简介，并将花期设为 1 至 12 月。"
    } else if !path.is_empty() && !valid_image_path(path) {
        "请填写 相对 PNG 路径，例如 assets/flowers/plate-example.png。"
    } else if invalid_source(&flower.source)
        || flower
            .image
            .as_ref()
            .is_some_and(|image| invalid_source(&image.attribution))
    {
        "已核验的资料需要填写来源名称，来源链接须使用 http 或 https。"
    } else {
        ""
    };
    (flower, message)
}

fn save_existing(store: &SqliteFlowerStore, mut flower: Flower) -> AppResult<bool> {
    let Some(existing) = store.find_by_id(&flower.id)? else {
        return Ok(false);
    };
    if let (Some(image), Some(previous)) = (&mut flower.image, existing.image)
        && image.relative_path == previous.relative_path
    {
        image.asset_id = previous.asset_id;
    }
    store.save(&flower)?;
    Ok(true)
}

fn invalid_source(source: &Attribution) -> bool {
    (source.verified && source.source_name.is_none())
        || source
            .source_url
            .as_ref()
            .is_some_and(|url| !url.starts_with("https://") && !url.starts_with("http://"))
}

fn valid_image_path(value: &str) -> bool {
    !value.contains(['\\', ':'])
        && value.ends_with(".png")
        && value
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".."))
        && Path::new(value).is_relative()
}

fn optional(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

fn not_found(res: &mut Response) {
    res.status_code(StatusCode::NOT_FOUND);
    page(res, "花卉记录不存在", "/admin/flowers", "花卉资料", "");
}

fn editor(res: &mut Response, flower: &Flower, message: &str) {
    let mut body = format!(
        "<p role=\"status\">{}</p><form action=\"/admin/flower\" method=\"post\"><input type=\"hidden\" name=\"id\" value=\"{}\"><fieldset><legend>基本资料</legend>",
        escape(message),
        escape(&flower.id)
    );
    input(&mut body, "name", "花名", &flower.common_name);
    input(&mut body, "scientific", "学名", &flower.scientific_name);
    let _ = write!(
        body,
        "<div class=\"months\"><label>花期开始月份<input type=\"number\" name=\"start\" min=\"1\" max=\"12\" value=\"{}\" required></label><label>花期结束月份<input type=\"number\" name=\"end\" min=\"1\" max=\"12\" value=\"{}\" required></label></div><small>起始月份晚于结束月份时，花期跨年。</small>",
        flower.bloom_period.start_month, flower.bloom_period.end_month
    );
    input(
        &mut body,
        "regions",
        "分布地区（用顿号分隔）",
        &flower.distribution.join("、"),
    );
    let _ = write!(
        body,
        "<label>简介<textarea name=\"description\" rows=\"4\" required>{}</textarea></label><label>记录状态<select name=\"status\">",
        escape(&flower.description)
    );
    for (status, key, label) in STATES {
        option(&mut body, key, label, flower.status == status);
    }
    body.push_str("</select></label></fieldset><fieldset><legend>资料来源</legend>");
    source_fields(&mut body, "data", Some(&flower.source));
    body.push_str("</fieldset><fieldset><legend>图片与授权</legend>");
    if super::LAN.get().is_some() {
        body.push_str(r#"<label>替换图片<input type="file" name="png" accept="image/png" onchange="if(this.files.length){this.form.commercial.value='';this.form.image_verified.checked=false;for(const key of ['image_name','image_url','image_license'])this.form.elements[key].value=''}"></label><small>PNG，最多 8 MB、800 万像素，单边不超过 4096。上传后请重新填写图片授权。</small>"#);
        body = body.replace(
            "<form action=",
            r#"<form enctype="multipart/form-data" action="#,
        );
    }
    let image = flower.image.as_ref();
    input(
        &mut body,
        "path",
        "PNG 路径（相对项目目录，留空移除图片关联）",
        image.map_or("", |image| &image.relative_path),
    );
    source_fields(&mut body, "image", image.map(|image| &image.attribution));
    body.push_str("<label>商业使用<select name=\"commercial\">");
    let commercial = image.and_then(|image| image.commercial_use_allowed);
    option(&mut body, "", "未知", commercial.is_none());
    option(&mut body, "yes", "允许", commercial == Some(true));
    option(&mut body, "no", "禁止", commercial == Some(false));
    body.push_str("</select></label></fieldset><button>保存花卉资料</button></form>");
    page(
        res,
        &flower.common_name,
        "/admin/flowers",
        "花卉资料",
        &body,
    );
}

fn source_fields(body: &mut String, prefix: &str, source: Option<&Attribution>) {
    input(
        body,
        &format!("{prefix}_name"),
        "来源名称",
        source
            .and_then(|source| source.source_name.as_deref())
            .unwrap_or(""),
    );
    input(
        body,
        &format!("{prefix}_url"),
        "来源链接",
        source
            .and_then(|source| source.source_url.as_deref())
            .unwrap_or(""),
    );
    input(
        body,
        &format!("{prefix}_license"),
        "授权说明",
        source
            .and_then(|source| source.license.as_deref())
            .unwrap_or(""),
    );
    let checked = if source.is_some_and(|source| source.verified) {
        " checked"
    } else {
        ""
    };
    let _ = write!(
        body,
        "<label class=\"check\"><input type=\"checkbox\" name=\"{prefix}_verified\" value=\"yes\"{checked}> 已核验</label>"
    );
}

fn input(body: &mut String, name: &str, label: &str, value: &str) {
    let _ = write!(
        body,
        "<label>{label}<input name=\"{name}\" value=\"{}\"></label>",
        escape(value)
    );
}

fn option(body: &mut String, key: &str, label: &str, active: bool) {
    let _ = write!(
        body,
        "<option value=\"{key}\"{}>{label}</option>",
        selected(active)
    );
}

fn query_value(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

fn page(res: &mut Response, title: &str, back_path: &str, back_label: &str, body: &str) {
    let (head, tail) = include_str!("catalog.html")
        .split_once("{{content}}")
        .expect("catalog content slot");
    let head = head
        .replace("{{back_path}}", back_path)
        .replace("{{back_label}}", back_label)
        .replace("{{title}}", &escape(title));
    res.render(Text::Html(format!("{head}{body}{tail}")));
}

#[cfg(test)]
mod tests {
    use super::*;
    use yunnan_flower_frame_poc::domain::PlateLayout;
    use yunnan_flower_frame_poc::service::SceneSelection;

    #[test]
    fn catalog_edit_updates_the_picture_selection_and_preserves_unknown_permission() -> AppResult<()>
    {
        let store = SqliteFlowerStore::open(":memory:")?;
        let id = "camellia-reticulata";
        let previous = store.find_by_id(id)?.unwrap().image.unwrap();
        let field = |key: &str| match key {
            "id" => id,
            "name" => "滇山茶",
            "scientific" => "Camellia reticulata",
            "start" => "11",
            "end" => "3",
            "regions" => "大理、丽江",
            "description" => "花卉编辑测试",
            "status" => "available",
            "path" => previous.relative_path.as_str(),
            _ => "",
        };
        let (flower, message) = parse_edit(field);
        assert!(message.is_empty(), "{message}");
        assert!(save_existing(&store, flower)?);
        let saved = store.find_by_id(id)?.unwrap();
        assert!(saved.bloom_period.contains_month(1));
        let image = saved.image.unwrap();
        assert_eq!(image.asset_id, previous.asset_id);
        assert_eq!(image.commercial_use_allowed, None);
        let (_, decisions) = SceneService::new(store).plan_display(
            DisplayMode::Seasonal,
            SceneSelection {
                month: 1,
                region: Some("昆明"),
                slot: 0,
            },
            "昆明",
            &[],
            PlateLayout::Tiled,
        )?;
        let entry = decisions
            .iter()
            .find(|entry| entry.flower.id == id)
            .unwrap();
        assert_eq!(entry.decision, PlateDecision::OutsideRegion);
        assert!(!valid_image_path("../outside.png"));
        Ok(())
    }
}
