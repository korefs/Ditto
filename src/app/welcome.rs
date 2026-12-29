use super::*;
use std::path::Path;

pub(super) const APPLE: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

/// Reserve the prompt before showing it. Closing the window or crashing before
/// eframe's next settings flush must not cause a second invitation.
fn claim(dir: &Path, first: bool, installed: bool, compatible: bool, apple: bool) -> bool {
    first
        && !installed
        && compatible
        && std::fs::create_dir_all(dir)
            .and_then(|_| std::fs::File::create_new(dir.join(if apple { "kirinki-global.offered" } else { "cohere-nano.offered" })))
            .is_ok()
}

pub(super) fn offer(first: bool) -> bool {
    if cfg!(feature = "teste") && std::env::var_os("DITADO_FIRST_RUN").is_none() {
        return false;
    }
    let installed = !APPLE && models::KINDS[0].path().is_some();
    claim(&win::data_dir(), first, installed, fix::able(), APPLE)
}

pub(super) fn show(ctx: &egui::Context, pal: Palette) -> Option<bool> {
    let installed = APPLE && models::KIRINKI.path().is_some();
    let (title, hint, action) = if installed {
        (t::KIRINKI_TITLE, t::KIRINKI_READY, t::USE_MODEL)
    } else if APPLE {
        (t::KIRINKI_TITLE, t::KIRINKI_HINT, t::DOWNLOAD_USE)
    } else {
        (t::COHERE_TITLE, t::COHERE_HINT, t::DOWNLOAD)
    };
    let frame = egui::Frame::new()
        .stroke((1., pal.edge))
        .fill(pal.side)
        .inner_margin(24)
        .corner_radius(14.);
    let response = egui::Modal::new(egui::Id::unique("model-welcome")).frame(frame).show(ctx, |ui| {
        ui.set_width(398.);
        ui.label(egui::RichText::new(title.get()).strong().size(21.).color(pal.ink));
        ui.add_space(10.);
        ui.label(egui::RichText::new(hint.get()).size(15.).color(pal.quiet));
        ui.add_space(20.);
        let row = slot(ui, 40.);
        let yes = end_of(row, 190., 40.);
        let no = end_of(row.with_max_x(yes.left() - 10.), 134., 40.);
        if button(ui, yes, action.get(), None, true, true).clicked() {
            Some(true)
        } else if button(ui, no, t::NOT_NOW.get(), None, false, true).clicked() {
            Some(false)
        } else {
            None
        }
    });
    response.inner.or_else(|| response.should_close().then_some(false))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invitation_is_claimed_only_on_a_supported_first_run() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        assert!(!claim(path, false, false, true, false));
        assert!(!claim(path, true, true, true, false));
        assert!(!claim(path, true, false, false, false));
        assert!(claim(path, true, false, true, false));
        assert!(path.join("cohere-nano.offered").exists());
        assert!(claim(path, true, false, true, true));
        assert!(path.join("kirinki-global.offered").exists());
        assert!(!claim(path, true, false, true, true));
        // Even if the first process was killed before prefs were saved.
        assert!(!claim(path, true, false, true, false));
        assert!(!claim(path, false, false, true, false));
    }
}
