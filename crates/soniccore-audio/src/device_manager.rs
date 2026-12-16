use crate::policy::{set_default_audio_endpoint, set_device_format};
use crate::wasapi::classify_soniccore_virtual;
use soniccore_common::config::SonicCoreConfig;
use soniccore_common::{
    device_auto_rank, is_third_party_virtual_device, AudioDeviceInfo, FallbackMode, VirtualEndpoint,
};

#[derive(Debug, Default)]
pub struct ResolvedRoutingTargets {
    pub physical_output_id: Option<String>,
    pub physical_input_id: Option<String>,
    pub virtual_endpoints: [Option<String>; 5],
}

pub fn resolve_targets(devices: &[AudioDeviceInfo], cfg: &SonicCoreConfig) -> ResolvedRoutingTargets {
    let mut res = ResolvedRoutingTargets::default();

    for d in devices {
        if d.is_active && d.is_soniccore_virtual {
            if let Some(ep) = d.virtual_endpoint.or_else(|| classify_soniccore_virtual(&d.name)) {
                res.virtual_endpoints[ep.index()] = Some(d.id.clone());
            }
        }
    }

    let physical_outputs: Vec<&AudioDeviceInfo> = devices
        .iter()
        .filter(|d| !d.is_input && d.is_active && !d.is_soniccore_virtual)
        .collect();
    let physical_inputs: Vec<&AudioDeviceInfo> = devices
        .iter()
        .filter(|d| d.is_input && d.is_active && !d.is_soniccore_virtual)
        .collect();

    res.physical_output_id = pick_best_device(
        &physical_outputs,
        cfg.channels[soniccore_common::ChannelId::Game.index()].device_id.as_deref(),
        &cfg.device_manager.output_priority,
        &cfg.device_manager.output_excluded,
        cfg.device_manager.fallback_mode,
    );

    res.physical_input_id = pick_best_device(
        &physical_inputs,
        cfg.channels[soniccore_common::ChannelId::Mic.index()].device_id.as_deref(),
        &cfg.device_manager.input_priority,
        &cfg.device_manager.input_excluded,
        cfg.device_manager.fallback_mode,
    );

    res
}

fn pick_best_device(
    active_physical: &[&AudioDeviceInfo],
    preferred_id: Option<&str>,
    priority: &[String],
    excluded: &[String],
    fallback_mode: FallbackMode,
) -> Option<String> {
    let available: Vec<&&AudioDeviceInfo> = active_physical
        .iter()
        .filter(|d| !excluded.contains(&d.id))
        .collect();

    if let Some(pref) = preferred_id {
        if available.iter().any(|d| d.id == pref) {
            return Some(pref.to_string());
        }
        if fallback_mode == FallbackMode::Manual {
            return None;
        }
    }

    for prio_id in priority {
        if available.iter().any(|d| d.id == *prio_id) {
            return Some(prio_id.clone());
        }
    }

    if let Some(def) = available
        .iter()
        .find(|d| d.is_default && !is_third_party_virtual_device(&d.name))
    {
        return Some(def.id.clone());
    }

    if let Some(best_hw) = available
        .iter()
        .filter(|d| !is_third_party_virtual_device(&d.name))
        .min_by_key(|d| device_auto_rank(&d.name, d.is_input))
    {
        return Some(best_hw.id.clone());
    }

    if let Some(def) = available.iter().find(|d| d.is_default) {
        return Some(def.id.clone());
    }

    available.first().map(|d| d.id.clone())
}

pub fn cycle_device(
    devices: &[AudioDeviceInfo],
    current_id: Option<&str>,
    is_input: bool,
    excluded: &[String],
    forward: bool,
) -> Option<String> {
    let list: Vec<&AudioDeviceInfo> = devices
        .iter()
        .filter(|d| d.is_input == is_input && d.is_active && !d.is_soniccore_virtual && !excluded.contains(&d.id))
        .collect();
    if list.is_empty() {
        return None;
    }
    let idx = current_id
        .and_then(|cur| list.iter().position(|d| d.id == cur))
        .unwrap_or(0);
    let next = if forward {
        (idx + 1) % list.len()
    } else if idx == 0 {
        list.len() - 1
    } else {
        idx - 1
    };
    Some(list[next].id.clone())
}

/// Applies Windows default routing (`Game`/`Mic`) and configured channel format for one virtual endpoint.
pub fn apply_virtual_endpoint_init(ep: VirtualEndpoint, endpoint_id: &str, cfg: &SonicCoreConfig) {
    if cfg.device_manager.fallback_on_boot
        && (ep == VirtualEndpoint::Game || ep == VirtualEndpoint::Mic)
    {
        let _ = set_default_audio_endpoint(endpoint_id);
    }
    if let Some(fmt) = cfg
        .device_manager
        .channel_formats
        .iter()
        .find(|f| f.endpoint == ep)
    {
        let _ = set_device_format(endpoint_id, fmt.sample_rate, fmt.bit_depth, fmt.channels);
    }
}

/// Ensures Windows default multimedia/comms playback & capture point to SonicCore virtual channels when driver is active
pub fn apply_virtual_defaults_and_formats(targets: &ResolvedRoutingTargets, cfg: &SonicCoreConfig) {
    for ep in VirtualEndpoint::ALL {
        if let Some(id) = &targets.virtual_endpoints[ep.index()] {
            apply_virtual_endpoint_init(ep, id, cfg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_dev(id: &str, name: &str, is_input: bool, is_default: bool, is_virt: bool) -> AudioDeviceInfo {
        AudioDeviceInfo {
            id: id.into(),
            name: name.into(),
            is_input,
            is_active: true,
            is_default,
            is_soniccore_virtual: is_virt,
            virtual_endpoint: classify_soniccore_virtual(name),
            max_channels: 2,
            sample_rate: 48000,
        }
    }

    #[test]
    fn resolves_priority_and_skips_excluded_and_virtual() {
        let mut cfg = SonicCoreConfig::default();
        cfg.device_manager.output_priority = vec!["headset".into(), "speakers".into()];
        cfg.device_manager.output_excluded = vec!["headset".into()];

        let devs = vec![
            mk_dev("sc_game", "SonicCore Game", false, true, true),
            mk_dev("headset", "Headset", false, false, false),
            mk_dev("speakers", "Speakers", false, false, false),
            mk_dev("mic1", "USB Mic", true, true, false),
        ];

        let t = resolve_targets(&devs, &cfg);
        assert_eq!(t.physical_output_id.as_deref(), Some("speakers"));
        assert_eq!(t.physical_input_id.as_deref(), Some("mic1"));
        assert_eq!(t.virtual_endpoints[VirtualEndpoint::Game.index()].as_deref(), Some("sc_game"));
    }

    #[test]
    fn prefers_physical_headphones_over_virtual_cables_and_digital() {
        let cfg = SonicCoreConfig::default();
        let devs = vec![
            mk_dev("cable", "CABLE In 16ch (VB-Audio Virtual Cable)", false, false, false),
            mk_dev("spdif", "Realtek Digital Output (Realtek(R) Audio)", false, false, false),
            mk_dev("sonar", "SteelSeries Sonar - Gaming (SteelSeries Sonar Virtual Audio Device)", false, true, false),
            mk_dev("buds", "Наушники (realme Buds T500 Pro)", false, false, false),
            mk_dev("v_mic", "Микрофон (WO Mic Device)", true, false, false),
            mk_dev("io_mic", "Микрофон (IO Mike)", true, false, false),
        ];

        let t = resolve_targets(&devs, &cfg);
        assert_eq!(t.physical_output_id.as_deref(), Some("buds"));
        assert_eq!(t.physical_input_id.as_deref(), Some("io_mic"));
    }

    #[test]
    fn resolves_virtual_endpoint_from_interface_even_when_name_is_localized() {
        let mut dev = mk_dev(
            "sc_chat_raw",
            "Динамики (SonicCore Virtual Audio Device)",
            false,
            false,
            true,
        );
        dev.virtual_endpoint = Some(VirtualEndpoint::Chat);
        let t = resolve_targets(&[dev], &SonicCoreConfig::default());
        assert_eq!(t.virtual_endpoints[VirtualEndpoint::Chat.index()].as_deref(), Some("sc_chat_raw"));
    }
}
