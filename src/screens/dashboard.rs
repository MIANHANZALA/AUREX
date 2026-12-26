use crate::components::{badge, button as ui_btn, card, chart, download_row, icons, states};
use crate::models::download::{DownloadItem, DownloadStatus};
use crate::theme::{palette, spacing, styles, typography};
use iced::widget::{column, container, row, space, text};
use iced::{Alignment, Element, Length};

pub struct DashboardProps<'a, M> {
    pub downloads: &'a [DownloadItem],
    pub speed_history: &'a [f32],
    pub display_total_speed: f32,
    pub kpi_progress: f32,
    pub shimmer_phase: f32,
    pub on_inspect: Box<dyn Fn(u64) -> M + 'a>,
    pub on_view_all: M,
    pub on_inspect_segments: M,
    pub on_open_recent: Box<dyn Fn(u64) -> M + 'a>,
}
pub fn view<'a, M: Clone + 'a>(p: DashboardProps<'a, M>) -> Element<'a, M> {
    let reveal = p.kpi_progress.clamp(0.0, 1.0);
    let active: Vec<_> = p
        .downloads
        .iter()
        .filter(|d| d.status == DownloadStatus::Downloading)
        .collect();
    let recent: Vec<_> = p
        .downloads
        .iter()
        .filter(|d| d.status == DownloadStatus::Completed)
        .take(3)
        .collect();
    let completed = p
        .downloads
        .iter()
        .filter(|d| d.status == DownloadStatus::Completed)
        .count();
    let transferred: u64 = p
        .downloads
        .iter()
        .map(|d| {
            (d.size_gb.max(0.0) * 1_000_000_000.0 * d.display_progress.clamp(0.0, 100.0) / 100.0)
                as u64
        })
        .sum();
    let kpi = |label: &'static str, value: String, meta: String, icon: Element<'a, M>| {
        card::card(
            column![
                row![
                    text(label).size(11.5).color(palette::TEXT_SECONDARY),
                    space::horizontal(),
                    container(icon)
                        .width(28)
                        .height(28)
                        .center_x(28)
                        .center_y(28)
                        .style(styles::icon_chip)
                ]
                .align_y(Alignment::Center),
                text(value)
                    .size(23)
                    .font(typography::FONT_UI_SEMIBOLD)
                    .color(palette::SILVER_HI),
                text(meta).size(11.5).color(palette::TEXT_MUTED)
            ]
            .spacing(6),
        )
    };
    let kpis = row![
        container(kpi(
            "Aggregate Throughput",
            format!("{:.1} MB/s", p.display_total_speed.max(0.0) * reveal),
            "Across active transfers".into(),
            icons::activity(15.0, palette::ACCENT_CYAN).into()
        ))
        .width(Length::FillPortion(1)),
        container(kpi(
            "Active Transfers",
            ((active.len() as f32 * reveal).round() as usize).to_string(),
            format!("{} total transfers", p.downloads.len()),
            icons::download(15.0, palette::ACCENT_CYAN).into()
        ))
        .width(Length::FillPortion(1)),
        container(kpi(
            "Data Transferred",
            format_bytes((transferred as f32 * reveal) as u64),
            "Current recorded progress".into(),
            icons::archive(15.0, palette::ACCENT_CYAN).into()
        ))
        .width(Length::FillPortion(1)),
        container(kpi(
            "Completed",
            ((completed as f32 * reveal).round() as usize).to_string(),
            "Verified files ready to open".into(),
            icons::check(15.0, palette::ACCENT_CYAN).into()
        ))
        .width(Length::FillPortion(1)),
    ]
    .spacing(14);
    let activity = card::card(
        column![
            card::section_header(
                "Network Activity (60s Window)",
                "Multi-connection aggregate throughput across active queues",
                Some(badge::pill(
                    "Live Stream",
                    palette::ACCENT_SOFT,
                    palette::ACCENT_CYAN,
                    palette::ACCENT_CYAN
                ))
            ),
            chart::speed_chart(
                p.speed_history.to_vec(),
                120.0,
                196.0,
                reveal,
                p.shimmer_phase
            )
        ]
        .spacing(12),
    );
    let mut recent_rows = column![].spacing(8);
    for d in recent {
        recent_rows = recent_rows.push(
            container(
                row![
                    column![
                        text(truncate_name(&d.name, 34))
                            .size(12.5)
                            .font(typography::FONT_UI_SEMIBOLD)
                            .color(palette::TEXT_PRIMARY)
                            .wrapping(iced::widget::text::Wrapping::None),
                        text(format!(
                            "{} · {}",
                            if d.category.trim().is_empty() {
                                "File"
                            } else {
                                &d.category
                            },
                            format_size_gb(d.size_gb)
                        ))
                        .size(11.5)
                        .color(palette::TEXT_MUTED)
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    ui_btn::secondary("Open", (p.on_open_recent)(d.id))
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([8, 10])
            .style(styles::card_nested),
        );
    }
    let recently = card::card(
        column![
            card::section_header(
                "Recently Completed",
                "Verified files ready to open",
                Some(ui_btn::ghost("View All", p.on_view_all))
            ),
            recent_rows
        ]
        .spacing(12),
    );
    let middle = row![
        container(activity).width(Length::FillPortion(155)),
        container(recently).width(Length::FillPortion(100))
    ]
    .spacing(14);
    let mut rows = column![].spacing(3);
    const MAX_ACTIVE_PREVIEW: usize = 12;
    for d in active.iter().copied().take(MAX_ACTIVE_PREVIEW) {
        rows = rows.push(download_row::compact_row(d, (p.on_inspect)(d.id)));
    }
    if active.len() > MAX_ACTIVE_PREVIEW {
        rows = rows.push(
            container(
                text(format!(
                    "Showing {MAX_ACTIVE_PREVIEW} of {} active transfers — open Downloads to view all.",
                    active.len()
                ))
                .size(typography::SIZE_CAPTION)
                .color(palette::TEXT_MUTED),
            )
            .padding([6, 12]),
        );
    }
    if active.is_empty() {
        rows = rows.push(states::empty_state(
            "No active transfers",
            "Resume a paused transfer or use Quick Download.",
        ));
    }
    let active_card = card::card(
        column![
            card::section_header(
                "Active Downloads",
                "Click any row to inspect segment telemetry",
                Some(ui_btn::secondary("Inspect Segments", p.on_inspect_segments))
            ),
            download_row::compact_header_row(),
            rows
        ]
        .spacing(10),
    );
    column![kpis, middle, active_card, space::vertical().height(2)]
        .spacing(spacing::GUTTER)
        .into()
}
fn truncate_name(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
fn format_size_gb(gb: f32) -> String {
    if gb >= 1.0 {
        format!("{gb:.2} GB")
    } else if gb >= 0.001 {
        format!("{:.1} MB", gb * 1024.0)
    } else {
        "< 1 MB".to_string()
    }
}
fn format_bytes(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.2} GB", n as f64 / 1_000_000_000.0)
    } else if n >= 1_000_000 {
        format!("{:.1} MB", n as f64 / 1_000_000.0)
    } else {
        format!("{:.0} KB", n as f64 / 1000.0)
    }
}
