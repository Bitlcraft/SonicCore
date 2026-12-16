use crossbeam_channel::Receiver;
use soniccore_audio::device_manager::{
    apply_virtual_endpoint_init, cycle_device, resolve_targets, ResolvedRoutingTargets,
};
use soniccore_audio::driver_client::DriverClient;
use soniccore_audio::hotkeys::HotkeyManager;
use soniccore_audio::policy::{set_app_audio_endpoint, set_default_audio_endpoint};
use soniccore_audio::wasapi::{
    enumerate_audio_sessions, enumerate_devices, enumerate_running_exe_names, to_wide, ComGuard,
    EndpointVolumeCache, WasapiCaptureStream, WasapiRenderStream,
};
use soniccore_common::config::{load_config, save_config, SonicCoreConfig};
use soniccore_common::ipc::{wake_ipc_server, IpcPipeServer, IpcRequest, IpcResponse};
use soniccore_common::shm::{
    decode_sample_u32, encode_sample_u32, mic_wire_format, SampleFormat, SonicCoreExchangeRequest,
    SonicCoreExchangeResponse, SONICCORE_EXCHANGE_MAX_FRAMES,
};
use soniccore_common::{
    AppRoutingRule, AudioDeviceInfo, AudioSessionInfo, ChannelId, HotkeyAction, LiveTelemetry,
    VirtualEndpoint,
};
use soniccore_dsp::SonicCoreDspEngine;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW;

struct SharedState {
    config: SonicCoreConfig,
    telemetry: LiveTelemetry,
    targets: ResolvedRoutingTargets,
    active_game_restore: Option<(String, ChannelId, String)>, // (exe, channel, previous_preset)
    config_generation: u64,
    user_sessions: Vec<AudioSessionInfo>,
    user_sessions_at: Option<Instant>,
    audio_cmd_tx: crossbeam_channel::Sender<AudioEngineCmd>,
    hotkey_mgr: HotkeyManager,
}

enum AudioEngineCmd {
    UpdateConfig(SonicCoreConfig),
    SetTestSample(Option<(ChannelId, String)>),
    StartMicRecord,
    PlayMicRecord,
    StopMicLoopback,
    TriggerAutoGate(ChannelId),
}

pub fn run_service_engine(shutdown: Arc<AtomicBool>) -> anyhow::Result<()> {
    let initial_cfg = load_config();
    let (audio_cmd_tx, audio_cmd_rx) = crossbeam_channel::unbounded();
    let (hotkey_mgr, hotkey_rx) = HotkeyManager::start(initial_cfg.device_manager.hotkeys.clone());

    let shared = Arc::new(Mutex::new(SharedState {
        config: initial_cfg.clone(),
        telemetry: LiveTelemetry::default(),
        targets: ResolvedRoutingTargets::default(),
        active_game_restore: None,
        config_generation: 1,
        user_sessions: Vec::new(),
        user_sessions_at: None,
        audio_cmd_tx,
        hotkey_mgr,
    }));

    // 1. Audio real-time thread
    let shared_audio = Arc::clone(&shared);
    let shut_audio = Arc::clone(&shutdown);
    let audio_handle = std::thread::Builder::new()
        .name("soniccore-audio-rt".into())
        .spawn(move || audio_worker_loop(shared_audio, audio_cmd_rx, shut_audio))?;

    // 2. Watcher thread (device enumeration, hot-plug fallback, persistent app routing, game profiles)
    let shared_watch = Arc::clone(&shared);
    let shut_watch = Arc::clone(&shutdown);
    let watch_handle = std::thread::Builder::new()
        .name("soniccore-watcher".into())
        .spawn(move || watcher_loop(shared_watch, shut_watch))?;

    // 3. Hotkey worker thread
    let shared_hk = Arc::clone(&shared);
    let shut_hk = Arc::clone(&shutdown);
    let hk_handle = std::thread::Builder::new()
        .name("soniccore-hotkey-handler".into())
        .spawn(move || hotkey_loop(shared_hk, hotkey_rx, shut_hk))?;

    // 4. Shutdown watchdog that wakes ConnectNamedPipe when SCM/Ctrl+C stops service
    let shut_wake = Arc::clone(&shutdown);
    std::thread::Builder::new()
        .name("soniccore-shutdown-wake".into())
        .spawn(move || {
            while !shut_wake.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
            }
            wake_ipc_server();
        })?;

    // 5. IPC server loop (blocks in ConnectNamedPipe at 0% CPU until client connects)
    while !shutdown.load(Ordering::Relaxed) {
        match IpcPipeServer::create_next() {
            Ok(server) => {
                if server.wait_for_client().is_err() || shutdown.load(Ordering::Relaxed) {
                    break;
                }
                let s_clone = Arc::clone(&shared);
                let shut_clone = Arc::clone(&shutdown);
                std::thread::spawn(move || {
                    let _ = server.serve_connected(|req| handle_ipc(&s_clone, &shut_clone, req));
                });
            }
            Err(e) => {
                tracing::warn!("CreateNamedPipeW failed: {e:?}");
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }

    let _ = audio_handle.join();
    let _ = watch_handle.join();
    let _ = hk_handle.join();
    Ok(())
}

fn handle_ipc(shared: &Arc<Mutex<SharedState>>, shutdown: &Arc<AtomicBool>, req: IpcRequest) -> IpcResponse {
    match req {
        IpcRequest::Ping => IpcResponse::Pong,
        IpcRequest::GetState => {
            let g = shared.lock().unwrap();
            IpcResponse::State {
                config: Box::new(g.config.clone()),
                telemetry: Box::new(g.telemetry.clone()),
            }
        }
        IpcRequest::UpdateConfig(new_cfg) => {
            let mut g = shared.lock().unwrap();
            let hk_changed = serde_json::to_string(&g.config.device_manager.hotkeys).ok()
                != serde_json::to_string(&new_cfg.device_manager.hotkeys).ok();
            g.config = new_cfg.clone();
            g.config_generation += 1;
            let _ = save_config(&g.config);
            let _ = g.audio_cmd_tx.send(AudioEngineCmd::UpdateConfig(new_cfg));
            if hk_changed {
                g.hotkey_mgr.update_bindings(g.config.device_manager.hotkeys.clone());
            }
            IpcResponse::Ack
        }
        IpcRequest::ApplyPreset { channel, preset_id } => {
            let mut g = shared.lock().unwrap();
            if g.config.apply_preset(channel, &preset_id) {
                g.config_generation += 1;
                let _ = save_config(&g.config);
                let cfg_clone = g.config.clone();
                let _ = g.audio_cmd_tx.send(AudioEngineCmd::UpdateConfig(cfg_clone));
                IpcResponse::Ack
            } else {
                IpcResponse::Error(format!("Preset '{preset_id}' not found for {channel:?}"))
            }
        }
        IpcRequest::SaveUserPreset(preset) => {
            let mut g = shared.lock().unwrap();
            if let Some(pos) = g.config.user_presets.iter().position(|p| p.id == preset.id) {
                g.config.user_presets[pos] = preset.clone();
            } else {
                g.config.user_presets.push(preset.clone());
            }
            let _ = g.config.apply_preset(preset.channel, &preset.id);
            g.config_generation += 1;
            let _ = save_config(&g.config);
            let cfg_clone = g.config.clone();
            let _ = g.audio_cmd_tx.send(AudioEngineCmd::UpdateConfig(cfg_clone));
            IpcResponse::Ack
        }
        IpcRequest::DeleteUserPreset(id) => {
            let mut g = shared.lock().unwrap();
            g.config.user_presets.retain(|p| p.id != id);
            for favs in g.config.favorites.values_mut() {
                favs.retain(|f| f != &id);
            }
            g.config_generation += 1;
            let _ = save_config(&g.config);
            IpcResponse::Ack
        }
        IpcRequest::ToggleFavorite { channel, preset_id } => {
            let mut g = shared.lock().unwrap();
            g.config.toggle_favorite(channel, &preset_id);
            let _ = save_config(&g.config);
            IpcResponse::Ack
        }
        IpcRequest::RouteApp {
            pid,
            exe_name,
            target,
            pin_rule,
        } => {
            let mut g = shared.lock().unwrap();
            let exe_lower = exe_name.to_ascii_lowercase();
            let is_capture = target == Some(VirtualEndpoint::Mic);
            let dev_id = target.and_then(|ep| g.targets.virtual_endpoints[ep.index()].clone());

            if target.is_some() && dev_id.is_none() {
                return IpcResponse::Error("SonicCore virtual audio endpoint not available".into());
            }

            if let Err(e) = set_app_audio_endpoint(pid, is_capture, dev_id.as_deref()) {
                tracing::warn!("set_app_audio_endpoint({pid}, {exe_lower}) warning: {e:?}");
            }

            if pin_rule {
                g.config.routing_rules.retain(|r| r.exe_name != exe_lower);
                if let Some(ep) = target {
                    g.config.routing_rules.push(AppRoutingRule {
                        exe_name: exe_lower,
                        target: ep,
                        pinned: true,
                    });
                }
                let _ = save_config(&g.config);
            }
            IpcResponse::Ack
        }
        IpcRequest::SyncUserSessions(user_sess) => {
            let mut g = shared.lock().unwrap();
            g.user_sessions = user_sess;
            g.user_sessions_at = Some(Instant::now());
            let merged = merge_sessions(&g.user_sessions, &[]);
            g.telemetry.sessions = merged.clone();
            apply_game_profile_switch(&mut g, &merged, &[]);
            IpcResponse::Ack
        }
        IpcRequest::ExecuteHotkey(action) => {
            apply_hotkey_action(shared, action);
            IpcResponse::Ack
        }
        IpcRequest::SetVirtualDefaults => {
            let _com = ComGuard::init_mta();
            let g = shared.lock().unwrap();
            let game = g.targets.virtual_endpoints[VirtualEndpoint::Game.index()].clone();
            let mic = g.targets.virtual_endpoints[VirtualEndpoint::Mic.index()].clone();
            drop(g);
            if let Some(id) = game {
                let _ = set_default_audio_endpoint(&id);
            }
            if let Some(id) = mic {
                let _ = set_default_audio_endpoint(&id);
            }
            IpcResponse::Ack
        }
        IpcRequest::PlayTestSample { channel, sample_id } => {
            let g = shared.lock().unwrap();
            let payload = sample_id.map(|s| (channel, s));
            let _ = g.audio_cmd_tx.send(AudioEngineCmd::SetTestSample(payload));
            IpcResponse::Ack
        }
        IpcRequest::ToggleMicLoopback {
            start_recording,
            play_recording,
        } => {
            let g = shared.lock().unwrap();
            let cmd = if start_recording {
                AudioEngineCmd::StartMicRecord
            } else if play_recording {
                AudioEngineCmd::PlayMicRecord
            } else {
                AudioEngineCmd::StopMicLoopback
            };
            let _ = g.audio_cmd_tx.send(cmd);
            IpcResponse::Ack
        }
        IpcRequest::TriggerAutoGateCalibration(ch) => {
            let g = shared.lock().unwrap();
            let _ = g.audio_cmd_tx.send(AudioEngineCmd::TriggerAutoGate(ch));
            IpcResponse::Ack
        }
        IpcRequest::RefreshDevices => {
            drop(shared.lock().unwrap());
            IpcResponse::Ack
        }
        IpcRequest::ShutdownService => {
            shutdown.store(true, Ordering::Relaxed);
            IpcResponse::Ack
        }
    }
}

fn audio_worker_loop(
    shared: Arc<Mutex<SharedState>>,
    cmd_rx: Receiver<AudioEngineCmd>,
    shutdown: Arc<AtomicBool>,
) {
    let _com = ComGuard::init_mta();
    let pro_audio = to_wide("Pro Audio");
    let mut task_idx = 0_u32;
    unsafe {
        let _ = AvSetMmThreadCharacteristicsW(PCWSTR(pro_audio.as_ptr()), &mut task_idx);
    }

    let initial_cfg = shared.lock().unwrap().config.clone();
    let mut dsp = SonicCoreDspEngine::new(initial_cfg);

    let mut req = Box::new(SonicCoreExchangeRequest::default());
    let mut resp = Box::new(SonicCoreExchangeResponse::default());

    let mut decoded_game = Vec::<f32>::with_capacity(SONICCORE_EXCHANGE_MAX_FRAMES * 8);
    let mut decoded_chat = Vec::<f32>::with_capacity(SONICCORE_EXCHANGE_MAX_FRAMES * 2);
    let mut decoded_media = Vec::<f32>::with_capacity(SONICCORE_EXCHANGE_MAX_FRAMES * 8);
    let mut decoded_aux = Vec::<f32>::with_capacity(SONICCORE_EXCHANGE_MAX_FRAMES * 8);
    let mut mix_out = Vec::<f32>::with_capacity(SONICCORE_EXCHANGE_MAX_FRAMES * 2);
    let mut mic_in_raw = Vec::<f32>::with_capacity(2048);
    let mut mic_out = Vec::<f32>::with_capacity(2048);

    let mut driver: Option<DriverClient> = DriverClient::open().ok();
    let mut last_driver_probe = Instant::now();

    let mut render_stream: Option<WasapiRenderStream> = None;
    let mut capture_stream: Option<WasapiCaptureStream> = None;
    let mut current_out_id: Option<String> = None;
    let mut current_in_id: Option<String> = None;
    let mut current_exclusive = false;
    let mut out_stream_err: Option<String> = None;
    let mut last_out_retry = Instant::now() - Duration::from_secs(5);
    let mut last_in_retry = Instant::now() - Duration::from_secs(5);
    let mut last_telemetry_push = Instant::now();

    while !shutdown.load(Ordering::Relaxed) {
        // 1. Drain engine commands
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                AudioEngineCmd::UpdateConfig(cfg) => dsp.update_config(cfg),
                AudioEngineCmd::SetTestSample(s) => dsp.set_test_sample(s),
                AudioEngineCmd::StartMicRecord => dsp.start_mic_recording(),
                AudioEngineCmd::PlayMicRecord => dsp.play_mic_recording(),
                AudioEngineCmd::StopMicLoopback => dsp.stop_mic_loopback(),
                AudioEngineCmd::TriggerAutoGate(ch) => dsp.trigger_auto_gate_calibration(ch),
            }
        }

        // 2. Check target physical devices
        let (want_out_id, want_in_id, want_exclusive) = {
            let g = shared.lock().unwrap();
            (
                g.targets.physical_output_id.clone(),
                g.targets.physical_input_id.clone(),
                g.config.device_manager.wasapi_exclusive,
            )
        };

        let out_changed = current_out_id != want_out_id || current_exclusive != want_exclusive;
        if out_changed || (render_stream.is_none() && last_out_retry.elapsed() >= Duration::from_millis(1000)) {
            // Always close any previous output stream BEFORE reopening (critical for Exclusive -> Shared)
            drop(render_stream.take());
            last_out_retry = Instant::now();
            match WasapiRenderStream::open(want_out_id.as_deref(), want_exclusive) {
                Ok(rs) => {
                    render_stream = Some(rs);
                    out_stream_err = None;
                }
                Err(e) => {
                    out_stream_err = Some(format!("{e:#}"));
                    tracing::warn!("WasapiRenderStream::open failed: {e:#}");
                }
            }
            current_out_id = want_out_id.clone();
            current_exclusive = want_exclusive;
        }
        let in_changed = current_in_id != want_in_id;
        if in_changed || (capture_stream.is_none() && last_in_retry.elapsed() >= Duration::from_millis(1000)) {
            drop(capture_stream.take());
            last_in_retry = Instant::now();
            capture_stream = WasapiCaptureStream::open(want_in_id.as_deref()).ok();
            current_in_id = want_in_id.clone();
        }

        // 3. Probe kernel driver connection if offline
        if driver.is_none() && last_driver_probe.elapsed() >= Duration::from_millis(1500) {
            driver = DriverClient::open().ok();
            last_driver_probe = Instant::now();
        }

        // 4. Wait for WASAPI output clock (or 5ms fallback tick)
        let out_rate = if let Some(rs) = &render_stream {
            rs.wait_ready(25);
            rs.sample_rate
        } else {
            std::thread::sleep(Duration::from_millis(5));
            48000
        };

        let loop_start = Instant::now();

        // 5. Capture & process physical Mic -> prepare next ExchangeRequest
        req.mic_frames = 0;
        let mic_st = unsafe {
            std::ptr::addr_of!(resp.endpoints)
                .cast::<soniccore_common::shm::SonicCoreEndpointStatus>()
                .add(VirtualEndpoint::Mic.index())
                .read_unaligned()
        };
        let mic_ep_rate = mic_st.sample_rate.max(48000);
        let mic_ep_fmt = SampleFormat::from_u16(mic_st.sample_format);
        let mic_wire_fmt = mic_wire_format(mic_ep_fmt);

        if let Some(cs) = &capture_stream {
            if cs.read_stereo(&mut mic_in_raw).is_err() {
                capture_stream = None;
            } else if !mic_in_raw.is_empty() {
                dsp.process_mic_chain(&mic_in_raw, cs.sample_rate, mic_ep_rate, &mut mic_out);
                let captured_frames = mic_out.len() / 2;
                // Prime 5ms cushion on Mic stream startup so 5ms DPC capture ticks never hit 0 fill
                let lead_silence = if mic_st.active != 0 && mic_st.ring_fill_frames == 0 {
                    240.min(SONICCORE_EXCHANGE_MAX_FRAMES.saturating_sub(captured_frames))
                } else {
                    0
                };
                let mic_frames = (lead_silence + captured_frames).min(SONICCORE_EXCHANGE_MAX_FRAMES);
                req.mic_frames = mic_frames as u32;
                req.mic_channels = 2;
                req.mic_sample_rate = mic_ep_rate;
                req.mic_sample_format = mic_wire_fmt as u32;
                let mic_ptr = std::ptr::addr_of_mut!(req.mic_data).cast::<u32>();
                for f in 0..lead_silence {
                    unsafe {
                        mic_ptr.add(f * 2).write_unaligned(encode_sample_u32(0.0, mic_wire_fmt));
                        mic_ptr.add(f * 2 + 1).write_unaligned(encode_sample_u32(0.0, mic_wire_fmt));
                    }
                }
                for f in 0..(mic_frames - lead_silence) {
                    unsafe {
                        mic_ptr
                            .add((lead_silence + f) * 2)
                            .write_unaligned(encode_sample_u32(mic_out[f * 2], mic_wire_fmt));
                        mic_ptr
                            .add((lead_silence + f) * 2 + 1)
                            .write_unaligned(encode_sample_u32(mic_out[f * 2 + 1], mic_wire_fmt));
                    }
                }
            }
        }

        // 6. Exchange audio with SonicCoreVad.sys (up to 2 passes if a 96kHz ring exceeded 1024 frames)
        let hw_avail_frames = if let Some(rs) = &render_stream {
            rs.available_frames().unwrap_or(0)
        } else {
            (out_rate / 100) as u32
        };

        let ep_ptr = std::ptr::addr_of!(resp.endpoints).cast::<soniccore_common::shm::SonicCoreEndpointStatus>();
        let max_read_ptr = std::ptr::addr_of_mut!(req.max_read_frames).cast::<u32>();
        for i in 0..4 {
            let ep_st = unsafe { ep_ptr.add(i).read_unaligned() };
            let to_read = if ep_st.active != 0 || ep_st.ring_fill_frames > 0 {
                SONICCORE_EXCHANGE_MAX_FRAMES as u32
            } else {
                0
            };
            unsafe {
                max_read_ptr.add(i).write_unaligned(to_read);
            }
        }

        let mut driver_ok = false;
        if let Some(drv) = &driver {
            if drv.exchange_audio(&req, &mut resp).is_ok() {
                driver_ok = true;
            } else {
                driver = None;
            }
        }

        // 7. Decode playback channels + compute closed-loop drift PI ratio
        let mut in_ch = [2_usize; 4];
        let mut in_rates = [48000_u32; 4];
        let mut drift = [1.0_f64; 4];

        decoded_game.clear();
        decoded_chat.clear();
        decoded_media.clear();
        decoded_aux.clear();

        if driver_ok {
            let mut dsts: [&mut Vec<f32>; 4] = [
                &mut decoded_game,
                &mut decoded_chat,
                &mut decoded_media,
                &mut decoded_aux,
            ];
            let mut last_fills = [0_u32; 4];
            let saturated = decode_playback_exchange(
                &resp,
                &mut dsts,
                &mut in_ch,
                &mut in_rates,
                &mut last_fills,
            );
            let need_follow_up = saturated.iter().any(|&s| s);

            if need_follow_up {
                if let Some(drv) = &driver {
                    req.mic_frames = 0;
                    for i in 0..4 {
                        unsafe {
                            max_read_ptr.add(i).write_unaligned(if saturated[i] {
                                SONICCORE_EXCHANGE_MAX_FRAMES as u32
                            } else {
                                0
                            });
                        }
                    }
                    if drv.exchange_audio(&req, &mut resp).is_ok() {
                        let mut dummy_ch = [2_usize; 4];
                        let mut dummy_sr = [48000_u32; 4];
                        let mut follow_fills = [0_u32; 4];
                        let _ = decode_playback_exchange(
                            &resp,
                            &mut dsts,
                            &mut dummy_ch,
                            &mut dummy_sr,
                            &mut follow_fills,
                        );
                        for i in 0..4 {
                            if saturated[i] {
                                last_fills[i] = follow_fills[i];
                            }
                        }
                    }
                }
            }

            let target_buf = out_rate as f64 * 0.016;
            for i in 0..4 {
                let sr = in_rates[i];
                let queued_out = dsp.playback_buffered_frames(i) as f64
                    + (last_fills[i] as f64 * out_rate as f64 / sr as f64);
                let err = queued_out - target_buf;
                drift[i] = (1.0 + (err / out_rate as f64) * 0.06).clamp(0.995, 1.005);
            }
        }

        // 8. Run DSP mix -> physical output (match exact WASAPI available frame count; 0 dropped frames)
        mix_out.resize(hw_avail_frames as usize * 2, 0.0);
        dsp.process_playback_mix(
            [&decoded_game, &decoded_chat, &decoded_media, &decoded_aux],
            in_ch,
            in_rates,
            drift,
            out_rate,
            &mut mix_out,
        );

        if hw_avail_frames > 0 {
            if let Some(rs) = &render_stream {
                if rs.write_stereo(&mix_out).is_err() {
                    render_stream = None;
                }
            }
        }

        let elapsed_us = loop_start.elapsed().as_micros() as f32;

        // 9. Update telemetry snapshot (~30 Hz)
        if last_telemetry_push.elapsed() >= Duration::from_millis(33) {
            last_telemetry_push = Instant::now();
            let snap = dsp.telemetry_snapshot();
            let mut g = shared.lock().unwrap();
            g.telemetry.channel_peaks = snap.channel_peaks;
            g.telemetry.channel_lufs = snap.channel_lufs;
            g.telemetry.waveform_chat = snap.waveform_chat;
            g.telemetry.waveform_mic = snap.waveform_mic;
            g.telemetry.ai_active_engine = snap.ai_active_engine;
            g.telemetry.onnx_model_info = snap.onnx_model_info;
            g.telemetry.onnx_model_bytes = snap.onnx_model_bytes;
            g.telemetry.driver_connected = driver_ok;
            for i in 0..5 {
                let st = unsafe { ep_ptr.add(i).read_unaligned() };
                g.telemetry.driver_endpoints_active[i] = driver_ok && st.active != 0;
                g.telemetry.driver_xruns[i] = if driver_ok { st.xruns } else { 0 };
            }
            g.telemetry.active_output_device = current_out_id.clone();
            g.telemetry.active_input_device = current_in_id.clone();
            g.telemetry.output_stream_error = out_stream_err.clone();
            g.telemetry.test_sample_playing = snap.test_sample_playing;
            g.telemetry.mic_loopback_state = snap.mic_loopback_state;
            g.telemetry.cpu_dsp_percent = (elapsed_us / 100.0).min(99.0);
            g.telemetry.latency_ms = if render_stream.is_none() {
                0.0
            } else if want_exclusive {
                3.5
            } else {
                10.0
            };

            if let Some((ch, db)) = snap.auto_gate_computed_db {
                g.telemetry.auto_gate_computed_db = Some(db);
                g.config.channels[ch.index()].voice.noise_gate_threshold_db = db;
                let _ = save_config(&g.config);
                let cfg_clone = g.config.clone();
                let _ = g.audio_cmd_tx.send(AudioEngineCmd::UpdateConfig(cfg_clone));
            }
        }
    }
}

fn decode_playback_exchange(
    resp: &SonicCoreExchangeResponse,
    dsts: &mut [&mut Vec<f32>; 4],
    in_ch: &mut [usize; 4],
    in_rates: &mut [u32; 4],
    ring_fills: &mut [u32; 4],
) -> [bool; 4] {
    let ep_ptr = std::ptr::addr_of!(resp.endpoints).cast::<soniccore_common::shm::SonicCoreEndpointStatus>();
    let rf_ptr = std::ptr::addr_of!(resp.read_frames).cast::<u32>();
    let ptrs: [*const u32; 4] = [
        std::ptr::addr_of!(resp.game_data).cast::<u32>(),
        std::ptr::addr_of!(resp.chat_data).cast::<u32>(),
        std::ptr::addr_of!(resp.media_data).cast::<u32>(),
        std::ptr::addr_of!(resp.aux_data).cast::<u32>(),
    ];
    let max_lens: [usize; 4] = [
        SONICCORE_EXCHANGE_MAX_FRAMES * 8,
        SONICCORE_EXCHANGE_MAX_FRAMES * 2,
        SONICCORE_EXCHANGE_MAX_FRAMES * 8,
        SONICCORE_EXCHANGE_MAX_FRAMES * 8,
    ];
    let mut saturated = [false; 4];

    for i in 0..4 {
        let st = unsafe { ep_ptr.add(i).read_unaligned() };
        let ch = (st.channels as usize).clamp(1, 8);
        let sr = st.sample_rate.clamp(44100, 96000);
        let fmt = SampleFormat::from_u16(st.sample_format);
        let frames = unsafe { rf_ptr.add(i).read_unaligned() as usize }.min(SONICCORE_EXCHANGE_MAX_FRAMES);

        in_ch[i] = ch;
        in_rates[i] = sr;
        ring_fills[i] = st.ring_fill_frames;
        saturated[i] = frames == SONICCORE_EXCHANGE_MAX_FRAMES && st.ring_fill_frames > 0;

        let count = (frames * ch).min(max_lens[i]);
        if count > 0 {
            dsts[i].reserve(count);
            let base = ptrs[i];
            for k in 0..count {
                let w = unsafe { base.add(k).read_unaligned() };
                dsts[i].push(decode_sample_u32(w, fmt));
            }
        }
    }

    saturated
}

struct VirtualVolumeSyncState {
    last_win: [Option<(f32, bool)>; 5],
    last_cfg: [Option<(f32, bool)>; 5],
    vols: EndpointVolumeCache,
    pending_save: bool,
    last_change_at: Instant,
}

impl VirtualVolumeSyncState {
    fn new() -> Self {
        Self {
            last_win: [None; 5],
            last_cfg: [None; 5],
            vols: EndpointVolumeCache::new(),
            pending_save: false,
            last_change_at: Instant::now(),
        }
    }

    fn step(&mut self, shared: &Arc<Mutex<SharedState>>) {
        let (ep_ids, cfg_vals) = {
            let g = shared.lock().unwrap();
            let mut vals = [(1.0_f32, false); 5];
            for ep in VirtualEndpoint::ALL {
                let c = &g.config.channels[ep.to_channel_id().index()];
                vals[ep.index()] = (c.volume.clamp(0.0, 1.0), c.muted);
            }
            (g.targets.virtual_endpoints.clone(), vals)
        };

        let mut updates_from_win: Vec<(usize, ChannelId, f32, bool, (f32, bool))> = Vec::new();

        for ep in VirtualEndpoint::ALL {
            let idx = ep.index();
            let Some(ref dev_id) = ep_ids[idx] else {
                self.last_win[idx] = None;
                self.last_cfg[idx] = None;
                self.vols.invalidate(idx);
                continue;
            };
            let (cfg_v, cfg_m) = cfg_vals[idx];

            if self.last_win[idx].is_none() {
                let Ok((win_v, win_m)) = self.vols.get_volume(idx, dev_id) else {
                    continue;
                };
                if (cfg_v - 1.0).abs() < 0.005 && !cfg_m && (win_v < 0.99 || win_m) {
                    updates_from_win.push((idx, ep.to_channel_id(), win_v, win_m, (cfg_v, cfg_m)));
                    self.last_win[idx] = Some((win_v, win_m));
                    self.last_cfg[idx] = Some((win_v, win_m));
                } else {
                    if (win_v - cfg_v).abs() > 0.006 || win_m != cfg_m {
                        let _ = self.vols.set_volume(idx, dev_id, cfg_v, cfg_m);
                    }
                    self.last_win[idx] = Some((cfg_v, cfg_m));
                    self.last_cfg[idx] = Some((cfg_v, cfg_m));
                }
                continue;
            }

            let prev_cfg = self.last_cfg[idx].unwrap_or((cfg_v, cfg_m));
            let prev_win = self.last_win[idx].unwrap_or((cfg_v, cfg_m));
            let cfg_changed = (cfg_v - prev_cfg.0).abs() > 0.002 || cfg_m != prev_cfg.1;

            if cfg_changed {
                if self.vols.set_volume(idx, dev_id, cfg_v, cfg_m).is_ok() {
                    self.last_win[idx] = Some((cfg_v, cfg_m));
                }
                self.last_cfg[idx] = Some((cfg_v, cfg_m));
            } else if let Ok((win_v, win_m)) = self.vols.get_volume(idx, dev_id) {
                if (win_v - prev_win.0).abs() > 0.006 || win_m != prev_win.1 {
                    updates_from_win.push((idx, ep.to_channel_id(), win_v, win_m, prev_cfg));
                    self.last_win[idx] = Some((win_v, win_m));
                    self.last_cfg[idx] = Some((win_v, win_m));
                }
            }
        }

        if !updates_from_win.is_empty() {
            let mut g = shared.lock().unwrap();
            let mut any_applied = false;
            for (idx, ch, win_v, win_m, expected_prev) in updates_from_win {
                let c = &mut g.config.channels[ch.index()];
                // Do not overwrite if UI concurrently moved the fader inside this 80ms tick
                if (c.volume - expected_prev.0).abs() < 0.002 && c.muted == expected_prev.1 {
                    c.volume = win_v;
                    c.muted = win_m;
                    any_applied = true;
                } else {
                    self.last_cfg[idx] = Some((c.volume, c.muted));
                }
            }
            if any_applied {
                g.config_generation += 1;
                let cfg_clone = g.config.clone();
                let _ = g.audio_cmd_tx.send(AudioEngineCmd::UpdateConfig(cfg_clone));
                self.pending_save = true;
                self.last_change_at = Instant::now();
            }
        }

        if self.pending_save && self.last_change_at.elapsed() >= Duration::from_millis(450) {
            self.pending_save = false;
            let cfg_snap = shared.lock().unwrap().config.clone();
            let _ = save_config(&cfg_snap);
        }
    }
}

fn merge_sessions(user: &[AudioSessionInfo], svc: &[AudioSessionInfo]) -> Vec<AudioSessionInfo> {
    let mut out = Vec::with_capacity(user.len() + svc.len());
    let mut seen = std::collections::HashSet::new();
    for s in user.iter().chain(svc.iter()) {
        let key = (s.pid, s.is_capture, s.routed_to.map(|e| e as u8));
        if seen.insert(key) {
            out.push(s.clone());
        }
    }
    out.sort_by(|a, b| a.display_name.cmp(&b.display_name));
    out
}

fn apply_game_profile_switch(
    g: &mut SharedState,
    sessions: &[AudioSessionInfo],
    running_exes: &[String],
) {
    let matched_rule = g
        .config
        .game_profiles
        .iter()
        .find(|gp| {
            gp.enabled
                && (sessions.iter().any(|s| s.exe_name == gp.exe_name)
                    || running_exes.iter().any(|exe| exe == &gp.exe_name))
        })
        .cloned();

    match (&g.active_game_restore.clone(), matched_rule) {
        (None, Some(gp)) => {
            let prev_id = g.config.channels[gp.channel.index()].active_preset_id.clone();
            if g.config.apply_preset(gp.channel, &gp.preset_id) {
                g.active_game_restore = Some((gp.exe_name.clone(), gp.channel, prev_id));
                g.telemetry.active_game_profile = Some(gp.exe_name);
                let cfg_clone = g.config.clone();
                let _ = g.audio_cmd_tx.send(AudioEngineCmd::UpdateConfig(cfg_clone));
            }
        }
        (Some((active_exe, ch, prev_id)), None) => {
            let _ = g.config.apply_preset(*ch, prev_id);
            tracing::info!("Restored preset {prev_id} after {active_exe} exited");
            g.active_game_restore = None;
            g.telemetry.active_game_profile = None;
            let cfg_clone = g.config.clone();
            let _ = g.audio_cmd_tx.send(AudioEngineCmd::UpdateConfig(cfg_clone));
        }
        _ => {}
    }
}

fn watcher_loop(shared: Arc<Mutex<SharedState>>, shutdown: Arc<AtomicBool>) {
    let _com = ComGuard::init_mta();
    let mut applied_ep_init = [false; 5];
    let mut vol_sync = VirtualVolumeSyncState::new();

    while !shutdown.load(Ordering::Relaxed) {
        let show_all = shared.lock().unwrap().config.device_manager.show_all_devices;
        let devices: Vec<AudioDeviceInfo> = enumerate_devices(show_all).unwrap_or_default();
        let svc_sessions: Vec<AudioSessionInfo> = enumerate_audio_sessions().unwrap_or_default();
        let running_exes: Vec<String> = enumerate_running_exe_names();

        let (cfg_snapshot, targets, sessions) = {
            let mut g = shared.lock().unwrap();
            let targets = resolve_targets(&devices, &g.config);
            let fresh_user = g
                .user_sessions_at
                .is_some_and(|at| at.elapsed() < Duration::from_secs(5));
            let merged = if fresh_user {
                merge_sessions(&g.user_sessions, &svc_sessions)
            } else {
                svc_sessions
            };
            g.telemetry.devices = devices;
            g.telemetry.sessions = merged.clone();
            g.targets = targets;
            let resolved_targets = resolve_targets(&g.telemetry.devices, &g.config);
            g.targets = resolved_targets;
            apply_game_profile_switch(&mut g, &merged, &running_exes);
            (
                g.config.clone(),
                resolve_targets(&g.telemetry.devices, &g.config),
                merged,
            )
        };

        // Ensure each virtual endpoint gets its format and Windows defaults as it comes online
        if !applied_ep_init.iter().all(|&done| done) {
            for ep in VirtualEndpoint::ALL {
                let idx = ep.index();
                if applied_ep_init[idx] {
                    continue;
                }
                if let Some(ep_id) = &targets.virtual_endpoints[idx] {
                    apply_virtual_endpoint_init(ep, ep_id, &cfg_snapshot);
                    applied_ep_init[idx] = true;
                }
            }
        }

        // Enforce persistent per-app routing rules for Session 0 fallback
        for sess in &sessions {
            if let Some(rule) = cfg_snapshot.routing_rules.iter().find(|r| r.pinned && r.exe_name == sess.exe_name) {
                if sess.routed_to != Some(rule.target) {
                    if let Some(dev_id) = &targets.virtual_endpoints[rule.target.index()] {
                        let is_cap = rule.target == VirtualEndpoint::Mic;
                        if sess.is_capture == is_cap {
                            let _ = set_app_audio_endpoint(sess.pid, is_cap, Some(dev_id));
                        }
                    }
                }
            }
        }

        for _ in 0..15 {
            if shutdown.load(Ordering::Relaxed) {
                break;
            }
            vol_sync.step(&shared);
            std::thread::sleep(Duration::from_millis(80));
        }
    }
}

fn hotkey_loop(shared: Arc<Mutex<SharedState>>, rx: Receiver<HotkeyAction>, shutdown: Arc<AtomicBool>) {
    while !shutdown.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(action) => apply_hotkey_action(&shared, action),
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn apply_hotkey_action(shared: &Arc<Mutex<SharedState>>, action: HotkeyAction) {
    let mut g = shared.lock().unwrap();
    let step = 0.05_f32;
    let cm_step = 0.1_f32;

    match action {
        HotkeyAction::MasterVolUp => adjust_vol(&mut g.config, ChannelId::Master, step),
        HotkeyAction::MasterVolDown => adjust_vol(&mut g.config, ChannelId::Master, -step),
        HotkeyAction::MasterMute => toggle_mute(&mut g.config, ChannelId::Master),
        HotkeyAction::GameVolUp => adjust_vol(&mut g.config, ChannelId::Game, step),
        HotkeyAction::GameVolDown => adjust_vol(&mut g.config, ChannelId::Game, -step),
        HotkeyAction::GameMute => toggle_mute(&mut g.config, ChannelId::Game),
        HotkeyAction::ChatVolUp => adjust_vol(&mut g.config, ChannelId::Chat, step),
        HotkeyAction::ChatVolDown => adjust_vol(&mut g.config, ChannelId::Chat, -step),
        HotkeyAction::ChatMute => toggle_mute(&mut g.config, ChannelId::Chat),
        HotkeyAction::MediaVolUp => adjust_vol(&mut g.config, ChannelId::Media, step),
        HotkeyAction::MediaVolDown => adjust_vol(&mut g.config, ChannelId::Media, -step),
        HotkeyAction::MediaMute => toggle_mute(&mut g.config, ChannelId::Media),
        HotkeyAction::AuxVolUp => adjust_vol(&mut g.config, ChannelId::Aux, step),
        HotkeyAction::AuxVolDown => adjust_vol(&mut g.config, ChannelId::Aux, -step),
        HotkeyAction::AuxMute => toggle_mute(&mut g.config, ChannelId::Aux),
        HotkeyAction::MicVolUp => adjust_vol(&mut g.config, ChannelId::Mic, step),
        HotkeyAction::MicVolDown => adjust_vol(&mut g.config, ChannelId::Mic, -step),
        HotkeyAction::MicMute => toggle_mute(&mut g.config, ChannelId::Mic),
        HotkeyAction::ChatMixTowardGame => {
            g.config.chat_mix.balance = (g.config.chat_mix.balance - cm_step).clamp(-1.0, 1.0);
        }
        HotkeyAction::ChatMixTowardChat => {
            g.config.chat_mix.balance = (g.config.chat_mix.balance + cm_step).clamp(-1.0, 1.0);
        }
        HotkeyAction::ChatMixReset => {
            g.config.chat_mix.balance = 0.0;
        }
        HotkeyAction::NextOutputDevice | HotkeyAction::PrevOutputDevice => {
            let fwd = action == HotkeyAction::NextOutputDevice;
            if let Some(next_id) = cycle_device(
                &g.telemetry.devices,
                g.targets.physical_output_id.as_deref(),
                false,
                &g.config.device_manager.output_excluded,
                fwd,
            ) {
                for ch in [ChannelId::Game, ChannelId::Chat, ChannelId::Media, ChannelId::Aux] {
                    g.config.channels[ch.index()].device_id = Some(next_id.clone());
                }
                g.targets.physical_output_id = Some(next_id);
            }
        }
        HotkeyAction::NextInputDevice | HotkeyAction::PrevInputDevice => {
            let fwd = action == HotkeyAction::NextInputDevice;
            if let Some(next_id) = cycle_device(
                &g.telemetry.devices,
                g.targets.physical_input_id.as_deref(),
                true,
                &g.config.device_manager.input_excluded,
                fwd,
            ) {
                g.config.channels[ChannelId::Mic.index()].device_id = Some(next_id.clone());
                g.targets.physical_input_id = Some(next_id);
            }
        }
    }

    let _ = save_config(&g.config);
    let cfg_clone = g.config.clone();
    let _ = g.audio_cmd_tx.send(AudioEngineCmd::UpdateConfig(cfg_clone));
}

fn adjust_vol(cfg: &mut SonicCoreConfig, ch: ChannelId, delta: f32) {
    let c = &mut cfg.channels[ch.index()];
    c.volume = (c.volume + delta).clamp(0.0, 1.0);
}

fn toggle_mute(cfg: &mut SonicCoreConfig, ch: ChannelId) {
    let c = &mut cfg.channels[ch.index()];
    c.muted = !c.muted;
}
