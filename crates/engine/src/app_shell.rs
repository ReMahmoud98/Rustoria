//! Rust-owned application shell navigation state.
//!
//! Android renders native platform views, but the authoritative current page
//! and drawer visibility live here so navigation behavior is not implemented
//! independently in the Android layer.

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(i32)]
pub enum AppSection {
    #[default]
    Home = 0,
    Play = 1,
    Worlds = 2,
    Storage = 3,
    Multiplayer = 4,
    Settings = 5,
    Engine = 6,
}

impl AppSection {
    pub const fn from_id(id: i32) -> Option<Self> {
        match id {
            0 => Some(Self::Home),
            1 => Some(Self::Play),
            2 => Some(Self::Worlds),
            3 => Some(Self::Storage),
            4 => Some(Self::Multiplayer),
            5 => Some(Self::Settings),
            6 => Some(Self::Engine),
            _ => None,
        }
    }

    pub const fn id(self) -> i32 {
        self as i32
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AppShellState {
    current_section: AppSection,
    drawer_open: bool,
}

impl AppShellState {
    pub const fn current_section(self) -> AppSection {
        self.current_section
    }

    pub const fn current_section_id(self) -> i32 {
        self.current_section.id()
    }

    pub const fn drawer_open(self) -> bool {
        self.drawer_open
    }

    pub fn navigate(&mut self, section: AppSection) {
        self.current_section = section;
        self.drawer_open = false;
    }

    pub fn set_drawer_open(&mut self, open: bool) {
        self.drawer_open = open;
    }

    /// Invalid IDs do not mutate the current page or drawer state.
    pub fn navigate_id(&mut self, id: i32) -> Option<i32> {
        let section = AppSection::from_id(id)?;
        self.navigate(section);
        Some(self.current_section_id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_changes_section_and_closes_drawer() {
        let mut state = AppShellState::default();
        state.set_drawer_open(true);
        assert_eq!(state.navigate_id(AppSection::Worlds.id()), Some(2));
        assert_eq!(state.current_section(), AppSection::Worlds);
        assert!(!state.drawer_open());
    }

    #[test]
    fn invalid_navigation_does_not_change_state() {
        let mut state = AppShellState::default();
        state.set_drawer_open(true);
        assert_eq!(state.navigate_id(99), None);
        assert_eq!(state.current_section(), AppSection::Home);
        assert!(state.drawer_open());
    }

    #[test]
    fn drawer_visibility_is_owned_by_shell_state() {
        let mut state = AppShellState::default();
        assert!(!state.drawer_open());
        state.set_drawer_open(true);
        assert!(state.drawer_open());
        state.set_drawer_open(false);
        assert!(!state.drawer_open());
    }

    #[test]
    fn every_section_has_a_stable_android_bridge_id() {
        for id in 0..=6 {
            assert_eq!(AppSection::from_id(id).map(AppSection::id), Some(id));
        }
        assert_eq!(AppSection::from_id(-1), None);
        assert_eq!(AppSection::from_id(7), None);
    }
}
