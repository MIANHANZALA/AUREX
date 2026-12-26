use iced::widget::{
    button, container, pick_list, progress_bar, scrollable, slider, text_input, toggler,
};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

use super::{palette, spacing};

pub fn card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BG_SURFACE_1)),
        border: Border {
            color: palette::BORDER,
            width: 1.0,
            radius: spacing::RADIUS_LG.into(),
        },
        text_color: Some(palette::TEXT_PRIMARY),
        shadow: Shadow::default(),
        ..Default::default()
    }
}

pub fn hero_card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BG_SURFACE_1)),
        border: Border {
            color: palette::BORDER_STRONG,
            width: 1.0,
            radius: spacing::RADIUS_LG.into(),
        },
        text_color: Some(palette::TEXT_PRIMARY),
        shadow: Shadow::default(),
        ..Default::default()
    }
}

pub fn card_nested(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BG_SURFACE_2)),
        border: Border {
            color: palette::BORDER,
            width: 1.0,
            radius: spacing::RADIUS_MD.into(),
        },
        text_color: Some(palette::TEXT_PRIMARY),
        ..Default::default()
    }
}

pub fn card_selected(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BG_SURFACE_2)),
        border: Border {
            color: palette::ACCENT_SOFT_BORDER,
            width: 1.0,
            radius: spacing::RADIUS_LG.into(),
        },
        text_color: Some(palette::TEXT_PRIMARY),
        ..Default::default()
    }
}

pub fn sidebar(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BG_VOID)),
        text_color: Some(palette::TEXT_PRIMARY),
        ..Default::default()
    }
}

pub fn topbar(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BG_VOID)),
        text_color: Some(palette::TEXT_PRIMARY),
        ..Default::default()
    }
}

pub fn canvas_bg(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BG_CANVAS)),
        text_color: Some(palette::TEXT_PRIMARY),
        ..Default::default()
    }
}

pub fn hairline_h(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BORDER)),
        ..Default::default()
    }
}

pub fn hairline_v(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BORDER)),
        ..Default::default()
    }
}

pub fn icon_chip(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BG_SURFACE_2)),
        border: Border {
            color: palette::BORDER,
            width: 1.0,
            radius: 8.0.into(),
        },
        text_color: Some(palette::ACCENT_CYAN),
        ..Default::default()
    }
}

pub fn badge(bg: Color, fg: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: spacing::RADIUS_PILL.into(),
        },
        text_color: Some(fg),
        ..Default::default()
    }
}

pub fn dot(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: spacing::RADIUS_PILL.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn modal_backdrop(alpha: f32) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            0.012,
            0.016,
            0.024,
            (0.76 * alpha).clamp(0.0, 0.78),
        ))),
        ..Default::default()
    }
}

pub fn modal_panel(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BG_SURFACE_1)),
        border: Border {
            color: palette::BORDER_STRONG,
            width: 1.0,
            radius: spacing::RADIUS_LG.into(),
        },
        text_color: Some(palette::TEXT_PRIMARY),
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.68),
            offset: Vector::new(0.0, 22.0),
            blur_radius: 48.0,
        },
        ..Default::default()
    }
}

pub fn context_menu_panel(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BG_SURFACE_2)),
        border: Border {
            color: palette::BORDER_STRONG,
            width: 1.0,
            radius: spacing::RADIUS_MD.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.58),
            offset: Vector::new(0.0, 12.0),
            blur_radius: 28.0,
        },
        ..Default::default()
    }
}

pub fn toast_card(accent: Color, alpha: f32) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(palette::with_alpha(
            palette::BG_SURFACE_2,
            0.96 * alpha,
        ))),
        border: Border {
            color: palette::with_alpha(accent, 0.75 * alpha),
            width: 1.0,
            radius: spacing::RADIUS_MD.into(),
        },
        text_color: Some(palette::with_alpha(palette::TEXT_PRIMARY, alpha)),
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.48 * alpha),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 24.0,
        },
        ..Default::default()
    }
}

pub fn tooltip_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette::BG_SURFACE_3)),
        border: Border {
            color: palette::BORDER_STRONG,
            width: 1.0,
            radius: spacing::RADIUS_SM.into(),
        },
        text_color: Some(palette::TEXT_PRIMARY),
        ..Default::default()
    }
}

pub fn btn_primary(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => palette::ACCENT_HOVER,
        button::Status::Pressed => Color::from_rgb(0.043, 0.525, 0.757),
        _ => palette::ACCENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: palette::ACCENT_TEXT_ON,
        border: Border {
            radius: spacing::RADIUS_SM.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn btn_secondary(_theme: &Theme, status: button::Status) -> button::Style {
    let (bg, border_c) = match status {
        button::Status::Hovered => (palette::BG_SURFACE_3, palette::BORDER_STRONG),
        button::Status::Pressed => (palette::BG_HOVER, palette::ACCENT_SOFT_BORDER),
        _ => (palette::BG_SURFACE_2, palette::BORDER),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: palette::TEXT_PRIMARY,
        border: Border {
            color: border_c,
            width: 1.0,
            radius: spacing::RADIUS_SM.into(),
        },
        ..Default::default()
    }
}

pub fn btn_ghost(_theme: &Theme, status: button::Status) -> button::Style {
    let (bg, text_c) = match status {
        button::Status::Hovered => (
            Some(Background::Color(palette::BG_SURFACE_2)),
            palette::TEXT_PRIMARY,
        ),
        button::Status::Pressed => (
            Some(Background::Color(palette::BG_SURFACE_3)),
            palette::TEXT_PRIMARY,
        ),
        _ => (None, palette::TEXT_SECONDARY),
    };
    button::Style {
        background: bg,
        text_color: text_c,
        border: Border {
            radius: spacing::RADIUS_SM.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn btn_danger(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(0.957, 0.247, 0.369, 0.22),
        button::Status::Pressed => Color::from_rgba(0.957, 0.247, 0.369, 0.30),
        _ => palette::STATUS_FAILED_SOFT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: palette::STATUS_FAILED_TEXT,
        border: Border {
            color: Color::from_rgba(0.957, 0.247, 0.369, 0.35),
            width: 1.0,
            radius: spacing::RADIUS_SM.into(),
        },
        ..Default::default()
    }
}

pub fn nav_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let (bg, fg) = if active {
            (
                Some(Background::Color(palette::BG_SURFACE_2)),
                palette::SILVER_HI,
            )
        } else {
            match status {
                button::Status::Hovered => (
                    Some(Background::Color(palette::BG_HOVER)),
                    palette::TEXT_PRIMARY,
                ),
                button::Status::Pressed => (
                    Some(Background::Color(palette::BG_SURFACE_2)),
                    palette::TEXT_PRIMARY,
                ),
                _ => (None, palette::TEXT_SECONDARY),
            }
        };
        button::Style {
            background: bg,
            text_color: fg,
            border: Border {
                color: if active {
                    palette::BORDER
                } else {
                    Color::TRANSPARENT
                },
                width: if active { 1.0 } else { 0.0 },
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn tab_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        if active {
            button::Style {
                background: Some(Background::Color(palette::BG_SURFACE_3)),
                text_color: palette::SILVER_HI,
                border: Border {
                    color: palette::BORDER_STRONG,
                    width: 1.0,
                    radius: spacing::RADIUS_SM.into(),
                },
                ..Default::default()
            }
        } else {
            let bg = match status {
                button::Status::Hovered => Some(Background::Color(palette::BG_SURFACE_2)),
                _ => None,
            };
            button::Style {
                background: bg,
                text_color: palette::TEXT_SECONDARY,
                border: Border {
                    radius: spacing::RADIUS_SM.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }
    }
}

pub fn row_button(
    selected: bool,
    flash_t: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let base_bg = if selected {
            palette::BG_SURFACE_2
        } else {
            match status {
                button::Status::Hovered => palette::BG_HOVER,
                button::Status::Pressed => palette::BG_SURFACE_2,
                _ => palette::BG_SURFACE_1,
            }
        };
        let bg = if flash_t > 0.01 {
            palette::lerp_color(base_bg, palette::ACCENT_SOFT, flash_t * 0.65)
        } else {
            base_bg
        };
        let border_c = if selected {
            palette::ACCENT_SOFT_BORDER
        } else if flash_t > 0.01 {
            palette::lerp_color(palette::BORDER, palette::ACCENT, flash_t * 0.5)
        } else {
            palette::BORDER
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: palette::TEXT_PRIMARY,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: spacing::RADIUS_MD.into(),
            },
            ..Default::default()
        }
    }
}

pub fn compact_row_button(flash_t: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let base_bg = match status {
            button::Status::Hovered => Some(palette::BG_HOVER),
            button::Status::Pressed => Some(palette::BG_SURFACE_2),
            _ => None,
        };
        let bg = if flash_t > 0.01 {
            Some(Background::Color(palette::lerp_color(
                palette::BG_SURFACE_1,
                palette::ACCENT_SOFT,
                flash_t * 0.5,
            )))
        } else {
            base_bg.map(Background::Color)
        };
        button::Style {
            background: bg,
            text_color: palette::TEXT_PRIMARY,
            border: Border {
                radius: spacing::RADIUS_SM.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn input(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_c = match status {
        text_input::Status::Focused { .. } => palette::ACCENT,
        text_input::Status::Hovered => palette::BORDER_STRONG,
        _ => palette::BORDER,
    };
    text_input::Style {
        background: Background::Color(palette::BG_SURFACE_2),
        border: Border {
            color: border_c,
            width: 1.0,
            radius: spacing::RADIUS_SM.into(),
        },
        icon: palette::TEXT_MUTED,
        placeholder: palette::TEXT_MUTED,
        value: palette::TEXT_PRIMARY,
        selection: palette::ACCENT_SOFT,
    }
}

pub fn search_input(_theme: &Theme, _status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        icon: palette::TEXT_MUTED,
        placeholder: palette::TEXT_MUTED,
        value: palette::TEXT_PRIMARY,
        selection: palette::ACCENT_SOFT,
    }
}

pub fn pick(_theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let border_c = match status {
        pick_list::Status::Hovered | pick_list::Status::Opened { .. } => palette::ACCENT,
        _ => palette::BORDER,
    };
    pick_list::Style {
        text_color: palette::TEXT_PRIMARY,
        placeholder_color: palette::TEXT_MUTED,
        handle_color: palette::TEXT_SECONDARY,
        background: Background::Color(palette::BG_SURFACE_2),
        border: Border {
            color: border_c,
            width: 1.0,
            radius: spacing::RADIUS_SM.into(),
        },
    }
}

pub fn progress(color: Color) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_theme: &Theme| progress_bar::Style {
        background: Background::Color(palette::BG_SURFACE_3),
        bar: Background::Color(color),
        border: Border {
            radius: spacing::RADIUS_PILL.into(),
            ..Default::default()
        },
    }
}

pub fn slider_style(_theme: &Theme, status: slider::Status) -> slider::Style {
    let handle_bg = match status {
        slider::Status::Hovered | slider::Status::Dragged => palette::ACCENT_CYAN,
        _ => palette::ACCENT,
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(palette::ACCENT),
                Background::Color(palette::BG_SURFACE_3),
            ),
            width: 4.0,
            border: Border {
                radius: spacing::RADIUS_PILL.into(),
                ..Default::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 7.0 },
            background: Background::Color(handle_bg),
            border_width: 2.0,
            border_color: palette::BG_SURFACE_1,
        },
    }
}

pub fn toggle(_theme: &Theme, status: toggler::Status) -> toggler::Style {
    let on = matches!(
        status,
        toggler::Status::Active { is_toggled: true }
            | toggler::Status::Hovered { is_toggled: true }
    );
    toggler::Style {
        background: if on {
            Background::Color(palette::ACCENT_SOFT)
        } else {
            Background::Color(palette::BG_SURFACE_3)
        },
        background_border_width: 1.0,
        background_border_color: if on {
            palette::ACCENT
        } else {
            palette::BORDER_STRONG
        },
        foreground: if on {
            Background::Color(palette::ACCENT_CYAN)
        } else {
            Background::Color(palette::SILVER_MID)
        },
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
        text_color: Some(palette::TEXT_PRIMARY),
        border_radius: Some(spacing::RADIUS_PILL.into()),
        padding_ratio: 0.16,
    }
}

pub fn scroll(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let scroller_color = match status {
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => {
            palette::BORDER_STRONG
        }
        _ => Color::from_rgb(0.118, 0.145, 0.212),
    };
    let rail = scrollable::Rail {
        background: Some(Background::Color(Color::TRANSPARENT)),
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::Color(scroller_color),
            border: Border {
                radius: 4.0.into(),
                ..Default::default()
            },
        },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: Background::Color(palette::BG_SURFACE_2),
            border: Border::default(),
            shadow: Shadow::default(),
            icon: palette::TEXT_SECONDARY,
        },
    }
}
