//! Theme selection from Knave's canonical layered configuration.
//!
//! Notes renders the same effective scheme, contrast, chroma and named theme CSS
//! as Knave surfaces, so it does not depend on a settings portal being present.
use super::theme::{ThemeProvider, ThemeSelection};
use knave_config::{AppearanceConfig, ChromaPreference, ConfigDocument, Theme as Preference};
use knave_ui::toolkit::{Chroma, Contrast, Theme, ThemePolicy, theme_file};
use std::path::{Path, PathBuf};

/// Reads `~/.config/knave/config.toml` layered over the system configuration.
pub struct KnaveConfigTheme;

impl ThemeProvider for KnaveConfigTheme {
    fn load(&self) -> Result<ThemeSelection, String> {
        let document = ConfigDocument::at_default_path().map_err(|error| error.to_string())?;
        let data = theme_file::data_home().map_err(|error| error.to_string())?;
        selection(&document.config().appearance, &data)
    }

    // Re-run by the watcher after every event, so a theme rename moves the CSS watches.
    fn watch_paths(&self) -> Vec<PathBuf> {
        let Ok(config) = user_config_path() else {
            return Vec::new();
        };
        let data = theme_file::data_home().ok();
        let document = ConfigDocument::at_default_path().ok();
        let theme_name = document
            .as_ref()
            .map(|document| document.config().appearance.theme_name.as_str());
        watch_paths(
            config,
            ConfigDocument::system_paths(),
            data.as_deref(),
            theme_name,
        )
    }
}

fn user_config_path() -> Result<PathBuf, String> {
    let path = ConfigDocument::default_path().map_err(|error| error.to_string())?;
    if path.is_absolute() {
        Ok(path)
    } else {
        std::env::current_dir()
            .map(|directory| directory.join(path))
            .map_err(|error| error.to_string())
    }
}

/// Resolve configured appearance and the matching named theme CSS under `data`.
///
/// A missing CSS file selects no user CSS; an unreadable one is an error so the
/// host keeps the previous stylesheet instead of silently dropping it.
fn selection(appearance: &AppearanceConfig, data: &Path) -> Result<ThemeSelection, String> {
    let scheme = scheme(appearance.effective_theme());
    let contrast = if appearance.high_contrast() {
        Contrast::High
    } else {
        Contrast::Standard
    };
    let chroma = match appearance.chroma {
        ChromaPreference::FullColor => Chroma::FullColor,
        ChromaPreference::Monochrome => Chroma::Monochrome,
    };
    let path = theme_file::theme_css_path(data, &appearance.theme_name, scheme)
        .map_err(|error| format!("theme {:?}: {error}", appearance.theme_name))?;
    let stylesheet = theme_file::load_css(&path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .unwrap_or_default();
    Ok(ThemeSelection {
        policy: ThemePolicy::new(scheme, contrast, chroma),
        stylesheet,
    })
}

fn scheme(effective: Preference) -> Theme {
    if effective.is_light() {
        Theme::Light
    } else {
        Theme::Dark
    }
}

/// Both configuration layers, plus both variants of the selected theme so a
/// mode switch or CSS edit reloads without re-reading the watch set first.
fn watch_paths(
    config: PathBuf,
    system: Vec<PathBuf>,
    data: Option<&Path>,
    theme_name: Option<&str>,
) -> Vec<PathBuf> {
    let mut paths = vec![config];
    paths.extend(system);
    if let (Some(data), Some(name)) = (data, theme_name) {
        for variant in [Theme::Dark, Theme::Light] {
            if let Ok(path) = theme_file::theme_css_path(data, name, variant) {
                paths.push(path);
            }
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;
    use knave_config::ContrastPreference;
    use std::fs;

    fn appearance(theme: Preference) -> AppearanceConfig {
        AppearanceConfig {
            theme,
            ..AppearanceConfig::default()
        }
    }

    #[test]
    fn system_and_dark_select_dark_and_light_selects_light() {
        let data = tempfile::tempdir().unwrap();
        for (preference, expected) in [
            (Preference::System, Theme::Dark),
            (Preference::Dark, Theme::Dark),
            (Preference::Light, Theme::Light),
        ] {
            let selected = selection(&appearance(preference), data.path()).unwrap();
            assert_eq!(selected.policy.scheme, expected, "{preference:?}");
            assert_eq!(selected.policy.contrast, Contrast::Standard);
            assert_eq!(selected.policy.chroma, Chroma::FullColor);
            assert_eq!(selected.stylesheet, "");
        }
    }

    #[test]
    fn contrast_and_chroma_follow_configuration() {
        let data = tempfile::tempdir().unwrap();
        let config = AppearanceConfig {
            theme: Preference::Light,
            contrast: ContrastPreference::High,
            chroma: ChromaPreference::Monochrome,
            ..AppearanceConfig::default()
        };
        let policy = selection(&config, data.path()).unwrap().policy;
        assert_eq!(
            policy,
            ThemePolicy::new(Theme::Light, Contrast::High, Chroma::Monochrome)
        );
    }

    #[test]
    fn named_theme_css_matches_the_effective_mode() {
        let data = tempfile::tempdir().unwrap();
        let theme = data.path().join("knave/themes/custom");
        fs::create_dir_all(&theme).unwrap();
        fs::write(theme.join("dark.css"), ":root { --accent: #123456; }").unwrap();
        fs::write(theme.join("light.css"), ":root { --accent: #abcdef; }").unwrap();
        let mut config = AppearanceConfig {
            theme_name: "custom".into(),
            ..AppearanceConfig::default()
        };
        // `system` resolves to dark, so it must load the dark variant.
        assert!(
            selection(&config, data.path())
                .unwrap()
                .stylesheet
                .contains("#123456")
        );
        config.theme = Preference::Light;
        assert!(
            selection(&config, data.path())
                .unwrap()
                .stylesheet
                .contains("#abcdef")
        );
    }

    #[test]
    fn invalid_theme_name_and_unreadable_css_are_errors() {
        let data = tempfile::tempdir().unwrap();
        let config = AppearanceConfig {
            theme_name: "../escape".into(),
            ..AppearanceConfig::default()
        };
        assert!(selection(&config, data.path()).is_err());
        let theme = data.path().join("knave/themes/knave");
        fs::create_dir_all(&theme).unwrap();
        fs::write(theme.join("dark.css"), [0xff, 0xfe]).unwrap();
        let error = selection(&AppearanceConfig::default(), data.path()).unwrap_err();
        assert!(error.contains("dark.css"), "{error}");
    }

    #[test]
    fn watch_paths_cover_both_layers_and_both_theme_variants() {
        let data = Path::new("/data");
        let paths = watch_paths(
            PathBuf::from("/home/u/.config/knave/config.toml"),
            vec![PathBuf::from("/etc/xdg/knave/config.toml")],
            Some(data),
            Some("custom"),
        );
        assert_eq!(
            paths,
            [
                PathBuf::from("/home/u/.config/knave/config.toml"),
                PathBuf::from("/etc/xdg/knave/config.toml"),
                PathBuf::from("/data/knave/themes/custom/dark.css"),
                PathBuf::from("/data/knave/themes/custom/light.css"),
            ]
        );
        // An unreadable config still watches both layers so fixing it reloads.
        assert_eq!(
            watch_paths(
                PathBuf::from("/c"),
                vec![PathBuf::from("/s")],
                Some(data),
                None
            ),
            [PathBuf::from("/c"), PathBuf::from("/s")]
        );
    }

    #[test]
    fn layered_document_selection_matches_user_override() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config.toml");
        fs::write(
            &config,
            "[appearance.theme]\nmode = \"light\"\ncontrast = \"high\"\n",
        )
        .unwrap();
        let document = ConfigDocument::load(&config).unwrap();
        let selected = selection(&document.config().appearance, root.path()).unwrap();
        assert_eq!(selected.policy.scheme, Theme::Light);
        assert_eq!(selected.policy.contrast, Contrast::High);
    }
}
