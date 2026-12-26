use iced::Font;
use iced::font::{Family, Weight};

pub const FONT_UI: Font = Font {
    family: Family::Name("Segoe UI"),
    weight: Weight::Normal,
    ..Font::DEFAULT
};

pub const FONT_UI_MEDIUM: Font = Font {
    family: Family::Name("Segoe UI"),
    weight: Weight::Normal,
    ..Font::DEFAULT
};

pub const FONT_UI_SEMIBOLD: Font = Font {
    family: Family::Name("Segoe UI"),
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

pub const FONT_UI_BOLD: Font = Font {
    family: Family::Name("Segoe UI"),
    weight: Weight::Bold,
    ..Font::DEFAULT
};

pub const FONT_MONO: Font = Font::MONOSPACE;

pub const SIZE_TITLE: f32 = 20.0;
pub const SIZE_SECTION: f32 = 14.5;
pub const SIZE_BODY: f32 = 13.5;
pub const SIZE_SUB: f32 = 12.0;
pub const SIZE_CAPTION: f32 = 11.0;
pub const SIZE_OVERLINE: f32 = 10.0;
