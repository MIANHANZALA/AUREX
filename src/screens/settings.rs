use iced::widget::{
    button, column, container, pick_list, row, slider, space, text, text_input, toggler,
};
use iced::{Alignment, Element, Length};

use crate::components::{button as ui_btn, card};
use crate::models::settings::{RenderingEngine, SettingsState, SettingsTab};
use crate::theme::{palette, spacing, styles, typography};

#[derive(Debug, Clone)]
pub enum SettingToggle {
    LaunchOnStartup(bool),
    MinimizeToTray(bool),
    AutoCheckUpdates(bool),
    AutoCategorize(bool),
    PreallocateDisk(bool),
    VerifyChecksums(bool),
    PreferHttp3(bool),
    AdaptiveMirrors(bool),
    GlobalLimitEnabled(bool),
    GamingMode(bool),
    UseSystemProxy(bool),
    BypassLocalProxy(bool),
    InterceptBrowser(bool),
    FloatingMediaBar(bool),
    NotifyComplete(bool),
    SoundOnFail(bool),
    HighContrast(bool),
    TabularNumbers(bool),
    ReducedMotion(bool),
}

#[allow(clippy::too_many_arguments)]
pub fn view<'a, M: Clone + 'a>(
    s: &'a SettingsState,
    on_tab: impl Fn(SettingsTab) -> M + 'a,
    on_toggle: impl Fn(SettingToggle) -> M + 'a + Copy,
    on_dir_change: impl Fn(String) -> M + 'a,
    on_proxy_change: impl Fn(String) -> M + 'a,
    on_limit_change: impl Fn(u32) -> M + 'a,
    on_segments_change: impl Fn(u32) -> M + 'a,
    on_rendering_engine: impl Fn(RenderingEngine) -> M + 'a,
    active_backend: &'a str,
    on_reset: M,
    tab_progress: f32,
) -> Element<'a, M> {
    // Compact horizontal settings tabs
    let mut rail_col = row![].spacing(4);
    for t in SettingsTab::ALL {
        let is_active = s.active_tab == t;
        rail_col = rail_col.push(
            button(
                container(
                    text(t.label())
                        .size(typography::SIZE_BODY - 0.5)
                        .font(if is_active {
                            typography::FONT_UI_SEMIBOLD
                        } else {
                            typography::FONT_UI
                        })
                        .align_y(Alignment::Center),
                )
                .height(Length::Fill)
                .align_y(Alignment::Center),
            )
            .height(34)
            .padding([0, 14])
            .style(styles::nav_button(is_active))
            .on_press(on_tab(t)),
        );
    }

    let left_rail = card::card(
        row![
            rail_col,
            space::horizontal(),
            ui_btn::ghost("Reset Defaults", on_reset)
        ]
        .align_y(Alignment::Center),
    );

    let toggle_row =
        |title: &'static str, desc: &'static str, val: bool, make: fn(bool) -> SettingToggle| {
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
                .spacing(3)
                .width(Length::Fill),
                toggler(val)
                    .on_toggle(move |v| on_toggle(make(v)))
                    .style(styles::toggle),
            ]
            .spacing(16)
            .align_y(Alignment::Center)
        };

    let section_body: Element<'a, M> = match s.active_tab {
        SettingsTab::General => column![
            toggle_row(
                "Launch AUREX on system startup",
                "Start quietly in the system tray when Windows signs in",
                s.launch_on_startup,
                SettingToggle::LaunchOnStartup,
            ),
            toggle_row(
                "Close button minimizes to tray",
                "Keep queue scheduling active in the background",
                s.minimize_to_tray,
                SettingToggle::MinimizeToTray,
            ),
            toggle_row(
                "Check for updates automatically",
                "Weekly signature check for AUREX desktop releases",
                s.auto_check_updates,
                SettingToggle::AutoCheckUpdates,
            ),
        ]
        .spacing(20)
        .into(),
        SettingsTab::Downloads => column![
            toggle_row(
                "Auto-categorize by file extension",
                "Route installers, archives, and media into category folders",
                s.auto_categorize,
                SettingToggle::AutoCategorize,
            ),
            toggle_row(
                "Pre-allocate disk space",
                "Reduce fragmentation on large ISO and archive transfers",
                s.preallocate_disk,
                SettingToggle::PreallocateDisk,
            ),
            toggle_row(
                "Verify SHA-256 checksums",
                "Compare hashes automatically when supplied by mirror",
                s.verify_checksums,
                SettingToggle::VerifyChecksums,
            ),
            column![
                text("Default Download Directory")
                    .size(typography::SIZE_CAPTION)
                    .color(palette::TEXT_SECONDARY),
                text_input("D:\\Downloads", &s.default_download_dir)
                    .on_input(on_dir_change)
                    .padding([9, 12])
                    .font(typography::FONT_MONO)
                    .style(styles::input),
            ]
            .spacing(6),
        ]
        .spacing(20)
        .into(),
        SettingsTab::Connections => column![
            column![
                row![
                    text("Default segments per download")
                        .size(typography::SIZE_BODY - 0.5)
                        .font(typography::FONT_UI_SEMIBOLD)
                        .color(palette::TEXT_PRIMARY),
                    space::horizontal(),
                    text(format!("{} streams", s.default_segments))
                        .size(typography::SIZE_SUB)
                        .font(typography::FONT_MONO)
                        .color(palette::ACCENT_CYAN),
                ],
                slider(1..=32, s.default_segments, on_segments_change).style(styles::slider_style),
            ]
            .spacing(8),
            toggle_row(
                "HTTP/3 & QUIC preference",
                "Prefer lower-latency transport when server advertises h3",
                s.prefer_http3,
                SettingToggle::PreferHttp3,
            ),
            toggle_row(
                "Adaptive connection scaling",
                "Drop failing mirrors automatically without stalling",
                s.adaptive_mirrors,
                SettingToggle::AdaptiveMirrors,
            ),
        ]
        .spacing(20)
        .into(),
        SettingsTab::SpeedLimits => column![
            toggle_row(
                "Enable global bandwidth limit",
                "Reserve headroom for video calls and browsing",
                s.global_limit_enabled,
                SettingToggle::GlobalLimitEnabled,
            ),
            column![
                row![
                    text("Global Ceiling")
                        .size(typography::SIZE_BODY - 0.5)
                        .font(typography::FONT_UI_SEMIBOLD)
                        .color(palette::TEXT_PRIMARY),
                    space::horizontal(),
                    text(format!("{} MB/s", s.global_limit_mbs))
                        .size(typography::SIZE_SUB)
                        .font(typography::FONT_MONO)
                        .color(palette::ACCENT_CYAN),
                ],
                slider(5..=120, s.global_limit_mbs, on_limit_change).style(styles::slider_style),
            ]
            .spacing(8),
            toggle_row(
                "Low-latency gaming mode",
                "Throttle bulk queues to 15 MB/s automatically",
                s.gaming_mode,
                SettingToggle::GamingMode,
            ),
        ]
        .spacing(20)
        .into(),
        SettingsTab::Proxy => column![
            toggle_row(
                "Use system proxy settings",
                "Inherit Windows HTTP/HTTPS proxy configuration",
                s.use_system_proxy,
                SettingToggle::UseSystemProxy,
            ),
            toggle_row(
                "Bypass proxy for local subnets",
                "Skip proxy for localhost and LAN addresses",
                s.bypass_local_proxy,
                SettingToggle::BypassLocalProxy,
            ),
            column![
                text("Custom Proxy Endpoint")
                    .size(typography::SIZE_CAPTION)
                    .color(palette::TEXT_SECONDARY),
                text_input("http://127.0.0.1:8080", &s.proxy_host)
                    .on_input(on_proxy_change)
                    .padding([9, 12])
                    .font(typography::FONT_MONO)
                    .style(styles::input),
            ]
            .spacing(6),
        ]
        .spacing(20)
        .into(),
        SettingsTab::Browser => column![
            toggle_row(
                "Intercept browser downloads",
                "Capture large files from connected Chromium browsers",
                s.intercept_browser_downloads,
                SettingToggle::InterceptBrowser,
            ),
            toggle_row(
                "Show floating capture bar on media",
                "Offer one-click handoff to Video Downloader",
                s.floating_media_bar,
                SettingToggle::FloatingMediaBar,
            ),
        ]
        .spacing(20)
        .into(),
        SettingsTab::Notifications => column![
            toggle_row(
                "Notify on transfer complete",
                "Native desktop toast with Open File action",
                s.notify_complete,
                SettingToggle::NotifyComplete,
            ),
            toggle_row(
                "Sound cue on failed transfer",
                "Subtle chime when automatic retries are exhausted",
                s.sound_on_fail,
                SettingToggle::SoundOnFail,
            ),
        ]
        .spacing(20)
        .into(),
        SettingsTab::Appearance => column![
            row![
                column![
                    text("Rendering Engine")
                        .size(typography::SIZE_BODY - 0.5)
                        .font(typography::FONT_UI_SEMIBOLD)
                        .color(palette::TEXT_PRIMARY),
                    text("Choose the renderer used when AUREX starts.")
                        .size(typography::SIZE_CAPTION)
                        .color(palette::TEXT_MUTED),
                ]
                .spacing(3)
                .width(Length::Fill),
                pick_list(
                    RenderingEngine::ALL,
                    Some(s.rendering_engine),
                    on_rendering_engine
                )
                .padding([8, 10])
                .style(styles::pick),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
            if active_backend.starts_with("env:") {
                container(
                    text("Active backend is overridden by the ICED_BACKEND environment variable.")
                        .size(typography::SIZE_CAPTION)
                        .color(palette::TEXT_MUTED),
                )
            } else if (s.rendering_engine == RenderingEngine::PowerSaving
                && active_backend != "tiny-skia")
                || (s.rendering_engine != RenderingEngine::PowerSaving && active_backend != "wgpu")
            {
                container(
                    text("Restart AUREX to apply the rendering engine change.")
                        .size(typography::SIZE_CAPTION)
                        .color(palette::TEXT_MUTED),
                )
            } else {
                container(text(""))
            },
            toggle_row(
                "Obsidian high-contrast palette",
                "Tuned for low eye strain during extended desktop sessions",
                s.high_contrast_theme,
                SettingToggle::HighContrast,
            ),
            toggle_row(
                "Tabular numeric alignment",
                "Keep speeds, sizes, and ETAs locked on fixed monospace widths",
                s.tabular_numbers,
                SettingToggle::TabularNumbers,
            ),
            toggle_row(
                "Reduced motion (accessibility)",
                "Disable screen transitions, shimmers, and count-up animations",
                s.reduced_motion,
                SettingToggle::ReducedMotion,
            ),
        ]
        .spacing(20)
        .into(),
    };

    let right_pane = card::card(
        column![
            card::section_header(s.active_tab.label(), s.active_tab.description(), None),
            container("")
                .width(Length::Fill)
                .height(1)
                .style(styles::hairline_h),
            section_body,
        ]
        .spacing(18),
    );

    container(column![left_rail, right_pane].spacing(spacing::GUTTER))
        .padding(iced::Padding {
            top: (1.0 - tab_progress) * 12.0,
            ..Default::default()
        })
        .into()
}
