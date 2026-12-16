pub const SONICCORE_ABI_VERSION: u32 = 1;
pub const SONICCORE_USER_DEVICE_PATH: &str = r"\\.\SonicCoreVad";
pub const SONICCORE_EP_COUNT: usize = 5;
pub const SONICCORE_EXCHANGE_MAX_FRAMES: usize = 1024;

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleFormat {
    None = 0,
    Pcm16 = 1,
    Pcm24In32 = 2,
    Pcm32 = 3,
    Float32 = 4,
}

impl SampleFormat {
    pub fn from_u16(v: u16) -> Self {
        match v {
            1 => SampleFormat::Pcm16,
            2 => SampleFormat::Pcm24In32,
            3 => SampleFormat::Pcm32,
            4 => SampleFormat::Float32,
            _ => SampleFormat::None,
        }
    }
}

pub const fn ctl_code(device_type: u32, function: u32, method: u32, access: u32) -> u32 {
    (device_type << 16) | (access << 14) | (function << 2) | method
}

pub const FILE_DEVICE_UNKNOWN: u32 = 0x0000_0022;
pub const METHOD_BUFFERED: u32 = 0;
pub const FILE_ANY_ACCESS: u32 = 0;

pub const IOCTL_SONICCORE_GET_STATUS: u32 =
    ctl_code(FILE_DEVICE_UNKNOWN, 0x800, METHOD_BUFFERED, FILE_ANY_ACCESS);
pub const IOCTL_SONICCORE_EXCHANGE_AUDIO: u32 =
    ctl_code(FILE_DEVICE_UNKNOWN, 0x801, METHOD_BUFFERED, FILE_ANY_ACCESS);

#[repr(C, packed)]
#[derive(Debug, Clone, Copy, Default)]
pub struct SonicCoreEndpointStatus {
    pub active: u32,
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: u16,
    pub ring_fill_frames: u32,
    pub ring_capacity_frames: u32,
    pub total_frames: u64,
    pub xruns: u32,
    pub topo_volume_db_q16: i32,
    pub topo_muted: u32,
}

#[repr(C, packed)]
#[derive(Debug, Clone, Copy)]
pub struct SonicCoreStatusResponse {
    pub abi_version: u32,
    pub driver_ready: u32,
    pub endpoints: [SonicCoreEndpointStatus; SONICCORE_EP_COUNT],
}

impl Default for SonicCoreStatusResponse {
    fn default() -> Self {
        Self {
            abi_version: 0,
            driver_ready: 0,
            endpoints: [SonicCoreEndpointStatus::default(); SONICCORE_EP_COUNT],
        }
    }
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct SonicCoreExchangeRequest {
    pub abi_version: u32,
    pub mic_frames: u32,
    pub mic_channels: u32,
    pub mic_sample_rate: u32,
    pub mic_sample_format: u32,
    pub max_read_frames: [u32; 4],
    pub mic_data: [u32; SONICCORE_EXCHANGE_MAX_FRAMES * 2],
}

impl Default for SonicCoreExchangeRequest {
    fn default() -> Self {
        Self {
            abi_version: SONICCORE_ABI_VERSION,
            mic_frames: 0,
            mic_channels: 2,
            mic_sample_rate: 48000,
            mic_sample_format: SampleFormat::Pcm32 as u32,
            max_read_frames: [SONICCORE_EXCHANGE_MAX_FRAMES as u32; 4],
            mic_data: [0; SONICCORE_EXCHANGE_MAX_FRAMES * 2],
        }
    }
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct SonicCoreExchangeResponse {
    pub abi_version: u32,
    pub endpoints: [SonicCoreEndpointStatus; SONICCORE_EP_COUNT],
    pub read_frames: [u32; 4],
    pub game_data: [u32; SONICCORE_EXCHANGE_MAX_FRAMES * 8],
    pub chat_data: [u32; SONICCORE_EXCHANGE_MAX_FRAMES * 2],
    pub media_data: [u32; SONICCORE_EXCHANGE_MAX_FRAMES * 8],
    pub aux_data: [u32; SONICCORE_EXCHANGE_MAX_FRAMES * 8],
}

impl Default for SonicCoreExchangeResponse {
    fn default() -> Self {
        Self {
            abi_version: 0,
            endpoints: [SonicCoreEndpointStatus::default(); SONICCORE_EP_COUNT],
            read_frames: [0; 4],
            game_data: [0; SONICCORE_EXCHANGE_MAX_FRAMES * 8],
            chat_data: [0; SONICCORE_EXCHANGE_MAX_FRAMES * 2],
            media_data: [0; SONICCORE_EXCHANGE_MAX_FRAMES * 8],
            aux_data: [0; SONICCORE_EXCHANGE_MAX_FRAMES * 8],
        }
    }
}

#[inline]
pub fn decode_sample_u32(raw: u32, fmt: SampleFormat) -> f32 {
    match fmt {
        SampleFormat::Float32 => f32::from_bits(raw),
        SampleFormat::Pcm16 => ((raw as i32) >> 16) as f32 / 32768.0,
        SampleFormat::Pcm24In32 | SampleFormat::Pcm32 => (raw as i32) as f32 / 2_147_483_648.0,
        SampleFormat::None => 0.0,
    }
}

#[inline]
pub fn encode_sample_u32(sample: f32, fmt: SampleFormat) -> u32 {
    let s = sample.clamp(-1.0, 1.0);
    match fmt {
        SampleFormat::Float32 => s.to_bits(),
        SampleFormat::Pcm16 | SampleFormat::Pcm24In32 | SampleFormat::Pcm32 => {
            let scaled = (s as f64 * 2_147_483_647.0).round() as i32;
            scaled as u32
        }
        SampleFormat::None => 0,
    }
}

#[inline]
pub fn mic_wire_format(ep_fmt: SampleFormat) -> SampleFormat {
    if ep_fmt == SampleFormat::Float32 {
        SampleFormat::Float32
    } else {
        SampleFormat::Pcm32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn verify_ioctl_abi_sizes() {
        assert_eq!(size_of::<SonicCoreEndpointStatus>(), 40);
        assert_eq!(size_of::<SonicCoreStatusResponse>(), 8 + 40 * 5);
        assert_eq!(
            size_of::<SonicCoreExchangeRequest>(),
            4 * 9 + SONICCORE_EXCHANGE_MAX_FRAMES * 2 * 4
        );
        assert_eq!(
            size_of::<SonicCoreExchangeResponse>(),
            4 + 40 * 5 + 16 + SONICCORE_EXCHANGE_MAX_FRAMES * (8 + 2 + 8 + 8) * 4
        );
        assert_eq!(IOCTL_SONICCORE_GET_STATUS, 0x0022_2000);
        assert_eq!(IOCTL_SONICCORE_EXCHANGE_AUDIO, 0x0022_2004);
    }

    #[test]
    fn sample_roundtrip() {
        let v = 0.5_f32;
        let raw_f = encode_sample_u32(v, SampleFormat::Float32);
        assert!((decode_sample_u32(raw_f, SampleFormat::Float32) - v).abs() < 1e-6);

        let raw_i = encode_sample_u32(v, SampleFormat::Pcm32);
        assert!((decode_sample_u32(raw_i, SampleFormat::Pcm32) - v).abs() < 1e-5);
    }
}
