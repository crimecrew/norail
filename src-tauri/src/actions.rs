use std::os::windows::process::CommandExt;
use std::path::Path;
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_NOT_ALL_ASSIGNED, HANDLE, LUID},
        Security::{
            AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES,
            SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
            TOKEN_QUERY,
        },
        System::{
            Power::SetSuspendState,
            Shutdown::LockWorkStation,
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
};

struct SleepPrivilege {
    token: HANDLE,
    previous: TOKEN_PRIVILEGES,
}
impl SleepPrivilege {
    fn enable() -> windows::core::Result<Self> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
                &mut token,
            )?;
            let mut privilege = Self {
                token,
                previous: TOKEN_PRIVILEGES::default(),
            };
            let mut luid = LUID::default();
            LookupPrivilegeValueW(PCWSTR::null(), SE_SHUTDOWN_NAME, &mut luid)?;
            let requested = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            let mut bytes = 0;
            AdjustTokenPrivileges(
                token,
                false,
                Some(&requested),
                std::mem::size_of::<TOKEN_PRIVILEGES>() as u32,
                Some(&mut privilege.previous),
                Some(&mut bytes),
            )?;
            if GetLastError() == ERROR_NOT_ALL_ASSIGNED {
                return Err(windows::core::Error::from_win32());
            }
            Ok(privilege)
        }
    }
}
impl Drop for SleepPrivilege {
    fn drop(&mut self) {
        unsafe {
            let _ = AdjustTokenPrivileges(self.token, false, Some(&self.previous), 0, None, None);
            let _ = CloseHandle(self.token);
        }
    }
}

pub fn open(target: &str) -> Result<(), String> {
    let path: Vec<u16> = target.encode_utf16().chain(Some(0)).collect();
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        Err(format!(
            "Windows не открыл {target}: код {}",
            result.0 as isize
        ))
    } else {
        Ok(())
    }
}
pub fn open_config(path: &Path) -> Result<(), String> {
    open(&path.to_string_lossy())
}
pub fn requires_confirmation(action: &str) -> bool {
    matches!(action, "restart" | "shutdown" | "signout")
}
fn shutdown_args(action: &str) -> Option<&'static [&'static str]> {
    match action {
        "restart" => Some(&["/r", "/t", "0"]),
        "shutdown" => Some(&["/s", "/t", "0"]),
        "signout" => Some(&["/l"]),
        _ => None,
    }
}
pub fn execute(action: &str, confirmed: bool, config: &Path) -> Result<(), String> {
    if requires_confirmation(action) && !confirmed {
        return Err("Требуется подтверждение в меню".into());
    }
    if let Some(args) = shutdown_args(action) {
        let result = std::process::Command::new("shutdown.exe")
            .args(args)
            .creation_flags(0x08000000)
            .output()
            .map_err(|e| e.to_string())?;
        return if result.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&result.stderr).trim().to_string())
        };
    }
    match action {
        "settings" => open("ms-settings:"),
        "store" => open("ms-windows-store:"),
        "details" => open("ms-settings:about"),
        "taskmgr" => std::process::Command::new("taskmgr.exe")
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string()),
        "workshop" => open_config(config),
        "lock" => unsafe { LockWorkStation().map_err(|e| e.to_string()) },
        "sleep" => {
            let _privilege = SleepPrivilege::enable().map_err(|e| e.to_string())?;
            if unsafe { SetSuspendState(false, false, false) } {
                Ok(())
            } else {
                Err(windows::core::Error::from_win32().to_string())
            }
        }
        _ => Err("Неизвестная системная команда".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn power_commands_require_confirmation() {
        for action in ["restart", "shutdown", "signout"] {
            assert!(execute(action, false, Path::new("config.json")).is_err());
        }
        assert_eq!(shutdown_args("restart"), Some(["/r", "/t", "0"].as_slice()));
        assert!(execute("invalid", true, Path::new("config.json")).is_err());
    }
}
