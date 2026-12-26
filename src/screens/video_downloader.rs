use iced::widget::{checkbox, column, container, pick_list, row, text, text_input};
use iced::{Alignment, Element, Length};

use crate::components::{badge, button as ui_btn, card, chart, states};
use crate::models::video::{VideoAnalysisState, VideoDownloaderState, VideoFormat, VideoQuality};
use crate::theme::{palette, spacing, styles, typography};

#[allow(clippy::too_many_arguments)]
pub fn view<'a, M: Clone + 'a>(
    state: &'a VideoDownloaderState,
    spinner_angle: f32,
    on_url_change: impl Fn(String) -> M + 'a,
    on_analyze: M,
    on_quality: impl Fn(VideoQuality) -> M + 'a,
    on_format: impl Fn(VideoFormat) -> M + 'a,
    on_audio_only: impl Fn(bool) -> M + 'a,
    on_subtitles: impl Fn(bool) -> M + 'a,
    on_add: M,
) -> Element<'a, M> {
    let input_card = card::hero_card(
        column![
            card::section_header(
                "Stream & Media Analyzer",
                "Metadata inspection for the selected video URL",
                None,
            ),
            row![
                text_input("Paste media URL…", &state.url_input)
                    .on_input(on_url_change)
                    .padding([10, 14])
                    .font(typography::FONT_MONO)
                    .width(Length::Fill)
                    .style(styles::input),
                ui_btn::primary("Analyze URL", on_analyze),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        ]
        .spacing(14),
    );

    let result_card: Element<'a, M> = match &state.analysis {
        VideoAnalysisState::Idle => container("").into(),
        VideoAnalysisState::Loading => card::card(states::loading_state(
            "Analyzing stream metadata (simulated)…",
            spinner_angle,
        )),
        VideoAnalysisState::Ready {
            title,
            duration,
            estimated_gb,
        } => card::card(
            column![
                row![
                    chart::video_preview_art(),
                    column![
                        card::section_header(
                            title.as_str(),
                            "Simulated adaptive stream manifest ready to queue",
                            Some(badge::pill(
                                "Ready",
                                palette::STATUS_DONE_SOFT,
                                palette::STATUS_DONE_TEXT,
                                palette::STATUS_DONE,
                            )),
                        ),
                        row![
                            text(format!("Duration {duration}"))
                                .size(typography::SIZE_SUB)
                                .font(typography::FONT_MONO)
                                .color(palette::TEXT_SECONDARY),
                            text(format!("Estimated {estimated_gb}"))
                                .size(typography::SIZE_SUB)
                                .font(typography::FONT_MONO)
                                .color(palette::ACCENT_CYAN),
                        ]
                        .spacing(18),
                        row![
                            column![
                                text("Quality")
                                    .size(typography::SIZE_CAPTION)
                                    .color(palette::TEXT_SECONDARY),
                                pick_list(VideoQuality::ALL, Some(state.quality), on_quality)
                                    .width(Length::Fill)
                                    .padding([9, 12])
                                    .style(styles::pick),
                            ]
                            .spacing(6)
                            .width(Length::Fill),
                            column![
                                text("Format")
                                    .size(typography::SIZE_CAPTION)
                                    .color(palette::TEXT_SECONDARY),
                                pick_list(VideoFormat::ALL, Some(state.format), on_format)
                                    .width(Length::Fill)
                                    .padding([9, 12])
                                    .style(styles::pick),
                            ]
                            .spacing(6)
                            .width(Length::Fill),
                        ]
                        .spacing(12),
                        row![
                            checkbox(state.audio_only)
                                .label("Audio only (FLAC / MP3)")
                                .on_toggle(on_audio_only),
                            checkbox(state.include_subtitles)
                                .label("Include subtitles (.srt)")
                                .on_toggle(on_subtitles),
                            container("").width(Length::Fill),
                            ui_btn::primary("Add to Downloads", on_add),
                        ]
                        .spacing(16)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(14)
                    .width(Length::Fill),
                ]
                .spacing(22)
                .align_y(Alignment::Center),
            ]
            .spacing(14),
        ),
    };

    column![input_card, result_card]
        .spacing(spacing::GUTTER)
        .into()
}
