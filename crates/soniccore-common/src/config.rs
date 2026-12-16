use crate::presets::{
    builtin_presets, default_eq_bands_flat, default_spatial_config, default_voice_config, AudioPreset,
};
use crate::{
    AppRoutingRule, ChannelConfig, ChannelFormatConfig, ChannelId, ChatMixConfig,
    DeviceManagerConfig, FallbackMode, GameProfileRule, HotkeyAction, HotkeyBinding, Language,
    SmartVolumeConfig, VirtualEndpoint,
};
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SonicCoreConfig {
    pub language: Language,
    pub channels: [ChannelConfig; 6],
    pub chat_mix: ChatMixConfig,
    pub routing_rules: Vec<AppRoutingRule>,
    pub game_profiles: Vec<GameProfileRule>,
    pub favorites: HashMap<String, Vec<String>>,
    pub user_presets: Vec<AudioPreset>,
    pub device_manager: DeviceManagerConfig,
}

impl Default for SonicCoreConfig {
    fn default() -> Self {
        let make_ch = |id: ChannelId| -> ChannelConfig {
            let preset_id = match id {
                ChannelId::Master => "master",
                ChannelId::Game => "game_custom",
                ChannelId::Chat => "chat_custom",
                ChannelId::Media => "media_custom",
                ChannelId::Aux => "aux_custom",
                ChannelId::Mic => "mic_custom",
            };
            ChannelConfig {
                id,
                volume: 1.0,
                muted: false,
                gain_db: 0.0,
                device_id: None,
                active_preset_id: preset_id.to_string(),
                eq_enabled: id != ChannelId::Master,
                eq_bands: default_eq_bands_flat(),
                macro_bass_db: 0.0,
                macro_voice_db: 0.0,
                macro_treble_db: 0.0,
                spatial: default_spatial_config(),
                smart_volume: SmartVolumeConfig {
                    enabled: false,
                    level: 0.0,
                },
                voice: default_voice_config(id == ChannelId::Mic),
            }
        };

        let hotkeys = HotkeyAction::ALL
            .iter()
            .map(|&action| HotkeyBinding {
                action,
                modifiers: 0,
                vk_code: 0,
                display: String::new(),
            })
            .collect();

        Self {
            language: Language::Ru,
            channels: [
                make_ch(ChannelId::Master),
                make_ch(ChannelId::Game),
                make_ch(ChannelId::Chat),
                make_ch(ChannelId::Media),
                make_ch(ChannelId::Aux),
                make_ch(ChannelId::Mic),
            ],
            chat_mix: ChatMixConfig { balance: 0.0 },
            routing_rules: vec![
                AppRoutingRule {
                    exe_name: "discord.exe".into(),
                    target: VirtualEndpoint::Chat,
                    pinned: true,
                },
                AppRoutingRule {
                    exe_name: "teamspeak3.exe".into(),
                    target: VirtualEndpoint::Chat,
                    pinned: true,
                },
            ],
            game_profiles: vec![
                GameProfileRule {
                    exe_name: "cs2.exe".into(),
                    channel: ChannelId::Game,
                    preset_id: "game_fps_footsteps".into(),
                    enabled: true,
                },
                GameProfileRule {
                    exe_name: "valorant-win64-shipping.exe".into(),
                    channel: ChannelId::Game,
                    preset_id: "game_fps_footsteps".into(),
                    enabled: true,
                },
            ],
            favorites: HashMap::new(),
            user_presets: Vec::new(),
            device_manager: DeviceManagerConfig {
                output_priority: Vec::new(),
                output_excluded: Vec::new(),
                input_priority: Vec::new(),
                input_excluded: Vec::new(),
                use_same_output_for_all: true,
                show_all_devices: false,
                fallback_mode: FallbackMode::Auto,
                fallback_on_boot: true,
                fallback_on_headset_off: true,
                wasapi_exclusive: false,
                auto_start_ui: false,
                channel_formats: [
                    ChannelFormatConfig {
                        endpoint: VirtualEndpoint::Game,
                        sample_rate: 96000,
                        bit_depth: 24,
                        channels: 8,
                    },
                    ChannelFormatConfig {
                        endpoint: VirtualEndpoint::Chat,
                        sample_rate: 48000,
                        bit_depth: 24,
                        channels: 2,
                    },
                    ChannelFormatConfig {
                        endpoint: VirtualEndpoint::Media,
                        sample_rate: 96000,
                        bit_depth: 24,
                        channels: 2,
                    },
                    ChannelFormatConfig {
                        endpoint: VirtualEndpoint::Aux,
                        sample_rate: 96000,
                        bit_depth: 24,
                        channels: 2,
                    },
                    ChannelFormatConfig {
                        endpoint: VirtualEndpoint::Mic,
                        sample_rate: 48000,
                        bit_depth: 24,
                        channels: 2,
                    },
                ],
                hotkeys,
            },
        }
    }
}

impl SonicCoreConfig {
    pub fn all_presets(&self) -> Vec<AudioPreset> {
        let mut out = builtin_presets();
        out.extend(self.user_presets.iter().cloned());
        out
    }

    pub fn apply_preset(&mut self, channel: ChannelId, preset_id: &str) -> bool {
        let presets = self.all_presets();
        let Some(p) = presets.iter().find(|p| p.id == preset_id && p.channel == channel) else {
            return false;
        };
        let ch = &mut self.channels[channel.index()];
        ch.active_preset_id = p.id.clone();
        ch.eq_enabled = p.eq_enabled;
        ch.eq_bands = p.eq_bands.clone();
        ch.macro_bass_db = p.macro_bass_db;
        ch.macro_voice_db = p.macro_voice_db;
        ch.macro_treble_db = p.macro_treble_db;
        ch.gain_db = p.gain_db;
        if let Some(sp) = &p.spatial {
            ch.spatial = sp.clone();
        }
        if let Some(sv) = &p.smart_volume {
            ch.smart_volume = sv.clone();
        }
        if let Some(vc) = &p.voice {
            let prev_onnx = ch.voice.custom_onnx_model_path.clone();
            ch.voice = vc.clone();
            if ch.voice.custom_onnx_model_path.is_none() {
                ch.voice.custom_onnx_model_path = prev_onnx;
            }
        }
        true
    }

    pub fn toggle_favorite(&mut self, channel: ChannelId, preset_id: &str) {
        let key = format!("{:?}", channel);
        let list = self.favorites.entry(key).or_default();
        if let Some(pos) = list.iter().position(|id| id == preset_id) {
            list.remove(pos);
        } else if list.len() < 9 {
            list.push(preset_id.to_string());
        }
    }

    pub fn favorites_for(&self, channel: ChannelId) -> Vec<String> {
        let key = format!("{:?}", channel);
        self.favorites.get(&key).cloned().unwrap_or_default()
    }
}

pub fn config_dir() -> PathBuf {
    // Prefer C:\ProgramData\SonicCore so LocalSystem Service and UI share config cleanly
    if let Ok(pd) = std::env::var("ProgramData") {
        let dir = PathBuf::from(pd).join("SonicCore");
        if std::fs::create_dir_all(&dir).is_ok() {
            let probe = dir.join(".write_probe");
            if std::fs::write(&probe, b"1").is_ok() {
                let _ = std::fs::remove_file(&probe);
                return dir;
            }
        }
    }
    if let Some(proj) = directories::ProjectDirs::from("com", "SonicCore", "SonicCore") {
        let dir = proj.data_local_dir().to_path_buf();
        let _ = std::fs::create_dir_all(&dir);
        return dir;
    }
    PathBuf::from(".")
}

pub fn config_file_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn load_config() -> SonicCoreConfig {
    let path = config_file_path();
    match std::fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str::<SonicCoreConfig>(&raw).unwrap_or_default(),
        Err(_) => {
            let cfg = SonicCoreConfig::default();
            let _ = save_config(&cfg);
            cfg
        }
    }
}

pub fn save_config(cfg: &SonicCoreConfig) -> anyhow::Result<()> {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).context("create config dir")?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(cfg).context("serialize config")?;
    std::fs::write(&tmp, json).context("write temp config")?;
    std::fs::rename(&tmp, &path).or_else(|_| {
        std::fs::copy(&tmp, &path)?;
        let _ = std::fs::remove_file(&tmp);
        Ok::<(), std::io::Error>(())
    })?;
    Ok(())
}

const AUTOSTART_REG_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const AUTOSTART_REG_VALUE: &str = "SonicCoreUI";

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Checks whether SonicCore UI autostart entry exists in HKCU Run.
pub fn is_ui_autostart_enabled() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ};

    let sub = to_wide_z(AUTOSTART_REG_SUBKEY);
    let val = to_wide_z(AUTOSTART_REG_VALUE);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), Some(0), KEY_READ, &mut hkey) }.is_err() {
        return false;
    }
    let mut len = 0_u32;
    let exists = unsafe {
        RegQueryValueExW(hkey, PCWSTR(val.as_ptr()), None, None, None, Some(&mut len))
    }
    .is_ok()
        && len > 2;
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    exists
}

/// Enables or disables automatic tray launch of `soniccore-ui.exe --tray` on user Windows logon.
pub fn set_ui_autostart_enabled(enabled: bool, exe_path: Option<&std::path::Path>) -> anyhow::Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    let sub = to_wide_z(AUTOSTART_REG_SUBKEY);
    let val = to_wide_z(AUTOSTART_REG_VALUE);
    let mut hkey = HKEY::default();
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .ok()
        .context("open HKCU Run key")?;
    }

    let res = if enabled {
        let exe = exe_path
            .map(PathBuf::from)
            .or_else(|| std::env::current_exe().ok())
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\SonicCore\soniccore-ui.exe"));
        let cmd = format!("\"{}\" --tray", exe.display());
        let wide_cmd = to_wide_z(&cmd);
        let bytes = unsafe {
            std::slice::from_raw_parts(wide_cmd.as_ptr() as *const u8, wide_cmd.len() * 2)
        };
        unsafe {
            RegSetValueExW(hkey, PCWSTR(val.as_ptr()), Some(0), REG_SZ, Some(bytes))
                .ok()
                .context("set HKCU Run SonicCoreUI")
        }
    } else {
        unsafe {
            let _ = RegDeleteValueW(hkey, PCWSTR(val.as_ptr()));
        }
        Ok(())
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    res
}
