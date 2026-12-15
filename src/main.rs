mod makepad_adapter;

use makepad_adapter::MakepadAdapter;
use makepad_widgets::*;

app_main!(App);

script_mod! {
    use mod.prelude.widgets.*

    startup() do #(App::script_component(vm)){
        ui: Root{
            main_window := Window{
                window.inner_size: vec2(1360, 860)
                body +: {
                    plate_view := SolidView{
                        width: Fill
                        height: Fill
                        flow: Down
                        padding: Inset{left: 16 right: 16 top: 8 bottom: 12}
                        draw_bg.color: #xF8F3E4

                        plate_image := Image{
                            width: Fill
                            height: Fill
                            fit: ImageFit.Smallest
                        }
                        plate_note := Label{
                            width: Fill
                            height: Fit
                            text: ""
                            draw_text.color: #x4E5A49
                            draw_text.text_style.font_size: 13
                        }
                    }
                }
            }
        }
    }
}

#[derive(Script, ScriptHook)]
pub struct App {
    #[live]
    ui: WidgetRef,
    #[rust]
    adapter: MakepadAdapter,
    #[rust]
    plate_poll: Timer,
}

impl AppMain for App {
    fn script_mod(vm: &mut ScriptVm) -> ScriptValue {
        makepad_widgets::script_mod(vm);
        self::script_mod(vm)
    }

    fn handle_event(&mut self, cx: &mut Cx, event: &Event) {
        if matches!(event, Event::Startup) {
            self.adapter.refresh(cx, &self.ui);
            self.plate_poll = cx.start_interval(2.0);
        } else if let Event::WindowGeomChange(change) = event {
            let size = change.new_geom.inner_size;
            self.adapter.resize(cx, &self.ui, size.x, size.y);
        } else if self.plate_poll.is_event(event).is_some() {
            self.adapter.refresh(cx, &self.ui);
        }
        self.ui.handle_event(cx, event, &mut Scope::empty());
    }
}
