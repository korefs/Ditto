use super::*;
use std::path::Path;

/// Reserve the prompt before showing it. Closing the window or crashing before
/// eframe's next settings flush must not cause a second invitation.
fn claim(dir: &Path, first: bool, installed: bool, compatible: bool) -> bool {
    first
        && !installed
        && compatible
        && std::fs::create_dir_all(dir)
            .and_then(|_| std::fs::File::create_new(dir.join("cohere-nano.offered")))
            .is_ok()
}

pub(super) fn offer(first: bool) -> bool {
    if cfg!(feature = "teste") && std::env::var_os("DITADO_FIRST_RUN").is_none() {
        return false;
    }
    claim(&win::data_dir(), first, models::KINDS[0].path().is_some(), fix::able())
}

pub(super) fn show(ctx: &egui::Context, pal: Palette) -> Option<bool> {
    let frame = egui::Frame::new()
        .stroke((1., pal.edge))
        .fill(pal.side)
        .inner_margin(24)
        .corner_radius(14.);
    let response = egui::Modal::new(egui::Id::unique("cohere-welcome")).frame(frame).show(ctx, |ui| {
        ui.set_width(398.);
        ui.label(egui::RichText::new(t::COHERE_TITLE.get()).strong().size(21.).color(pal.ink));
        ui.add_space(10.);
        ui.label(egui::RichText::new(t::COHERE_HINT.get()).size(15.).color(pal.quiet));
        ui.add_space(20.);
        let row = slot(ui, 40.);
        let yes = end_of(row, 144., 40.);
        let no = end_of(row.with_max_x(yes.left() - 10.), 134., 40.);
        if button(ui, yes, t::DOWNLOAD.get(), None, true, true).clicked() {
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
        assert!(!claim(path, false, false, true));
        assert!(!claim(path, true, true, true));
        assert!(!claim(path, true, false, false));
        assert!(claim(path, true, false, true));
        // Even if the first process was killed before prefs were saved.
        assert!(!claim(path, true, false, true));
        assert!(!claim(path, false, false, true));
    }
}
