use iced::widget::{container, row, text};
use iced::{Alignment, Element};

use crate::models::download::DownloadStatus;
use crate::models::queue::QueueState;
use crate::theme::{palette, styles, typography};

pub fn status_badge<'a, M: 'a>(status: DownloadStatus) -> Element<'a, M> {
    let (bg, fg, dot_c) = match status {
        DownloadStatus::Downloading => (
            palette::ACCENT_SOFT,
            palette::ACCENT_CYAN,
            palette::ACCENT_CYAN,
        ),
        DownloadStatus::Completed => (
            palette::STATUS_DONE_SOFT,
            palette::STATUS_DONE_TEXT,
            palette::STATUS_DONE,
        ),
        DownloadStatus::Queued => (
            palette::STATUS_QUEUED_SOFT,
            palette::STATUS_QUEUED_TEXT,
            palette::STATUS_QUEUED,
        ),
        DownloadStatus::Paused => (
            palette::STATUS_PAUSED_SOFT,
            palette::STATUS_PAUSED_TEXT,
            palette::STATUS_PAUSED,
        ),
        DownloadStatus::Failed => (
            palette::STATUS_FAILED_SOFT,
            palette::STATUS_FAILED_TEXT,
            palette::STATUS_FAILED,
        ),
    };
    pill(status.label(), bg, fg, dot_c)
}

pub fn queue_badge<'a, M: 'a>(state: QueueState) -> Element<'a, M> {
    let (bg, fg, dot_c) = match state {
        QueueState::Running => (
            palette::ACCENT_SOFT,
            palette::ACCENT_CYAN,
            palette::ACCENT_CYAN,
        ),
        QueueState::Scheduled => (
            palette::STATUS_QUEUED_SOFT,
            palette::STATUS_QUEUED_TEXT,
            palette::STATUS_QUEUED,
        ),
        QueueState::Paused | QueueState::Idle => (
            palette::STATUS_PAUSED_SOFT,
            palette::STATUS_PAUSED_TEXT,
            palette::STATUS_PAUSED,
        ),
    };
    pill(state.label(), bg, fg, dot_c)
}

pub fn pill<'a, M: 'a>(
    label: &'a str,
    bg: iced::Color,
    fg: iced::Color,
    dot_color: iced::Color,
) -> Element<'a, M> {
    let dot = container("")
        .width(6)
        .height(6)
        .style(styles::dot(dot_color));
    container(
        row![
            dot,
            text(label)
                .size(typography::SIZE_CAPTION)
                .color(fg)
                .font(typography::FONT_UI_MEDIUM)
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([3, 9])
    .style(styles::badge(bg, fg))
    .into()
}
