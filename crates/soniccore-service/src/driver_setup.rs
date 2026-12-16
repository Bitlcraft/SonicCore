use anyhow::{bail, Context};
use std::path::Path;
use windows::core::{BOOL, GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiCallClassInstaller, SetupDiCreateDeviceInfoList, SetupDiCreateDeviceInfoW,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceRegistryPropertyW, SetupDiGetINFClassW, SetupDiRemoveDevice,
    SetupDiSetDeviceRegistryPropertyW, UpdateDriverForPlugAndPlayDevicesW, DICD_GENERATE_ID,
    DIF_REGISTERDEVICE, DIGCF_ALLCLASSES, HDEVINFO, INSTALLFLAG_FORCE, MAX_CLASS_NAME_LEN,
    SPDRP_HARDWAREID, SP_DEVINFO_DATA,
};

const SONICCORE_HARDWARE_ID: &str = "ROOT\\SonicCoreVad";

struct DevInfoGuard(HDEVINFO);

impl Drop for DevInfoGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = SetupDiDestroyDeviceInfoList(self.0);
            }
        }
    }
}

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn to_multi_sz_bytes(s: &str) -> Vec<u8> {
    let mut wide: Vec<u16> = s.encode_utf16().collect();
    wide.push(0);
    wide.push(0);
    unsafe { std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2).to_vec() }
}

fn clean_win32_path(p: &Path) -> anyhow::Result<String> {
    let abs = std::fs::canonicalize(p)
        .with_context(|| format!("canonicalize driver INF path {}", p.display()))?;
    let s = abs.to_string_lossy();
    Ok(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
}

pub fn multi_sz_contains_id(bytes: &[u8], needle_lower: &str) -> bool {
    let u16s: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    for part in u16s.split(|&c| c == 0) {
        if part.is_empty() {
            continue;
        }
        let item = String::from_utf16_lossy(part).to_ascii_lowercase();
        if item == needle_lower {
            return true;
        }
    }
    false
}

fn device_has_soniccore_hwid(hdev: HDEVINFO, dev_data: &SP_DEVINFO_DATA) -> bool {
    let mut buf = [0_u8; 1024];
    let mut reg_type = 0_u32;
    let mut req_size = 0_u32;
    let ok = unsafe {
        SetupDiGetDeviceRegistryPropertyW(
            hdev,
            dev_data,
            SPDRP_HARDWAREID,
            Some(&mut reg_type),
            Some(&mut buf),
            Some(&mut req_size),
        )
    };
    if ok.is_err() {
        return false;
    }
    let valid_len = (req_size as usize).min(buf.len());
    multi_sz_contains_id(&buf[..valid_len], "root\\soniccorevad")
}

fn count_existing_virtual_devices() -> usize {
    let root_w = to_wide_z("ROOT");
    let Ok(hdev_raw) = (unsafe {
        SetupDiGetClassDevsW(None, PCWSTR(root_w.as_ptr()), None, DIGCF_ALLCLASSES)
    }) else {
        return 0;
    };
    let hdev = DevInfoGuard(hdev_raw);
    let mut found = 0_usize;
    let mut idx = 0_u32;
    loop {
        let mut dev_data = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        if unsafe { SetupDiEnumDeviceInfo(hdev.0, idx, &mut dev_data) }.is_err() {
            break;
        }
        if device_has_soniccore_hwid(hdev.0, &dev_data) {
            found += 1;
        }
        idx += 1;
    }
    found
}

/// Installs or updates the `ROOT\SonicCoreVad` virtual audio device without requiring WDK `devcon.exe`.
/// Returns `Ok(true)` if Windows flagged that a reboot is required.
pub fn install_virtual_driver(inf_path: &Path) -> anyhow::Result<bool> {
    if !inf_path.exists() {
        bail!("Driver INF not found: {}", inf_path.display());
    }
    let inf_clean = clean_win32_path(inf_path)?;
    let inf_w = to_wide_z(&inf_clean);
    let hwid_w = to_wide_z(SONICCORE_HARDWARE_ID);

    if count_existing_virtual_devices() == 0 {
        let mut class_guid = GUID::zeroed();
        let mut class_name = vec![0_u16; MAX_CLASS_NAME_LEN as usize + 1];
        unsafe {
            SetupDiGetINFClassW(
                PCWSTR(inf_w.as_ptr()),
                &mut class_guid,
                &mut class_name,
                None,
            )
            .context("SetupDiGetINFClassW failed")?;
        }

        let hdev = DevInfoGuard(unsafe {
            SetupDiCreateDeviceInfoList(Some(&class_guid), None)
                .context("SetupDiCreateDeviceInfoList failed")?
        });

        let mut dev_data = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        unsafe {
            SetupDiCreateDeviceInfoW(
                hdev.0,
                PCWSTR(class_name.as_ptr()),
                &class_guid,
                None,
                None,
                DICD_GENERATE_ID,
                Some(&mut dev_data),
            )
            .context("SetupDiCreateDeviceInfoW failed")?;

            let hwid_bytes = to_multi_sz_bytes(SONICCORE_HARDWARE_ID);
            SetupDiSetDeviceRegistryPropertyW(
                hdev.0,
                &mut dev_data,
                SPDRP_HARDWAREID,
                Some(&hwid_bytes),
            )
            .context("SetupDiSetDeviceRegistryPropertyW failed")?;

            SetupDiCallClassInstaller(DIF_REGISTERDEVICE, hdev.0, Some(&dev_data))
                .context("SetupDiCallClassInstaller(DIF_REGISTERDEVICE) failed")?;
        }
    }

    let mut reboot_required = BOOL(0);
    unsafe {
        UpdateDriverForPlugAndPlayDevicesW(
            None,
            PCWSTR(hwid_w.as_ptr()),
            PCWSTR(inf_w.as_ptr()),
            INSTALLFLAG_FORCE,
            Some(&mut reboot_required),
        )
        .context("UpdateDriverForPlugAndPlayDevicesW failed")?;
    }

    Ok(reboot_required.as_bool())
}

/// Removes all `ROOT\SonicCoreVad` virtual device instances using native Win32 SetupAPI.
pub fn uninstall_virtual_driver() -> anyhow::Result<usize> {
    let root_w = to_wide_z("ROOT");
    let hdev = DevInfoGuard(unsafe {
        SetupDiGetClassDevsW(None, PCWSTR(root_w.as_ptr()), None, DIGCF_ALLCLASSES)
            .context("SetupDiGetClassDevsW(ROOT) failed")?
    });

    let mut targets = Vec::new();
    let mut idx = 0_u32;
    loop {
        let mut dev_data = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        if unsafe { SetupDiEnumDeviceInfo(hdev.0, idx, &mut dev_data) }.is_err() {
            break;
        }
        if device_has_soniccore_hwid(hdev.0, &dev_data) {
            targets.push(dev_data);
        }
        idx += 1;
    }

    let mut removed = 0_usize;
    for mut dev in targets {
        if unsafe { SetupDiRemoveDevice(hdev.0, &mut dev) }.as_bool() {
            removed += 1;
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_utf16_multi_sz_hardware_ids() {
        let raw = to_multi_sz_bytes("ROOT\\SonicCoreVad");
        assert!(multi_sz_contains_id(&raw, "root\\soniccorevad"));
        assert!(!multi_sz_contains_id(&raw, "root\\otherdevice"));
    }
}
