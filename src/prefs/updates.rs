use super::*;
use ditado::update::{self, Channel, Status};
use ditado::profile;
use std::sync::{Arc, Mutex};

const INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

pub struct Updates {
    channel: Channel,
    automatic: bool,
    last: Option<Instant>,
    status: Arc<Mutex<Status>>,
}

impl Default for Updates {
    fn default() -> Self {
        Self {
            channel: Channel::installed(),
            automatic: profile::UPDATES,
            last: None,
            status: Arc::new(Mutex::new(Status::Idle)),
        }
    }
}

impl Updates {
    pub fn load(&mut self, get: impl Fn(&str) -> Option<String>) {
        if !profile::UPDATES { return; }
        if let Some(on) = get("auto-update").and_then(|s| s.parse().ok()) {
            self.automatic = on;
        }
        if let Some(channel) = get("update-channel") {
            self.channel = match channel.as_str() {
                "nightly" => Channel::Nightly,
                "stable" => Channel::Stable,
                _ => Channel::installed(),
            };
        }
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        storage.set_string("auto-update", self.automatic.to_string());
        // A manually installed binary should follow its own channel. Only keep
        // the user's choice on disk while a transition is pending.
        if !profile::UPDATES || self.channel == Channel::installed() || self.state() == Status::Ready {
            storage.remove_string("update-channel");
        } else {
            storage.set_string("update-channel", self.channel.key().into());
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if !self.automatic || matches!(self.state(), Status::Ready) {
            return;
        }
        let remaining = self.last.map(|t| INTERVAL.saturating_sub(t.elapsed())).unwrap_or_default();
        if remaining.is_zero() {
            self.start(ctx);
            ctx.request_repaint_after(INTERVAL);
        } else {
            ctx.request_repaint_after(remaining);
        }
    }

    fn state(&self) -> Status {
        *self.status.lock().unwrap()
    }

    fn start(&mut self, ctx: &egui::Context) {
        if !profile::UPDATES || matches!(self.state(), Status::Checking | Status::Downloading | Status::Ready) {
            return;
        }
        self.last = Some(Instant::now());
        let (ctx, channel, status) = (ctx.clone(), self.channel, self.status.clone());
        *status.lock().unwrap() = Status::Checking;
        std::thread::spawn(move || {
            let set = |s| {
                *status.lock().unwrap() = s;
                ctx.request_repaint();
            };
            set(update::check(channel, set));
        });
    }

    pub fn show(&mut self, ui: &mut Ui, pal: Palette) {
        section(ui, t::UPDATES.get(), pal);
        let title = format!("{}  {}", t::VERSION.get(), profile::version());
        if !profile::UPDATES {
            setting(ui, &title, t::DEV_UPDATES.get(), 0., false, pal);
            return;
        }
        let state = self.state();
        let available = !matches!(state, Status::Checking | Status::Downloading | Status::Ready);
        let toggle = switch(ui, t::AUTO_UPDATE.get(), t::UPDATE_HINT.get(), self.automatic, false, pal);
        if toggle {
            self.automatic = !self.automatic;
            if self.automatic {
                self.last = None;
            }
        }
        let name = |c| match c {
            Channel::Stable => t::STABLE.get(),
            Channel::Nightly => t::NIGHTLY.get(),
        };
        let r = setting(ui, t::CHANNEL.get(), "", 218., true, pal);
        let b = dropdown(ui, end_of(r, 210., 34.), t::CHANNEL.get(), name(self.channel), available);
        if available {
            Popup::menu(&b).show(|ui| {
                for c in [Channel::Stable, Channel::Nightly] {
                    if choice(ui, c == self.channel, name(c)) && c != self.channel {
                        self.channel = c;
                        *self.status.lock().unwrap() = Status::Idle;
                        self.last = None;
                        ui.ctx().request_repaint();
                    }
                }
            });
        }
        let r = setting(ui, &title, "", 154., true, pal);
        if small_button(ui, r, t::CHECK.get(), &title, available, pal) {
            self.start(ui.ctx());
        }
        let label = match state {
            Status::Idle => return,
            Status::Checking => t::CHECKING,
            Status::Downloading => t::DOWNLOADING,
            Status::Current => t::CURRENT,
            Status::Unavailable => t::NO_RELEASE,
            Status::Failed => t::UPDATE_ERROR,
            Status::Invalid => t::UNVERIFIED,
            Status::InstallError => t::UPDATE_INSTALL,
            Status::Ready => t::READY,
        };
        ui.label(egui::RichText::new(label.get()).color(pal.quiet).size(14.));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Memory(HashMap<String, String>);
    impl eframe::Storage for Memory {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    #[test]
    fn only_pending_channel_switches_override_the_installed_build() {
        let mut store = Memory::default();
        let mut settings = Updates::default();
        if !profile::UPDATES {
            settings.load(|k| Some(if k == "auto-update" { "true" } else { "nightly" }.into()));
            assert!(!settings.automatic);
            settings.start(&egui::Context::default());
            assert!(settings.last.is_none());
            assert_eq!(update::check(Channel::Stable, |_| panic!()), Status::Unavailable);
            return;
        }
        settings.save(&mut store);
        assert!(!store.0.contains_key("update-channel"));

        let other = match Channel::installed() {
            Channel::Stable => Channel::Nightly,
            Channel::Nightly => Channel::Stable,
        };
        settings.channel = other;
        settings.automatic = false;
        settings.save(&mut store);
        let mut after_restart = Updates::default();
        after_restart.load(|k| store.0.get(k).cloned());
        assert_eq!(after_restart.channel, other);
        assert!(!after_restart.automatic);

        *after_restart.status.lock().unwrap() = Status::Ready;
        after_restart.save(&mut store);
        assert!(!store.0.contains_key("update-channel"));
    }
}
