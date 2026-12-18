use super::{LAN, escape, project_database, send_picture, storage_error};
use salvo::{
    http::{StatusCode, header},
    prelude::*,
    writing::Redirect,
};
use std::fmt::Write;
const PAGE: u32 = 12;

fn stamp(epoch: i64) -> String {
    chrono::DateTime::from_timestamp(epoch, 0)
        .map(|dt| {
            dt.with_timezone(&chrono::FixedOffset::east_opt(8 * 3600).unwrap())
                .format("%Y.%m.%d　%H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

#[handler]
pub async fn index_page(req: &Request, res: &mut Response) {
    let fav = req.query::<u8>("favorites") == Some(1);
    let page = req.query::<u32>("page").unwrap_or(1).clamp(1, 1000000);
    let Ok(Ok(mut rows)) = tokio::task::spawn_blocking(move || {
        project_database()?.gallery(fav, (page - 1) * PAGE, PAGE + 1)
    })
    .await
    else {
        return storage_error(res);
    };
    let more = rows.len() > PAGE as usize;
    rows.truncate(PAGE as usize);
    let mut cards = String::new();
    let tab = u8::from(fav);
    for item in rows {
        let id = item.id;
        let title = if item.title.is_empty() {
            format!("花束 {id:03}")
        } else {
            escape(&item.title)
        };
        let date = stamp(item.saved);
        let state = if item.displayed.is_some() {
            "已上屏"
        } else {
            "预览"
        };
        let (action, label) = if item.favorite {
            ("unfavorite", "♥ 已收藏")
        } else {
            ("favorite", "♡ 收藏")
        };
        let replay = if LAN.get().is_some() {
            r#"<button class="primary" name="action" value="replay">立即上屏</button>"#
        } else {
            ""
        };
        let _ = write!(
            cards,
            r#"<article>
<a class="picture" href="/admin/gallery/image.png?id={id}" target="_blank" rel="noopener"><img width="800" height="480" loading="lazy" src="/admin/gallery/image.png?id={id}" alt="{title}，查看原图"></a>
<div class="info"><div class="meta"><time>{date}</time><span>{state}</span></div>
<h2>{title}</h2>
<form method="post" action="/admin/gallery">
<input type="hidden" name="id" value="{id}"><input type="hidden" name="favorites" value="{tab}"><input type="hidden" name="page" value="{page}">
<div class="actions"><button name="action" aria-pressed="{pressed}" value="{action}">{label}</button>{replay}</div>
</form>
<details><summary>重命名</summary><form class="edit" method="post" action="/admin/gallery">
<input type="hidden" name="id" value="{id}"><input type="hidden" name="favorites" value="{tab}"><input type="hidden" name="page" value="{page}">
<input name="title" aria-label="花束名称" maxlength="40" placeholder="给这束花起个名字" value="{name}"><button name="action" value="rename">保存</button></form></details></div></article>"#,
            pressed = item.favorite,
            name = escape(&item.title)
        );
    }
    if cards.is_empty() {
        if page > 1 {
            res.render(Redirect::other(format!(
                "/admin/gallery?favorites={tab}&page={}",
                page - 1
            )));
            return;
        }
        let tip = if fav {
            "还没有收藏。点击画面下方的「♡ 收藏」，就能在这里找到它。"
        } else {
            "还没有历史画面。回到相框设置，生成第一张预览。"
        };
        cards = format!(r#"<p class="empty">{tip}</p>"#);
    }
    let mut pager = String::new();
    if page > 1 {
        let _ = write!(
            pager,
            r#"<a href="?favorites={tab}&page={}">← 上一页</a>"#,
            page - 1
        );
    }
    if more {
        let _ = write!(
            pager,
            r#"<a href="?favorites={tab}&page={}">下一页 →</a>"#,
            page + 1
        );
    }
    let message = match req.query::<String>("notice").as_deref() {
        Some("favorite") => "已加入收藏夹。",
        Some("unfavorite") => "已取消收藏。",
        Some("rename") => "名称已保存。",
        Some("replayed") => "已重新上屏，下次仍按原计划刷新。",
        _ => "",
    };
    res.render(Text::Html(
        include_str!("gallery.html")
            .replace("{{tab}}", if fav { "favorites" } else { "history" })
            .replace("{{message}}", message)
            .replace("{{pager}}", &pager)
            .replace("{{cards}}", &cards),
    ));
}

#[handler]
pub async fn image_page(req: &Request, res: &mut Response) {
    let Some(id) = req.query::<i64>("id") else {
        res.status_code(StatusCode::BAD_REQUEST);
        return;
    };
    match tokio::task::spawn_blocking(move || project_database()?.gallery_image(id)).await {
        Ok(Ok(Some(bytes))) => {
            res.headers_mut().insert(
                header::CONTENT_TYPE,
                header::HeaderValue::from_static("image/png"),
            );
            let _ = res.write_body(bytes);
        }
        Ok(Ok(None)) => {
            res.status_code(StatusCode::NOT_FOUND);
        }
        _ => storage_error(res),
    }
}

#[handler]
pub async fn update(req: &mut Request, res: &mut Response) {
    let Some(id) = req.form::<i64>("id").await.filter(|id| *id > 0) else {
        res.status_code(StatusCode::BAD_REQUEST);
        return;
    };
    let action = req.form::<String>("action").await.unwrap_or_default();
    let title = req.form::<String>("title").await.unwrap_or_default();
    let tab = req.form::<u8>("favorites").await.unwrap_or(1).min(1);
    let page = req.form::<u32>("page").await.unwrap_or(1).clamp(1, 1000000);
    if action == "replay" && LAN.get().is_some() {
        send_picture(res, Some(id)).await;
        return;
    }
    if !matches!(action.as_str(), "favorite" | "unfavorite" | "rename")
        || title.chars().count() > 40
    {
        res.status_code(StatusCode::BAD_REQUEST);
        return;
    }
    let redirect = format!("/admin/gallery?favorites={tab}&page={page}&notice={action}");
    match tokio::task::spawn_blocking(move || {
        let db = project_database()?;
        if action == "rename" {
            db.name_image(id, &title)
        } else {
            db.favorite(id, action == "favorite")
        }
    })
    .await
    {
        Ok(Ok(true)) => res.render(Redirect::other(redirect)),
        Ok(Ok(false)) => {
            res.status_code(StatusCode::NOT_FOUND);
        }
        _ => storage_error(res),
    }
}
