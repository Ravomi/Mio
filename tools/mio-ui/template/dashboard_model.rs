//! Shared device control-panel state model (decoupled from physical strip/page rendering).

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelModel {
    pub battery_pct: u8,
    pub connected: bool,
    pub alert_open: bool,
    pub in_settings: bool,
    pub focus_id: &'static str,
    pub saved_brightness: u8,
    pub draft_brightness: u8,
    pub commit_count: u32,
}

impl Default for PanelModel {
    fn default() -> Self {
        Self::new()
    }
}

impl PanelModel {
    pub const fn new() -> Self {
        Self {
            battery_pct: 100,
            connected: true,
            alert_open: false,
            in_settings: false,
            focus_id: "home_settings_btn",
            saved_brightness: 70,
            draft_brightness: 70,
            commit_count: 0,
        }
    }

    pub fn set_battery(&mut self, pct: u8) -> bool {
        let clamped = pct.min(100);
        if self.battery_pct == clamped {
            return false;
        }
        self.battery_pct = clamped;
        true
    }

    pub fn open_settings(&mut self) {
        if self.alert_open {
            return;
        }
        self.in_settings = true;
        self.draft_brightness = self.saved_brightness;
        self.focus_id = "brightness_slider";
    }

    pub fn adjust_draft(&mut self, delta: i32) {
        if self.alert_open || !self.in_settings {
            return;
        }
        let next = (self.draft_brightness as i32 + delta).clamp(0, 100) as u8;
        self.draft_brightness = next;
        self.focus_id = "brightness_slider";
    }

    /// Inserts a disconnect alert without overwriting the underlying editing focus or draft.
    pub fn trigger_disconnect(&mut self) {
        self.connected = false;
        self.alert_open = true;
    }

    pub fn reconnect(&mut self) {
        self.connected = true;
    }

    pub fn dismiss_alert(&mut self) {
        self.alert_open = false;
    }

    /// Commits brightness at most once when connected, modal-free, and draft differs from saved.
    pub fn confirm_save(&mut self) -> bool {
        if self.alert_open || !self.in_settings {
            return false;
        }
        if !self.connected {
            self.alert_open = true;
            return false;
        }
        if self.draft_brightness == self.saved_brightness {
            self.in_settings = false;
            self.focus_id = "home_settings_btn";
            return false;
        }
        self.saved_brightness = self.draft_brightness;
        self.commit_count += 1;
        self.in_settings = false;
        self.focus_id = "home_settings_btn";
        true
    }

    pub fn cancel_edit(&mut self) {
        if self.alert_open {
            return;
        }
        self.draft_brightness = self.saved_brightness;
        self.in_settings = false;
        self.focus_id = "home_settings_btn";
    }
}
