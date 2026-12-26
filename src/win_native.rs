//! Native Windows shell integration. The non-Windows implementation is intentionally inert.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ShowHide,
    PauseAll,
    ResumeAll,
    Exit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarProgressState {
    NoProgress,
    Normal,
    Paused,
    Error,
}

pub fn format_tray_tooltip(active_count: usize, total_speed_mbs: f32) -> String {
    let text = if active_count == 0 {
        "AUREX — Idle".to_owned()
    } else {
        format!("AUREX — {active_count} active · {total_speed_mbs:.1} MB/s")
    };
    let mut result = String::new();
    let mut units = 0;
    for ch in text.chars() {
        let count = ch.len_utf16();
        if units + count > 127 {
            break;
        }
        result.push(ch);
        units += count;
    }
    result
}

pub fn is_main_window_title(title: &str) -> bool {
    let trimmed = title.trim_end_matches('\0');
    trimmed.starts_with("AUREX —")
}

#[cfg(windows)]
mod platform {
    use super::{TaskbarProgressState, TrayCommand, is_main_window_title};
    use std::mem::size_of;
    use std::sync::mpsc as std_mpsc;
    use std::sync::{Arc, Condvar, Mutex, OnceLock};
    use std::thread::{self, JoinHandle};
    use tokio::sync::mpsc;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::Shell::{
        ITaskbarList3, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIM_ADD,
        NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW, TBPF_ERROR, TBPF_NOPROGRESS,
        TBPF_NORMAL, TBPF_PAUSED, TaskbarList,
    };
    use windows::Win32::UI::WindowsAndMessaging::IDI_APPLICATION;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{PCWSTR, w};

    const WM_TRAY: u32 = WM_USER + 21;
    const ID_SHOW: usize = 1001;
    const ID_PAUSE: usize = 1002;
    const ID_RESUME: usize = 1003;
    const ID_EXIT: usize = 1004;
    static COMMAND_TX: Mutex<Option<mpsc::Sender<TrayCommand>>> = Mutex::new(None);
    static TASKBAR_CREATED_MSG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    struct NativeStatusUpdate {
        tray: Option<Arc<TrayHandle>>,
        tooltip: String,
        state: TaskbarProgressState,
        completed: u64,
        total: u64,
    }
    type StatusSlot = Arc<(Mutex<Option<NativeStatusUpdate>>, Condvar)>;
    static STATUS_SLOT: OnceLock<StatusSlot> = OnceLock::new();

    pub fn submit_native_status(
        tray: Option<Arc<TrayHandle>>,
        tooltip: String,
        state: TaskbarProgressState,
        completed: u64,
        total: u64,
    ) {
        let slot = STATUS_SLOT.get_or_init(|| {
            let slot = Arc::new((Mutex::new(None), Condvar::new()));
            let worker_slot = Arc::clone(&slot);
            let _ = thread::Builder::new()
                .name("aurex-native-status".into())
                .spawn(move || native_status_worker(worker_slot));
            slot
        });
        if let Ok(mut pending) = slot.0.lock() {
            *pending = Some(NativeStatusUpdate {
                tray,
                tooltip,
                state,
                completed,
                total,
            });
            slot.1.notify_one();
        }
    }

    fn native_status_worker(slot: StatusSlot) {
        let com_initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
        let taskbar = if com_initialized {
            unsafe {
                CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
                    .ok()
                    .filter(|taskbar| taskbar.HrInit().is_ok())
            }
        } else {
            None
        };
        'worker: loop {
            let update = {
                let Ok(mut pending) = slot.0.lock() else {
                    break 'worker;
                };
                while pending.is_none() {
                    match slot.1.wait(pending) {
                        Ok(next) => pending = next,
                        Err(_) => break 'worker,
                    }
                }
                pending.take()
            };
            if let Some(update) = update {
                if let Some(tray) = update.tray {
                    tray.update_tooltip(&update.tooltip);
                }
                if let (Some(taskbar), Some(raw)) = (&taskbar, find_main_window_hwnd()) {
                    let hwnd = HWND(raw as *mut _);
                    let native = match update.state {
                        TaskbarProgressState::NoProgress => TBPF_NOPROGRESS,
                        TaskbarProgressState::Normal => TBPF_NORMAL,
                        TaskbarProgressState::Paused => TBPF_PAUSED,
                        TaskbarProgressState::Error => TBPF_ERROR,
                    };
                    unsafe {
                        if taskbar.SetProgressState(hwnd, native).is_ok()
                            && update.state != TaskbarProgressState::NoProgress
                        {
                            let total = update.total.max(1);
                            let _ =
                                taskbar.SetProgressValue(hwnd, update.completed.min(total), total);
                        }
                    }
                }
            }
        }
        if com_initialized {
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }

    pub fn find_main_window_hwnd() -> Option<isize> {
        unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
            let mut pid = 0;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
            let title_len = unsafe { GetWindowTextLengthW(hwnd) };
            let mut title = vec![0u16; title_len.max(0) as usize + 1];
            unsafe {
                GetWindowTextW(hwnd, &mut title);
            }
            let title = String::from_utf16_lossy(&title);
            if pid == unsafe { GetCurrentProcessId() } && is_main_window_title(&title) {
                unsafe {
                    *(data.0 as *mut isize) = hwnd.0 as isize;
                }
                return BOOL(0);
            }
            BOOL(1)
        }
        let mut found = 0isize;
        unsafe {
            let _ = EnumWindows(Some(visit), LPARAM(&mut found as *mut _ as isize));
        }
        (found != 0).then_some(found)
    }

    pub fn hide_main_window() -> bool {
        let Some(raw) = find_main_window_hwnd() else {
            return false;
        };
        unsafe {
            let _ = ShowWindow(HWND(raw as *mut _), SW_HIDE);
        }
        true
    }

    pub fn toggle_main_window_visibility() -> bool {
        let Some(raw) = find_main_window_hwnd() else {
            return false;
        };
        let hwnd = HWND(raw as *mut _);
        let hidden_or_min = unsafe { !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() };
        if hidden_or_min {
            show_main_window()
        } else {
            hide_main_window()
        }
    }

    pub fn show_main_window() -> bool {
        let Some(raw) = find_main_window_hwnd() else {
            return false;
        };
        let hwnd = HWND(raw as *mut _);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
        true
    }

    pub fn update_taskbar_progress(state: TaskbarProgressState, completed: u64, total: u64) {
        submit_native_status(None, String::new(), state, completed, total);
    }

    fn load_tray_icon() -> HICON {
        unsafe {
            if let Ok(module) = GetModuleHandleW(None) {
                let hinst = windows::Win32::Foundation::HINSTANCE(module.0);
                if let Ok(handle) = LoadImageW(
                    hinst,
                    PCWSTR(std::ptr::without_provenance::<u16>(1)),
                    IMAGE_ICON,
                    16,
                    16,
                    LR_DEFAULTCOLOR,
                ) && !handle.0.is_null()
                {
                    return HICON(handle.0);
                }
            }
            if let Ok(exe) = std::env::current_exe()
                && let Some(dir) = exe.parent()
            {
                let ico_path = dir.join("assets").join("brand").join("aurex-icon.ico");
                if ico_path.is_file() {
                    let mut wide: Vec<u16> = ico_path
                        .to_string_lossy()
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    if let Ok(handle) = LoadImageW(
                        None,
                        PCWSTR(wide.as_mut_ptr()),
                        IMAGE_ICON,
                        16,
                        16,
                        LR_LOADFROMFILE,
                    ) && !handle.0.is_null()
                    {
                        return HICON(handle.0);
                    }
                }
            }
            LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
        }
    }

    fn make_data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: load_tray_icon(),
            ..Default::default()
        };
        let tip = super::format_tray_tooltip(0, 0.0);
        for (dst, src) in data.szTip.iter_mut().zip(tip.encode_utf16()) {
            *dst = src;
        }
        data
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let tc = TASKBAR_CREATED_MSG.load(std::sync::atomic::Ordering::Relaxed);
        if tc != 0 && msg == tc {
            let data = make_data(hwnd);
            let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
            return LRESULT(0);
        }
        if msg == WM_TRAY {
            let event = lparam.0 as u32;
            if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                if let Ok(tx) = COMMAND_TX.lock()
                    && let Some(tx) = tx.as_ref()
                {
                    let _ = tx.try_send(TrayCommand::ShowHide);
                }
            } else if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
                    return LRESULT(0);
                };
                {
                    unsafe {
                        let _ = AppendMenuW(menu, MF_STRING, ID_SHOW, w!("Show/Hide AUREX"));
                        let _ = AppendMenuW(menu, MF_STRING, ID_PAUSE, w!("Pause All"));
                        let _ = AppendMenuW(menu, MF_STRING, ID_RESUME, w!("Resume All"));
                        let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, w!("Exit AUREX"));
                        let mut point = POINT::default();
                        let _ = GetCursorPos(&mut point);
                        let _ = SetForegroundWindow(hwnd);
                        let selected =
                            TrackPopupMenu(menu, TPM_RETURNCMD, point.x, point.y, 0, hwnd, None);
                        let _ = DestroyMenu(menu);
                        let command = match selected.0 as usize {
                            ID_SHOW => Some(TrayCommand::ShowHide),
                            ID_PAUSE => Some(TrayCommand::PauseAll),
                            ID_RESUME => Some(TrayCommand::ResumeAll),
                            ID_EXIT => Some(TrayCommand::Exit),
                            _ => None,
                        };
                        if let (Some(command), Ok(tx)) = (command, COMMAND_TX.lock())
                            && let Some(tx) = tx.as_ref()
                        {
                            let _ = tx.try_send(command);
                        }
                    }
                }
            }
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    pub struct TrayHandle {
        tx: std_mpsc::Sender<TrayAction>,
        thread: Option<JoinHandle<()>>,
    }
    enum TrayAction {
        Tooltip(String),
        Notify(String, String, bool),
        Stop,
    }
    unsafe impl Send for TrayHandle {}
    unsafe impl Sync for TrayHandle {}

    impl TrayHandle {
        pub fn spawn() -> Option<(Self, mpsc::Receiver<TrayCommand>)> {
            let (action_tx, action_rx) = std_mpsc::channel();
            let (cmd_tx, cmd_rx) = mpsc::channel(16);
            let (ready_tx, ready_rx) = std_mpsc::sync_channel(1);
            let thread = thread::Builder::new()
                .name("aurex-tray".into())
                .spawn(move || unsafe {
                    let Ok(instance) = GetModuleHandleW(None) else {
                        let _ = ready_tx.send(false);
                        return;
                    };
                    let instance = windows::Win32::Foundation::HINSTANCE(instance.0);
                    let class = w!("AurexTrayWindow");
                    let wc = WNDCLASSW {
                        lpfnWndProc: Some(window_proc),
                        hInstance: instance,
                        lpszClassName: class,
                        ..Default::default()
                    };
                    let _ = RegisterClassW(&wc);
                    let Ok(hwnd) = CreateWindowExW(
                        WS_EX_TOOLWINDOW,
                        class,
                        w!("AUREX tray"),
                        WS_POPUP,
                        0,
                        0,
                        0,
                        0,
                        None,
                        None,
                        instance,
                        None,
                    ) else {
                        let _ = ready_tx.send(false);
                        return;
                    };
                    let tc_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
                    TASKBAR_CREATED_MSG.store(tc_msg, std::sync::atomic::Ordering::Relaxed);
                    let data = make_data(hwnd);
                    if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                        let _ = ready_tx.send(false);
                        let _ = DestroyWindow(hwnd);
                        return;
                    }
                    if let Ok(mut slot) = COMMAND_TX.lock() {
                        *slot = Some(cmd_tx);
                    }
                    let _ = ready_tx.send(true);
                    loop {
                        match action_rx.recv_timeout(std::time::Duration::from_millis(25)) {
                            Ok(TrayAction::Tooltip(tip)) => {
                                let mut d = NOTIFYICONDATAW {
                                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                                    hWnd: hwnd,
                                    uID: 1,
                                    uFlags: NIF_TIP,
                                    ..Default::default()
                                };
                                for (dst, src) in d.szTip.iter_mut().zip(tip.encode_utf16()) {
                                    *dst = src;
                                }
                                let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
                            }
                            Ok(TrayAction::Notify(title, body, error)) => {
                                let mut d = NOTIFYICONDATAW {
                                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                                    hWnd: hwnd,
                                    uID: 1,
                                    uFlags: NIF_INFO,
                                    dwInfoFlags: if error { NIIF_ERROR } else { NIIF_INFO },
                                    ..Default::default()
                                };
                                for (dst, src) in d.szInfoTitle.iter_mut().zip(title.encode_utf16())
                                {
                                    *dst = src;
                                }
                                for (dst, src) in d.szInfo.iter_mut().zip(body.encode_utf16()) {
                                    *dst = src;
                                }
                                let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
                            }
                            Ok(TrayAction::Stop)
                            | Err(std_mpsc::RecvTimeoutError::Disconnected) => break,
                            Err(std_mpsc::RecvTimeoutError::Timeout) => {}
                        }
                        let mut msg = MSG::default();
                        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                    let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                    if let Ok(mut slot) = COMMAND_TX.lock() {
                        *slot = None;
                    }
                    let _ = DestroyWindow(hwnd);
                })
                .ok()?;
            if !ready_rx.recv().ok()? {
                let _ = thread.join();
                return None;
            }
            Some((
                Self {
                    tx: action_tx,
                    thread: Some(thread),
                },
                cmd_rx,
            ))
        }
        pub fn update_tooltip(&self, tip: &str) {
            let _ = self.tx.send(TrayAction::Tooltip(tip.to_owned()));
        }
        pub fn notify(&self, title: &str, body: &str, is_error: bool) {
            let _ = self.tx.send(TrayAction::Notify(
                title.to_owned(),
                body.to_owned(),
                is_error,
            ));
        }
    }
    impl Drop for TrayHandle {
        fn drop(&mut self) {
            let _ = self.tx.send(TrayAction::Stop);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{TaskbarProgressState, TrayCommand};
    use tokio::sync::mpsc;
    pub struct TrayHandle;
    impl TrayHandle {
        pub fn spawn() -> Option<(Self, mpsc::Receiver<TrayCommand>)> {
            None
        }
        pub fn update_tooltip(&self, _: &str) {}
        pub fn notify(&self, _: &str, _: &str, _: bool) {}
    }
    pub fn find_main_window_hwnd() -> Option<isize> {
        None
    }
    pub fn hide_main_window() -> bool {
        false
    }
    pub fn toggle_main_window_visibility() -> bool {
        false
    }
    pub fn show_main_window() -> bool {
        false
    }
    pub fn update_taskbar_progress(_: TaskbarProgressState, _: u64, _: u64) {}
    pub fn submit_native_status(
        _: Option<std::sync::Arc<TrayHandle>>,
        _: String,
        _: TaskbarProgressState,
        _: u64,
        _: u64,
    ) {
    }
}

pub use platform::{
    TrayHandle, find_main_window_hwnd, hide_main_window, show_main_window, submit_native_status,
    toggle_main_window_visibility, update_taskbar_progress,
};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tooltip_idle_and_active() {
        assert_eq!(format_tray_tooltip(0, 0.0), "AUREX — Idle");
        assert_eq!(format_tray_tooltip(2, 4.25), "AUREX — 2 active · 4.2 MB/s");
    }
    #[test]
    fn tooltip_is_limited_to_notifyicon_utf16_capacity() {
        let tip = format_tray_tooltip(usize::MAX, f32::MAX);
        assert!(tip.encode_utf16().count() <= 127);
    }
    #[test]
    fn progress_states_are_defined() {
        assert_eq!(
            TaskbarProgressState::NoProgress,
            TaskbarProgressState::NoProgress
        );
        assert_eq!(TaskbarProgressState::Normal, TaskbarProgressState::Normal);
        assert_eq!(TaskbarProgressState::Paused, TaskbarProgressState::Paused);
        assert_eq!(TaskbarProgressState::Error, TaskbarProgressState::Error);
    }
    #[test]
    fn main_window_title_excludes_tray_helper() {
        assert!(is_main_window_title("AUREX — Beyond Downloading."));
        assert!(is_main_window_title("AUREX — Beyond Downloading.\0"));
        assert!(!is_main_window_title("AUREX tray"));
        assert!(!is_main_window_title(""));
    }
}
