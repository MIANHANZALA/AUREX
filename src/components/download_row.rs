use iced::widget::{button, checkbox, column, container, row, text};
use iced::{Alignment, Element, Length};

use crate::components::{badge, icons, progress};
use crate::models::download::{DownloadItem, DownloadStatus};
use crate::theme::{palette, spacing, styles, typography};

pub const COL_CHECK: f32 = 20.0;
pub const COL_CAT: f32 = 86.0;
pub const COL_SPEED: f32 = 86.0;
pub const COL_SIZE: f32 = 84.0;
pub const COL_ETA: f32 = 68.0;
pub const COL_STATUS: f32 = 108.0;
pub const COL_ACTION: f32 = 68.0;
pub const COL_MENU: f32 = 28.0;
pub const ROW_SPACING: f32 = 10.0;
pub const ROW_PAD_X: u16 = 14;

pub fn header_row<'a, M: Clone + 'a>(
    all_selected: bool,
    on_select_all: impl Fn(bool) -> M + 'a,
) -> Element<'a, M> {
    container(
        row![
            container(checkbox(all_selected).on_toggle(on_select_all)).width(COL_CHECK),
            text("FILE NAME").width(Length::FillPortion(4)),
            text("CATEGORY").width(COL_CAT),
            text("PROGRESS").width(Length::FillPortion(2)),
            text("SPEED").width(COL_SPEED),
            text("SIZE").width(COL_SIZE),
            text("ETA").width(COL_ETA),
            text("STATUS").width(COL_STATUS),
            container(text("ACTIONS").width(Length::Fill))
                .width(COL_ACTION + ROW_SPACING + COL_MENU)
                .align_x(Alignment::Center),
        ]
        .spacing(ROW_SPACING)
        .align_y(Alignment::Center),
    )
    .padding([0, ROW_PAD_X])
    .into()
}

pub fn compact_header_row<'a, M: 'a>() -> Element<'a, M> {
    container(
        row![
            text("FILE").width(Length::FillPortion(4)),
            text("CATEGORY").width(COL_CAT),
            text("PROGRESS").width(Length::FillPortion(2)),
            text("SPEED").width(COL_SPEED),
            text("SIZE").width(COL_SIZE),
            text("ETA").width(COL_ETA),
            text("STATUS").width(COL_STATUS),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding([0, 12])
    .into()
}

pub fn compact_row<'a, M: Clone + 'a>(item: &'a DownloadItem, on_select: M) -> Element<'a, M> {
    let icon_chip: Element<'a, M> = container(icons::category_icon(
        &item.category,
        14.0,
        palette::SILVER_MID,
    ))
    .width(30)
    .height(30)
    .center_x(30)
    .center_y(30)
    .style(styles::icon_chip)
    .into();

    let speed_str = if item.display_speed_mbs > 0.1 {
        format!("{:.1} MB/s", item.display_speed_mbs)
    } else {
        "—".to_string()
    };
    let cat_str = if item.category.trim().is_empty() {
        "—"
    } else {
        item.category.as_str()
    };
    let eta_str = match item.status {
        DownloadStatus::Failed
        | DownloadStatus::Paused
        | DownloadStatus::Queued
        | DownloadStatus::Completed => "—",
        DownloadStatus::Downloading => {
            let trimmed = item.eta.trim();
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("failed") {
                "—"
            } else {
                trimmed
            }
        }
    };

    let inner = row![
        row![
            icon_chip,
            container(
                column![
                    text(&item.name)
                        .size(typography::SIZE_BODY - 0.5)
                        .color(palette::TEXT_PRIMARY)
                        .font(typography::FONT_UI_SEMIBOLD)
                        .wrapping(iced::widget::text::Wrapping::None),
                    text(item.host())
                        .size(typography::SIZE_CAPTION)
                        .font(typography::FONT_MONO)
                        .color(palette::TEXT_MUTED)
                        .wrapping(iced::widget::text::Wrapping::None),
                ]
                .spacing(2)
                .width(Length::Fill),
            )
            .clip(true)
            .width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(4)),
        text(cat_str)
            .size(typography::SIZE_SUB)
            .color(palette::TEXT_SECONDARY)
            .width(COL_CAT),
        container(progress::labeled_progress(
            item.display_progress,
            item.status,
            5.0,
        ))
        .width(Length::FillPortion(2)),
        text(speed_str)
            .size(typography::SIZE_SUB)
            .font(typography::FONT_MONO)
            .color(if item.display_speed_mbs > 0.1 {
                palette::ACCENT_CYAN
            } else {
                palette::TEXT_MUTED
            })
            .width(COL_SPEED),
        text(item.format_size())
            .size(typography::SIZE_SUB)
            .font(typography::FONT_MONO)
            .color(palette::TEXT_PRIMARY)
            .width(COL_SIZE),
        text(eta_str)
            .size(typography::SIZE_SUB)
            .font(typography::FONT_MONO)
            .color(palette::TEXT_SECONDARY)
            .width(COL_ETA),
        container(badge::status_badge(item.status)).width(COL_STATUS),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    button(inner)
        .width(Length::Fill)
        .height(spacing::ROW_H)
        .padding([0, 12])
        .style(styles::compact_row_button(item.status_flash_t))
        .on_press(on_select)
        .into()
}

pub fn full_row<'a, M: Clone + 'a>(
    item: &'a DownloadItem,
    is_active: bool,
    on_toggle_check: impl Fn(bool) -> M + 'a,
    on_select: M,
    on_toggle_pause: M,
    on_retry: M,
    on_menu: M,
) -> Element<'a, M> {
    let icon_chip: Element<'a, M> = container(icons::category_icon(
        &item.category,
        14.0,
        palette::SILVER_MID,
    ))
    .width(30)
    .height(30)
    .center_x(30)
    .center_y(30)
    .style(styles::icon_chip)
    .into();

    let speed_str = if item.display_speed_mbs > 0.1 {
        format!("{:.1} MB/s", item.display_speed_mbs)
    } else {
        "—".to_string()
    };

    let pause_label = if item.status == DownloadStatus::Downloading {
        "Pause"
    } else if item.status == DownloadStatus::Completed {
        "Done"
    } else if item.status == DownloadStatus::Failed {
        "Retry"
    } else {
        "Resume"
    };

    let row_body = row![
        container(checkbox(item.selected).on_toggle(on_toggle_check)).width(COL_CHECK),
        button(
            row![
                icon_chip,
                container(
                    column![
                        text(&item.name)
                            .size(typography::SIZE_BODY - 0.5)
                            .color(palette::TEXT_PRIMARY)
                            .font(typography::FONT_UI_SEMIBOLD)
                            .wrapping(iced::widget::text::Wrapping::None),
                        text(if item.status == DownloadStatus::Failed {
                            item.short_error()
                                .unwrap_or_else(|| item.host().to_string())
                        } else {
                            item.host().to_string()
                        })
                        .size(typography::SIZE_CAPTION)
                        .font(typography::FONT_MONO)
                        .color(palette::TEXT_MUTED)
                        .wrapping(iced::widget::text::Wrapping::None),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                )
                .clip(true)
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding(0)
        .style(styles::btn_ghost)
        .width(Length::FillPortion(4))
        .on_press(on_select),
        text(&item.category)
            .size(typography::SIZE_SUB)
            .color(palette::TEXT_SECONDARY)
            .width(COL_CAT),
        container(progress::labeled_progress(
            item.display_progress,
            item.status,
            5.0,
        ))
        .width(Length::FillPortion(2)),
        text(speed_str)
            .size(typography::SIZE_SUB)
            .font(typography::FONT_MONO)
            .color(if item.display_speed_mbs > 0.1 {
                palette::ACCENT_CYAN
            } else {
                palette::TEXT_MUTED
            })
            .width(COL_SPEED),
        text(item.format_size())
            .size(typography::SIZE_SUB)
            .font(typography::FONT_MONO)
            .color(palette::TEXT_PRIMARY)
            .width(COL_SIZE),
        text(
            if matches!(
                item.status,
                DownloadStatus::Failed
                    | DownloadStatus::Paused
                    | DownloadStatus::Queued
                    | DownloadStatus::Completed
            ) || item.eta.is_empty()
                || item.eta == "Failed"
            {
                "—".to_string()
            } else {
                item.eta.clone()
            }
        )
        .size(typography::SIZE_SUB)
        .font(typography::FONT_MONO)
        .color(palette::TEXT_SECONDARY)
        .width(COL_ETA),
        container(badge::status_badge(item.status)).width(COL_STATUS),
        button(
            container(
                text(pause_label)
                    .size(11.5)
                    .font(typography::FONT_UI_MEDIUM)
                    .align_y(Alignment::Center),
            )
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .height(26)
        .padding([0, 10])
        .style(styles::btn_secondary)
        .width(COL_ACTION)
        .on_press(if item.status == DownloadStatus::Failed {
            on_retry
        } else {
            on_toggle_pause
        }),
        button(
            container(
                text("...")
                    .size(13)
                    .color(palette::TEXT_SECONDARY)
                    .align_y(Alignment::Center),
            )
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .height(26)
        .padding([0, 8])
        .style(styles::btn_ghost)
        .width(COL_MENU)
        .on_press(on_menu),
    ]
    .spacing(ROW_SPACING)
    .align_y(Alignment::Center);

    container(row_body)
        .width(Length::Fill)
        .height(spacing::ROW_H)
        .padding([0, ROW_PAD_X])
        .align_y(Alignment::Center)
        .style(if is_active {
            styles::card_selected
        } else if item.status_flash_t > 0.05 {
            styles::card_nested
        } else {
            styles::card
        })
        .into()
}
