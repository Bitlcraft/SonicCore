use crate::wasapi::{to_wide, ComGuard};
use anyhow::{bail, Context};
use core::ffi::c_void;
use windows::core::{GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Media::Audio::{eCommunications, eConsole, eMultimedia, WAVEFORMATEX, WAVEFORMATEXTENSIBLE};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::WinRT::RoGetActivationFactory;

// CPolicyConfigClient & IPolicyConfig (Vista / Win7 / Win10 / Win11)
const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

// Windows.Media.Internal.AudioPolicyConfig
const IID_AUDIO_POLICY_WIN11: GUID = GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324);
const IID_AUDIO_POLICY_WIN10: GUID = GUID::from_u128(0x2a59116d_6c4f_45e0_a74f_707e3fef9258);

const DEVINTERFACE_AUDIO_RENDER: &str = "{e6327cad-dcec-4949-ae8a-991e976a79d2}";
const DEVINTERFACE_AUDIO_CAPTURE: &str = "{2eef81be-33fa-4800-9670-1cd474972c3f}";

const KSDATAFORMAT_SUBTYPE_PCM: GUID =
    GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

#[repr(C)]
struct UnknownRaw {
    vtbl: *const *const c_void,
}

unsafe fn release_raw(ptr: *mut c_void) {
    if !ptr.is_null() {
        let unk = ptr as *const UnknownRaw;
        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
            unsafe { std::mem::transmute((*unk).vtbl.add(2).read()) };
        unsafe { release(ptr) };
    }
}

pub fn set_default_audio_endpoint(device_id: &str) -> anyhow::Result<()> {
    let _com = ComGuard::init_mta();
    let mut raw_ptr: *mut c_void = std::ptr::null_mut();
    let hr = unsafe {
        windows::Win32::System::Com::CoCreateInstance::<_, windows::core::IUnknown>(
            &CLSID_POLICY_CONFIG,
            None,
            CLSCTX_ALL,
        )
    };
    let unk = hr.context("CoCreateInstance CPolicyConfigClient")?;
    let q_hr = unsafe {
        let vtbl = *(windows::core::Interface::as_raw(&unk) as *const *const *const c_void);
        let qi: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(vtbl.read());
        qi(windows::core::Interface::as_raw(&unk), &IID_POLICY_CONFIG, &mut raw_ptr)
    };
    if q_hr.is_err() || raw_ptr.is_null() {
        bail!("QueryInterface IPolicyConfig failed: {:?}", q_hr);
    }

    let wide = to_wide(device_id);
    let mut last_err = HRESULT(0);
    unsafe {
        let vtbl = *(raw_ptr as *const *const *const c_void);
        // IPolicyConfig::SetDefaultEndpoint is vtable slot 13
        let set_default: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT =
            std::mem::transmute(vtbl.add(13).read());
        for role in [eConsole.0, eMultimedia.0, eCommunications.0] {
            let r = set_default(raw_ptr, PCWSTR(wide.as_ptr()), role);
            if r.is_err() {
                last_err = r;
            }
        }
        release_raw(raw_ptr);
    }

    if last_err.is_err() {
        bail!("IPolicyConfig::SetDefaultEndpoint failed: {:?}", last_err);
    }
    Ok(())
}

pub fn set_device_format(device_id: &str, sample_rate: u32, bit_depth: u16, channels: u16) -> anyhow::Result<()> {
    let _com = ComGuard::init_mta();
    let unk: windows::core::IUnknown =
        unsafe { CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL) }
            .context("CoCreateInstance CPolicyConfigClient")?;

    let mut raw_ptr: *mut c_void = std::ptr::null_mut();
    let q_hr = unsafe {
        let vtbl = *(windows::core::Interface::as_raw(&unk) as *const *const *const c_void);
        let qi: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(vtbl.read());
        qi(windows::core::Interface::as_raw(&unk), &IID_POLICY_CONFIG, &mut raw_ptr)
    };
    if q_hr.is_err() || raw_ptr.is_null() {
        bail!("QueryInterface IPolicyConfig failed");
    }

    let container_bits: u16 = if bit_depth == 24 || bit_depth == 32 { 32 } else { 16 };
    let block_align = channels * (container_bits / 8);
    let channel_mask: u32 = match channels {
        1 => 0x4,
        2 => 0x3,
        6 => 0x3F,
        8 => 0x63F, // 7.1 Surround
        _ => 0x3,
    };

    let mut wfx = WAVEFORMATEXTENSIBLE::default();
    wfx.Format.wFormatTag = WAVE_FORMAT_EXTENSIBLE;
    wfx.Format.nChannels = channels;
    wfx.Format.nSamplesPerSec = sample_rate;
    wfx.Format.wBitsPerSample = container_bits;
    wfx.Format.nBlockAlign = block_align;
    wfx.Format.nAvgBytesPerSec = sample_rate * block_align as u32;
    wfx.Format.cbSize = (std::mem::size_of::<WAVEFORMATEXTENSIBLE>() - std::mem::size_of::<WAVEFORMATEX>()) as u16;
    wfx.Samples.wValidBitsPerSample = bit_depth;
    wfx.dwChannelMask = channel_mask;
    wfx.SubFormat = KSDATAFORMAT_SUBTYPE_PCM;

    let wide = to_wide(device_id);
    let hr = unsafe {
        let vtbl = *(raw_ptr as *const *const *const c_void);
        // IPolicyConfig::SetDeviceFormat is vtable slot 6
        let set_fmt: unsafe extern "system" fn(*mut c_void, PCWSTR, *const WAVEFORMATEX, *const WAVEFORMATEX) -> HRESULT =
            std::mem::transmute(vtbl.add(6).read());
        let res = set_fmt(raw_ptr, PCWSTR(wide.as_ptr()), &wfx.Format, std::ptr::null());
        release_raw(raw_ptr);
        res
    };

    if hr.is_err() {
        bail!("IPolicyConfig::SetDeviceFormat failed: {:?}", hr);
    }
    Ok(())
}

fn format_swd_device_path(mmdevice_id: &str, is_capture: bool) -> String {
    if mmdevice_id.starts_with(r"\\?\SWD#") {
        return mmdevice_id.to_string();
    }
    let iface = if is_capture {
        DEVINTERFACE_AUDIO_CAPTURE
    } else {
        DEVINTERFACE_AUDIO_RENDER
    };
    format!(r"\\?\SWD#MMDEVAPI#{}#{}", mmdevice_id, iface)
}

unsafe fn get_audio_policy_factory() -> anyhow::Result<*mut c_void> {
    let class_id = HSTRING::from("Windows.Media.Internal.AudioPolicyConfig");
    let unk: windows::core::IUnknown = unsafe { RoGetActivationFactory(&class_id) }
        .context("RoGetActivationFactory AudioPolicyConfig")?;
    let vtbl = unsafe { *(windows::core::Interface::as_raw(&unk) as *const *const *const c_void) };
    let qi: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT =
        unsafe { std::mem::transmute(vtbl.read()) };
    for iid in [&IID_AUDIO_POLICY_WIN11, &IID_AUDIO_POLICY_WIN10] {
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let hr = unsafe { qi(windows::core::Interface::as_raw(&unk), iid, &mut ptr) };
        if hr.is_ok() && !ptr.is_null() {
            return Ok(ptr);
        }
    }
    bail!("Failed to acquire Windows.Media.Internal.AudioPolicyConfig factory")
}

/// Routes a running process (`pid`) to a specific Windows MMDevice ID (or clears routing when `None`).
pub fn set_app_audio_endpoint(pid: u32, is_capture: bool, mmdevice_id: Option<&str>) -> anyhow::Result<()> {
    let _com = ComGuard::init_mta();
    let factory = unsafe { get_audio_policy_factory() }?;
    let flow: u32 = if is_capture { 1 } else { 0 };

    let h_dev = match mmdevice_id {
        Some(id) if !id.is_empty() => HSTRING::from(&format_swd_device_path(id, is_capture)),
        _ => HSTRING::new(),
    };

    let mut result_hr = HRESULT(0);
    unsafe {
        let vtbl = *(factory as *const *const *const c_void);
        // SetPersistedDefaultAudioEndpoint is vtable slot 25
        let set_persisted: unsafe extern "system" fn(*mut c_void, u32, u32, u32, *mut c_void) -> HRESULT =
            std::mem::transmute(vtbl.add(25).read());
        let raw_hstr = std::mem::transmute_copy::<HSTRING, *mut c_void>(&h_dev);
        for role in [0_u32, 1_u32, 2_u32] {
            let hr = set_persisted(factory, pid, flow, role, raw_hstr);
            if hr.is_err() {
                result_hr = hr;
            }
        }
        release_raw(factory);
    }

    if result_hr.is_err() {
        bail!("SetPersistedDefaultAudioEndpoint failed: {:?}", result_hr);
    }
    Ok(())
}

pub fn get_app_audio_endpoint(pid: u32, is_capture: bool) -> Option<String> {
    let _com = ComGuard::init_mta();
    let factory = unsafe { get_audio_policy_factory() }.ok()?;
    let flow: u32 = if is_capture { 1 } else { 0 };
    let mut raw_hstr: *mut c_void = std::ptr::null_mut();

    let hr = unsafe {
        let vtbl = *(factory as *const *const *const c_void);
        // GetPersistedDefaultAudioEndpoint is vtable slot 26
        let get_persisted: unsafe extern "system" fn(*mut c_void, u32, u32, u32, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(vtbl.add(26).read());
        let res = get_persisted(factory, pid, flow, 1, &mut raw_hstr);
        release_raw(factory);
        res
    };

    if hr.is_err() || raw_hstr.is_null() {
        return None;
    }

    let h: HSTRING = unsafe { std::mem::transmute(raw_hstr) };
    let s = h.to_string_lossy();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}
