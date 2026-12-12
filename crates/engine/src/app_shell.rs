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

/// Immutable copy of the launcher-facing text for one application section.
/// Android may render these strings, but the product wording is owned here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AppSectionDescriptor {
    pub navigation_label: &'static str,
    pub eyebrow: &'static str,
    pub title: &'static str,
    pub description: &'static str,
}

impl AppSection {
    pub const fn descriptor(self) -> AppSectionDescriptor {
        match self {
            Self::Home => AppSectionDescriptor {
                navigation_label: "Home",
                eyebrow: "WELCOME",
                title: "A new world begins here.",
                description: "Rustoria is an independent voxel sandbox written in Rust. Its built-in world, player, inventory, crafting, and rendering systems are under active development.",
            },
            Self::Play => AppSectionDescriptor {
                navigation_label: "Play Rustoria",
                eyebrow: "PLAY",
                title: "Rustoria world",
                description: "Open the world catalogue to create or resume a saved Rustoria world. World data is stored through Android's document-provider interface.",
            },
            Self::Worlds => AppSectionDescriptor {
                navigation_label: "Worlds",
                eyebrow: "WORLDS",
                title: "World catalogue",
                description: "Create, browse, or resume saved Rustoria worlds.",
            },
            Self::Storage => AppSectionDescriptor {
                navigation_label: "Storage",
                eyebrow: "STORAGE",
                title: "Game files and worlds",
                description: "Choose a shared storage folder. Rustoria prepares Worlds and Backups there.",
            },
            Self::Multiplayer => AppSectionDescriptor {
                navigation_label: "Multiplayer",
                eyebrow: "MULTIPLAYER",
                title: "Local network play",
                description: "LAN discovery, hosting, and joining are not implemented yet. Multiplayer follows world-session and save-lifecycle stabilization.",
            },
            Self::Settings => AppSectionDescriptor {
                navigation_label: "Settings",
                eyebrow: "SETTINGS",
                title: "Game preferences",
                description: "Settings will appear here when each option is connected to a real runtime behavior. No non-functional performance switches are exposed.",
            },
            Self::Engine => AppSectionDescriptor {
                navigation_label: "Engine status",
                eyebrow: "ENGINE",
                title: "Native engine",
                description: "Inspect the native engine connection and open the Rustoria world catalogue.",
            },
        }
    }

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
    fn every_section_exposes_complete_rust_owned_launcher_copy() {
        for id in 0..=6 {
            let section = AppSection::from_id(id).unwrap();
            let descriptor = section.descriptor();
            assert!(!descriptor.navigation_label.is_empty());
            assert!(!descriptor.eyebrow.is_empty());
            assert!(!descriptor.title.is_empty());
            assert!(!descriptor.description.is_empty());
        }
        assert_eq!(
            AppSection::Worlds.descriptor().navigation_label,
            "Worlds"
        );
        assert_eq!(
            AppSection::Multiplayer.descriptor().eyebrow,
            "MULTIPLAYER"
        );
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
