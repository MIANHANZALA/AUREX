use iced::widget::{column, container, progress_bar, row, space, text};
use iced::{Alignment, Element, Length};

use crate::components::{badge, button as ui_btn, card, chart, progress, states};
use crate::models::download::{DownloadItem, DownloadStatus};
use crate::theme::{palette, spacing, styles, typography};

#[allow(clippy::too_many_arguments)]
pub fn view<'a, M: Clone + 'a>(
    item: Option<&'a DownloadItem>,
    speed_history: &'a [f32],
    shimmer_phase: f32,
    on_toggle_pause: impl Fn(u64) -> M + 'a,
    on_retry: impl Fn(u64) -> M + 'a,
    on_cancel: impl Fn(u64) -> M + 'a,
    on_open_in_browser: impl Fn(u64) -> M + 'a,
    on_update_url: impl Fn(u64) -> M + 'a,
    on_copy_diagnostics: impl Fn(u64) -> M + 'a,
) -> Element<'a, M> {
    let Some(item) = item else {
        return card::card(states::empty_state(
            "No transfer selected",
            "Select any download from Dashboard or Downloads to inspect its segments.",
        ));
    };

    let pause_label = if item.status == DownloadStatus::Downloading {
        "Pause"
    } else {
        "Resume"
    };

    let header = card::hero_card(
        column![
            row![
                column![
                    row![
                        text(&item.name)
                            .size(16)
                            .font(typography::FONT_UI_SEMIBOLD)
                            .color(palette::SILVER_HI),
                        badge::status_badge(item.status),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                    text(&item.url)
                        .size(typography::SIZE_CAPTION)
                        .font(typography::FONT_MONO)
                        .color(palette::TEXT_MUTED),
                ]
                .spacing(6)
                .width(Length::Fill),
                ui_btn::secondary(pause_label, on_toggle_pause(item.id)),
                ui_btn::secondary("Retry", on_retry(item.id)),
                ui_btn::danger("Cancel", on_cancel(item.id)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            progress::labeled_progress(item.display_progress, item.status, 7.0),
        ]
        .spacing(16),
    );

    let mut seg_grid = row![].spacing(6);
    for (i, &pct) in item.display_segments.iter().enumerate().take(8) {
        seg_grid = seg_grid.push(
            container(
                column![
                    text(format!("S{}", i + 1))
                        .size(9.5)
                        .font(typography::FONT_MONO)
                        .color(palette::TEXT_SECONDARY),
                    progress_bar(0.0..=100.0, pct.clamp(0.0, 100.0))
                        .girth(18.0)
                        .style(styles::progress(palette::ACCENT))
                ]
                .spacing(3),
            )
            .width(Length::Fill),
        );
    }
    let left_panel = card::card(
        column![
            card::section_header(
                "Segment Connection Matrix (8 Streams)",
                "Multi-connection aggregate throughput across active queues",
                Some(
                    text("TLS 1.3 · Range Active")
                        .size(typography::SIZE_CAPTION)
                        .font(typography::FONT_MONO)
                        .color(palette::TEXT_MUTED)
                        .into(),
                ),
            ),
            seg_grid,
            row![
                text("SEGMENT").width(Length::FillPortion(2)),
                text("BYTE RANGE").width(Length::FillPortion(4)),
                text("RATE").width(Length::FillPortion(2)),
                text("STATE").width(Length::FillPortion(2)),
            ]
            .spacing(8),
        ]
        .spacing(14),
    );

    let scaled_history: Vec<f32> = speed_history
        .iter()
        .map(|v| {
            if item.display_speed_mbs > 0.1 {
                (v * (item.display_speed_mbs / 84.6)).max(0.0)
            } else {
                0.0
            }
        })
        .collect();

    let meta_row = |k: &'static str, v: String| {
        row![
            text(k)
                .size(typography::SIZE_SUB)
                .color(palette::TEXT_MUTED),
            space::horizontal(),
            text(v)
                .size(typography::SIZE_SUB)
                .font(typography::FONT_MONO)
                .color(palette::TEXT_PRIMARY),
        ]
    };

    let right_panel = card::card(
        column![
            card::section_header(
                "Speed History",
                "Per-transfer rolling throughput (MB/s)",
                None
            ),
            chart::speed_chart(scaled_history, 50.0, 196.0, 1.0, shimmer_phase),
            container("")
                .width(Length::Fill)
                .height(1)
                .style(styles::hairline_h),
            column![
                meta_row("Category", item.category.clone()),
                meta_row("File Size", item.format_size()),
                meta_row("ETA", item.eta.clone()),
                meta_row("Destination", item.destination.clone()),
            ]
            .spacing(12),
        ]
        .spacing(14),
    );

    let mut content = column![
        header,
        row![
            container(left_panel).width(Length::FillPortion(15)),
            container(right_panel).width(Length::FillPortion(10)),
        ]
        .spacing(spacing::GUTTER),
    ]
    .spacing(spacing::GUTTER);
    if item.status == DownloadStatus::Failed {
        let reason = item
            .short_error()
            .unwrap_or_else(|| "Transfer failed".to_string());
        let error_panel = card::card(
            column![
                text("Transfer Error")
                    .size(typography::SIZE_BODY)
                    .font(typography::FONT_UI_SEMIBOLD)
                    .color(palette::SILVER_HI),
                text(reason)
                    .size(typography::SIZE_SUB)
                    .color(palette::TEXT_SECONDARY),
                row![
                    ui_btn::primary("Retry", on_retry(item.id)),
                    ui_btn::secondary("Open in Browser", on_open_in_browser(item.id)),
                    ui_btn::secondary("Update URL", on_update_url(item.id)),
                    ui_btn::secondary("Copy Diagnostics", on_copy_diagnostics(item.id)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(12),
        );
        content = content.push(error_panel);
    }
    content.into()
}
