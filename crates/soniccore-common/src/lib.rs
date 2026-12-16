pub mod config;
pub mod i18n;
pub mod ipc;
pub mod presets;
pub mod shm;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChannelId {
    Master = 0,
    Game = 1,
    Chat = 2,
    Media = 3,
    Aux = 4,
    Mic = 5,
}

impl ChannelId {
    pub const ALL: [ChannelId; 6] = [
        ChannelId::Master,
        ChannelId::Game,
        ChannelId::Chat,
        ChannelId::Media,
        ChannelId::Aux,
        ChannelId::Mic,
    ];

    pub const VIRTUAL_CHANNELS: [ChannelId; 5] = [
        ChannelId::Game,
        ChannelId::Chat,
        ChannelId::Media,
        ChannelId::Aux,
        ChannelId::Mic,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn is_input(self) -> bool {
        self == ChannelId::Mic
    }

    pub fn to_virtual_endpoint(self) -> Option<VirtualEndpoint> {
        match self {
            ChannelId::Game => Some(VirtualEndpoint::Game),
            ChannelId::Chat => Some(VirtualEndpoint::Chat),
            ChannelId::Media => Some(VirtualEndpoint::Media),
            ChannelId::Aux => Some(VirtualEndpoint::Aux),
            ChannelId::Mic => Some(VirtualEndpoint::Mic),
            ChannelId::Master => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VirtualEndpoint {
    Game = 0,
    Chat = 1,
    Media = 2,
    Aux = 3,
    Mic = 4,
}

impl VirtualEndpoint {
    pub const ALL: [VirtualEndpoint; 5] = [
        VirtualEndpoint::Game,
        VirtualEndpoint::Chat,
        VirtualEndpoint::Media,
        VirtualEndpoint::Aux,
        VirtualEndpoint::Mic,
    ];

    pub const OUTPUTS: [VirtualEndpoint; 4] = [
        VirtualEndpoint::Game,
        VirtualEndpoint::Chat,
        VirtualEndpoint::Media,
        VirtualEndpoint::Aux,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn windows_friendly_name(self) -> &'static str {
        match self {
            VirtualEndpoint::Game => "SonicCore Game",
            VirtualEndpoint::Chat => "SonicCore Chat",
            VirtualEndpoint::Media => "SonicCore Media",
            VirtualEndpoint::Aux => "SonicCore Aux",
            VirtualEndpoint::Mic => "SonicCore Mic",
        }
    }

    pub fn to_channel_id(self) -> ChannelId {
        match self {
            VirtualEndpoint::Game => ChannelId::Game,
            VirtualEndpoint::Chat => ChannelId::Chat,
            VirtualEndpoint::Media => ChannelId::Media,
            VirtualEndpoint::Aux => ChannelId::Aux,
            VirtualEndpoint::Mic => ChannelId::Mic,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    Ru,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EqFilterType {
    Peak,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EqBand {
    pub enabled: bool,
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
    pub filter_type: EqFilterType,
    pub color_rgb: [u8; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpatialMode {
    Headphones,
    Speakers,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpatialSpeaker {
    pub label: String,
    pub angle_deg: f32, // 0 = front center, + = right, - = left, +/-180 = rear
    pub distance: f32,  // 0.2..=1.5
    pub gain_db: f32,   // -12..=+6
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpatialConfig {
    pub enabled: bool,
    pub mode: SpatialMode,
    pub performance_immersion: f32, // 0.0 (Performance/Pinpoint) .. 1.0 (Immersion/Room)
    pub distance: f32,              // 0.0 .. 100.0
    pub speakers: Vec<SpatialSpeaker>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiDenoiseEngine {
    HybridAuto,
    RnNoise,
    OnnxNeural,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceDspConfig {
    pub ai_noise_cancel_enabled: bool,
    pub ai_noise_cancel_strength: f32, // 0.0..=1.0
    pub ai_engine: AiDenoiseEngine,
    pub nr_background_enabled: bool,
    pub nr_background_level: f32,
    pub nr_impact_enabled: bool,
    pub nr_impact_level: f32,
    pub noise_gate_enabled: bool,
    pub noise_gate_threshold_db: f32, // -80.0..=0.0
    pub noise_gate_auto: bool,
    pub compressor_enabled: bool,
    pub compressor_level: f32, // 0.0..=1.0
    #[serde(default)]
    pub custom_onnx_model_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartVolumeConfig {
    pub enabled: bool,
    pub level: f32, // 0.0..=1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelConfig {
    pub id: ChannelId,
    pub volume: f32,     // 0.0..=1.0
    pub muted: bool,
    pub gain_db: f32,    // 0.0..=18.0
    pub device_id: Option<String>,
    pub active_preset_id: String,
    pub eq_enabled: bool,
    pub eq_bands: Vec<EqBand>,
    pub macro_bass_db: f32,
    pub macro_voice_db: f32,
    pub macro_treble_db: f32,
    pub spatial: SpatialConfig,
    pub smart_volume: SmartVolumeConfig,
    pub voice: VoiceDspConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMixConfig {
    /// -1.0 = 100% Game / 0% Chat, 0.0 = 100% both, +1.0 = 0% Game / 100% Chat
    pub balance: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppRoutingRule {
    pub exe_name: String,
    pub target: VirtualEndpoint,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameProfileRule {
    pub exe_name: String,
    pub channel: ChannelId,
    pub preset_id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FallbackMode {
    Auto,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelFormatConfig {
    pub endpoint: VirtualEndpoint,
    pub sample_rate: u32,
    pub bit_depth: u16,
    pub channels: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HotkeyAction {
    PrevOutputDevice,
    NextOutputDevice,
    PrevInputDevice,
    NextInputDevice,
    MasterVolUp,
    MasterVolDown,
    MasterMute,
    GameVolUp,
    GameVolDown,
    GameMute,
    ChatVolUp,
    ChatVolDown,
    ChatMute,
    MediaVolUp,
    MediaVolDown,
    MediaMute,
    AuxVolUp,
    AuxVolDown,
    AuxMute,
    MicVolUp,
    MicVolDown,
    MicMute,
    ChatMixTowardGame,
    ChatMixTowardChat,
    ChatMixReset,
}

impl HotkeyAction {
    pub const ALL: [HotkeyAction; 25] = [
        HotkeyAction::PrevOutputDevice,
        HotkeyAction::NextOutputDevice,
        HotkeyAction::PrevInputDevice,
        HotkeyAction::NextInputDevice,
        HotkeyAction::MasterVolUp,
        HotkeyAction::MasterVolDown,
        HotkeyAction::MasterMute,
        HotkeyAction::GameVolUp,
        HotkeyAction::GameVolDown,
        HotkeyAction::GameMute,
        HotkeyAction::ChatVolUp,
        HotkeyAction::ChatVolDown,
        HotkeyAction::ChatMute,
        HotkeyAction::MediaVolUp,
        HotkeyAction::MediaVolDown,
        HotkeyAction::MediaMute,
        HotkeyAction::AuxVolUp,
        HotkeyAction::AuxVolDown,
        HotkeyAction::AuxMute,
        HotkeyAction::MicVolUp,
        HotkeyAction::MicVolDown,
        HotkeyAction::MicMute,
        HotkeyAction::ChatMixTowardGame,
        HotkeyAction::ChatMixTowardChat,
        HotkeyAction::ChatMixReset,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub action: HotkeyAction,
    pub modifiers: u32, // bitmask: 1=Alt, 2=Ctrl, 4=Shift, 8=Win
    pub vk_code: u32,   // Win32 virtual key code, 0 = unbound
    pub display: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceManagerConfig {
    pub output_priority: Vec<String>,
    pub output_excluded: Vec<String>,
    pub input_priority: Vec<String>,
    pub input_excluded: Vec<String>,
    pub use_same_output_for_all: bool,
    pub show_all_devices: bool,
    pub fallback_mode: FallbackMode,
    pub fallback_on_boot: bool,
    pub fallback_on_headset_off: bool,
    pub wasapi_exclusive: bool,
    #[serde(default)]
    pub auto_start_ui: bool,
    pub channel_formats: [ChannelFormatConfig; 5],
    pub hotkeys: Vec<HotkeyBinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_input: bool,
    pub is_active: bool,
    pub is_default: bool,
    pub is_soniccore_virtual: bool,
    #[serde(default)]
    pub virtual_endpoint: Option<VirtualEndpoint>,
    pub max_channels: u16,
    pub sample_rate: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSessionInfo {
    pub pid: u32,
    pub exe_name: String,
    pub display_name: String,
    pub routed_to: Option<VirtualEndpoint>,
    pub peak_level: f32,
    pub is_capture: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MicTestState {
    Idle,
    Recording,
    Playing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveTelemetry {
    pub channel_peaks: [f32; 6],
    pub channel_lufs: [f32; 6],
    pub waveform_chat: Vec<f32>,
    pub waveform_mic: Vec<f32>,
    pub ai_active_engine: String,
    #[serde(default)]
    pub onnx_model_info: Option<String>,
    #[serde(default)]
    pub onnx_model_bytes: Option<u64>,
    pub driver_connected: bool,
    pub driver_endpoints_active: [bool; 5],
    pub driver_xruns: [u32; 5],
    pub active_output_device: Option<String>,
    pub active_input_device: Option<String>,
    pub auto_gate_computed_db: Option<f32>,
    pub test_sample_playing: Option<String>,
    pub mic_loopback_state: MicTestState,
    pub cpu_dsp_percent: f32,
    pub latency_ms: f32,
    #[serde(default)]
    pub output_stream_error: Option<String>,
    pub devices: Vec<AudioDeviceInfo>,
    pub sessions: Vec<AudioSessionInfo>,
    pub active_game_profile: Option<String>,
}

impl Default for LiveTelemetry {
    fn default() -> Self {
        Self {
            channel_peaks: [0.0; 6],
            channel_lufs: [-90.0; 6],
            waveform_chat: vec![0.0; 64],
            waveform_mic: vec![0.0; 64],
            ai_active_engine: "RNNoise (Built-in)".to_string(),
            onnx_model_info: None,
            onnx_model_bytes: None,
            driver_connected: false,
            driver_endpoints_active: [false; 5],
            driver_xruns: [0; 5],
            active_output_device: None,
            active_input_device: None,
            auto_gate_computed_db: None,
            test_sample_playing: None,
            mic_loopback_state: MicTestState::Idle,
            cpu_dsp_percent: 0.0,
            latency_ms: 5.0,
            output_stream_error: None,
            devices: Vec::new(),
            sessions: Vec::new(),
            active_game_profile: None,
        }
    }
}

pub fn is_third_party_virtual_device(name: &str) -> bool {
    let l = name.to_lowercase();
    l.contains("vb-audio")
        || l.contains("virtual cable")
        || l.contains("steelseries sonar")
        || l.contains("screaming bee")
        || l.contains("wo mic")
        || l.contains("ivcam")
        || l.contains("voicemeeter")
}

/// Auto-priority rank for physical endpoints when user has not explicitly ordered them (0 = best).
pub fn device_auto_rank(name: &str, is_input: bool) -> u8 {
    if is_third_party_virtual_device(name) {
        return 3;
    }
    let l = name.to_lowercase();
    if is_input {
        if l.contains("digital") {
            2
        } else if l.contains("io mike") || l.contains("usb") || l.contains("headset") || l.contains("buds") {
            0
        } else {
            1
        }
    } else if l.contains("наушники") || l.contains("headphones") || l.contains("headset") || l.contains("buds") {
        0
    } else if l.contains("digital") || l.contains("spdif") || l.contains("nvidia") || l.contains("hdmi") {
        2
    } else {
        1
    }
}
