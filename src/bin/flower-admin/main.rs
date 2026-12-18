mod catalog;
mod gallery;
use chrono::Datelike;

use salvo::{
    http::{StatusCode, header},
    prelude::*,
    writing::Redirect,
};
use yunnan_flower_frame_poc::{
    AppResult,
    asset_manager::AssetManager,
    domain::{BouquetDesign, BouquetStyle, DisplayMode, PlateLayout, Vessel},
    flower_store::{BouquetChoice, FramePreferences, FrameRuntime, PanelOptions, project_database},
    plate,
    service::SceneService,
    settings::FrameSettings,
};

static LAN: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();

const PORT: u16 = 8765;

#[tokio::main]
async fn main() -> AppResult<()> {
    project_database()?;
    let mut ip = std::net::Ipv4Addr::LOCALHOST;
    if let Ok(bind) = std::env::var("FLOWER_ADMIN_IP") {
        ip = bind.parse()?;
        if !ip.is_private() {
            return Err("expected private IPv4 address".into());
        }
        let token = std::env::var("FLOWER_ADMIN_BASIC")?;
        if token.len() < 20 {
            return Err("missing credentials".into());
        }
        LAN.set((format!("{ip}:{PORT}"), format!("Basic {token}")))
            .ok();
    }
    let router = Router::new()
        .hoop(local_request)
        .get(index)
        .push(Router::with_path("admin").get(admin).post(save))
        .push(Router::with_path("admin/bouquet").post(bouquet))
        .push(Router::with_path("admin/preview.png").get(preview))
        .push(Router::with_path("admin/refresh").post(refresh))
        .push(Router::with_path("admin/last.png").get(last_frame))
        .push(
            Router::with_path("admin/gallery")
                .get(gallery::index_page)
                .post(gallery::update),
        )
        .push(Router::with_path("admin/gallery/image.png").get(gallery::image_page))
        .push(Router::with_path("admin/flowers").get(catalog::list))
        .push(
            Router::with_path("admin/flower")
                .get(catalog::edit)
                .post(catalog::save),
        );
    let acceptor = TcpListener::new((ip, PORT)).try_bind().await?;
    println!("云南花事管理后台 · http://{ip}:{PORT}/admin");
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
    res.headers_mut().insert(
        header::X_FRAME_OPTIONS,
        header::HeaderValue::from_static("DENY"),
    );
    res.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    if let Some((address, auth)) = LAN.get() {
        let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
        let expected = format!("http://{address}");
        if host != Some(address.as_str())
            || (req.method().as_str() == "POST" || headers.contains_key(header::ORIGIN))
                && origin != Some(expected.as_str())
        {
            res.status_code(StatusCode::FORBIDDEN);
            ctrl.skip_rest();
        } else if headers.get(header::AUTHORIZATION).map(|v| v.as_bytes()) != Some(auth.as_bytes())
        {
            res.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                header::HeaderValue::from_static("Basic realm=Fancywall"),
            );
            res.status_code(StatusCode::UNAUTHORIZED);
            ctrl.skip_rest();
        }
        return;
    }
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
            render_preview().ok().and_then(|png| {
                store
                    .archive(&png, chrono::Utc::now().timestamp(), false)
                    .map_err(|e| eprintln!("gallery: {e}"))
                    .ok()
            }),
            store.bouquet_choice()?,
            store.frame_runtime()?,
            store.panel_options()?,
        ))
    })
    .await
    {
        Ok(Ok((prefs, snapshot_id, choice, runtime, options))) => render_page(
            res,
            &prefs,
            Some(&runtime),
            snapshot_id,
            choice,
            options,
            if let Some(code) = req.query::<String>("bouquet") {
                match code.as_str() {
                    "next" => "新花束已保存。可继续换一束，或锁定当前组合。",
                    "lock" => "已锁定预览中的组合，暂停每日换花。",
                    "unlock" => "已恢复每日轮换。",
                    "reset" => "已恢复今天的默认花束。",
                    "empty" => "没有可锁定的花束，请调整花期或地区。",
                    "few" => "当前可选花卉不足两种，请调整月份或地区。",
                    _ => "花束状态已变化，请重新操作。",
                }
            } else if req.query::<u8>("sent") == Some(1) {
                "已完成全刷，屏幕已休眠。"
            } else if req.query::<u8>("failed") == Some(1) {
                "未完成刷新，请检查画面与设备状态，稍后再试。"
            } else if req.query::<u8>("saved") == Some(1) {
                "设置已保存。可预览后立即刷新。"
            } else {
                ""
            },
        ),
        _ => storage_error(res),
    }
}

#[handler]
async fn bouquet(req: &mut Request, res: &mut Response) {
    let action = req.form::<String>("action").await.unwrap_or_default();
    let offset = req.form::<u32>("offset").await;
    match tokio::task::spawn_blocking(move || -> AppResult<&'static str> {
        let store = project_database()?;
        let settings = FrameSettings::from_store(&store)?;
        let old = settings.choice;
        if !settings.daily || Some(old.offset) != offset {
            return Ok("stale");
        }
        let service = SceneService::new(store);
        let mut choice = old;
        let result = match action.as_str() {
            "next" | "random" if old.locked_day.is_none() => {
                let Some(new) = settings.next_choice(&service, action == "random")? else {
                    return Ok("few");
                };
                choice = new;
                "next"
            }
            "lock" if old.locked_day.is_none() => {
                if settings.display_plate(&service)?.1.specimens.is_empty() {
                    return Ok("empty");
                }
                choice.locked_day = Some(settings.day.num_days_from_ce());
                "lock"
            }
            "unlock" if old.locked_day.is_some() => {
                choice.locked_day = None;
                "unlock"
            }
            "reset" if old.locked_day.is_none() => {
                choice.offset = 0;
                "reset"
            }
            _ => return Ok("stale"),
        };
        Ok(if service.repository().change_bouquet(old, choice)? {
            result
        } else {
            "stale"
        })
    })
    .await
    {
        Ok(Ok(code)) => res.render(Redirect::other(format!("/admin?bouquet={code}"))),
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
    let style = req.form::<String>("style").await;
    let vessel = req.form::<String>("vessel").await;
    let Some(style) = BouquetStyle::from_key(style.as_deref().unwrap_or("round")) else {
        return bad_form(res, "请选择花艺风格");
    };
    let Some(vessel) = Vessel::from_key(vessel.as_deref().unwrap_or("auto")) else {
        return bad_form(res, "请选择花器");
    };
    let prefs = FramePreferences {
        calendar: req.form::<String>("calendar").await.as_deref() == Some("on"),
        design: BouquetDesign { style, vessel },
        daily: req.form::<String>("daily").await.as_deref() == Some("on")
            && mode == DisplayMode::Seasonal
            && layout == PlateLayout::Bouquet,
        mode,
        layout,
        region: (!region.is_empty()).then_some(region),
        month,
        mock_snapshot,
    };
    if let Err(error) = prefs.validate() {
        res.status_code(StatusCode::BAD_REQUEST);
        render_page(
            res,
            &prefs,
            None,
            None,
            Default::default(),
            Default::default(),
            &error.to_string(),
        );
        return;
    }
    let panel = LAN.get().is_some();
    let mut options = PanelOptions::default();
    let has_options = panel || req.form::<String>("gray").await.is_some();
    if has_options {
        let Some(brightness) = req
            .form::<i16>("brightness")
            .await
            .filter(|v| (-50..=50).contains(v))
        else {
            return bad_form(res, "亮度超出范围");
        };
        let Some(contrast) = req
            .form::<i16>("contrast")
            .await
            .filter(|v| (-50..=50).contains(v))
        else {
            return bad_form(res, "对比度超出范围");
        };
        let Some(hour) = req
            .form::<i8>("hour")
            .await
            .filter(|h| (-2..=23).contains(h))
        else {
            return bad_form(res, "请选择刷新时间");
        };
        options = PanelOptions {
            brightness,
            contrast,
            native: req.form::<String>("gray").await.as_deref() == Some("4"),
            hour: (hour != -2).then_some(hour),
        };
    }
    if req.query::<u8>("draft") == Some(1) {
        let ink = req.query::<String>("view").as_deref() == Some("ink");
        match tokio::task::spawn_blocking(move || {
            let store = project_database()?;
            if !has_options {
                options = store.panel_options()?;
            }
            let settings = FrameSettings::draft(&store, prefs, options.hour)?;
            preview_bytes(store, &settings, options, ink)
        })
        .await
        {
            Ok(Ok(png)) => {
                res.headers_mut().insert(
                    header::CONTENT_TYPE,
                    header::HeaderValue::from_static("image/png"),
                );
                let _ = res.write_body(png);
            }
            _ => {
                res.status_code(StatusCode::UNPROCESSABLE_ENTITY);
            }
        }
        return;
    }
    let send = panel && req.form::<String>("action").await.as_deref() == Some("send");
    match tokio::task::spawn_blocking(move || {
        if has_options {
            project_database()?.save_panel(&prefs, options)
        } else {
            project_database()?.save_frame_preferences(&prefs)
        }
    })
    .await
    {
        Ok(Ok(())) if send => send_frame(res).await,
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
async fn refresh(res: &mut Response) {
    if LAN.get().is_none() {
        res.status_code(StatusCode::NOT_FOUND);
        return;
    }
    send_frame(res).await;
}

async fn send_frame(res: &mut Response) {
    send_picture(res, None).await;
}
async fn send_picture(res: &mut Response, replay: Option<i64>) {
    let result = tokio::task::spawn_blocking(move || {
        let exe = std::env::current_exe()?.with_file_name("fancywall-pi");
        let mut command = std::process::Command::new(exe);
        if let Some(id) = replay {
            command.arg("--replay").arg(id.to_string());
        } else {
            command.arg("--refresh");
        }
        command.status()
    })
    .await;
    res.render(Redirect::other(
        if matches!(result,Ok(Ok(status)) if status.success()) {
            if replay.is_some() {
                "/admin/gallery?notice=replayed"
            } else {
                "/admin?sent=1"
            }
        } else {
            "/admin?failed=1"
        },
    ));
}

#[handler]
async fn last_frame(res: &mut Response) {
    if LAN.get().is_some()
        && let Ok(bytes) = std::fs::read("last.png")
    {
        res.headers_mut().insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("image/png"),
        );
        let _ = res.write_body(bytes);
    } else {
        res.status_code(StatusCode::NOT_FOUND);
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
    let options = store.panel_options()?;
    let settings = FrameSettings::from_store(&store)?;
    preview_bytes(store, &settings, options, LAN.get().is_some())
}

fn preview_bytes(
    store: yunnan_flower_frame_poc::flower_store::SqliteFlowerStore,
    settings: &FrameSettings,
    options: PanelOptions,
    ink: bool,
) -> AppResult<Vec<u8>> {
    if ink {
        let gray = yunnan_flower_frame_poc::panel_image::render_settings(store, settings, options)?;
        let mut png = std::io::Cursor::new(Vec::new());
        gray.write_to(&mut png, image::ImageFormat::Png)?;
        return Ok(png.into_inner());
    }
    let (_, plate) = settings.display_plate(&SceneService::new(store))?;
    if plate.specimens.is_empty() {
        return Err("empty selection".into());
    }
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
    render_page(
        res,
        &FramePreferences::default(),
        None,
        None,
        Default::default(),
        Default::default(),
        message,
    );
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
    snapshot_id: Option<i64>,
    choice: BouquetChoice,
    options: PanelOptions,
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
    let hours: String = (-2i8..24)
        .map(|h| {
            let label = match h {
                -2 => "每小时检查".to_owned(),
                -1 => "仅手动刷新".to_owned(),
                _ => format!("每天 {h:02}:00"),
            };
            format!(
                "<option value='{h}'{}>{label}</option>",
                selected(options.hour.unwrap_or(-2) == h)
            )
        })
        .collect();
    let controls = if prefs.daily {
        let controls = if choice.locked_day.is_some() {
            r#"<button name="action" value="unlock">解锁并恢复每日轮换</button>"#
        } else {
            r#"<button name="action" value="next">换一束</button><button class="secondary" name="action" value="random">随机搭配</button><button class="secondary" name="action" value="lock">锁定这束</button>"#
        };
        let reset = if choice.offset != 0 && choice.locked_day.is_none() {
            r#"<button class="reset" name="action" value="reset">恢复今日默认</button>"#
        } else {
            ""
        };
        format!(
            r#"<form class="bouquet" method="post" action="/admin/bouquet"><input type="hidden" name="offset" value="{}">{controls}{reset}</form><p class="frame-status">换花会保存预览。锁定后不再跨日轮换，更改地区或月份会解除锁定。</p>"#,
            choice.offset
        )
    } else {
        String::new()
    };
    let (url,favorite)=snapshot_id.map_or_else(||("/admin/preview.png".to_owned(),String::new()),|id|(
        format!("/admin/gallery/image.png?id={id}"),
        format!(r#"<form method="post" action="/admin/gallery"><input type="hidden" name="id" value="{id}"><button class="secondary" name="action" value="favorite">♡ 收藏这张预览</button></form>"#)
    ));
    let styles: String = BouquetStyle::OPTIONS
        .iter()
        .map(|&(style, key, label)| {
            format!(
                "<option value='{key}'{}>{label}</option>",
                selected(style == prefs.design.style)
            )
        })
        .collect();
    let vessels: String = Vessel::OPTIONS
        .iter()
        .map(|&(vessel, key, label)| {
            format!(
                "<option value='{key}'{}>{label}</option>",
                selected(vessel == prefs.design.vessel)
            )
        })
        .collect();
    let day = choice
        .locked_day
        .and_then(chrono::NaiveDate::from_num_days_from_ce_opt)
        .unwrap_or_else(|| {
            yunnan_flower_frame_poc::settings::bouquet_day(
                chrono::Utc::now(),
                options.hour.filter(|&h| h >= 0).unwrap_or(8),
            )
        });
    let theme = yunnan_flower_frame_poc::calendar::theme(day)
        .map(|(name, _)| name)
        .unwrap_or("常规花束");
    let page = include_str!("admin.html")
        .replace("{{calendar}}",if prefs.calendar{"checked"}else{""})
        .replace("{{theme}}",&format!("{day} · {theme}"))
        .replace("{{styles}}",&styles)
        .replace("{{vessels}}",&vessels)
        .replace("{{preview_url}}",&url)
        .replace("{{favorite}}",&favorite)
        .replace("{{controls}}",&controls)
        .replace("{{device}}",include_str!("device.html"))
        .replace("{{send}}",if LAN.get().is_some(){r#"<button type="submit" name="action" value="send">保存并立即刷新</button>"#}else{""})
        .replace("{{view}}",if LAN.get().is_some(){"ink"}else{"color"})
        .replace("{{last}}",if LAN.get().is_some() && std::path::Path::new("last.png").is_file(){"<details><summary>上次成功刷屏</summary><img src='/admin/last.png' alt='上次成功刷屏'></details>"}else{""})
        .replace("{{hours}}",&hours)
        .replace("{{native}}",selected(options.native))
        .replace("{{contrast}}",&options.contrast.to_string())
        .replace("{{brightness}}",&options.brightness.to_string())
        .replace("{{daily}}",if prefs.daily{"checked"}else{""})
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
