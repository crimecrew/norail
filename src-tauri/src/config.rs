use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Config {
    pub height: u32,
    pub padding_x: u32,
    pub gap: u32,
    pub theme: String,
    pub matrix_density: u8,
    pub show_grid: bool,
    pub reserve_app_bar: bool,
    pub modules: Modules,
    pub launcher_enabled: bool,
    pub launcher_hotkey: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Modules {
    pub left: Vec<String>,
    pub center: Vec<String>,
    pub right: Vec<String>,
}
impl Default for Modules {
    fn default() -> Self {
        Self {
            left: ["brand", "workspaces"].map(String::from).to_vec(),
            center: ["activeWindow", "rhythm"].map(String::from).to_vec(),
            right: ["cpu", "ram", "volume", "language", "clock"]
                .map(String::from)
                .to_vec(),
        }
    }
}
impl Default for Config {
    fn default() -> Self {
        Self {
            height: 36,
            padding_x: 12,
            gap: 8,
            theme: "dark".into(),
            matrix_density: 2,
            show_grid: false,
            reserve_app_bar: true,
            modules: Modules::default(),
            launcher_enabled: true,
            launcher_hotkey: "Alt+Space".into(),
        }
    }
}
impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if !(32..=64).contains(&self.height) || self.height % 4 != 0 {
            return Err("height: от 32 до 64, кратно 4".into());
        }
        if self.padding_x > 48 || self.padding_x % 4 != 0 || self.gap > 24 || self.gap % 4 != 0 {
            return Err("paddingX/gap: кратно 4; максимум 48/24".into());
        }
        if !["dark", "light"].contains(&self.theme.as_str()) {
            return Err("theme: dark или light".into());
        }
        if !(1..=3).contains(&self.matrix_density) {
            return Err("matrixDensity: 1, 2 или 3".into());
        }
        crate::launcher::hotkey(&self.launcher_hotkey)?;
        let mut seen = HashSet::new();
        for id in self
            .modules
            .left
            .iter()
            .chain(&self.modules.center)
            .chain(&self.modules.right)
        {
            if ![
                "brand",
                "workspaces",
                "activeWindow",
                "rhythm",
                "cpu",
                "ram",
                "volume",
                "language",
                "clock",
            ]
            .contains(&id.as_str())
            {
                return Err(format!("Неизвестный модуль: {id}"));
            }
            if !seen.insert(id) {
                return Err(format!("Повтор модуля: {id}"));
            }
        }
        if !self
            .modules
            .left
            .iter()
            .chain(&self.modules.center)
            .chain(&self.modules.right)
            .any(|id| id == "clock")
        {
            return Err("modules должен содержать clock для доступа к пульту".into());
        }
        Ok(())
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let config: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        config.validate()?;
        Ok(config)
    }
}
pub fn path() -> PathBuf {
    if cfg!(debug_assertions) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("config.json")
    } else {
        std::env::current_exe()
            .expect("exe path")
            .with_file_name("config.json")
    }
}
pub fn write(path: &std::path::Path, config: &Config) -> Result<(), String> {
    config.validate()?;
    let temp = path.with_extension("json.tmp");
    let mut bytes = serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launcher_defaults_and_validation_are_backward_compatible() {
        let old = Config::parse(br#"{}"#).unwrap();
        assert!(old.launcher_enabled);
        assert_eq!(old.launcher_hotkey, "Alt+Space");
        assert!(
            Config::parse(br#"{"launcherEnabled":false,"launcherHotkey":"Ctrl+Shift+F12"}"#)
                .is_ok()
        );
        assert!(Config::parse(br#"{"launcherHotkey":"Space"}"#).is_err());
    }
    #[test]
    fn rejects_unreachable_controls_and_invalid_layout() {
        let mut c = Config::default();
        c.modules.right.clear();
        assert!(c.validate().is_err());
        let mut c = Config::default();
        c.modules.left.push("cpu".into());
        assert!(c.validate().is_err());
        let mut c = Config::default();
        c.height = 37;
        assert!(c.validate().is_err());
    }
    #[test]
    fn real_config_roundtrips() {
        let c = Config::parse(include_bytes!("../../config.json")).unwrap();
        assert_eq!(Config::parse(&serde_json::to_vec(&c).unwrap()).unwrap(), c);
        assert!(Config::parse(br#"{"reserveAppbar":true}"#).is_err());
    }
    #[test]
    fn clock_can_stay_in_users_center_zone() {
        let mut c = Config::default();
        c.modules.right.retain(|id| id != "clock");
        c.modules.center = vec!["clock".into()];
        assert!(c.validate().is_ok());
    }
}
