use serde::Serialize;
use std::{
    collections::HashSet,
    os::windows::fs::MetadataExt,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{Emitter, Manager};

#[derive(Clone)]
pub struct Entry {
    id: String,
    name: String,
    path: PathBuf,
}
#[derive(Default)]
pub struct Index {
    entries: Mutex<Vec<Entry>>,
    ready: AtomicBool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    id: String,
    name: String,
    detail: String,
    kind: &'static str,
    confirm: bool,
}
#[derive(Serialize)]
pub struct Results {
    items: Vec<Item>,
    status: String,
    count: usize,
}
const ACTIONS: [(&str, &str); 9] = [
    ("settings", "Параметры Windows"),
    ("store", "Microsoft Store"),
    ("taskmgr", "Диспетчер задач"),
    ("config", "Открыть config.json"),
    ("sleep", "Спящий режим"),
    ("restart", "Перезагрузить компьютер"),
    ("shutdown", "Выключить компьютер"),
    ("lock", "Заблокировать компьютер"),
    ("quit", "Выйти из NORAIL"),
];

pub fn hotkey(value: &str) -> Result<(u32, u32), String> {
    let mut modifiers = 0;
    let mut key = None;
    for token in value.split('+').map(str::trim) {
        let token = token.to_ascii_uppercase();
        let modifier = match token.as_str() {
            "ALT" => 1,
            "CTRL" | "CONTROL" => 2,
            "SHIFT" => 4,
            "WIN" => 8,
            _ => 0,
        };
        if modifier != 0 {
            if modifiers & modifier != 0 {
                return Err("launcherHotkey: повтор модификатора".into());
            }
            modifiers |= modifier;
        } else {
            let code = match token.as_str() {
                "SPACE" => Some(32),
                t if t.len() == 1 && t.as_bytes()[0].is_ascii_alphanumeric() => {
                    Some(t.as_bytes()[0] as u32)
                }
                t if t.starts_with('F') => t[1..]
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (1..=24).contains(n))
                    .map(|n| 111 + n),
                _ => None,
            }
            .ok_or(
                "launcherHotkey: используйте Alt/Ctrl/Shift/Win + Space, букву, цифру или F1–F24",
            )?;
            if key.replace(code).is_some() {
                return Err("launcherHotkey: допустима одна клавиша".into());
            }
        }
    }
    if modifiers == 0 {
        return Err("launcherHotkey: нужен модификатор".into());
    }
    Ok((modifiers, key.ok_or("launcherHotkey: не указана клавиша")?))
}
pub fn score(query: &str, name: &str) -> Option<i32> {
    let q = query.trim().to_lowercase();
    let n = name.to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    if q == n {
        return Some(10000);
    }
    if n.starts_with(&q) {
        return Some(8000 - n.chars().count() as i32);
    }
    if let Some(pos) = n.find(&q) {
        return Some(6000 - pos as i32 - n.chars().count() as i32);
    }
    let chars: Vec<char> = n.chars().collect();
    let mut cursor = 0;
    let mut points = 2000;
    let mut previous = None;
    for c in q.chars().filter(|c| !c.is_whitespace()) {
        let at = (cursor..chars.len()).find(|i| chars[*i] == c)?;
        points += if at == 0 || !chars[at - 1].is_alphanumeric() {
            150
        } else {
            0
        };
        if previous == Some(at.wrapping_sub(1)) {
            points += 60;
        }
        points -= (at - cursor) as i32 * 3;
        previous = Some(at);
        cursor = at + 1;
    }
    Some(points - chars.len() as i32)
}
fn roots() -> Vec<PathBuf> {
    [
        ("APPDATA", "Microsoft/Windows/Start Menu/Programs"),
        ("ProgramData", "Microsoft/Windows/Start Menu/Programs"),
    ]
    .iter()
    .filter_map(|(key, suffix)| std::env::var_os(key).map(|v| PathBuf::from(v).join(suffix)))
    .collect()
}
fn enumerate(roots: Vec<PathBuf>) -> Vec<Entry> {
    let mut pending: Vec<_> = roots.into_iter().map(|p| (p, 0)).collect();
    let mut names = HashSet::new();
    let mut entries = Vec::new();
    let mut visited = 0;
    while let Some((dir, depth)) = pending.pop() {
        if depth > 16 || visited >= 30000 {
            continue;
        }
        let Ok(metadata) = std::fs::symlink_metadata(&dir) else {
            continue;
        };
        if metadata.file_attributes() & 0x400 != 0 {
            continue;
        }
        let Ok(list) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut list: Vec<_> = list.filter_map(Result::ok).take(30001 - visited).collect();
        list.sort_by_key(|a| a.file_name());
        for file in list {
            visited += 1;
            let path = file.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_attributes() & 0x400 != 0 {
                continue;
            }
            if meta.is_dir() {
                pending.push((path, depth + 1));
                continue;
            }
            if !meta.is_file()
                || !path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("lnk") || s.eq_ignore_ascii_case("url"))
            {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if name.chars().count() > 256 || !names.insert(name.to_lowercase()) {
                continue;
            }
            let mut hash = 14695981039346656037u64;
            for b in path.to_string_lossy().to_lowercase().bytes() {
                hash = (hash ^ u64::from(b)).wrapping_mul(1099511628211);
            }
            entries.push(Entry {
                id: format!("app:{hash:016x}"),
                name: name.into(),
                path,
            });
            if entries.len() >= 8000 {
                break;
            }
        }
        if entries.len() >= 8000 {
            break;
        }
    }
    entries.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.id.cmp(&b.id))
    });
    entries
}
pub fn start(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        if app.state::<crate::State>().stop.load(Ordering::Relaxed) {
            break;
        }
        let entries = enumerate(roots());
        let index = app.state::<Index>();
        *index.entries.lock().unwrap() = entries;
        index.ready.store(true, Ordering::Release);
        let _ = app.emit_to("launcher", "launcher-indexed", ());
        for _ in 0..240 {
            if app.state::<crate::State>().stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}
fn bounded(query: &str) -> Result<&str, String> {
    if query.len() > 1024 || query.chars().count() > 256 || query.contains('\0') {
        return Err("Запрос слишком длинный".into());
    }
    Ok(query.trim())
}
fn route(query: &str) -> (&str, &str) {
    for prefix in [">", "=", "?"] {
        if let Some(rest) = query.strip_prefix(prefix) {
            return (prefix, rest.trim());
        }
    }
    ("app", query)
}
pub fn search(index: &Index, query: &str) -> Result<Results, String> {
    let (kind, text) = route(bounded(query)?);
    let mut matches: Vec<(i32, Item)> = Vec::new();
    let count = index.entries.lock().unwrap().len();
    let mut status = match kind {
        "app" => {
            if index.ready.load(Ordering::Acquire) {
                format!("{count} приложений · > команды · = счёт · ? поиск")
            } else {
                "Индексируем меню «Пуск»…".into()
            }
        }
        ">" => "Команды NORAIL · ↑↓ выбор · Enter выполнить".into(),
        "=" => "Enter — скопировать результат".into(),
        _ => "Enter — поиск в браузере по умолчанию".into(),
    };
    match kind {
        ">" => {
            for (id, name) in ACTIONS {
                if let Some(s) = score(text, id).or_else(|| score(text, name)) {
                    matches.push((
                        s,
                        Item {
                            id: format!("action:{id}"),
                            name: name.into(),
                            detail: format!("> {id}"),
                            kind: "action",
                            confirm: crate::actions::requires_confirmation(id),
                        },
                    ));
                }
            }
        }
        "=" => match calculate(text) {
            Ok(value) => matches.push((
                0,
                Item {
                    id: "calc".into(),
                    name: value,
                    detail: text.into(),
                    kind: "calc",
                    confirm: false,
                },
            )),
            Err(error) => status = error,
        },
        "?" => {
            if !text.is_empty() {
                matches.push((
                    0,
                    Item {
                        id: "web".into(),
                        name: text.into(),
                        detail: "Поиск в интернете".into(),
                        kind: "web",
                        confirm: false,
                    },
                ));
            }
        }
        _ => {
            for e in index.entries.lock().unwrap().iter() {
                if let Some(s) = score(text, &e.name) {
                    matches.push((
                        s,
                        Item {
                            id: e.id.clone(),
                            name: e.name.clone(),
                            detail: "Приложение · меню «Пуск»".into(),
                            kind: "app",
                            confirm: false,
                        },
                    ));
                }
            }
        }
    }
    matches.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
            .then_with(|| a.1.id.cmp(&b.1.id))
    });
    Ok(Results {
        items: matches.into_iter().take(48).map(|(_, item)| item).collect(),
        status,
        count,
    })
}
pub fn web_url(query: &str) -> String {
    let mut encoded = String::new();
    for b in query.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    format!("https://www.google.com/search?q={encoded}")
}
pub fn activate(
    app: &tauri::AppHandle,
    query: &str,
    id: &str,
    confirmed: bool,
) -> Result<(), String> {
    let query = bounded(query)?;
    let index = app.state::<Index>();
    if !search(&index, query)?.items.iter().any(|i| i.id == id) {
        return Err("Результат изменился. Повторите поиск".into());
    }
    if let Some(action) = id.strip_prefix("action:") {
        match action {
            "config" => crate::actions::open_config(&app.state::<crate::State>().path),
            "quit" => {
                app.exit(0);
                Ok(())
            }
            "about" => {
                let handle = app.clone();
                app.run_on_main_thread(move || {
                    let _ = crate::native::show_about(&handle);
                })
                .map_err(|e| e.to_string())
            }
            _ => crate::actions::execute(action, confirmed, &app.state::<crate::State>().path),
        }
    } else if id == "calc" {
        copy(&calculate(route(query).1)?)
    } else if id == "web" {
        crate::actions::open(&web_url(route(query).1))
    } else {
        let entries = index.entries.lock().unwrap();
        let entry = entries
            .iter()
            .find(|e| e.id == id)
            .ok_or("Приложение больше недоступно")?;
        crate::actions::open(&entry.path.to_string_lossy())
    }
}
pub fn copy(text: &str) -> Result<(), String> {
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: *mut std::ffi::c_void) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, memory: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn CloseClipboard() -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut std::ffi::c_void;
        fn GlobalLock(memory: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn GlobalUnlock(memory: *mut std::ffi::c_void) -> i32;
        fn GlobalFree(memory: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }
    let value: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let memory = GlobalAlloc(2, value.len() * 2);
        if memory.is_null() {
            return Err("Недостаточно памяти".into());
        }
        let pointer = GlobalLock(memory);
        if pointer.is_null() {
            GlobalFree(memory);
            return Err("Буфер обмена недоступен".into());
        }
        std::ptr::copy_nonoverlapping(value.as_ptr(), pointer as *mut u16, value.len());
        GlobalUnlock(memory);
        if OpenClipboard(crate::native::launcher_handle()).eq(&0) {
            GlobalFree(memory);
            return Err("Буфер обмена занят. Повторите Enter".into());
        }
        let ok = EmptyClipboard() != 0 && !SetClipboardData(13, memory).is_null();
        CloseClipboard();
        if !ok {
            GlobalFree(memory);
            return Err("Не удалось скопировать результат".into());
        }
    }
    Ok(())
}
pub fn calculate(text: &str) -> Result<String, String> {
    struct Parser<'a> {
        bytes: &'a [u8],
        at: usize,
        depth: usize,
    }
    impl Parser<'_> {
        fn skip(&mut self) {
            while self.bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) {
                self.at += 1;
            }
        }
        fn expression(&mut self, min: u8) -> Result<f64, ()> {
            self.depth += 1;
            if self.depth > 32 {
                return Err(());
            }
            self.skip();
            let mut left = match self.bytes.get(self.at) {
                Some(b'+') => {
                    self.at += 1;
                    self.expression(5)?
                }
                Some(b'-') => {
                    self.at += 1;
                    -self.expression(5)?
                }
                Some(b'(') => {
                    self.at += 1;
                    let v = self.expression(0)?;
                    self.skip();
                    if self.bytes.get(self.at) != Some(&b')') {
                        return Err(());
                    }
                    self.at += 1;
                    v
                }
                _ => {
                    let start = self.at;
                    while self
                        .bytes
                        .get(self.at)
                        .is_some_and(|b| b.is_ascii_digit() || *b == b'.')
                    {
                        self.at += 1;
                    }
                    std::str::from_utf8(&self.bytes[start..self.at])
                        .map_err(|_| ())?
                        .parse::<f64>()
                        .map_err(|_| ())?
                }
            };
            loop {
                self.skip();
                let op = self.bytes.get(self.at).copied().unwrap_or(0);
                let (l, r) = match op {
                    b'+' | b'-' => (1, 2),
                    b'*' | b'/' | b'%' => (3, 4),
                    b'^' => (6, 5),
                    _ => break,
                };
                if l < min {
                    break;
                }
                self.at += 1;
                let right = self.expression(r)?;
                left = match op {
                    b'+' => left + right,
                    b'-' => left - right,
                    b'*' => left * right,
                    b'/' => left / right,
                    b'%' => left % right,
                    _ => left.powf(right),
                };
                if !left.is_finite() {
                    return Err(());
                }
            }
            self.depth -= 1;
            if left.is_finite() {
                Ok(left)
            } else {
                Err(())
            }
        }
    }
    if text.is_empty() {
        return Err("Введите выражение: = (24 + 6) / 3".into());
    }
    if text.len() > 256 {
        return Err("Выражение слишком длинное".into());
    }
    let mut p = Parser {
        bytes: text.as_bytes(),
        at: 0,
        depth: 0,
    };
    let error = "Проверьте выражение · + − * / % ^ и скобки";
    let value = p.expression(0).map_err(|_| error.to_string())?;
    p.skip();
    if p.at != p.bytes.len() {
        return Err(error.into());
    }
    let value = if value == 0.0 { 0.0 } else { value };
    Ok(value.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hotkey_validation() {
        assert_eq!(hotkey("Alt+Space").unwrap(), (1, 32));
        assert_eq!(hotkey("Ctrl+Shift+F12").unwrap(), (6, 123));
        for key in ["Space", "Alt", "Alt+Alt+X", "Alt+A+B", "Alt+F25", "Alt+"] {
            assert!(hotkey(key).is_err(), "{key}");
        }
    }
    #[test]
    fn fuzzy_ranking_and_unicode() {
        assert!(score("code", "Code") > score("code", "Code Editor"));
        assert!(score("code", "Code Editor") > score("code", "Visual Studio Code"));
        assert!(score("vsc", "Visual Studio Code").is_some());
        assert!(score("блк", "Блокнот").is_some());
        assert!(score("zzz", "Windows").is_none());
    }
    #[test]
    fn calculator_bounds_and_precedence() {
        for (q, v) in [
            ("2+3*4", "14"),
            ("(24+6)/3", "10"),
            ("2^3^2", "512"),
            ("-2^2", "-4"),
            ("0.1+0.2", "0.30000000000000004"),
            ("-0", "0"),
        ] {
            assert_eq!(calculate(q).unwrap(), v);
        }
        for q in [
            "",
            "1/0",
            "2+",
            "NaN",
            "2(3)",
            "1;shutdown",
            "2^9999",
            "(2",
            ".",
        ] {
            assert!(calculate(q).is_err(), "{q}");
        }
        assert!(calculate(&"(".repeat(100)).is_err());
    }
    #[test]
    fn routes_urls_and_stable_results() {
        assert_eq!(route(">settings"), (">", "settings"));
        assert_eq!(route("? a &б"), ("?", "a &б"));
        assert_eq!(
            web_url("a &б"),
            "https://www.google.com/search?q=a%20%26%D0%B1"
        );
        let index = Index::default();
        let result = search(&index, ">restart").unwrap();
        assert_eq!(result.items[0].id, "action:restart");
        assert!(result.items[0].confirm);
        assert!(search(&index, &"x".repeat(257)).is_err());
        assert!(search(&index, "=1/0").unwrap().items.is_empty());
    }
    #[test]
    fn actual_start_menu_index() {
        let entries = enumerate(roots());
        assert!(!entries.is_empty(), "Windows Start Menu is empty");
        let mut names = HashSet::new();
        for e in &entries {
            assert!(e.path.is_file());
            assert!(names.insert(e.name.to_lowercase()));
            assert!(e.id.starts_with("app:"));
        }
        println!("Indexed {} real Start Menu applications", entries.len());
    }
}
