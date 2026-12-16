//! Minimal starter state model for `blank` UI projects.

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
            focus_id: "primary_btn",
            saved_brightness: 50,
            draft_brightness: 50,
            commit_count: 0,
        }
    }

    pub fn set_battery(&mut self, pct: u8) -> bool {
        let c = pct.min(100);
        if self.battery_pct == c {
            return false;
        }
        self.battery_pct = c;
        true
    }

    pub fn open_settings(&mut self) {
        self.in_settings = true;
        self.focus_id = "brightness_slider";
    }

    pub fn adjust_draft(&mut self, delta: i32) {
        if !self.alert_open && self.in_settings {
            self.draft_brightness = (self.draft_brightness as i32 + delta).clamp(0, 100) as u8;
        }
    }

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

    pub fn confirm_save(&mut self) -> bool {
        if self.alert_open || !self.connected || !self.in_settings {
            return false;
        }
        if self.draft_brightness != self.saved_brightness {
            self.saved_brightness = self.draft_brightness;
            self.commit_count += 1;
        }
        self.in_settings = false;
        self.focus_id = "primary_btn";
        true
    }

    pub fn cancel_edit(&mut self) {
        self.draft_brightness = self.saved_brightness;
        self.in_settings = false;
        self.focus_id = "primary_btn";
    }
}
