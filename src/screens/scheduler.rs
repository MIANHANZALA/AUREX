use iced::widget::{column, container, pick_list, row, slider, space, text, text_input, toggler};
use iced::{Alignment, Element, Length};

use crate::components::{button as ui_btn, card};
use crate::models::scheduler::{CompletionAction, SchedulerConfig};
use crate::theme::{palette, spacing, styles, typography};

#[allow(clippy::too_many_arguments)]
pub fn view<'a, M: Clone + 'a>(
    cfg: &'a SchedulerConfig,
    on_toggle_enabled: impl Fn(bool) -> M + 'a,
    on_start_change: impl Fn(String) -> M + 'a,
    on_stop_change: impl Fn(String) -> M + 'a,
    on_cap_change: impl Fn(u32) -> M + 'a,
    on_action: impl Fn(CompletionAction) -> M + 'a,
    on_nightly: impl Fn(bool) -> M + 'a,
    on_auto_primary: impl Fn(bool) -> M + 'a,
    on_auto_retry: impl Fn(bool) -> M + 'a,
    on_save: M,
) -> Element<'a, M> {
    let left = card::card(
        column![
            row![
                text("Automated Schedule Window")
                    .size(typography::SIZE_SECTION)
                    .font(typography::FONT_UI_SEMIBOLD)
                    .color(palette::SILVER_HI),
                space::horizontal(),
                toggler(cfg.enabled)
                    .on_toggle(on_toggle_enabled)
                    .style(styles::toggle),
            ]
            .align_y(Alignment::Center),
            row![
                column![
                    text("Start Execution")
                        .size(typography::SIZE_CAPTION)
                        .color(palette::TEXT_SECONDARY),
                    text_input("HH:MM", &cfg.start_time)
                        .on_input(on_start_change)
                        .padding([9, 12])
                        .font(typography::FONT_MONO)
                        .style(styles::input),
                ]
                .spacing(6)
                .width(Length::Fill),
                column![
                    text("Stop Execution")
                        .size(typography::SIZE_CAPTION)
                        .color(palette::TEXT_SECONDARY),
                    text_input("HH:MM", &cfg.stop_time)
                        .on_input(on_stop_change)
                        .padding([9, 12])
                        .font(typography::FONT_MONO)
                        .style(styles::input),
                ]
                .spacing(6)
                .width(Length::Fill),
            ]
            .spacing(12),
            column![
                text("On Completion Action")
                    .size(typography::SIZE_CAPTION)
                    .color(palette::TEXT_SECONDARY),
                pick_list(
                    CompletionAction::ALL,
                    Some(cfg.completion_action),
                    on_action,
                )
                .width(Length::Fill)
                .padding([9, 12])
                .style(styles::pick),
            ]
            .spacing(6),
            ui_btn::primary("Save Schedule", on_save),
        ]
        .spacing(16),
    );

    let toggle_row =
        |title: &'static str, desc: &'static str, val: bool, f: Box<dyn Fn(bool) -> M + 'a>| {
            row![
                column![
                    text(title)
                        .size(typography::SIZE_BODY - 0.5)
                        .font(typography::FONT_UI_SEMIBOLD)
                        .color(palette::TEXT_PRIMARY),
                    text(desc)
                        .size(typography::SIZE_CAPTION)
                        .color(palette::TEXT_MUTED),
                ]
                .spacing(2)
                .width(Length::Fill),
                toggler(val).on_toggle(f).style(styles::toggle),
            ]
            .spacing(14)
            .align_y(Alignment::Center)
        };

    let right = card::card(
        column![
            text("Bandwidth Guardrails")
                .size(typography::SIZE_SECTION)
                .font(typography::FONT_UI_SEMIBOLD)
                .color(palette::SILVER_HI),
            column![
                row![
                    text("Daytime Speed Cap")
                        .size(typography::SIZE_BODY - 0.5)
                        .font(typography::FONT_UI_SEMIBOLD)
                        .color(palette::TEXT_PRIMARY),
                    space::horizontal(),
                    text(format!("{} MB/s", cfg.speed_cap_mbs))
                        .size(typography::SIZE_SUB)
                        .font(typography::FONT_MONO)
                        .color(palette::ACCENT_CYAN),
                ],
                slider(5..=120, cfg.speed_cap_mbs, on_cap_change).style(styles::slider_style),
            ]
            .spacing(8),
            toggle_row(
                "Nightly Uncapped Mode",
                "Use full line capacity inside the scheduled window",
                cfg.nightly_uncapped,
                Box::new(on_nightly),
            ),
            toggle_row(
                "Auto-Start Primary Queue",
                "Trigger pending items when window opens",
                cfg.auto_start_primary,
                Box::new(on_auto_primary),
            ),
            toggle_row(
                "Retry Failed Transfers",
                "Up to 5 retries with exponential backoff",
                cfg.auto_retry_failed,
                Box::new(on_auto_retry),
            ),
        ]
        .spacing(16),
    );

    row![
        container(left).width(Length::Fill),
        container(right).width(Length::Fill)
    ]
    .spacing(spacing::GUTTER)
    .into()
}
