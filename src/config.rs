//! The user's settings in `$HERDR_PLUGIN_CONFIG_DIR/config.toml`.

use crate::herdr::ResizeDirection;
use serde::Deserialize;
use std::ops::RangeInclusive;
use std::path::Path;

pub const DEFAULT_WIDTH_PERCENT: u8 = 35;
const WIDTH_RANGE: RangeInclusive<i64> = 10..=90;

#[derive(Debug, Default, Deserialize)]
struct Settings {
    width_percent: Option<i64>,
}

/// The pin pane width in percent. A missing file, a file that is not valid
/// TOML, or a value outside 10 to 90 gives the default.
pub fn width_percent(config_dir: &Path) -> u8 {
    let Ok(text) = std::fs::read_to_string(config_dir.join("config.toml")) else {
        return DEFAULT_WIDTH_PERCENT;
    };
    let settings: Settings = toml::from_str(&text).unwrap_or_default();
    settings
        .width_percent
        .filter(|width| WIDTH_RANGE.contains(width))
        .and_then(|width| u8::try_from(width).ok())
        .unwrap_or(DEFAULT_WIDTH_PERCENT)
}

/// `herdr plugin pane open` splits a pane in two equal halves. This is the
/// move of that split that takes the pin pane, the right half, from 50 percent
/// to `width_percent`: right makes the pin pane narrower, left makes it wider.
/// None for 50. The viewer picks the pane to resize (`set_width`).
pub fn resize_for_width(width_percent: u8) -> Option<(ResizeDirection, f32)> {
    let change = (50.0 - f32::from(width_percent)) / 100.0;
    if change > 0.0 {
        Some((ResizeDirection::Right, change))
    } else if change < 0.0 {
        Some((ResizeDirection::Left, -change))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn width_with(config: Option<&str>) -> u8 {
        let dir = tempfile::tempdir().unwrap();
        if let Some(config) = config {
            fs::write(dir.path().join("config.toml"), config).unwrap();
        }
        width_percent(dir.path())
    }

    #[test]
    fn width_percent_comes_from_the_file_or_falls_back_to_35() {
        assert_eq!(width_with(None), 35);
        assert_eq!(width_with(Some("width_percent = 40\n")), 40);
        assert_eq!(width_with(Some("width_percent = 95\n")), 35);
        assert_eq!(width_with(Some("width_percent = \"wide\"\n")), 35);
        assert_eq!(width_with(Some("not toml [")), 35);
    }

    #[test]
    fn resize_for_width_moves_the_split_from_the_middle() {
        let (direction, amount) = resize_for_width(35).unwrap();
        assert_eq!(direction, ResizeDirection::Right);
        assert!((amount - 0.15).abs() < 1e-6, "amount was {amount}");

        let (direction, amount) = resize_for_width(60).unwrap();
        assert_eq!(direction, ResizeDirection::Left);
        assert!((amount - 0.10).abs() < 1e-6, "amount was {amount}");

        assert_eq!(resize_for_width(50), None);
    }
}
