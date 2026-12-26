use iced::widget::{button, column, container, progress_bar, row, text};
use iced::{Alignment, Element, Length};

use crate::theme::{palette, styles, typography};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
}

#[derive(Debug, Clone)]
pub struct ToastItem {
    pub id: u64,
    pub message: String,
    pub kind: ToastKind,
    pub elapsed: f32,
    pub duration: f32,
}

impl ToastItem {
    pub fn progress_left(&self) -> f32 {
        (1.0 - (self.elapsed / self.duration.max(0.1))).clamp(0.0, 1.0)
    }

    pub fn alpha(&self) -> f32 {
        let enter = (self.elapsed / 0.18).clamp(0.0, 1.0);
        let remain = (self.duration - self.elapsed).max(0.0);
        let exit = (remain / 0.28).clamp(0.0, 1.0);
        enter.min(exit)
    }
}

pub fn toast_stack<'a, M: Clone + 'a>(
    toasts: &'a [ToastItem],
    on_dismiss: impl Fn(u64) -> M + 'a,
) -> Element<'a, M> {
    let mut col = column![].spacing(10).width(340);
    for t in toasts {
        let alpha = t.alpha();
        let accent = match t.kind {
            ToastKind::Info => palette::ACCENT,
            ToastKind::Success => palette::STATUS_DONE,
            ToastKind::Warning => palette::STATUS_PAUSED,
        };
        let card = container(
            column![
                row![
                    text(&t.message)
                        .size(typography::SIZE_SUB)
                        .color(palette::with_alpha(palette::TEXT_PRIMARY, alpha))
                        .width(Length::Fill),
                    button(
                        container(
                            text("×")
                                .size(14)
                                .color(palette::with_alpha(palette::TEXT_MUTED, alpha))
                                .align_y(Alignment::Center),
                        )
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                    )
                    .height(24)
                    .padding([0, 6])
                    .style(styles::btn_ghost)
                    .on_press(on_dismiss(t.id)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                progress_bar(0.0..=1.0, t.progress_left())
                    .girth(2.0)
                    .length(Length::Fill)
                    .style(styles::progress(palette::with_alpha(accent, alpha))),
            ]
            .spacing(8),
        )
        .padding([11, 14])
        .width(Length::Fill)
        .style(styles::toast_card(accent, alpha));
        col = col.push(card);
    }
    container(col)
        .padding(20)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::End)
        .into()
}
