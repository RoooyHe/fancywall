mod catalog;

use salvo::{
    http::{StatusCode, header},
    prelude::*,
    writing::Redirect,
};
use yunnan_flower_frame_poc::{
    AppResult,
    asset_manager::AssetManager,
    domain::{DisplayMode, PlateLayout},
    flower_store::{FramePreferences, FrameRuntime, project_database},
    plate,
    service::SceneService,
    settings::FrameSettings,
};

const PORT: u16 = 8765;

#[tokio::main]
async fn main() -> AppResult<()> {
    project_database()?;
    let router = Router::new()
        .hoop(local_request)
        .get(index)
        .push(Router::with_path("admin").get(admin).post(save))
        .push(Router::with_path("admin/preview.png").get(preview))
        .push(Router::with_path("admin/flowers").get(catalog::list))
        .push(
            Router::with_path("admin/flower")
                .get(catalog::edit)
                .post(catalog::save),
        );
    let acceptor = TcpListener::new(("127.0.0.1", PORT)).try_bind().await?;
    println!("云南花事管理后台 · http://127.0.0.1:{PORT}/admin");
    Server::new(acceptor).serve(router).await;
    Ok(())
}

#[handler]
async fn local_request(req: &Request, res: &mut Response, ctrl: &mut FlowCtrl) {
    let address = format!("127.0.0.1:{PORT}");
    let localhost = format!("localhost:{PORT}");
    let headers = req.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    let origin = headers.get(header::ORIGIN);
    let origin_ok = origin.is_none_or(|value| {
        value.to_str().is_ok_and(|value| {
            value
                .strip_prefix("http://")
                .is_some_and(|host| host == address || host == localhost)
        })
    });
    if !matches!(host, Some(value) if value == address || value == localhost) || !origin_ok {
        res.status_code(StatusCode::FORBIDDEN);
        ctrl.skip_rest();
    }
}

#[handler]
async fn index(res: &mut Response) {
    res.render(Redirect::other("/admin"));
}

#[handler]
async fn admin(req: &Request, res: &mut Response) {
    match tokio::task::spawn_blocking(|| {
        let store = project_database()?;
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>((
            store.frame_preferences()?,
            store.frame_runtime()?,
        ))
    })
    .await
    {
        Ok(Ok((prefs, runtime))) => render_page(
            res,
            &prefs,
            Some(&runtime),
            if req.query::<u8>("saved") == Some(1) {
                "设置已保存。相框会自动读取更新。"
            } else {
                ""
            },
        ),
        _ => storage_error(res),
    }
}

#[handler]
async fn save(req: &mut Request, res: &mut Response) {
    let Some(region) = req.form::<String>("region").await else {
        bad_form(res, "请填写地区。");
        return;
    };
    let mode = req.form::<String>("mode").await;
    let Some(mode) = mode.as_deref().and_then(DisplayMode::from_key) else {
        bad_form(res, "请选择有效的展示模式。");
        return;
    };
    let layout = req.form::<String>("layout").await;
    let Some(layout) = layout.as_deref().and_then(PlateLayout::from_key) else {
        bad_form(res, "请选择有效的构图方式。");
        return;
    };
    let month = req.form::<String>("month").await;
    let snapshot = req.form::<String>("snapshot").await;
    let Some((month, mock_snapshot)) = parse_choice(month).zip(parse_choice(snapshot)) else {
        bad_form(res, "请选择有效的月份和销量设置。");
        return;
    };
    let region = region.trim().to_owned();
    let prefs = FramePreferences {
        mode,
        layout,
        region: (!region.is_empty()).then_some(region),
        month,
        mock_snapshot,
    };
    if let Err(error) = prefs.validate() {
        res.status_code(StatusCode::BAD_REQUEST);
        render_page(res, &prefs, None, &error.to_string());
        return;
    }
    match tokio::task::spawn_blocking(move || project_database()?.save_frame_preferences(&prefs))
        .await
    {
        Ok(Ok(())) => res.render(Redirect::other("/admin?saved=1")),
        _ => storage_error(res),
    }
}

fn parse_choice(value: Option<String>) -> Option<Option<u8>> {
    let value = value?;
    if value == "auto" {
        Some(None)
    } else {
        value.parse().ok().map(Some)
    }
}

#[handler]
async fn preview(res: &mut Response) {
    match tokio::task::spawn_blocking(render_preview).await {
        Ok(Ok(bytes)) => {
            res.headers_mut().insert(
                header::CONTENT_TYPE,
                header::HeaderValue::from_static("image/png"),
            );
            res.headers_mut().insert(
                header::CACHE_CONTROL,
                header::HeaderValue::from_static("no-store"),
            );
            let _ = res.write_body(bytes);
        }
        _ => storage_error(res),
    }
}

fn render_preview() -> AppResult<Vec<u8>> {
    let store = project_database()?;
    let settings = FrameSettings::from_store(&store)?;
    let (_, plate) = settings.display_plate(&SceneService::new(store))?;
    let mut png = std::io::Cursor::new(Vec::new());
    plate::compose(
        &plate,
        &mut AssetManager::default(),
        plate::PAPER,
        settings.layout,
    )?
    .write_to(&mut png, image::ImageFormat::Png)?;
    Ok(png.into_inner())
}

fn bad_form(res: &mut Response, message: &str) {
    res.status_code(StatusCode::BAD_REQUEST);
    render_page(res, &FramePreferences::default(), None, message);
}

fn storage_error(res: &mut Response) {
    res.status_code(StatusCode::INTERNAL_SERVER_ERROR);
    res.render(Text::Plain(
        "无法读取或更新相框数据。请检查数据库与素材路径。",
    ));
}

fn render_page(
    res: &mut Response,
    prefs: &FramePreferences,
    runtime: Option<&FrameRuntime>,
    message: &str,
) {
    let month_options: String = (1..=12)
        .map(|month| {
            format!(
                "<option value=\"{month}\"{}>{month} 月</option>",
                selected(prefs.month == Some(month))
            )
        })
        .collect();
    let snapshot_options: String = [(0, "关闭"), (1, "模拟销量 1"), (2, "模拟销量 2")]
        .into_iter()
        .map(|(value, name)| {
            format!(
                "<option value=\"{value}\"{}>{name}</option>",
                selected(prefs.mock_snapshot == Some(value))
            )
        })
        .collect();
    let mode_options: String = DisplayMode::ALL
        .into_iter()
        .map(|mode| {
            let label = match mode {
                DisplayMode::Seasonal => "当季图版",
                _ => mode.label(),
            };
            format!(
                "<option value=\"{}\"{}>{label}</option>",
                mode.key(),
                selected(prefs.mode == mode)
            )
        })
        .collect();
    let layouts: String = PlateLayout::ALL
        .into_iter()
        .map(|layout| {
            format!(
                "<option value=\"{}\"{}>{}</option>",
                layout.key(),
                selected(layout == prefs.layout),
                layout.label()
            )
        })
        .collect();
    let page = include_str!("admin.html")
        .replace("{{layouts}}", &layouts)
        .replace("{{modes}}", &mode_options)
        .replace("{{month_auto}}", selected(prefs.month.is_none()))
        .replace("{{snapshot_auto}}", selected(prefs.mock_snapshot.is_none()))
        .replace("{{months}}", &month_options)
        .replace("{{snapshots}}", &snapshot_options)
        .replace("{{message}}", &escape(message))
        .replace(
            "{{frame_status}}",
            &escape(&runtime.map(frame_status).unwrap_or_default()),
        )
        .replace("{{region}}", &escape(prefs.region.as_deref().unwrap_or("")));
    res.render(Text::Html(page));
}

fn selected(active: bool) -> &'static str {
    if active { " selected" } else { "" }
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn frame_status(runtime: &FrameRuntime) -> String {
    let last = runtime
        .last_success_at
        .and_then(|epoch| chrono::DateTime::from_timestamp(epoch, 0))
        .map_or_else(
            || "暂无成功画面记录".to_owned(),
            |time| {
                let china = chrono::FixedOffset::east_opt(8 * 3600)
                    .expect("valid China Standard Time offset");
                format!(
                    "最近成功刷新 · {}（北京时间）",
                    time.with_timezone(&china).format("%m-%d %H:%M:%S")
                )
            },
        );
    match &runtime.error {
        Some(error) => format!("{last} · 最近更新失败：{error}"),
        None => last,
    }
}
