//! Library model mirroring `shared/schema/library.schema.json` (Android: `HubEntry`).

use serde::{Deserialize, Serialize};
use std::{fmt, fs, io, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HubSection {
    #[default]
    Games,
    Emulators,
    Hubs,
    Consoles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SourceOrigin {
    OfficialStore,
    #[default]
    RecompPortApk,
    ConsoleGame,
    SystemDetected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConsolePlatform {
    #[serde(rename = "SWITCH_1")]
    Switch1,
    #[serde(rename = "SWITCH_2")]
    Switch2,
    #[serde(rename = "PC")]
    Pc,
    #[serde(rename = "PS3")]
    Ps3,
    #[serde(rename = "PS4")]
    Ps4,
    #[serde(rename = "PS2")]
    Ps2,
    #[serde(rename = "RETRO")]
    Retro,
}

/// One library entry. Unknown keys are ignored on read so newer Android builds stay compatible.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HubEntry {
    pub id: String,
    pub title: String,
    pub package_name: Option<String>,
    pub apk_path_or_uri: Option<String>,
    pub rom_or_launch_uri: Option<String>,
    pub target_emulator_package: Option<String>,
    pub section: HubSection,
    pub source_origin: SourceOrigin,
    pub console_platform: Option<ConsolePlatform>,
    pub custom_background_path: Option<String>,
    pub custom_logo_path: Option<String>,
    pub custom_icon_path: Option<String>,
    pub logo_scale: f32,
    pub primary_color_argb: i32,
    pub secondary_color_argb: i32,
    pub is_installed: bool,
    pub is_favorite: bool,
    pub is_hidden: bool,
    pub is_demo_seed: bool,
    pub is_user_customized: bool,
    pub last_played_epoch_ms: u64,
    pub launch_count: u32,
}

impl Default for HubEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            package_name: None,
            apk_path_or_uri: None,
            rom_or_launch_uri: None,
            target_emulator_package: None,
            section: HubSection::default(),
            source_origin: SourceOrigin::default(),
            console_platform: None,
            custom_background_path: None,
            custom_logo_path: None,
            custom_icon_path: None,
            logo_scale: 1.0,
            primary_color_argb: 0xFF18_181F_u32 as i32,
            secondary_color_argb: 0xFF27_2732_u32 as i32,
            is_installed: true,
            is_favorite: false,
            is_hidden: false,
            is_demo_seed: false,
            is_user_customized: false,
            last_played_epoch_ms: 0,
            launch_count: 0,
        }
    }
}

#[derive(Debug)]
pub enum LibraryError {
    Io(io::Error),
    Json(serde_json::Error),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "library I/O: {e}"),
            Self::Json(e) => write!(f, "library JSON: {e}"),
        }
    }
}

impl std::error::Error for LibraryError {}

impl From<io::Error> for LibraryError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for LibraryError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

/// The persisted library, same file format as Android's `prism_library.json`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Library {
    pub entries: Vec<HubEntry>,
}

impl Library {
    pub fn from_json(bytes: &[u8]) -> Result<Self, LibraryError> {
        Ok(Self {
            entries: serde_json::from_slice(bytes)?,
        })
    }

    pub fn to_json(&self) -> Result<Vec<u8>, LibraryError> {
        Ok(serde_json::to_vec_pretty(&self.entries)?)
    }

    /// Missing file means an empty library (first run).
    pub fn load(path: &Path) -> Result<Self, LibraryError> {
        match fs::read(path) {
            Ok(bytes) => Self::from_json(&bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Atomic save: write a sibling temp file, then rename over the target.
    pub fn save(&self, path: &Path) -> Result<(), LibraryError> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, self.to_json()?)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Same ordering as Android's `HubRepository.librarySortOrder`.
    pub fn sorted(&self) -> Vec<&HubEntry> {
        let mut v: Vec<&HubEntry> = self.entries.iter().collect();
        v.sort_by(|a, b| {
            b.is_favorite
                .cmp(&a.is_favorite)
                .then(b.last_played_epoch_ms.cmp(&a.last_played_epoch_ms))
                .then(a.is_demo_seed.cmp(&b.is_demo_seed))
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const EXAMPLE: &str = include_str!("../../../../shared/schema/examples/library.example.json");
    const SCHEMA: &str = include_str!("../../../../shared/schema/library.schema.json");

    #[test]
    fn decodes_shared_example() {
        let lib = Library::from_json(EXAMPLE.as_bytes()).unwrap();
        assert_eq!(lib.entries.len(), 2);
        assert_eq!(lib.entries[0].primary_color_argb, 0xFF18_181F_u32 as i32);
        assert_eq!(lib.entries[1].console_platform, Some(ConsolePlatform::Ps2));
        assert!(
            lib.entries[1].is_installed,
            "missing keys take schema defaults"
        );
    }

    #[test]
    fn fields_match_schema() {
        let schema: Value = serde_json::from_str(SCHEMA).unwrap();
        let mut expected: Vec<&String> = schema["$defs"]["HubEntry"]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .collect();
        let encoded = serde_json::to_value(HubEntry::default()).unwrap();
        let mut actual: Vec<&String> = encoded.as_object().unwrap().keys().collect();
        expected.sort();
        actual.sort();
        assert_eq!(expected, actual);
    }

    fn assert_enum_matches<T: serde::de::DeserializeOwned + Serialize>(
        schema: &Value,
        def: &str,
        variants: usize,
    ) {
        let names = schema["$defs"][def]["enum"].as_array().unwrap();
        assert_eq!(
            names.len(),
            variants,
            "{def}: schema and Rust enum differ in size"
        );
        for name in names {
            let parsed: T = serde_json::from_value(name.clone())
                .unwrap_or_else(|_| panic!("{def}: unknown {name}"));
            assert_eq!(&serde_json::to_value(parsed).unwrap(), name);
        }
    }

    #[test]
    fn enums_match_schema() {
        let schema: Value = serde_json::from_str(SCHEMA).unwrap();
        assert_enum_matches::<HubSection>(&schema, "HubSection", 4);
        assert_enum_matches::<SourceOrigin>(&schema, "SourceOrigin", 4);
        assert_enum_matches::<ConsolePlatform>(&schema, "ConsolePlatform", 7);
    }

    #[test]
    fn save_then_load_roundtrips() {
        let dir = std::env::temp_dir().join(format!("prismhub-core-test-{}", std::process::id()));
        let path = dir.join("prism_library.json");
        let lib = Library::from_json(EXAMPLE.as_bytes()).unwrap();
        lib.save(&path).unwrap();
        assert_eq!(Library::load(&path).unwrap(), lib);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sort_matches_android_order() {
        let e = |id: &str, fav: bool, last: u64| HubEntry {
            id: id.into(),
            title: id.into(),
            is_favorite: fav,
            last_played_epoch_ms: last,
            ..Default::default()
        };
        let lib = Library {
            entries: vec![
                e("b", false, 5),
                e("a", false, 5),
                e("fav", true, 0),
                e("recent", false, 9),
            ],
        };
        let ids: Vec<&str> = lib.sorted().iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["fav", "recent", "a", "b"]);
    }

    #[test]
    fn motion_tokens_are_generated() {
        assert_eq!(crate::tokens::duration::BASE_MS, 280);
        assert_eq!(crate::tokens::spring::tactile::STIFFNESS, 420.0);
        assert_eq!(crate::tokens::easing::EMPHASIZED, [0.2, 0.0, 0.0, 1.0]);
    }
}
