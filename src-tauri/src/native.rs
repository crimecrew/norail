use crate::config::Config;
use std::sync::{
    atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering},
    OnceLock,
};
use tauri::{Emitter, Manager, PhysicalPosition, PhysicalSize};
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY,
                DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
            },
            Gdi::{
                CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromPoint, SetWindowRgn,
                MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
            },
        },
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
static BAR: AtomicUsize = AtomicUsize::new(0);
static CONTROLS: AtomicUsize = AtomicUsize::new(0);
static MENU: AtomicUsize = AtomicUsize::new(0);
static ABOUT: AtomicUsize = AtomicUsize::new(0);
static BAR_VISIBLE: AtomicBool = AtomicBool::new(false);
static CONTROLS_VISIBLE: AtomicBool = AtomicBool::new(false);
static MENU_VISIBLE: AtomicBool = AtomicBool::new(false);
static ABOUT_VISIBLE: AtomicBool = AtomicBool::new(false);
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
static REGISTERED: AtomicBool = AtomicBool::new(false);
static RESERVE_REQUESTED: AtomicBool = AtomicBool::new(true);
static FULLSCREEN_HIDDEN: AtomicBool = AtomicBool::new(false);
static REFRESHING: AtomicBool = AtomicBool::new(false);
static POSITIONING: AtomicBool = AtomicBool::new(false);
static HEIGHT: AtomicI32 = AtomicI32::new(36);
static CORNER_DIAMETER: AtomicI32 = AtomicI32::new(32);
static CALLBACK: AtomicUsize = AtomicUsize::new(0);
static MOUSE_HOOK: AtomicUsize = AtomicUsize::new(0);
fn visible_state(role: usize) -> &'static AtomicBool {
    match role {
        1 => &BAR_VISIBLE,
        2 => &MENU_VISIBLE,
        3 => &ABOUT_VISIBLE,
        _ => &CONTROLS_VISIBLE,
    }
}
unsafe fn round_window(hwnd: HWND) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_ok() {
        let radius = CORNER_DIAMETER.load(Ordering::SeqCst);
        let region = CreateRoundRectRgn(0, 0, rc.right + 1, rc.bottom + 1, radius, radius);
        if !region.0.is_null() && SetWindowRgn(hwnd, Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
        }
    }
}
unsafe extern "system" fn outside_click(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0
        && MENU_VISIBLE.load(Ordering::SeqCst)
        && matches!(
            wp.0 as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        )
    {
        let point = (*(lp.0 as *const MSLLHOOKSTRUCT)).pt;
        let inside = [MENU.load(Ordering::SeqCst), BAR.load(Ordering::SeqCst)]
            .iter()
            .any(|raw| {
                let mut rc = RECT::default();
                GetWindowRect(HWND(*raw as *mut _), &mut rc).is_ok()
                    && point.x >= rc.left
                    && point.x < rc.right
                    && point.y >= rc.top
                    && point.y < rc.bottom
            });
        if !inside {
            hide_menu();
        }
    }
    CallNextHookEx(None, code, wp, lp)
}
type SubclassProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT;
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(
        hwnd: HWND,
        proc: Option<SubclassProc>,
        id: usize,
        data: usize,
    ) -> windows::core::BOOL;
    fn RemoveWindowSubclass(
        hwnd: HWND,
        proc: Option<SubclassProc>,
        id: usize,
    ) -> windows::core::BOOL;
    fn DefSubclassProc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT;
}
pub fn primary_rect() -> RECT {
    unsafe {
        let monitor = MonitorFromPoint(
            windows::Win32::Foundation::POINT { x: 0, y: 0 },
            MONITOR_DEFAULTTOPRIMARY,
        );
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        info.rcMonitor
    }
}
fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uEdge: ABE_TOP,
        ..Default::default()
    }
}
unsafe fn position(reserve: bool) {
    if hidden_for_fullscreen() || POSITIONING.swap(true, Ordering::SeqCst) {
        return;
    }
    let hwnd = HWND(BAR.load(Ordering::SeqCst) as *mut _);
    let mut d = data(hwnd);
    let mut rc = primary_rect();
    rc.bottom = rc.top + HEIGHT.load(Ordering::SeqCst);
    if reserve {
        d.rc = rc;
        SHAppBarMessage(ABM_QUERYPOS, &mut d);

        d.rc.bottom = d.rc.top + HEIGHT.load(Ordering::SeqCst);
        SHAppBarMessage(ABM_SETPOS, &mut d);
        rc = d.rc;
    }
    let _ = SetWindowPos(
        hwnd,
        Some(HWND_TOPMOST),
        rc.left,
        rc.top,
        rc.right - rc.left,
        rc.bottom - rc.top,
        SWP_NOACTIVATE,
    );
    POSITIONING.store(false, Ordering::SeqCst);
}
unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    is_bar: usize,
) -> LRESULT {
    if msg == WM_STYLECHANGING {
        let result = DefSubclassProc(hwnd, msg, wp, lp);
        let style = &mut *(lp.0 as *mut STYLESTRUCT);
        if wp.0 as i32 == GWL_EXSTYLE.0 {
            style.styleNew &= !(WS_EX_APPWINDOW | WS_EX_WINDOWEDGE).0;
            style.styleNew |= WS_EX_TOOLWINDOW.0;
            if is_bar == 1 {
                style.styleNew |= WS_EX_NOACTIVATE.0;
            }
        } else if wp.0 as i32 == GWL_STYLE.0 {
            style.styleNew &=
                !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX).0;
            style.styleNew |= WS_POPUP.0;

            let visible = visible_state(is_bar);
            if visible.load(Ordering::SeqCst) {
                style.styleNew |= WS_VISIBLE.0;
            } else {
                style.styleNew &= !WS_VISIBLE.0;
            }
        }
        return result;
    }
    if matches!(is_bar, 2 | 3) && msg == WM_SIZE {
        round_window(hwnd);
    }
    if is_bar != 1 {
        return DefSubclassProc(hwnd, msg, wp, lp);
    }
    if msg == CALLBACK.load(Ordering::SeqCst) as u32 && wp.0 == ABN_POSCHANGED as usize {
        position(REGISTERED.load(Ordering::SeqCst));
    }
    if msg == CALLBACK.load(Ordering::SeqCst) as u32 && wp.0 == ABN_FULLSCREENAPP as usize {
        let _ = refresh_visibility();
    }
    if msg == WM_WINDOWPOSCHANGED && REGISTERED.load(Ordering::SeqCst) {
        let mut d = data(hwnd);
        SHAppBarMessage(ABM_WINDOWPOSCHANGED, &mut d);
    }
    if msg == WM_DISPLAYCHANGE || msg == WM_DPICHANGED {
        position(REGISTERED.load(Ordering::SeqCst));
    }
    if msg == WM_DESTROY {
        cleanup();
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}
pub fn init(app: &tauri::AppHandle) -> Result<(), String> {
    let _ = APP.set(app.clone());
    unsafe {
        for (label, role) in [("bar", 1), ("controls", 0), ("menu", 2), ("about", 3)] {
            let window = app.get_webview_window(label).ok_or("Окно не найдено")?;
            let raw = window.hwnd().map_err(|e| e.to_string())?;
            let hwnd = HWND(raw.0);
            SetWindowSubclass(hwnd, Some(subclass), 1, role)
                .ok()
                .map_err(|e| e.to_string())?;
            let mut style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            style &= !(WS_EX_APPWINDOW.0 as isize);
            style |= WS_EX_TOOLWINDOW.0 as isize;
            if label == "bar" {
                style |= WS_EX_NOACTIVATE.0 as isize;
                BAR.store(hwnd.0 as usize, Ordering::SeqCst);
            }
            match role {
                0 => CONTROLS.store(hwnd.0 as usize, Ordering::SeqCst),
                2 => MENU.store(hwnd.0 as usize, Ordering::SeqCst),
                3 => ABOUT.store(hwnd.0 as usize, Ordering::SeqCst),
                _ => {}
            }
            let _ = ShowWindow(hwnd, SW_HIDE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
            let frame = WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) & !(frame.0 as isize);
            SetWindowLongPtrW(hwnd, GWL_STYLE, style | WS_POPUP.0 as isize);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &DWMWCP_DONOTROUND as *const _ as _,
                4,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY,
                &DWMNCRP_DISABLED as *const _ as _,
                4,
            );
        }
        CALLBACK.store(
            RegisterWindowMessageW(w!("NORAIL.AppBar.Notify")) as usize,
            Ordering::SeqCst,
        );
        crate::fullscreen::install();
        if let Ok(hook) = SetWindowsHookExW(WH_MOUSE_LL, Some(outside_click), None, 0) {
            MOUSE_HOOK.store(hook.0 as usize, Ordering::SeqCst);
        }
        Ok(())
    }
}
pub fn apply(app: &tauri::AppHandle, config: &Config) -> Result<(), String> {
    unsafe {
        let window = app.get_webview_window("bar").ok_or("bar missing")?;
        let scale = window
            .primary_monitor()
            .map_err(|e| e.to_string())?
            .map(|m| m.scale_factor())
            .unwrap_or(1.0);
        HEIGHT.store(
            (config.height as f64 * scale).round() as i32,
            Ordering::SeqCst,
        );
        CORNER_DIAMETER.store((32.0 * scale).round() as i32, Ordering::SeqCst);
        RESERVE_REQUESTED.store(config.reserve_app_bar, Ordering::SeqCst);
        refresh_visibility()?;
        position(REGISTERED.load(Ordering::SeqCst));
        place_popup(app, config)?;
        place_menu(app)?;
        for slot in [&MENU, &ABOUT] {
            round_window(HWND(slot.load(Ordering::SeqCst) as *mut _));
        }
        Ok(())
    }
}
pub fn hidden_for_fullscreen() -> bool {
    FULLSCREEN_HIDDEN.load(Ordering::SeqCst)
}
fn set_visibility(handle: &AtomicUsize, state: &AtomicBool, visible: bool) -> Result<(), String> {
    let hwnd = HWND(handle.load(Ordering::SeqCst) as *mut _);
    if hwnd.0.is_null() {
        return Err("Нативное окно не инициализировано".into());
    }

    state.store(visible, Ordering::SeqCst);
    unsafe {
        let _ = ShowWindow(hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
        if visible {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
pub fn hide_controls() {
    let _ = set_visibility(&CONTROLS, &CONTROLS_VISIBLE, false);
}
pub fn toggle_controls(app: &tauri::AppHandle) -> Result<(), String> {
    if CONTROLS_VISIBLE.load(Ordering::SeqCst) {
        hide_controls();
        return Ok(());
    }
    refresh_visibility()?;
    if hidden_for_fullscreen() || !BAR_VISIBLE.load(Ordering::SeqCst) {
        return Ok(());
    }
    hide_menu();
    let config = app.state::<crate::State>().config.lock().unwrap().clone();
    place_popup(app, &config)?;
    set_visibility(&CONTROLS, &CONTROLS_VISIBLE, true)?;

    unsafe {
        let _ = SetForegroundWindow(HWND(CONTROLS.load(Ordering::SeqCst) as *mut _));
    }
    Ok(())
}
pub fn hide_menu() {
    let was_visible = MENU_VISIBLE.load(Ordering::SeqCst);
    let _ = set_visibility(&MENU, &MENU_VISIBLE, false);
    if was_visible {
        if let Some(app) = APP.get() {
            let _ = app.emit_to("menu", "menu-closed", ());
        }
    }
}
pub fn hide_about() {
    let _ = set_visibility(&ABOUT, &ABOUT_VISIBLE, false);
}
pub fn toggle_menu(app: &tauri::AppHandle) -> Result<(), String> {
    if MENU_VISIBLE.load(Ordering::SeqCst) {
        hide_menu();
        return Ok(());
    }
    refresh_visibility()?;
    if hidden_for_fullscreen() {
        return Ok(());
    }
    hide_controls();
    place_menu(app)?;
    let _ = app.emit_to("menu", "menu-opened", ());
    set_visibility(&MENU, &MENU_VISIBLE, true)?;
    unsafe {
        let _ = SetForegroundWindow(HWND(MENU.load(Ordering::SeqCst) as *mut _));
    }
    Ok(())
}
pub fn show_about(app: &tauri::AppHandle) -> Result<(), String> {
    hide_menu();
    hide_controls();
    refresh_visibility()?;
    if hidden_for_fullscreen() {
        return Ok(());
    }
    let window = app.get_webview_window("about").ok_or("about missing")?;
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let rect = primary_rect();
    let width = (520.0 * scale).round() as i32;
    let height = (624.0 * scale).round() as i32;
    window
        .set_size(PhysicalSize::new(width as u32, height as u32))
        .map_err(|e| e.to_string())?;
    window
        .set_position(PhysicalPosition::new(
            rect.left + (rect.right - rect.left - width) / 2,
            rect.top + (rect.bottom - rect.top - height) / 2,
        ))
        .map_err(|e| e.to_string())?;
    unsafe {
        round_window(HWND(ABOUT.load(Ordering::SeqCst) as *mut _));
    }
    set_visibility(&ABOUT, &ABOUT_VISIBLE, true)?;
    unsafe {
        let _ = SetForegroundWindow(HWND(ABOUT.load(Ordering::SeqCst) as *mut _));
    }
    Ok(())
}
fn place_menu(app: &tauri::AppHandle) -> Result<(), String> {
    let window = app.get_webview_window("menu").ok_or("menu missing")?;
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let mut rc = RECT::default();
    unsafe {
        GetWindowRect(HWND(BAR.load(Ordering::SeqCst) as *mut _), &mut rc)
            .map_err(|e| e.to_string())?;
    }
    window
        .set_size(PhysicalSize::new(
            (288.0 * scale).round() as u32,
            (480.0 * scale).round() as u32,
        ))
        .map_err(|e| e.to_string())?;
    window
        .set_position(PhysicalPosition::new(rc.left, rc.bottom))
        .map_err(|e| e.to_string())?;
    unsafe {
        round_window(HWND(MENU.load(Ordering::SeqCst) as *mut _));
    }
    Ok(())
}
fn sync_appbar(reserve: bool) -> Result<bool, String> {
    unsafe {
        let hwnd = HWND(BAR.load(Ordering::SeqCst) as *mut _);
        let mut d = data(hwnd);
        if reserve && !REGISTERED.load(Ordering::SeqCst) {
            d.uCallbackMessage = CALLBACK.load(Ordering::SeqCst) as u32;
            if SHAppBarMessage(ABM_NEW, &mut d) == 0 {
                return Err("Не удалось зарегистрировать AppBar".into());
            }
            REGISTERED.store(true, Ordering::SeqCst);
            return Ok(true);
        }
        if !reserve && REGISTERED.swap(false, Ordering::SeqCst) {
            SHAppBarMessage(ABM_REMOVE, &mut d);
            return Ok(true);
        }
        Ok(false)
    }
}
pub fn refresh_visibility() -> Result<(), String> {
    let Some(app) = APP.get() else {
        return Ok(());
    };
    if REFRESHING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            REFRESHING.store(false, Ordering::SeqCst);
        }
    }
    let _guard = Guard;
    let hidden = crate::fullscreen::foreground_covers_bar();
    let changed = FULLSCREEN_HIDDEN.swap(hidden, Ordering::SeqCst) != hidden;
    if hidden
        && (changed
            || BAR_VISIBLE.load(Ordering::SeqCst)
            || CONTROLS_VISIBLE.load(Ordering::SeqCst)
            || MENU_VISIBLE.load(Ordering::SeqCst)
            || ABOUT_VISIBLE.load(Ordering::SeqCst))
    {
        hide_controls();
        hide_menu();
        hide_about();
        set_visibility(&BAR, &BAR_VISIBLE, false)?;
    }
    let reservation_changed = sync_appbar(RESERVE_REQUESTED.load(Ordering::SeqCst) && !hidden)?;
    if !hidden && (changed || reservation_changed || !BAR_VISIBLE.load(Ordering::SeqCst)) {
        unsafe {
            position(REGISTERED.load(Ordering::SeqCst));
        }
        set_visibility(&BAR, &BAR_VISIBLE, true)?;
        let config = app.state::<crate::State>().config.lock().unwrap().clone();
        place_popup(app, &config)?;
        place_menu(app)?;
    }
    Ok(())
}
pub fn place_popup(app: &tauri::AppHandle, config: &Config) -> Result<(), String> {
    let window = app
        .get_webview_window("controls")
        .ok_or("controls missing")?;
    let scale = window
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .map(|m| m.scale_factor())
        .unwrap_or(1.0);
    let rect = primary_rect();
    let mut bar_rect = RECT::default();
    unsafe {
        let _ = GetWindowRect(HWND(BAR.load(Ordering::SeqCst) as *mut _), &mut bar_rect);
    }
    let width = (352.0 * scale).round() as u32;
    let height = (480.0 * scale).round() as u32;
    window
        .set_size(PhysicalSize::new(
            width.min((rect.right - rect.left) as u32),
            height.min((rect.bottom - rect.top) as u32),
        ))
        .map_err(|e| e.to_string())?;
    window
        .set_position(PhysicalPosition::new(
            (bar_rect.right - width as i32).max(rect.left),
            bar_rect.bottom,
        ))
        .map_err(|e| e.to_string())?;
    let _ = config;
    Ok(())
}
pub fn cleanup() {
    crate::fullscreen::cleanup();
    unsafe {
        let hook = MOUSE_HOOK.swap(0, Ordering::SeqCst);
        if hook != 0 {
            let _ = UnhookWindowsHookEx(HHOOK(hook as *mut _));
        }
        let hwnd = HWND(BAR.load(Ordering::SeqCst) as *mut _);
        if REGISTERED.swap(false, Ordering::SeqCst) {
            let mut d = data(hwnd);
            SHAppBarMessage(ABM_REMOVE, &mut d);
        }
        if !hwnd.0.is_null() {
            let _ = RemoveWindowSubclass(hwnd, Some(subclass), 1);
        }
    }
}
pub fn handles(app: &tauri::AppHandle) -> [usize; 4] {
    ["bar", "controls", "menu", "about"].map(|label| {
        app.get_webview_window(label)
            .and_then(|w| w.hwnd().ok())
            .map(|h| h.0 as usize)
            .unwrap_or(0)
    })
}
