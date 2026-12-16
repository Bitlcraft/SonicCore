use anyhow::{bail, Context};
use soniccore_common::{AudioDeviceInfo, AudioSessionInfo, VirtualEndpoint};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::{Interface, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, PROPERTYKEY, S_OK, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    eAll, eCapture, eConsole, eRender, IAudioCaptureClient, IAudioClient, IAudioRenderClient,
    IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceCollection,
    IMMDeviceEnumerator, IMMEndpoint, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_EXCLUSIVE,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
    DEVICE_STATE_ACTIVE, DEVICE_STATE_DISABLED, DEVICE_STATE_UNPLUGGED, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Threading::{
    CreateEventW, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

const CLSID_MMDEVICE_ENUMERATOR: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
const PKEY_AUDIO_ENDPOINT_INTERFACE: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x233164c8_1b2c_4c7d_bc68_b671687a2567),
    pid: 1,
};
const PKEY_ENDPOINT_DEVICE_DESC: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xb3f8fa53_0004_438e_9003_51a46e139bfc),
    pid: 6,
};

const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
const KSDATAFORMAT_SUBTYPE_PCM: GUID =
    GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

pub struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    pub fn init_mta() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub unsafe fn pwstr_to_string_and_free(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let s = unsafe { ptr.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(ptr.0 as *const _)) };
    s
}

pub fn create_enumerator() -> anyhow::Result<IMMDeviceEnumerator> {
    unsafe {
        CoCreateInstance(&CLSID_MMDEVICE_ENUMERATOR, None, CLSCTX_ALL)
            .context("CoCreateInstance MMDeviceEnumerator")
    }
}

pub fn classify_soniccore_virtual(name: &str) -> Option<VirtualEndpoint> {
    if name.contains("SonicCore Game") {
        Some(VirtualEndpoint::Game)
    } else if name.contains("SonicCore Chat") {
        Some(VirtualEndpoint::Chat)
    } else if name.contains("SonicCore Media") {
        Some(VirtualEndpoint::Media)
    } else if name.contains("SonicCore Aux") {
        Some(VirtualEndpoint::Aux)
    } else if name.contains("SonicCore Mic") {
        Some(VirtualEndpoint::Mic)
    } else {
        None
    }
}

pub fn classify_soniccore_interface(iface: &str) -> Option<VirtualEndpoint> {
    let lower = iface.to_ascii_lowercase();
    const MAP: &[(&str, VirtualEndpoint)] = &[
        ("\\wavegame", VirtualEndpoint::Game),
        ("\\wavechat", VirtualEndpoint::Chat),
        ("\\wavemedia", VirtualEndpoint::Media),
        ("\\waveaux", VirtualEndpoint::Aux),
        ("\\wavemic", VirtualEndpoint::Mic),
    ];
    MAP.iter()
        .find(|(suffix, _)| lower.ends_with(suffix))
        .map(|(_, ep)| *ep)
}

fn read_device_string_prop(dev: &IMMDevice, key: &PROPERTYKEY) -> Option<String> {
    unsafe {
        let store = dev.OpenPropertyStore(STGM_READ).ok()?;
        let mut prop = store.GetValue(key).ok()?;
        let val = PropVariantToStringAlloc(&prop)
            .ok()
            .map(|pw| pwstr_to_string_and_free(pw));
        let _ = PropVariantClear(&mut prop);
        val
    }
}

pub fn classify_device_endpoint(dev: &IMMDevice, friendly_name: &str) -> Option<VirtualEndpoint> {
    if let Some(ep) = classify_soniccore_virtual(friendly_name) {
        return Some(ep);
    }
    let desc = read_device_string_prop(dev, &PKEY_ENDPOINT_DEVICE_DESC).unwrap_or_default();
    if !desc.contains("SonicCore") && !friendly_name.contains("SonicCore") {
        return None;
    }
    read_device_string_prop(dev, &PKEY_AUDIO_ENDPOINT_INTERFACE)
        .as_deref()
        .and_then(classify_soniccore_interface)
}

fn is_bluetooth_endpoint(dev: &IMMDevice) -> bool {
    read_device_string_prop(dev, &PKEY_AUDIO_ENDPOINT_INTERFACE)
        .map(|s| {
            let lower = s.to_ascii_lowercase();
            lower.contains("bthenum#") || lower.contains("bthhfenum#")
        })
        .unwrap_or(false)
}

fn read_device_name(dev: &IMMDevice) -> String {
    read_device_string_prop(dev, &PKEY_DEVICE_FRIENDLY_NAME)
        .unwrap_or_else(|| "Unknown Device".to_string())
}

pub fn enumerate_devices(include_all: bool) -> anyhow::Result<Vec<AudioDeviceInfo>> {
    let _com = ComGuard::init_mta();
    let enumerator = create_enumerator()?;

    let default_out = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
        .ok()
        .and_then(|d| unsafe { d.GetId().ok().map(|p| pwstr_to_string_and_free(p)) });
    let default_in = unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eConsole) }
        .ok()
        .and_then(|d| unsafe { d.GetId().ok().map(|p| pwstr_to_string_and_free(p)) });

    let mask = if include_all {
        windows::Win32::Media::Audio::DEVICE_STATE(
            DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_DISABLED.0 | DEVICE_STATE_UNPLUGGED.0,
        )
    } else {
        DEVICE_STATE_ACTIVE
    };

    let mut out = Vec::new();
    for (flow, is_input) in [(eRender, false), (eCapture, true)] {
        let Ok(col): anyhow::Result<IMMDeviceCollection> =
            unsafe { enumerator.EnumAudioEndpoints(flow, mask) }.map_err(Into::into)
        else {
            continue;
        };
        let count = unsafe { col.GetCount() }.unwrap_or(0);
        for i in 0..count {
            let Ok(dev) = (unsafe { col.Item(i) }) else {
                continue;
            };
            let id = match unsafe { dev.GetId() } {
                Ok(p) => unsafe { pwstr_to_string_and_free(p) },
                Err(_) => continue,
            };
            let state = unsafe { dev.GetState() }.unwrap_or(DEVICE_STATE_ACTIVE);
            let is_active = state == DEVICE_STATE_ACTIVE;
            let Some(name) = read_device_string_prop(&dev, &PKEY_DEVICE_FRIENDLY_NAME) else {
                continue;
            };
            let virtual_endpoint = classify_device_endpoint(&dev, &name);
            let is_soniccore_virtual =
                virtual_endpoint.is_some() || name.contains("SonicCore Virtual");

            let (mut max_channels, mut sample_rate) = (2_u16, 48000_u32);
            if is_active {
                if let Ok(client) = unsafe { dev.Activate::<IAudioClient>(CLSCTX_ALL, None) } {
                    if let Ok(fmt_ptr) = unsafe { client.GetMixFormat() } {
                        unsafe {
                            max_channels = (*fmt_ptr).nChannels;
                            sample_rate = (*fmt_ptr).nSamplesPerSec;
                            CoTaskMemFree(Some(fmt_ptr as *const _));
                        }
                    }
                }
            }

            let is_default = if is_input {
                default_in.as_deref() == Some(id.as_str())
            } else {
                default_out.as_deref() == Some(id.as_str())
            };

            out.push(AudioDeviceInfo {
                id,
                name,
                is_input,
                is_active,
                is_default,
                is_soniccore_virtual,
                virtual_endpoint,
                max_channels,
                sample_rate,
            });
        }
    }

    Ok(out)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WireSampleFmt {
    Float32,
    Pcm16,
    Pcm32,
}

fn inspect_waveformat(wfx: *const WAVEFORMATEX) -> (u32, u16, WireSampleFmt) {
    unsafe {
        let rate = (*wfx).nSamplesPerSec;
        let ch = (*wfx).nChannels;
        let tag = (*wfx).wFormatTag;
        let bits = (*wfx).wBitsPerSample;

        if tag == WAVE_FORMAT_IEEE_FLOAT && bits == 32 {
            return (rate, ch, WireSampleFmt::Float32);
        }
        if tag == WAVE_FORMAT_PCM {
            return match bits {
                16 => (rate, ch, WireSampleFmt::Pcm16),
                _ => (rate, ch, WireSampleFmt::Pcm32),
            };
        }
        if tag == WAVE_FORMAT_EXTENSIBLE {
            let ext = wfx as *const WAVEFORMATEXTENSIBLE;
            let sub = (*ext).SubFormat;
            if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT && bits == 32 {
                return (rate, ch, WireSampleFmt::Float32);
            }
            if sub == KSDATAFORMAT_SUBTYPE_PCM {
                return match bits {
                    16 => (rate, ch, WireSampleFmt::Pcm16),
                    _ => (rate, ch, WireSampleFmt::Pcm32),
                };
            }
        }
        (rate, ch, WireSampleFmt::Float32)
    }
}

pub struct WasapiRenderStream {
    pub device_id: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub buffer_frames: u32,
    wire_fmt: WireSampleFmt,
    client: IAudioClient,
    render: IAudioRenderClient,
    event: HANDLE,
}

unsafe impl Send for WasapiRenderStream {}

impl WasapiRenderStream {
    pub fn open(device_id: Option<&str>, exclusive: bool) -> anyhow::Result<Self> {
        let enumerator = create_enumerator()?;
        let dev = if let Some(id) = device_id {
            let wide = to_wide(id);
            unsafe { enumerator.GetDevice(PCWSTR(wide.as_ptr())) }
                .context("GetDevice output")?
        } else {
            unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
                .context("GetDefaultAudioEndpoint output")?
        };

        let resolved_id = unsafe { dev.GetId().map(|p| pwstr_to_string_and_free(p)) }?;
        let name = read_device_name(&dev);
        if classify_device_endpoint(&dev, &name).is_some() || name.contains("SonicCore Virtual") {
            bail!("Refusing to open SonicCore virtual device {name} as physical output (prevents feedback loop)");
        }

        let is_bt = is_bluetooth_endpoint(&dev);
        let mut client: IAudioClient = unsafe { dev.Activate(CLSCTX_ALL, None) }
            .context("Activate IAudioClient output")?;

        let mix_fmt = unsafe { client.GetMixFormat() }
            .with_context(|| format!("GetMixFormat failed for {name}"))?;
        let (sample_rate, channels, wire_fmt) = inspect_waveformat(mix_fmt);

        let mut default_period = 0_i64;
        let mut min_period = 0_i64;
        unsafe {
            let _ = client.GetDevicePeriod(Some(&mut default_period), Some(&mut min_period));
        }

        // Bluetooth A2DP stacks (btha2dp.sys) often enter 0x88890008 when initialized in Exclusive mode;
        // also never reuse an IAudioClient instance after a failed Initialize call.
        let init_result = if exclusive && !is_bt {
            let period = min_period.max(30_000); // min 3 ms
            let res = unsafe {
                client.Initialize(
                    AUDCLNT_SHAREMODE_EXCLUSIVE,
                    AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    period,
                    period,
                    mix_fmt,
                    None,
                )
            };
            if res.is_ok() {
                Ok(())
            } else {
                client = unsafe { dev.Activate(CLSCTX_ALL, None) }
                    .context("Reactivate IAudioClient for shared fallback")?;
                unsafe {
                    client.Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                        0,
                        0,
                        mix_fmt,
                        None,
                    )
                }
            }
        } else {
            let req_dur = if is_bt { 400_000_i64 } else { 250_000_i64 };
            let res = unsafe {
                client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    req_dur,
                    0,
                    mix_fmt,
                    None,
                )
            };
            if res.is_ok() {
                Ok(())
            } else {
                client = unsafe { dev.Activate(CLSCTX_ALL, None) }
                    .context("Reactivate IAudioClient for default shared buffer")?;
                unsafe {
                    client.Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                        0,
                        0,
                        mix_fmt,
                        None,
                    )
                }
            }
        };

        unsafe { CoTaskMemFree(Some(mix_fmt as *const _)) };
        init_result.context("IAudioClient::Initialize output")?;

        let event = unsafe { CreateEventW(None, false, false, None) }.context("CreateEventW")?;
        unsafe { client.SetEventHandle(event) }.context("SetEventHandle")?;

        let buffer_frames = unsafe { client.GetBufferSize() }.context("GetBufferSize")?;
        let render: IAudioRenderClient = unsafe { client.GetService() }.context("GetService IAudioRenderClient")?;

        // Pre-fill initial buffer with silence before Start()
        if let Ok(ptr) = unsafe { render.GetBuffer(buffer_frames) } {
            let bytes = buffer_frames as usize * channels as usize * if wire_fmt == WireSampleFmt::Pcm16 { 2 } else { 4 };
            unsafe {
                std::ptr::write_bytes(ptr, 0, bytes);
                let _ = render.ReleaseBuffer(buffer_frames, 0);
            }
        }

        unsafe { client.Start() }.context("IAudioClient::Start output")?;

        Ok(Self {
            device_id: resolved_id,
            sample_rate,
            channels,
            buffer_frames,
            wire_fmt,
            client,
            render,
            event,
        })
    }

    pub fn wait_ready(&self, timeout_ms: u32) -> bool {
        unsafe { WaitForSingleObject(self.event, timeout_ms) == WAIT_OBJECT_0 }
    }

    pub fn available_frames(&self) -> anyhow::Result<u32> {
        let padding = unsafe { self.client.GetCurrentPadding() }?;
        Ok(self.buffer_frames.saturating_sub(padding))
    }

    pub fn write_stereo(&self, stereo: &[f32]) -> anyhow::Result<()> {
        let frames = (stereo.len() / 2) as u32;
        if frames == 0 {
            return Ok(());
        }
        let avail = self.available_frames()?;
        let write_frames = frames.min(avail);
        if write_frames == 0 {
            return Ok(());
        }

        let ptr = unsafe { self.render.GetBuffer(write_frames) }?;
        let ch = self.channels as usize;

        unsafe {
            match self.wire_fmt {
                WireSampleFmt::Float32 => {
                    let dst = std::slice::from_raw_parts_mut(ptr as *mut f32, write_frames as usize * ch);
                    for f in 0..write_frames as usize {
                        let l = stereo[f * 2];
                        let r = stereo[f * 2 + 1];
                        let base = f * ch;
                        if ch == 1 {
                            dst[base] = 0.5 * (l + r);
                        } else {
                            dst[base] = l;
                            dst[base + 1] = r;
                            for c in 2..ch {
                                dst[base + c] = 0.0;
                            }
                        }
                    }
                }
                WireSampleFmt::Pcm16 => {
                    let dst = std::slice::from_raw_parts_mut(ptr as *mut i16, write_frames as usize * ch);
                    for f in 0..write_frames as usize {
                        let l = (stereo[f * 2].clamp(-1.0, 1.0) * 32767.0) as i16;
                        let r = (stereo[f * 2 + 1].clamp(-1.0, 1.0) * 32767.0) as i16;
                        let base = f * ch;
                        if ch == 1 {
                            dst[base] = ((l as i32 + r as i32) / 2) as i16;
                        } else {
                            dst[base] = l;
                            dst[base + 1] = r;
                            for c in 2..ch {
                                dst[base + c] = 0;
                            }
                        }
                    }
                }
                WireSampleFmt::Pcm32 => {
                    let dst = std::slice::from_raw_parts_mut(ptr as *mut i32, write_frames as usize * ch);
                    for f in 0..write_frames as usize {
                        let l = (stereo[f * 2].clamp(-1.0, 1.0) as f64 * 2_147_483_647.0) as i32;
                        let r = (stereo[f * 2 + 1].clamp(-1.0, 1.0) as f64 * 2_147_483_647.0) as i32;
                        let base = f * ch;
                        if ch == 1 {
                            dst[base] = (l / 2) + (r / 2);
                        } else {
                            dst[base] = l;
                            dst[base + 1] = r;
                            for c in 2..ch {
                                dst[base + c] = 0;
                            }
                        }
                    }
                }
            }
            self.render.ReleaseBuffer(write_frames, 0)?;
        }

        Ok(())
    }
}

impl Drop for WasapiRenderStream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            if !self.event.is_invalid() {
                let _ = CloseHandle(self.event);
            }
        }
    }
}

pub struct WasapiCaptureStream {
    pub device_id: String,
    pub sample_rate: u32,
    pub channels: u16,
    wire_fmt: WireSampleFmt,
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: HANDLE,
}

unsafe impl Send for WasapiCaptureStream {}

impl WasapiCaptureStream {
    pub fn open(device_id: Option<&str>) -> anyhow::Result<Self> {
        let enumerator = create_enumerator()?;
        let dev = if let Some(id) = device_id {
            let wide = to_wide(id);
            unsafe { enumerator.GetDevice(PCWSTR(wide.as_ptr())) }
                .context("GetDevice mic")?
        } else {
            unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eConsole) }
                .context("GetDefaultAudioEndpoint mic")?
        };

        let resolved_id = unsafe { dev.GetId().map(|p| pwstr_to_string_and_free(p)) }?;
        let name = read_device_name(&dev);
        if classify_device_endpoint(&dev, &name).is_some() || name.contains("SonicCore Virtual") {
            bail!("Refusing to open SonicCore virtual mic {name} as physical input");
        }

        let client: IAudioClient = unsafe { dev.Activate(CLSCTX_ALL, None) }
            .context("Activate IAudioClient mic")?;
        let mix_fmt = unsafe { client.GetMixFormat() }.context("GetMixFormat mic")?;
        let (sample_rate, channels, wire_fmt) = inspect_waveformat(mix_fmt);

        let init_res = unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                200_000, // 20 ms buffer
                0,
                mix_fmt,
                None,
            )
        };
        unsafe { CoTaskMemFree(Some(mix_fmt as *const _)) };
        init_res.context("IAudioClient::Initialize mic")?;

        let event = unsafe { CreateEventW(None, false, false, None) }.context("CreateEventW mic")?;
        unsafe { client.SetEventHandle(event) }.context("SetEventHandle mic")?;
        let capture: IAudioCaptureClient =
            unsafe { client.GetService() }.context("GetService IAudioCaptureClient")?;
        unsafe { client.Start() }.context("IAudioClient::Start mic")?;

        Ok(Self {
            device_id: resolved_id,
            sample_rate,
            channels,
            wire_fmt,
            client,
            capture,
            event,
        })
    }

    pub fn read_stereo(&self, out: &mut Vec<f32>) -> anyhow::Result<()> {
        out.clear();
        let ch = self.channels as usize;
        loop {
            let next_frames = unsafe { self.capture.GetNextPacketSize() }?;
            if next_frames == 0 {
                break;
            }
            let mut data_ptr = std::ptr::null_mut();
            let mut num_frames = 0_u32;
            let mut flags = 0_u32;
            unsafe {
                self.capture
                    .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)?;
            }

            let silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data_ptr.is_null();
            if silent {
                out.resize(out.len() + num_frames as usize * 2, 0.0);
            } else {
                unsafe {
                    match self.wire_fmt {
                        WireSampleFmt::Float32 => {
                            let src = std::slice::from_raw_parts(
                                data_ptr as *const f32,
                                num_frames as usize * ch,
                            );
                            for f in 0..num_frames as usize {
                                let l = src[f * ch];
                                let r = if ch >= 2 { src[f * ch + 1] } else { l };
                                out.push(l);
                                out.push(r);
                            }
                        }
                        WireSampleFmt::Pcm16 => {
                            let src = std::slice::from_raw_parts(
                                data_ptr as *const i16,
                                num_frames as usize * ch,
                            );
                            for f in 0..num_frames as usize {
                                let l = src[f * ch] as f32 / 32768.0;
                                let r = if ch >= 2 { src[f * ch + 1] as f32 / 32768.0 } else { l };
                                out.push(l);
                                out.push(r);
                            }
                        }
                        WireSampleFmt::Pcm32 => {
                            let src = std::slice::from_raw_parts(
                                data_ptr as *const i32,
                                num_frames as usize * ch,
                            );
                            for f in 0..num_frames as usize {
                                let l = src[f * ch] as f32 / 2_147_483_648.0;
                                let r = if ch >= 2 {
                                    src[f * ch + 1] as f32 / 2_147_483_648.0
                                } else {
                                    l
                                };
                                out.push(l);
                                out.push(r);
                            }
                        }
                    }
                }
            }

            unsafe {
                self.capture.ReleaseBuffer(num_frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for WasapiCaptureStream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            if !self.event.is_invalid() {
                let _ = CloseHandle(self.event);
            }
        }
    }
}

/// Cached COM handles for fast bidirectional Windows endpoint volume & mute synchronization.
pub struct EndpointVolumeCache {
    slots: [Option<(String, IAudioEndpointVolume)>; 5],
}

impl Default for EndpointVolumeCache {
    fn default() -> Self {
        Self {
            slots: [None, None, None, None, None],
        }
    }
}

impl EndpointVolumeCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn invalidate(&mut self, slot: usize) {
        if let Some(s) = self.slots.get_mut(slot) {
            *s = None;
        }
    }

    fn ensure_handle(&mut self, slot: usize, device_id: &str) -> anyhow::Result<&IAudioEndpointVolume> {
        let need_open = match self.slots.get(slot) {
            Some(Some((id, _))) => id != device_id,
            _ => true,
        };
        if need_open {
            let enumerator = create_enumerator()?;
            let wide = to_wide(device_id);
            let dev = unsafe { enumerator.GetDevice(PCWSTR(wide.as_ptr())) }
                .context("GetDevice for IAudioEndpointVolume")?;
            let vol: IAudioEndpointVolume = unsafe { dev.Activate(CLSCTX_ALL, None) }
                .context("Activate IAudioEndpointVolume")?;
            if let Some(entry) = self.slots.get_mut(slot) {
                *entry = Some((device_id.to_string(), vol));
            }
        }
        Ok(&self.slots[slot].as_ref().unwrap().1)
    }

    pub fn get_volume(&mut self, slot: usize, device_id: &str) -> anyhow::Result<(f32, bool)> {
        if slot >= 5 {
            bail!("invalid endpoint slot {slot}");
        }
        let read_once = |vol: &IAudioEndpointVolume| -> anyhow::Result<(f32, bool)> {
            let scalar = unsafe { vol.GetMasterVolumeLevelScalar() }?;
            let muted = unsafe { vol.GetMute() }?.as_bool();
            Ok((scalar.clamp(0.0, 1.0), muted))
        };
        if let Ok(v) = self.ensure_handle(slot, device_id).and_then(&read_once) {
            return Ok(v);
        }
        self.invalidate(slot);
        let h = self.ensure_handle(slot, device_id)?;
        read_once(h)
    }

    pub fn set_volume(
        &mut self,
        slot: usize,
        device_id: &str,
        volume: f32,
        muted: bool,
    ) -> anyhow::Result<()> {
        if slot >= 5 {
            bail!("invalid endpoint slot {slot}");
        }
        let v = volume.clamp(0.0, 1.0);
        let ctx = GUID::zeroed();
        let write_once = |vol: &IAudioEndpointVolume| -> anyhow::Result<()> {
            unsafe {
                vol.SetMasterVolumeLevelScalar(v, &ctx)?;
                vol.SetMute(muted, &ctx)?;
            }
            Ok(())
        };
        if self.ensure_handle(slot, device_id).and_then(&write_once).is_ok() {
            return Ok(());
        }
        self.invalidate(slot);
        let h = self.ensure_handle(slot, device_id)?;
        write_once(h)
    }
}

fn process_exe_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0_u16; 520];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut size);
        let _ = CloseHandle(handle);
        if ok.is_err() || size == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..size as usize]);
        std::path::Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
    }
}

fn should_replace_session(
    existing: &(bool, AudioSessionInfo),
    cand_active: bool,
    cand_peak: f32,
    cand_virtual: bool,
) -> bool {
    let (old_active, ref old_info) = *existing;
    let old_has_audio = old_info.peak_level > 0.0001;
    let cand_has_audio = cand_peak > 0.0001;
    (
        cand_active,
        cand_has_audio,
        cand_peak > old_info.peak_level + 0.0005,
        cand_virtual,
    ) > (
        old_active,
        old_has_audio,
        false,
        old_info.routed_to.is_some(),
    )
}

pub fn enumerate_running_exe_names() -> Vec<String> {
    let mut pids = vec![0_u32; 2048];
    let mut bytes_returned = 0_u32;
    let ok = unsafe {
        EnumProcesses(
            pids.as_mut_ptr(),
            (pids.len() * std::mem::size_of::<u32>()) as u32,
            &mut bytes_returned,
        )
    };
    if ok.is_err() {
        return Vec::new();
    }
    let count = (bytes_returned as usize) / std::mem::size_of::<u32>();
    let mut names = Vec::with_capacity(count.min(256));
    let mut seen = std::collections::HashSet::new();
    for &pid in &pids[..count.min(pids.len())] {
        if pid == 0 {
            continue;
        }
        if let Some(exe) = process_exe_name(pid) {
            let lower = exe.to_ascii_lowercase();
            if seen.insert(lower.clone()) {
                names.push(lower);
            }
        }
    }
    names
}

pub fn enumerate_audio_sessions() -> anyhow::Result<Vec<AudioSessionInfo>> {
    let _com = ComGuard::init_mta();
    let enumerator = create_enumerator()?;
    let col = unsafe { enumerator.EnumAudioEndpoints(eAll, DEVICE_STATE_ACTIVE) }?;
    let count = unsafe { col.GetCount() }.unwrap_or(0);

    let mut best_by_key: std::collections::HashMap<(u32, bool), (bool, AudioSessionInfo)> =
        std::collections::HashMap::new();

    for i in 0..count {
        let Ok(dev) = (unsafe { col.Item(i) }) else {
            continue;
        };
        let Some(dev_name) = read_device_string_prop(&dev, &PKEY_DEVICE_FRIENDLY_NAME) else {
            continue;
        };
        let virtual_ep = classify_device_endpoint(&dev, &dev_name);
        let is_capture = dev
            .cast::<IMMEndpoint>()
            .and_then(|ep| unsafe { ep.GetDataFlow() })
            .map(|df| df == eCapture)
            .unwrap_or(virtual_ep == Some(VirtualEndpoint::Mic));

        let Ok(mgr): anyhow::Result<IAudioSessionManager2> =
            unsafe { dev.Activate(CLSCTX_ALL, None) }.map_err(Into::into)
        else {
            continue;
        };
        let Ok(enum_sess) = (unsafe { mgr.GetSessionEnumerator() }) else {
            continue;
        };
        let scount = unsafe { enum_sess.GetCount() }.unwrap_or(0);
        for s_idx in 0..scount {
            let Ok(ctrl) = (unsafe { enum_sess.GetSession(s_idx) }) else {
                continue;
            };
            let Ok(ctrl2): Result<IAudioSessionControl2, _> = ctrl.cast() else {
                continue;
            };
            // Skip Windows audio host itself and expired ghost sessions (AudioSessionStateExpired = 2)
            if unsafe { ctrl2.IsSystemSoundsSession() } == S_OK {
                continue;
            }
            let state = unsafe { ctrl2.GetState() }.map(|s| s.0).unwrap_or(0);
            if state == 2 {
                continue;
            }
            let is_active = state == 1;
            let pid = unsafe { ctrl2.GetProcessId() }.unwrap_or(0);
            if pid == 0 || pid == std::process::id() {
                continue;
            }

            let Some(exe) = process_exe_name(pid) else {
                continue;
            };
            let exe_lower = exe.to_ascii_lowercase();
            // Skip Windows audio host and SonicCore binaries
            if exe_lower == "audiodg.exe"
                || exe_lower == "soniccore-service.exe"
                || exe_lower == "soniccore-ui.exe"
            {
                continue;
            }

            let peak = ctrl
                .cast::<IAudioMeterInformation>()
                .ok()
                .and_then(|m| unsafe { m.GetPeakValue() }.ok())
                .unwrap_or(0.0);

            let display_name = exe
                .strip_suffix(".exe")
                .or_else(|| exe.strip_suffix(".EXE"))
                .unwrap_or(&exe)
                .to_string();

            let key = (pid, is_capture);
            let info = AudioSessionInfo {
                pid,
                exe_name: exe_lower,
                display_name,
                routed_to: virtual_ep,
                peak_level: peak,
                is_capture,
            };
            match best_by_key.get(&key) {
                Some(prev) if !should_replace_session(prev, is_active, peak, virtual_ep.is_some()) => {}
                _ => {
                    best_by_key.insert(key, (is_active, info));
                }
            }
        }
    }

    let mut sessions: Vec<AudioSessionInfo> = best_by_key.into_values().map(|(_, s)| s).collect();
    sessions.sort_by(|a, b| a.display_name.cmp(&b.display_name).then(a.is_capture.cmp(&b.is_capture)));
    Ok(sessions)
}

#[cfg(test)]
mod tests {
    use super::{classify_soniccore_interface, should_replace_session};
    use soniccore_common::{AudioSessionInfo, VirtualEndpoint};

    #[test]
    fn classifies_soniccore_wave_interface_suffixes() {
        assert_eq!(
            classify_soniccore_interface("{2}.\\\\?\\root#media#0006#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\\wavegame"),
            Some(VirtualEndpoint::Game)
        );
        assert_eq!(
            classify_soniccore_interface("{2}.\\\\?\\root#media#0006#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\\WaveChat"),
            Some(VirtualEndpoint::Chat)
        );
        assert_eq!(
            classify_soniccore_interface("{2}.\\\\?\\root#media#0006#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\\wavemedia"),
            Some(VirtualEndpoint::Media)
        );
        assert_eq!(
            classify_soniccore_interface("{2}.\\\\?\\root#media#0006#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\\waveaux"),
            Some(VirtualEndpoint::Aux)
        );
        assert_eq!(
            classify_soniccore_interface("{2}.\\\\?\\root#media#0006#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\\wavemic"),
            Some(VirtualEndpoint::Mic)
        );
        assert_eq!(
            classify_soniccore_interface("{2}.\\\\?\\root#media#0004#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\\game_wave_speaker"),
            None
        );
    }

    #[test]
    fn deduplicates_sessions_prefers_active_and_higher_peak() {
        let inactive_chat = (
            false,
            AudioSessionInfo {
                pid: 12200,
                exe_name: "msedge.exe".into(),
                display_name: "msedge".into(),
                routed_to: Some(VirtualEndpoint::Chat),
                peak_level: 0.0,
                is_capture: false,
            },
        );
        assert!(should_replace_session(&inactive_chat, true, 0.01, true));
        let active_game = (
            true,
            AudioSessionInfo {
                pid: 12200,
                exe_name: "msedge.exe".into(),
                display_name: "msedge".into(),
                routed_to: Some(VirtualEndpoint::Game),
                peak_level: 0.05,
                is_capture: false,
            },
        );
        assert!(!should_replace_session(&active_game, false, 0.0, true));
    }
}
