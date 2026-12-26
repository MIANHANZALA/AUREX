pub mod palette;
pub mod spacing;
pub mod styles;
pub mod typography;

use iced::Theme;

pub fn aurex_theme() -> Theme {
    Theme::custom(
        "AUREX Obsidian".to_string(),
        iced::theme::Palette {
            background: palette::BG_CANVAS,
            text: palette::TEXT_PRIMARY,
            primary: palette::ACCENT,
            success: palette::STATUS_DONE,
            warning: palette::STATUS_PAUSED,
            danger: palette::STATUS_FAILED,
        },
    )
}
