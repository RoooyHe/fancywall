use makepad_widgets::*;
use yunnan_flower_frame_poc::{
    AppResult,
    asset_manager::AssetManager,
    flower_store::{FrameRuntime, SqliteFlowerStore, project_database},
    frame_refresh::{FrameRefresh, FrameRequest},
    plate::{self, CanvasSize},
    service::SceneService,
    settings::FrameSettings,
};

#[derive(Default)]
pub struct MakepadAdapter {
    service: Option<SceneService<SqliteFlowerStore>>,
    assets: AssetManager,
    refresh: FrameRefresh,
    canvas: Option<CanvasSize>,
    displayed_note: Option<String>,
    reported_runtime: Option<FrameRuntime>,
    logged_error: Option<String>,
}

impl MakepadAdapter {
    pub fn refresh(&mut self, cx: &mut Cx, ui: &WidgetRef) {
        let candidate = self.current_plate();
        let assets = &mut self.assets;
        self.refresh.update(candidate, |frame| {
            let color =
                plate::compose_at(&frame.plate, assets, plate::PAPER, frame.size, frame.layout)?;
            let image = ui.image(cx, ids!(plate_image));
            if image.borrow().is_none() {
                return Err("相框图像控件尚未就绪".into());
            }
            let data = color
                .pixels()
                .map(|pixel| u32::from_le_bytes([pixel[2], pixel[1], pixel[0], 255]))
                .collect();
            let texture = Texture::new_with_format(
                cx,
                TextureFormat::VecBGRAu8_32 {
                    width: color.width() as usize,
                    height: color.height() as usize,
                    data: Some(data),
                    updated: TextureUpdated::Full,
                },
            );
            image.set_texture(cx, Some(texture));
            Ok(())
        });

        let note = self
            .refresh
            .note()
            .unwrap_or_else(|| "图版加载失败".to_owned());
        if self.displayed_note.as_ref() != Some(&note) {
            ui.label(cx, ids!(plate_note)).set_text(cx, &note);
            self.displayed_note = Some(note);
        }
        self.report_runtime();
    }

    fn report_runtime(&mut self) {
        let runtime = self.refresh.runtime();
        if self.logged_error != runtime.error {
            if let Some(error) = &runtime.error {
                eprintln!("Scene update failed: {error}");
            }
            self.logged_error = runtime.error.clone();
        }

        if self.reported_runtime.as_ref() != Some(runtime) {
            if let Some(service) = &self.service {
                if service.repository().save_frame_runtime(runtime).is_ok() {
                    self.reported_runtime = Some(runtime.clone());
                }
            }
        }
    }

    pub fn resize(&mut self, cx: &mut Cx, ui: &WidgetRef, width: f64, height: f64) {
        let next = CanvasSize::for_viewport(width - 32.0, height - 54.0);
        if self.canvas != Some(next) {
            self.canvas = Some(next);
            self.refresh(cx, ui);
        }
    }

    fn current_plate(&mut self) -> AppResult<FrameRequest> {
        if self.service.is_none() {
            self.service = Some(SceneService::new(project_database()?));
        }
        let service = self.service.as_ref().unwrap();
        let settings = FrameSettings::from_store(service.repository())?;
        let (mode, plate) = settings.display_plate(service)?;
        Ok(FrameRequest {
            mode,
            plate,
            layout: settings.layout,
            size: self.canvas.unwrap_or(CanvasSize::LANDSCAPE),
        })
    }
}
