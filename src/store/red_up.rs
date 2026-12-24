//! Whether rising is red and falling green (Settings ▸ Appearance), kept as one `setting`.

use super::Store;

pub const KEY: &str = "appearance.redUp";

impl Store {
    /// The saved choice: green for rising, the app's own default and TradingView's.
    pub fn red_up(&self) -> bool {
        self.setting::<bool>(KEY).unwrap_or(false)
    }

    pub fn set_red_up(&self, red_up: bool) -> rusqlite::Result<()> {
        self.set_setting(KEY, &red_up)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_green_for_rising() {
        let store = Store::open_in_memory().expect("store");
        assert!(!store.red_up());
        store.set_red_up(true).expect("save");
        assert!(store.red_up());
        store.set_red_up(false).expect("save");
        assert!(!store.red_up());
    }
}
