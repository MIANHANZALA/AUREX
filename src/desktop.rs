use crate::models::scheduler::CompletionAction;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::{fs, io};
use thiserror::Error;

#[derive(Debug)]
pub struct SingleInstanceGuard {
    path: std::path::PathBuf,
}
impl SingleInstanceGuard {
    pub fn try_acquire(lock_path: &Path) -> Result<Option<Self>, io::Error> {
        if let Some(parent) = lock_path.parent() {
            fs::create_dir_all(parent)?;
        }
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(lock_path)
        {
            Ok(mut file) => {
                use std::io::Write;
                writeln!(file, "{}", std::process::id())?;
                Ok(Some(Self {
                    path: lock_path.to_path_buf(),
                }))
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if stale_lock(lock_path)? {
                    fs::remove_file(lock_path)?;
                    Self::try_acquire(lock_path)
                } else {
                    Ok(None)
                }
            }
            Err(e) => Err(e),
        }
    }
}
fn stale_lock(path: &Path) -> Result<bool, io::Error> {
    let contents = fs::read_to_string(path)?;
    let pid = match contents.trim().parse::<u32>() {
        Ok(pid) => pid,
        Err(_) => return Ok(true),
    };
    if pid == std::process::id() {
        return Ok(false);
    }
    Ok(!process_is_alive(pid))
}

#[cfg(windows)]
fn process_is_alive(pid: u32) -> bool {
    let filter = format!("PID eq {pid}");
    let Ok(output) = std::process::Command::new("tasklist")
        .args(["/NH", "/FO", "CSV", "/FI", &filter])
        .creation_flags(0x0800_0000)
        .output()
    else {
        return true;
    };
    if !output.status.success() {
        return true;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout.contains(&format!("\"{pid}\""))
}

#[cfg(not(windows))]
fn process_is_alive(_pid: u32) -> bool {
    false
}
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[derive(Debug, Error)]
pub enum DesktopError {
    #[error("startup registry command failed: {0}")]
    Registry(String),
    #[error("startup path contains invalid text")]
    InvalidPath,
    #[error("completion action was not confirmed")]
    NotConfirmed,
    #[error("power action failed: {0}")]
    Power(String),
}
pub fn startup_registry_key() -> &'static str {
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run"
}
pub fn set_launch_on_startup(
    app_name: &str,
    exe_path: &Path,
    enabled: bool,
) -> Result<(), DesktopError> {
    #[cfg(windows)]
    {
        let mut command = std::process::Command::new("reg.exe");
        command.creation_flags(0x0800_0000);
        if enabled {
            command
                .args([
                    "add",
                    startup_registry_key(),
                    "/v",
                    app_name,
                    "/t",
                    "REG_SZ",
                    "/d",
                ])
                .arg(exe_path)
                .arg("/f");
        } else {
            command.args(["delete", startup_registry_key(), "/v", app_name, "/f"]);
        }
        let out = command
            .output()
            .map_err(|e| DesktopError::Registry(e.to_string()))?;
        if !out.status.success() {
            return Err(DesktopError::Registry(
                String::from_utf8_lossy(&out.stderr).into_owned(),
            ));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app_name, exe_path, enabled);
    }
    Ok(())
}
pub fn is_launch_on_startup_enabled(app_name: &str) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("reg.exe")
            .args(["query", startup_registry_key(), "/v", app_name])
            .creation_flags(0x0800_0000)
            .output()
            .is_ok_and(|o| o.status.success())
    }
    #[cfg(not(windows))]
    {
        let _ = app_name;
        false
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionActionPlan {
    pub action: CompletionAction,
    pub requires_confirmation: bool,
    pub program: Option<String>,
    pub args: Vec<String>,
    pub description: String,
}
pub fn plan_completion_action(action: CompletionAction) -> CompletionActionPlan {
    let (program, args, description, confirm) = match action {
        CompletionAction::NotifyOnly => {
            (None, vec![], "Show a completion notification".into(), false)
        }
        CompletionAction::SleepSystem => (
            None,
            vec![],
            "Put the system to sleep using the native Windows Power API".into(),
            true,
        ),
        CompletionAction::ExitAurex => (
            Some("AUREX".into()),
            vec!["--exit".into()],
            "Exit AUREX".into(),
            true,
        ),
        CompletionAction::ShutDown => (
            None,
            vec![],
            "Shut down Windows using the native Windows Shutdown API".into(),
            true,
        ),
    };
    CompletionActionPlan {
        action,
        requires_confirmation: confirm,
        program,
        args,
        description,
    }
}

pub fn execute_completion_action(
    action: CompletionAction,
    confirmed: bool,
    dry_run: bool,
) -> Result<String, DesktopError> {
    if !confirmed {
        return Err(DesktopError::NotConfirmed);
    }
    if dry_run || cfg!(test) || std::env::var_os("AUREX_DRY_RUN_POWER").is_some() {
        return Ok(format!("dry-run: {action:?}"));
    }
    match action {
        CompletionAction::ExitAurex => Ok("exit-requested".into()),
        CompletionAction::NotifyOnly => Ok("notify-only".into()),
        CompletionAction::SleepSystem => {
            #[cfg(windows)]
            {
                if !unsafe { windows::Win32::System::Power::SetSuspendState(false, false, false) }
                    .as_bool()
                {
                    return Err(DesktopError::Power(
                        "SetSuspendState returned failure".into(),
                    ));
                }
                Ok("sleep-requested".into())
            }
            #[cfg(not(windows))]
            {
                Err(DesktopError::Power(
                    "sleep is only supported on Windows".into(),
                ))
            }
        }
        CompletionAction::ShutDown => {
            #[cfg(windows)]
            {
                use windows::Win32::Foundation::GetLastError;
                use windows::Win32::Security::{
                    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW,
                    SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
                };
                use windows::Win32::System::Shutdown::{
                    EWX_POWEROFF, EWX_SHUTDOWN, ExitWindowsEx, SHTDN_REASON_MAJOR_APPLICATION,
                    SHTDN_REASON_MINOR_OTHER,
                };
                use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
                use windows::core::w;
                let mut token = windows::Win32::Foundation::HANDLE::default();
                unsafe {
                    OpenProcessToken(
                        GetCurrentProcess(),
                        TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
                        &mut token,
                    )
                }
                .map_err(|e| DesktopError::Power(e.to_string()))?;
                let mut luid = windows::Win32::Foundation::LUID::default();
                unsafe { LookupPrivilegeValueW(None, w!("SeShutdownPrivilege"), &mut luid) }
                    .map_err(|e| DesktopError::Power(e.to_string()))?;
                let privileges = TOKEN_PRIVILEGES {
                    PrivilegeCount: 1,
                    Privileges: [LUID_AND_ATTRIBUTES {
                        Luid: luid,
                        Attributes: SE_PRIVILEGE_ENABLED,
                    }],
                };
                unsafe { AdjustTokenPrivileges(token, false, Some(&privileges), 0, None, None) }
                    .map_err(|e| DesktopError::Power(e.to_string()))?;
                let last_error = unsafe { GetLastError() };
                if last_error != windows::Win32::Foundation::WIN32_ERROR(0) {
                    return Err(DesktopError::Power(format!(
                        "could not enable shutdown privilege: {last_error:?}"
                    )));
                }
                unsafe {
                    ExitWindowsEx(
                        EWX_SHUTDOWN | EWX_POWEROFF,
                        SHTDN_REASON_MAJOR_APPLICATION | SHTDN_REASON_MINOR_OTHER,
                    )
                }
                .map_err(|e| DesktopError::Power(e.to_string()))?;
                Ok("shutdown-requested".into())
            }
            #[cfg(not(windows))]
            {
                Err(DesktopError::Power(
                    "shutdown is only supported on Windows".into(),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn instance_lock_releases_on_drop() {
        let path = std::env::temp_dir().join(format!("aurex-lock-{}", std::process::id()));
        let first = SingleInstanceGuard::try_acquire(&path).unwrap().unwrap();
        assert!(SingleInstanceGuard::try_acquire(&path).unwrap().is_none());
        drop(first);
        assert!(SingleInstanceGuard::try_acquire(&path).unwrap().is_some());
        let _ = fs::remove_file(path);
    }
    #[test]
    fn completion_actions_are_planned_and_guarded() {
        for action in CompletionAction::ALL {
            let plan = plan_completion_action(action);
            assert_eq!(plan.action, action);
            assert_eq!(
                plan.requires_confirmation,
                !matches!(action, CompletionAction::NotifyOnly)
            );
            if matches!(
                action,
                CompletionAction::SleepSystem | CompletionAction::ShutDown
            ) {
                assert!(plan.program.is_none());
                assert!(plan.args.is_empty());
                assert!(plan.description.contains("native Windows"));
            }
        }
    }
    #[test]
    fn completion_action_confirmation_and_dry_run() {
        assert!(matches!(
            execute_completion_action(CompletionAction::SleepSystem, false, true),
            Err(DesktopError::NotConfirmed)
        ));
        for action in CompletionAction::ALL {
            assert!(
                execute_completion_action(action, true, true)
                    .unwrap()
                    .starts_with("dry-run: ")
            );
        }
    }
}
