use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
        Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY},
    },
    System::Threading::GetCurrentProcessId,
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        WindowsAndMessaging::*,
    },
};

static FOREGROUND_HOOK: AtomicUsize = AtomicUsize::new(0);
static RESIZE_HOOK: AtomicUsize = AtomicUsize::new(0);
static TRACKED: Mutex<Option<(usize, RECT)>> = Mutex::new(None);

fn shell_overlay_class(class: &str) -> bool {
    matches!(
        class,
        "XamlExplorerHostIslandWindow"
            | "MultitaskingViewFrame"
            | "ForegroundStaging"
            | "Windows.UI.Core.CoreWindow"
            | "TaskSwitcherWnd"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Progman"
            | "WorkerW"
    )
}
unsafe fn excluded(hwnd: HWND) -> bool {
    let mut process = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut process));
    if process == GetCurrentProcessId() {
        return true;
    }
    let mut class = [0u16; 128];
    let length = GetClassNameW(hwnd, &mut class);
    shell_overlay_class(&String::from_utf16_lossy(&class[..length.max(0) as usize]))
}

fn covers(window: RECT, area: RECT) -> bool {
    const TOLERANCE: i32 = 2;
    area.right > area.left
        && area.bottom > area.top
        && window.left <= area.left + TOLERANCE
        && window.top <= area.top + TOLERANCE
        && window.right >= area.right - TOLERANCE
        && window.bottom >= area.bottom - TOLERANCE
}

fn occupies_screen(window: RECT, monitor: RECT, work: RECT, borderless: bool) -> bool {
    covers(window, monitor) || (borderless && covers(window, work))
}

pub fn foreground_covers_bar() -> bool {
    unsafe {
        let foreground = GetForegroundWindow();

        if foreground.0.is_null() || excluded(foreground) {
            *TRACKED.lock().unwrap() = None;
            return false;
        }
        let hwnd = GetAncestor(foreground, GA_ROOTOWNER);
        if hwnd.0.is_null() || excluded(hwnd) {
            *TRACKED.lock().unwrap() = None;
            return false;
        }
        if hwnd == GetDesktopWindow()
            || hwnd == GetShellWindow()
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
        {
            *TRACKED.lock().unwrap() = None;
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut _ as _,
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return false;
        }

        let mut window = RECT::default();
        if GetWindowRect(hwnd, &mut window).is_err() {
            return false;
        }
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut window as *mut _ as _,
            std::mem::size_of::<RECT>() as u32,
        );
        let monitor = MonitorFromPoint(
            windows::Win32::Foundation::POINT { x: 0, y: 0 },
            MONITOR_DEFAULTTOPRIMARY,
        );
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let borderless = style & (WS_CAPTION | WS_THICKFRAME).0 == 0;
        let mut tracked = TRACKED.lock().unwrap();
        let work = tracked
            .as_ref()
            .filter(|(previous, _)| *previous == hwnd.0 as usize)
            .map(|(_, work)| *work)
            .unwrap_or(info.rcWork);
        let fullscreen = occupies_screen(window, info.rcMonitor, work, borderless)
            || occupies_screen(window, info.rcMonitor, info.rcWork, borderless);
        *tracked = fullscreen.then_some((hwnd.0 as usize, work));
        fullscreen
    }
}

unsafe extern "system" fn on_window_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND
        || (event == EVENT_OBJECT_LOCATIONCHANGE
            && object == OBJID_WINDOW.0
            && hwnd == GetForegroundWindow())
    {
        if let Err(error) = crate::native::refresh_visibility() {
            eprintln!("Fullscreen visibility: {error}");
        }
    }
}

pub fn install() {
    unsafe {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_window_event),
            0,
            0,
            flags,
        );
        FOREGROUND_HOOK.store(hook.0 as usize, Ordering::SeqCst);
        let hook = SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            None,
            Some(on_window_event),
            0,
            0,
            flags,
        );
        RESIZE_HOOK.store(hook.0 as usize, Ordering::SeqCst);
    }
}

pub fn cleanup() {
    for slot in [&FOREGROUND_HOOK, &RESIZE_HOOK] {
        let hook = slot.swap(0, Ordering::SeqCst);
        if hook != 0 {
            unsafe {
                let _ = UnhookWinEvent(HWINEVENTHOOK(hook as *mut _));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_overlays_are_never_games() {
        for class in [
            "XamlExplorerHostIslandWindow",
            "MultitaskingViewFrame",
            "ForegroundStaging",
            "Windows.UI.Core.CoreWindow",
            "TaskSwitcherWnd",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "Progman",
            "WorkerW",
        ] {
            assert!(shell_overlay_class(class), "{class}");
        }
        assert!(!shell_overlay_class("UnityWndClass"));
        assert!(!shell_overlay_class("UnrealWindow"));
    }
    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    #[test]
    fn fullscreen_and_borderless_cover_primary_monitor() {
        let monitor = rect(0, 0, 1920, 1080);
        let work = rect(0, 36, 1920, 1032);
        assert!(occupies_screen(monitor, monitor, work, false));
        assert!(occupies_screen(monitor, monitor, work, true));
        assert!(occupies_screen(work, monitor, work, true));
        assert!(
            !occupies_screen(work, monitor, work, false),
            "ordinary maximized window stays visible"
        );
        assert!(!occupies_screen(
            rect(100, 100, 1200, 800),
            monitor,
            work,
            true
        ));
        assert!(
            !occupies_screen(rect(1920, 0, 3840, 1080), monitor, work, true),
            "other monitor does not hide primary bar"
        );
    }
    #[test]
    fn releasing_appbar_does_not_unhide_borderless_game() {
        let monitor = rect(0, 0, 1920, 1080);
        let original_work = rect(0, 36, 1920, 1032);
        let released_work = rect(0, 0, 1920, 1032);
        assert!(!occupies_screen(
            original_work,
            monitor,
            released_work,
            true
        ));
        assert!(
            occupies_screen(original_work, monitor, original_work, true),
            "keep original work area while hidden"
        );
        assert!(
            !occupies_screen(rect(100, 100, 1200, 800), monitor, original_work, true),
            "resizing out of fullscreen restores bar"
        );
    }
}
