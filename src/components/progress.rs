use iced::widget::{progress_bar, row, text};
use iced::{Alignment, Color, Element, Length};

use crate::models::download::DownloadStatus;
use crate::theme::{palette, styles, typography};

pub fn status_color(status: DownloadStatus) -> Color {
    match status {
        DownloadStatus::Downloading => palette::ACCENT,
        DownloadStatus::Completed => palette::STATUS_DONE,
        DownloadStatus::Queued => palette::STATUS_QUEUED,
        DownloadStatus::Paused => palette::STATUS_PAUSED,
        DownloadStatus::Failed => palette::STATUS_FAILED,
    }
}

pub fn labeled_progress<'a, M: 'a>(
    value: f32,
    status: DownloadStatus,
    height: f32,
) -> Element<'a, M> {
    let bar = progress_bar(0.0..=100.0, value.clamp(0.0, 100.0))
        .girth(height)
        .length(Length::Fill)
        .style(styles::progress(status_color(status)));

    row![
        bar,
        text(format!("{value:.0}%"))
            .size(typography::SIZE_CAPTION)
            .font(typography::FONT_MONO)
            .color(palette::TEXT_SECONDARY)
            .width(36),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}
