use serde::Serialize;
use std::collections::BTreeMap;
use windows::{
    core::{BSTR, PCWSTR},
    Win32::{
        Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE},
        System::{
            Com::*,
            Registry::*,
            Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
            Variant::VARIANT,
            Wmi::*,
        },
    },
};

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PcInfo {
    pub name: String,
    pub board: String,
    pub cpu: String,
    pub cpu_mhz: Option<u32>,
    pub gpus: Vec<Gpu>,
    pub memory_bytes: Option<u64>,
    pub memory_mhz: Vec<u32>,
    pub memory_types: Vec<String>,
    pub edition: String,
    pub version: String,
    pub build: String,
    pub warnings: Vec<String>,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gpu {
    pub name: String,
    pub memory_bytes: u64,
}
type Row = BTreeMap<String, String>;

struct Wmi {
    services: IWbemServices,
    _com: crate::system::Com,
}
impl Wmi {
    fn connect() -> windows::core::Result<Self> {
        let com = crate::system::Com::init()?;
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let services = locator.ConnectServer(
                &BSTR::from("ROOT\\CIMV2"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )?;
            CoSetProxyBlanket(
                &services,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            Ok(Self {
                services,
                _com: com,
            })
        }
    }
    fn query(&self, class: &str, fields: &[&str]) -> windows::core::Result<Vec<Row>> {
        unsafe {
            let query = BSTR::from(format!("SELECT {} FROM {class}", fields.join(",")));
            let items = self.services.ExecQuery(
                &BSTR::from("WQL"),
                &query,
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )?;
            let mut rows = vec![];
            loop {
                let mut next = [None];
                let mut count = 0;
                items.Next(3000, &mut next, &mut count).ok()?;
                if count == 0 {
                    break;
                }
                let Some(object) = next[0].take() else {
                    break;
                };
                let mut row = Row::new();
                for field in fields {
                    let key: Vec<u16> = field.encode_utf16().chain(Some(0)).collect();
                    let mut value = VARIANT::default();
                    if object
                        .Get(PCWSTR(key.as_ptr()), 0, &mut value, None, None)
                        .is_ok()
                    {
                        row.insert(field.to_string(), value.to_string().trim().to_string());
                    }
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
}
fn text(row: &Row, key: &str) -> String {
    row.get(key).cloned().unwrap_or_default()
}
fn number(row: &Row, key: &str) -> Option<u64> {
    row.get(key)?.parse().ok().filter(|v| *v > 0)
}
fn registry_version() -> (String, Option<u32>) {
    unsafe {
        let key: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut version = [0u16; 128];
        let mut bytes = std::mem::size_of_val(&version) as u32;
        let _ = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            windows::core::w!("DisplayVersion"),
            RRF_RT_REG_SZ,
            None,
            Some(version.as_mut_ptr().cast()),
            Some(&mut bytes),
        );
        let length = version
            .iter()
            .position(|v| *v == 0)
            .unwrap_or(version.len());
        let mut revision = 0u32;
        let mut size = 4;
        let ok = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            windows::core::w!("UBR"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut revision as *mut u32).cast()),
            Some(&mut size),
        )
        .is_ok();
        (
            String::from_utf16_lossy(&version[..length]),
            ok.then_some(revision),
        )
    }
}
fn gpus() -> windows::core::Result<Vec<Gpu>> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut devices = vec![];
        let mut index = 0;
        while let Ok(adapter) = factory.EnumAdapters1(index) {
            index += 1;
            let desc = adapter.GetDesc1()?;
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let length = desc
                .Description
                .iter()
                .position(|v| *v == 0)
                .unwrap_or(desc.Description.len());
            devices.push(Gpu {
                name: String::from_utf16_lossy(&desc.Description[..length]),
                memory_bytes: desc.DedicatedVideoMemory as u64,
            });
        }
        Ok(devices)
    }
}
fn memory_type(value: u64) -> String {
    match value {
        20 => "DDR",
        21 => "DDR2",
        24 => "DDR3",
        26 => "DDR4",
        27 => "LPDDR",
        28 => "LPDDR2",
        29 => "LPDDR3",
        30 => "LPDDR4",
        34 => "DDR5",
        35 => "LPDDR5",
        _ => "Тип не сообщён SMBIOS",
    }
    .to_string()
}
pub fn read() -> Result<PcInfo, String> {
    let wmi = Wmi::connect().map_err(|e| format!("WMI: {e}"))?;
    let mut pc = PcInfo::default();
    let mut query = |class, fields: &[&str]| match wmi.query(class, fields) {
        Ok(rows) => rows,
        Err(error) => {
            pc.warnings.push(format!("{class}: {error}"));
            vec![]
        }
    };
    let computers = query("Win32_ComputerSystem", &["Name"]);
    let boards = query("Win32_BaseBoard", &["Manufacturer", "Product"]);
    let processors = query("Win32_Processor", &["Name", "MaxClockSpeed"]);
    let memory = query(
        "Win32_PhysicalMemory",
        &[
            "Capacity",
            "ConfiguredClockSpeed",
            "Speed",
            "SMBIOSMemoryType",
            "MemoryType",
        ],
    );
    let systems = query(
        "Win32_OperatingSystem",
        &["Caption", "Version", "BuildNumber"],
    );
    if let Some(row) = computers.first() {
        pc.name = text(row, "Name");
    }
    if let Some(row) = boards.first() {
        pc.board = format!("{} {}", text(row, "Manufacturer"), text(row, "Product"))
            .trim()
            .to_string();
    }
    pc.cpu = processors
        .iter()
        .map(|r| text(r, "Name"))
        .collect::<Vec<_>>()
        .join(" / ");
    pc.cpu_mhz = processors
        .iter()
        .filter_map(|r| number(r, "MaxClockSpeed"))
        .max()
        .map(|n| n as u32);
    let bytes: u64 = memory.iter().filter_map(|r| number(r, "Capacity")).sum();
    pc.memory_bytes = (bytes > 0).then_some(bytes);
    pc.memory_mhz = memory
        .iter()
        .filter_map(|r| number(r, "ConfiguredClockSpeed").or_else(|| number(r, "Speed")))
        .map(|n| n as u32)
        .collect();
    pc.memory_mhz.sort_unstable();
    pc.memory_mhz.dedup();
    pc.memory_types = memory
        .iter()
        .map(|r| {
            memory_type(
                number(r, "SMBIOSMemoryType")
                    .or_else(|| number(r, "MemoryType"))
                    .unwrap_or(0),
            )
        })
        .collect();
    pc.memory_types.sort();
    pc.memory_types.dedup();
    if let Some(row) = systems.first() {
        pc.edition = text(row, "Caption");
        let (display, revision) = registry_version();
        pc.version = if display.is_empty() {
            text(row, "Version")
        } else {
            display
        };
        pc.build = text(row, "BuildNumber");
        if let Some(revision) = revision {
            pc.build.push_str(&format!(".{revision}"));
        }
    }
    match gpus() {
        Ok(gpus) => pc.gpus = gpus,
        Err(e) => pc.warnings.push(format!("DXGI: {e}")),
    }
    Ok(pc)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ddr_types_follow_smbios() {
        assert_eq!(memory_type(26), "DDR4");
        assert_eq!(memory_type(34), "DDR5");
        assert_eq!(memory_type(0), "Тип не сообщён SMBIOS");
    }
    #[test]
    fn reads_real_hardware() {
        let pc = read().unwrap();
        assert!(!pc.name.is_empty());
        assert!(!pc.cpu.is_empty());
        assert!(pc.memory_bytes.is_some());
        assert!(!pc.edition.is_empty());
    }
}
