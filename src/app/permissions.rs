//! The macOS setup window owns no recorder, global shortcut or model invitation.
use super::*;
use std::process::Command;

unsafe extern "C" {
    fn ditto_microphone_allowed() -> bool;
    fn ditto_request_microphone() -> bool;
    fn ditto_input_allowed() -> bool;
    fn ditto_accessibility_allowed() -> bool;
}

#[derive(Clone, Copy)]
pub(super) struct Access {
    microphone: bool,
    input: bool,
    accessibility: bool,
}

impl Access {
    fn read() -> Self {
        // SAFETY: main-thread queries without arguments or callbacks into Rust.
        unsafe {
            Self {
                microphone: ditto_microphone_allowed(),
                input: ditto_input_allowed(),
                accessibility: ditto_accessibility_allowed(),
            }
        }
    }

    fn ready(self) -> bool {
        self.microphone && self.input && self.accessibility
    }

    pub(super) fn pending() -> Option<Self> {
        if cfg!(feature = "teste") {
            return None;
        }
        let access = Self::read();
        (!access.ready()).then_some(access)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Permission {
    Microphone,
    Input,
    Accessibility,
}

impl Permission {
    fn open(self) {
        let pane = match self {
            Self::Microphone => {
                // SAFETY: AVFoundation handles its own asynchronous completion.
                if unsafe { ditto_request_microphone() } {
                    return;
                }
                "Microphone"
            }
            Self::Input => "ListenEvent",
            Self::Accessibility => "Accessibility",
        };
        let url = format!("x-apple.systempreferences:com.apple.preference.security?Privacy_{pane}");
        let _ = Command::new("open").arg(url).spawn();
    }
}

fn reveal() {
    if let Ok(exe) = std::env::current_exe() {
        let app = exe.ancestors().find(|p| p.extension().is_some_and(|ext| ext == "app"));
        win::show_in_folder(app.unwrap_or(&exe));
    }
}

pub(super) struct Setup {
    startup: Option<Startup>,
    access: Access,
    checked: Instant,
    app: Option<Box<App>>,
}

impl Setup {
    pub(super) fn new(startup: Startup, access: Access) -> Self {
        Self { startup: Some(startup), access, checked: Instant::now(), app: None }
    }
}

impl eframe::App for Setup {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(app) = &mut self.app {
            app.logic(ctx, frame);
        } else {
            let interval = Duration::from_millis(750);
            if self.checked.elapsed() >= interval {
                self.access = Access::read();
                self.checked = Instant::now();
            }
            ctx.request_repaint_after(interval.saturating_sub(self.checked.elapsed()));
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        if let Some(app) = &mut self.app {
            app.ui(ui, frame);
        } else if show(ui, self.access) {
            // Recheck at the click, even if Settings changed between polls.
            self.access = Access::read();
            if self.access.ready() && let Some(startup) = self.startup.take() {
                self.app = Some(Box::new(App::new(startup, ui.ctx(), frame.storage())));
                ui.ctx().request_repaint();
            }
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if let Some(app) = &mut self.app {
            app.save(storage);
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Some(app) = &mut self.app {
            app.on_exit(gl);
        }
    }
}

fn show(ui: &mut Ui, access: Access) -> bool {
    let pal = palette(ui.ctx());
    let all = ui.max_rect();
    ui.painter().rect_filled(all, 0., pal.paper);
    App::chrome(ui, all, pal);
    let body = all.with_min_y(all.top() + TOP);
    let area = Rect::from_center_size(body.center(), vec2((body.width() - 64.).min(650.), 398.));
    let mut ui = ui.new_child(UiBuilder::new().max_rect(area).id_salt("permissions"));
    ui.spacing_mut().item_spacing.y = 0.;
    let title = slot(&mut ui, 38.);
    label(&ui, title, t::MAC_SETUP.get(), TITLE, SEMI, pal.ink);
    let guide = slot(&mut ui, 28.);
    label(&ui, guide, t::MAC_GUIDE.get(), 14., REGULAR, pal.quiet);
    ui.add_space(15.);
    let rows = [
        (Permission::Microphone, access.microphone, Icon::Mic, t::MICROPHONE, t::MAC_MIC),
        (Permission::Input, access.input, Icon::Keyboard, t::MAC_INPUT, t::MAC_INPUT_HINT),
        (Permission::Accessibility, access.accessibility, Icon::Gear, t::MAC_ACCESS, t::MAC_ACCESS_HINT),
    ];
    let mut first = true;
    for (i, (kind, allowed, glyph, title, hint)) in rows.into_iter().enumerate() {
        let row = slot(&mut ui, 70.);
        panel(&ui, row, pal.side, pal.line);
        icon(ui.painter(), glyph, row.left_center() + vec2(29., 0.), 20., pal.ink, pal.side);
        let action = end_of(row.shrink(14.), 144., 36.);
        let copy = row.with_min_x(row.left() + 56.).with_max_x(action.left() - 8.);
        label(&ui, copy.translate(vec2(0., -10.)), title.get(), 16., SEMI, pal.ink);
        label(&ui, copy.translate(vec2(0., 11.)), hint.get(), SMALL, REGULAR, pal.quiet);
        if allowed {
            let ink = if ui.ctx().theme() == egui::Theme::Dark {
                egui::Color32::from_rgb(111, 216, 167)
            } else {
                egui::Color32::from_rgb(18, 119, 74)
            };
            icon(ui.painter(), Icon::Check, action.left_center() + vec2(25., 0.), 14., ink, pal.side);
            label(&ui, action.with_min_x(action.left() + 40.), t::MAC_ALLOWED.get(), 14., SEMI, ink);
        } else {
            let mut child = ui.new_child(UiBuilder::new().max_rect(action).id_salt(i));
            let name = if kind == Permission::Microphone { t::MAC_ALLOW } else { t::MAC_SETTINGS };
            if button(&mut child, action, name.get(), None, first, true).clicked() {
                kind.open();
            }
            first = false;
        }
        ui.add_space(8.);
    }
    ui.add_space(8.);
    let footer = slot(&mut ui, 66.);
    let action = end_of(footer, 160., 38.);
    let ready = access.ready();
    let hint = if ready { t::MAC_READY } else { t::MAC_HELP };
    let mut job = text(hint.get(), SMALL, REGULAR, pal.quiet);
    job.wrap.max_width = action.left() - footer.left() - 18.;
    let galley = ui.painter().layout_job(job);
    let pos = footer.left_center() - vec2(0., galley.size().y / 2.);
    ui.painter().galley(pos, galley, pal.quiet);
    if ready {
        button(&mut ui, action, t::MAC_OPEN.get(), None, true, true).clicked()
    } else {
        if button(&mut ui, action, t::MAC_FIND.get(), None, false, true).clicked() {
            reveal();
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_all_three_permissions_unlock_dictation() {
        let ctx = egui::Context::default();
        setup(&ctx);
        for mask in 0..8 {
            let access = Access {
                microphone: mask & 1 != 0,
                input: mask & 2 != 0,
                accessibility: mask & 4 != 0,
            };
            assert_eq!(access.ready(), mask == 7);
            let screen = Rect::from_min_size(egui::Pos2::ZERO, win::LEAST.into());
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| assert!(!show(ui, access)));
            out.textures_delta.clear();
            let labels: Vec<_> = out.shapes.iter().filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => {
                    assert!(screen.contains_rect(t.galley.rect.translate(t.pos.to_vec2())));
                    Some(t.galley.text())
                }
                _ => None,
            }).collect();
            assert_eq!(labels.contains(&t::MAC_OPEN.get()), mask == 7);
            assert_eq!(labels.contains(&t::MAC_FIND.get()), mask != 7);
            assert_eq!(labels.iter().filter(|s| **s == t::MAC_ALLOWED.get()).count(), (mask as u32).count_ones() as usize);
        }
    }
}
