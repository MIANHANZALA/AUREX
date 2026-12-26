//! Demand-driven motion system for AUREX.
//! Frames are scheduled at ~60 FPS only while an animation or live transfer interpolation
//! is active, keeping idle CPU/GPU usage near zero.

use crate::components::toast::ToastItem;
use crate::models::download::{DownloadItem, DownloadStatus};
use std::time::Duration;

pub const SPLASH_DURATION: f32 = 1.25;
pub const NAV_DURATION: f32 = 0.28;
pub const SCREEN_ENTER_DURATION: f32 = 0.30;
pub const KPI_REVEAL_DURATION: f32 = 0.48;
pub const TAB_ENTER_DURATION: f32 = 0.22;
pub const MODAL_DURATION: f32 = 0.20;

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

#[cfg(test)]
pub fn ease_out_quint(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(5)
}

#[allow(dead_code)]
pub fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Tween {
    start: f32,
    target: f32,
    elapsed: f32,
    duration: f32,
}

impl Tween {
    pub fn settled(value: f32) -> Self {
        Self {
            start: value,
            target: value,
            elapsed: 1.0,
            duration: 1.0,
        }
    }

    pub fn animate_to(&mut self, new_target: f32, duration: f32, instant: bool) {
        if instant || duration <= 0.001 {
            self.start = new_target;
            self.target = new_target;
            self.elapsed = 1.0;
            self.duration = 1.0;
            return;
        }
        let current = self.value();
        self.start = current;
        self.target = new_target;
        self.elapsed = 0.0;
        self.duration = duration;
    }

    pub fn advance(&mut self, dt: f32) {
        if self.elapsed < self.duration {
            self.elapsed = (self.elapsed + dt).min(self.duration);
        }
    }

    pub fn value(&self) -> f32 {
        if self.duration <= 0.001 || self.elapsed >= self.duration {
            return self.target;
        }
        let t = ease_out_cubic(self.elapsed / self.duration);
        self.start + (self.target - self.start) * t
    }

    pub fn is_active(&self) -> bool {
        self.elapsed < self.duration
    }
}

#[derive(Debug, Clone)]
pub struct MotionState {
    pub splash_active: bool,
    pub splash_t: f32,
    pub nav_indicator_y: Tween,
    pub screen_enter_t: f32,
    pub kpi_reveal_t: f32,
    pub tab_enter_t: f32,
    pub display_total_speed: f32,
    pub modal_t: f32,
    pub modal_closing: bool,
    pub spinner_angle: f32,
    pub shimmer_phase: f32,
    pub reduced_motion: bool,
}

impl MotionState {
    pub fn new(show_splash: bool, initial_nav_y: f32, initial_speed: f32) -> Self {
        Self {
            splash_active: show_splash,
            splash_t: if show_splash { 0.0 } else { 1.0 },
            nav_indicator_y: Tween::settled(initial_nav_y),
            screen_enter_t: 0.0,
            kpi_reveal_t: 1.0,
            tab_enter_t: 1.0,
            display_total_speed: initial_speed,
            modal_t: 0.0,
            modal_closing: false,
            spinner_angle: 0.0,
            shimmer_phase: 0.0,
            reduced_motion: false,
        }
    }

    pub fn trigger_screen_enter(&mut self, nav_y: f32, is_dashboard: bool) {
        self.nav_indicator_y
            .animate_to(nav_y, NAV_DURATION, self.reduced_motion);
        if self.reduced_motion {
            self.screen_enter_t = 1.0;
            self.kpi_reveal_t = 1.0;
        } else {
            self.screen_enter_t = 0.0;
            if is_dashboard {
                self.kpi_reveal_t = 0.0;
            }
        }
    }

    pub fn open_modal(&mut self) {
        self.modal_closing = false;
        self.modal_t = if self.reduced_motion { 1.0 } else { 0.0 };
    }

    pub fn trigger_tab_enter(&mut self) {
        self.tab_enter_t = if self.reduced_motion { 1.0 } else { 0.0 };
    }

    pub fn close_modal(&mut self) -> bool {
        if self.reduced_motion {
            self.modal_t = 0.0;
            self.modal_closing = false;
            return true;
        }
        self.modal_closing = true;
        false
    }

    pub fn skip_splash(&mut self) {
        self.splash_active = false;
        self.splash_t = 1.0;
    }

    /// Returns true if the modal finished closing and should be unmounted.
    pub fn advance(
        &mut self,
        dt: f32,
        target_speed: f32,
        has_active_downloads: bool,
        has_spinner: bool,
    ) -> bool {
        if self.reduced_motion {
            self.splash_active = false;
            self.splash_t = 1.0;
            self.nav_indicator_y.advance(10.0);
            self.screen_enter_t = 1.0;
            self.kpi_reveal_t = 1.0;
            self.tab_enter_t = 1.0;
            self.display_total_speed = target_speed;
            self.shimmer_phase = 0.0;
            if self.modal_closing {
                self.modal_t = 0.0;
                self.modal_closing = false;
                return true;
            }
            return false;
        }

        if self.splash_active {
            self.splash_t = (self.splash_t + dt / SPLASH_DURATION).min(1.0);
            if self.splash_t >= 1.0 {
                self.splash_active = false;
            }
        }

        self.nav_indicator_y.advance(dt);
        if self.screen_enter_t < 1.0 {
            self.screen_enter_t = (self.screen_enter_t + dt / SCREEN_ENTER_DURATION).min(1.0);
        }
        if self.kpi_reveal_t < 1.0 {
            self.kpi_reveal_t = (self.kpi_reveal_t + dt / KPI_REVEAL_DURATION).min(1.0);
        }
        if self.tab_enter_t < 1.0 {
            self.tab_enter_t = (self.tab_enter_t + dt / TAB_ENTER_DURATION).min(1.0);
        }

        // Smooth exponential speed interpolation
        let speed_diff = target_speed - self.display_total_speed;
        if speed_diff.abs() > 0.04 {
            let factor = (dt * 7.5).min(1.0);
            self.display_total_speed += speed_diff * factor;
        } else {
            self.display_total_speed = target_speed;
        }

        if has_spinner {
            self.spinner_angle = (self.spinner_angle + dt * 5.2) % std::f32::consts::TAU;
        }
        if has_active_downloads {
            self.shimmer_phase = (self.shimmer_phase + dt * 0.65) % 1.0;
        }

        if self.modal_closing {
            self.modal_t = (self.modal_t - dt / MODAL_DURATION).max(0.0);
            if self.modal_t <= 0.001 {
                self.modal_closing = false;
                return true;
            }
        } else if self.modal_t < 1.0 {
            self.modal_t = (self.modal_t + dt / MODAL_DURATION).min(1.0);
        }

        false
    }

    pub fn needs_frames(
        &self,
        downloads: &[DownloadItem],
        toasts: &[ToastItem],
        modal_open: bool,
        has_spinner: bool,
        is_minimized: bool,
    ) -> bool {
        self.frame_interval(downloads, toasts, modal_open, has_spinner, is_minimized)
            .is_some()
    }

    pub fn frame_interval(
        &self,
        downloads: &[DownloadItem],
        toasts: &[ToastItem],
        modal_open: bool,
        has_spinner: bool,
        is_minimized: bool,
    ) -> Option<Duration> {
        if is_minimized {
            return None;
        }
        let interactive = self.splash_active
            || self.nav_indicator_y.is_active()
            || self.screen_enter_t < 1.0
            || self.kpi_reveal_t < 1.0
            || self.tab_enter_t < 1.0
            || (modal_open && self.modal_t < 1.0)
            || self.modal_closing
            || has_spinner
            || !toasts.is_empty();
        let target_speed: f32 = downloads
            .iter()
            .filter(|d| d.status == DownloadStatus::Downloading)
            .map(|d| d.speed_mbs)
            .sum();
        let speed_interpolating = (target_speed - self.display_total_speed).abs() > 0.05;
        let download_animation = downloads.iter().any(|d| {
            d.status_flash_t > 0.01
                || d.enter_t < 1.0
                || (d.progress - d.display_progress).abs() > 0.05
        });
        if interactive || speed_interpolating || download_animation {
            return Some(Duration::from_millis(16));
        }
        if !self.reduced_motion
            && downloads
                .iter()
                .any(|d| d.status == DownloadStatus::Downloading)
        {
            return Some(Duration::from_millis(50));
        }
        None
    }

    pub fn screen_progress(&self) -> f32 {
        ease_out_cubic(self.screen_enter_t)
    }

    pub fn modal_progress(&self) -> f32 {
        ease_out_cubic(self.modal_t)
    }

    pub fn kpi_progress(&self) -> f32 {
        ease_out_cubic(self.kpi_reveal_t)
    }

    pub fn tab_progress(&self) -> f32 {
        ease_out_cubic(self.tab_enter_t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_curves_hit_endpoints() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert_eq!(ease_out_quint(0.0), 0.0);
        assert_eq!(ease_out_quint(1.0), 1.0);
        assert_eq!(ease_in_out_cubic(0.0), 0.0);
        assert_eq!(ease_in_out_cubic(1.0), 1.0);
    }

    #[test]
    fn reduced_motion_settles_immediately_and_sleeps() {
        let mut m = MotionState::new(true, 0.0, 0.0);
        m.reduced_motion = true;
        m.trigger_screen_enter(120.0, true);
        assert_eq!(m.screen_enter_t, 1.0);
        assert_eq!(m.kpi_reveal_t, 1.0);
        assert_eq!(m.nav_indicator_y.value(), 120.0);
        let closed = m.close_modal();
        assert!(closed);
        m.advance(0.016, 0.0, false, false);
        assert!(!m.needs_frames(&[], &[], false, false, false));
    }

    #[test]
    fn idle_motion_stops_requesting_frames() {
        let mut m = MotionState::new(false, 0.0, 0.0);
        for _ in 0..40 {
            m.advance(0.02, 0.0, false, false);
        }
        assert!(!m.needs_frames(&[], &[], false, false, false));
    }

    #[test]
    fn frame_interval_is_none_when_idle_or_minimized() {
        let mut m = MotionState::new(false, 0.0, 0.0);
        for _ in 0..40 {
            m.advance(0.02, 0.0, false, false);
        }
        assert_eq!(m.frame_interval(&[], &[], false, false, false), None);
        assert_eq!(m.frame_interval(&[], &[], false, false, true), None);
    }

    #[test]
    fn frame_interval_is_fast_for_interactive_motion() {
        let mut m = MotionState::new(false, 0.0, 0.0);
        m.nav_indicator_y.animate_to(10.0, NAV_DURATION, false);
        assert_eq!(
            m.frame_interval(&[], &[], false, false, false),
            Some(Duration::from_millis(16))
        );
        let mut m = MotionState::new(false, 0.0, 0.0);
        for _ in 0..40 {
            m.advance(0.02, 0.0, false, false);
        }
        let toast = ToastItem {
            id: 1,
            message: "toast".into(),
            kind: crate::components::toast::ToastKind::Info,
            elapsed: 0.0,
            duration: 2.0,
        };
        assert_eq!(
            m.frame_interval(&[], &[toast], false, false, false),
            Some(Duration::from_millis(16))
        );
    }

    #[test]
    fn frame_interval_is_slow_for_background_download() {
        let mut m = MotionState::new(false, 0.0, 0.0);
        for _ in 0..40 {
            m.advance(0.02, 0.0, false, false);
        }
        let download = DownloadItem {
            id: 1,
            name: "download".into(),
            url: String::new(),
            category: String::new(),
            size_gb: 1.0,
            progress: 0.0,
            display_progress: 0.0,
            speed_mbs: 0.0,
            display_speed_mbs: 0.0,
            status: DownloadStatus::Downloading,
            eta: String::new(),
            segments: [0.0; 16],
            display_segments: [0.0; 16],
            selected: false,
            checksum_verified: false,
            destination: String::new(),
            status_flash_t: 0.0,
            enter_t: 1.0,
            queue_id: 0,
            queue_position: 0,
            last_error: None,
            downloaded_bytes: 0,
            total_bytes: Some(1_073_741_824),
        };
        assert_eq!(
            m.frame_interval(&[download], &[], false, false, false),
            Some(Duration::from_millis(50))
        );
    }
}
