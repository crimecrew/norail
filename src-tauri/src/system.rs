use serde::Serialize;
use windows::{
    core::GUID,
    Win32::{
        Foundation::{FILETIME, HWND},
        Media::Audio::{
            eConsole, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator,
            MMDeviceEnumerator,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
            },
            Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY},
            RemoteDesktop::ProcessIdToSessionId,
            SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{GetCurrentProcessId, GetSystemTimes},
        },
        UI::{
            Input::KeyboardAndMouse::*,
            Shell::{IVirtualDesktopManager, VirtualDesktopManager},
            WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId},
        },
    },
};

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub cpu: Option<u32>,
    pub cores: Vec<u32>,
    pub ram: Option<u32>,
    pub volume: Option<u32>,
    pub muted: Option<bool>,
    pub title: String,
    pub language: String,
    pub time: String,
    pub date: String,
    pub active_desktop: Option<usize>,
    pub desktop_count: usize,
}
pub struct Com;
impl Com {
    pub fn init() -> windows::core::Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)?
            .Activate(CLSCTX_ALL, None)
    }
}
pub fn audio() -> windows::core::Result<(u32, bool)> {
    unsafe {
        let e = endpoint()?;
        Ok((
            (e.GetMasterVolumeLevelScalar()? * 100.0).round() as u32,
            e.GetMute()?.as_bool(),
        ))
    }
}
pub fn toggle_mute() -> Result<(), String> {
    let _com = Com::init().map_err(|e| e.to_string())?;
    unsafe {
        let e = endpoint().map_err(|e| e.to_string())?;
        e.SetMute(
            !e.GetMute().map_err(|e| e.to_string())?.as_bool(),
            std::ptr::null(),
        )
        .map_err(|e| e.to_string())
    }
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct ProcessorTimes {
    idle: i64,
    kernel: i64,
    user: i64,
    dpc: i64,
    interrupt: i64,
    interrupt_count: u32,
}
#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(
        class: u32,
        info: *mut std::ffi::c_void,
        size: u32,
        returned: *mut u32,
    ) -> i32;
}
fn core_times() -> Vec<ProcessorTimes> {
    let mut entries = vec![ProcessorTimes::default(); 1024];
    let mut bytes = 0;
    let status = unsafe {
        NtQuerySystemInformation(
            8,
            entries.as_mut_ptr().cast(),
            (entries.len() * std::mem::size_of::<ProcessorTimes>()) as u32,
            &mut bytes,
        )
    };
    if status < 0 {
        return vec![];
    }
    entries.truncate(bytes as usize / std::mem::size_of::<ProcessorTimes>());
    entries
}
fn ticks(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}
fn overall_times() -> Option<(u64, u64)> {
    unsafe {
        let (mut i, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)).ok()?;
        Some((ticks(i), ticks(k) + ticks(u)))
    }
}
fn usage(idle: u64, total: u64) -> u32 {
    if total == 0 {
        0
    } else {
        (100.0 * (1.0 - idle as f64 / total as f64))
            .clamp(0.0, 100.0)
            .round() as u32
    }
}
pub struct Sampler {
    previous: Vec<ProcessorTimes>,
    overall: Option<(u64, u64)>,
    title: String,
    language: String,
}
impl Sampler {
    pub fn new() -> Self {
        Self {
            previous: core_times(),
            overall: overall_times(),
            title: String::new(),
            language: String::new(),
        }
    }
    pub fn sample(&mut self, own: impl AsRef<[usize]>) -> Snapshot {
        unsafe {
            let now = core_times();
            let cores = now
                .iter()
                .zip(&self.previous)
                .map(|(n, p)| {
                    usage(
                        (n.idle - p.idle).max(0) as u64,
                        (n.kernel - p.kernel + n.user - p.user).max(0) as u64,
                    )
                })
                .collect();
            self.previous = now;
            let overall = overall_times();
            let cpu = overall
                .zip(self.overall)
                .map(|(n, p)| usage(n.0.saturating_sub(p.0), n.1.saturating_sub(p.1)));
            self.overall = overall;
            let mut mem = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            let ram = GlobalMemoryStatusEx(&mut mem)
                .ok()
                .map(|_| mem.dwMemoryLoad);
            let fg = GetForegroundWindow();
            if !fg.0.is_null() && !own.as_ref().contains(&(fg.0 as usize)) {
                let mut title = [0u16; 2048];
                let n = GetWindowTextW(fg, &mut title);
                self.title = String::from_utf16_lossy(&title[..n.max(0) as usize]);
                let thread = GetWindowThreadProcessId(fg, None);
                let layout = GetKeyboardLayout(thread).0 as usize & 0xffff;
                self.language = match layout {
                    0x0419 => "RU".into(),
                    0x0409 | 0x0809 | 0x0c09 => "EN".into(),
                    _ => format!("{:04X}", layout),
                };
            }
            let t = GetLocalTime();
            let audio = audio().ok();
            let (active_desktop, desktop_count) = desktops(fg);
            Snapshot {
                cpu,
                cores,
                ram,
                volume: audio.map(|v| v.0),
                muted: audio.map(|v| v.1),
                title: self.title.clone(),
                language: self.language.clone(),
                time: format!("{:02}:{:02}", t.wHour, t.wMinute),
                date: format!("{:02}.{:02}.{}", t.wDay, t.wMonth, t.wYear),
                active_desktop,
                desktop_count,
            }
        }
    }
}
fn registry_bytes(path: &str, name: &str) -> Option<Vec<u8>> {
    unsafe {
        let path: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let mut size = 0;
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(path.as_ptr()),
            windows::core::PCWSTR(name.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            None,
            Some(&mut size),
        )
        .ok()
        .ok()?;
        let mut bytes = vec![0u8; size as usize];
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(path.as_ptr()),
            windows::core::PCWSTR(name.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(bytes.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()
        .ok()?;
        bytes.truncate(size as usize);
        Some(bytes)
    }
}
pub fn desktops(fg: HWND) -> (Option<usize>, usize) {
    let root = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";
    let ids = registry_bytes(root, "VirtualDesktopIDs").unwrap_or_default();
    let mut current = registry_bytes(root, "CurrentVirtualDesktop");
    if current.as_ref().is_none_or(|v| v.len() != 16) {
        unsafe {
            let mut session = 0;
            let _ = ProcessIdToSessionId(GetCurrentProcessId(), &mut session);
            current = registry_bytes(
                &format!(
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo\{session}\VirtualDesktops"
                ),
                "CurrentVirtualDesktop",
            );
        }
    }
    if current.as_ref().is_none_or(|v| v.len() != 16) {
        unsafe {
            if let Ok(manager) = CoCreateInstance::<_, IVirtualDesktopManager>(
                &VirtualDesktopManager,
                None,
                CLSCTX_ALL,
            ) {
                if let Ok(id) = manager.GetWindowDesktopId(fg) {
                    if id != GUID::zeroed() {
                        current = Some(
                            std::slice::from_raw_parts((&id as *const GUID).cast::<u8>(), 16)
                                .to_vec(),
                        );
                    }
                }
            }
        }
    }
    (
        current.and_then(|c| ids.chunks_exact(16).position(|id| id == c)),
        ids.len() / 16,
    )
}
pub fn switch_desktop(target: usize) -> Result<(), String> {
    let _com = Com::init().map_err(|e| e.to_string())?;
    let (current, count) = desktops(unsafe { GetForegroundWindow() });
    let current = current.ok_or("Windows не сообщил активный рабочий стол")?;
    if target >= count || target >= 4 {
        return Err("Этот рабочий стол не создан. Создайте его через Win+Tab.".into());
    }
    let key = if target > current { VK_RIGHT } else { VK_LEFT };
    for step in 0..target.abs_diff(current) {
        unsafe {
            let keys = [
                (VK_LWIN, false),
                (VK_LCONTROL, false),
                (key, false),
                (key, true),
                (VK_LCONTROL, true),
                (VK_LWIN, true),
            ];
            let input: Vec<INPUT> = keys
                .iter()
                .map(|(vk, up)| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: *vk,
                            dwFlags: if *up {
                                KEYEVENTF_KEYUP
                            } else {
                                KEYBD_EVENT_FLAGS(0)
                            },
                            ..Default::default()
                        },
                    },
                })
                .collect();
            if SendInput(&input, std::mem::size_of::<INPUT>() as i32) != input.len() as u32 {
                return Err("Windows отклонил переключение рабочего стола".into());
            }
            let expected = if target > current {
                current + step + 1
            } else {
                current - step - 1
            };
            let mut switched = false;
            for _ in 0..30 {
                std::thread::sleep(std::time::Duration::from_millis(30));
                if desktops(GetForegroundWindow()).0 == Some(expected) {
                    switched = true;
                    break;
                }
            }
            if !switched {
                return Err("Windows не подтвердил переключение рабочего стола".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_delta_math() {
        assert_eq!(usage(25, 100), 75);
        assert_eq!(usage(0, 0), 0);
        assert_eq!(usage(101, 100), 0);
    }
    #[test]
    fn reads_real_windows_data() {
        let _com = Com::init().unwrap();
        let mut s = Sampler::new();
        std::thread::sleep(std::time::Duration::from_millis(100));
        let v = s.sample([0, 0]);
        assert!(v.cpu.is_some());
        assert!(!v.cores.is_empty());
        assert!(v.ram.is_some_and(|n| n <= 100));
        assert_eq!(v.time.len(), 5);
    }
}
