use crate::theme::{
    channel_color, install_studio_theme_and_fonts, ACCENT_INDIGO, BG_ELEVATED, BG_MAIN, BG_PANEL,
    BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::tray::{TrayAction, TrayController};
use crate::views::channel::{render_channel_view, ChannelAction, ChannelViewState};
use crate::views::device_manager::{
    render_device_manager, DeviceManagerAction, DeviceManagerState,
};
use crate::views::mixer::{render_mixer_view, MixerAction};
use crate::views::tray_popup::{render_tray_popup, TrayPopupAction};
use crate::widgets::icons::{paint_icon, IconKind};
use eframe::egui::{self, Color32, RichText, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
use soniccore_audio::device_manager::resolve_targets;
use soniccore_audio::hotkeys::HotkeyManager;
use soniccore_audio::policy::set_app_audio_endpoint;
use soniccore_audio::wasapi::{enumerate_audio_sessions, ComGuard};
use soniccore_common::config::{
    is_ui_autostart_enabled, load_config, save_config, set_ui_autostart_enabled, SonicCoreConfig,
};
use soniccore_common::i18n::{channel_title, texts};
use soniccore_common::ipc::{send_ipc_request, IpcRequest, IpcResponse};
use soniccore_common::{
    AudioDeviceInfo, AudioSessionInfo, ChannelId, HotkeyAction, Language, LiveTelemetry,
    VirtualEndpoint,
};
use std::os::windows::process::CommandExt;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Mixer,
    Channel(ChannelId),
    DeviceManager,
}

struct SharedIpcSnapshot {
    service_online: bool,
    config_from_service: Option<SonicCoreConfig>,
    telemetry: LiveTelemetry,
    last_error: Option<String>,
}

pub struct SonicCoreApp {
    config: SonicCoreConfig,
    telemetry: LiveTelemetry,
    service_online: bool,
    active_tab: ActiveTab,
    channel_state: ChannelViewState,
    dm_state: DeviceManagerState,
    tray: Option<TrayController>,
    show_tray_popup: bool,
    window_visible: bool,
    tray_hide_remaining: u8,
    should_quit: bool,
    config_dirty: bool,
    last_config_push: Instant,
    last_autostart_flag: bool,
    show_event_raw: isize,
    hotkey_mgr: HotkeyManager,
    hotkey_rx: crossbeam_channel::Receiver<HotkeyAction>,
    applied_hotkeys_sig: String,
    ipc_tx: Sender<IpcRequest>,
    ipc_snapshot: Arc<Mutex<SharedIpcSnapshot>>,
}

impl SonicCoreApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_tab: Option<&str>,
        start_in_tray: bool,
        show_event_raw: isize,
    ) -> Self {
        install_studio_theme_and_fonts(&cc.egui_ctx);
        let mut initial_cfg = load_config();
        let actual_autostart = is_ui_autostart_enabled();
        initial_cfg.device_manager.auto_start_ui = actual_autostart;
        let (hotkey_mgr, hotkey_rx) =
            HotkeyManager::start(initial_cfg.device_manager.hotkeys.clone());
        let applied_hotkeys_sig = serde_json::to_string(&initial_cfg.device_manager.hotkeys)
            .unwrap_or_default();
        let tray = TrayController::create(initial_cfg.language).ok();
        let active_tab = match initial_tab {
            Some("game") => ActiveTab::Channel(ChannelId::Game),
            Some("chat") => ActiveTab::Channel(ChannelId::Chat),
            Some("media") => ActiveTab::Channel(ChannelId::Media),
            Some("aux") => ActiveTab::Channel(ChannelId::Aux),
            Some("mic") => ActiveTab::Channel(ChannelId::Mic),
            Some("devices") | Some("dm") => ActiveTab::DeviceManager,
            _ => ActiveTab::Mixer,
        };

        let (ipc_tx, ipc_rx) = mpsc::channel::<IpcRequest>();
        let ipc_snapshot = Arc::new(Mutex::new(SharedIpcSnapshot {
            service_online: false,
            config_from_service: None,
            telemetry: LiveTelemetry::default(),
            last_error: None,
        }));

        let snap_clone = Arc::clone(&ipc_snapshot);
        let ctx_clone = cc.egui_ctx.clone();
        std::thread::Builder::new()
            .name("soniccore-ui-ipc".into())
            .spawn(move || ipc_worker_loop(ipc_rx, snap_clone, ctx_clone))
            .ok();

        Self {
            config: initial_cfg,
            telemetry: LiveTelemetry::default(),
            service_online: false,
            active_tab,
            channel_state: ChannelViewState::default(),
            dm_state: DeviceManagerState::default(),
            tray,
            show_tray_popup: false,
            window_visible: !start_in_tray,
            tray_hide_remaining: if start_in_tray { 2 } else { 0 },
            should_quit: false,
            config_dirty: false,
            last_config_push: Instant::now(),
            last_autostart_flag: actual_autostart,
            show_event_raw,
            hotkey_mgr,
            hotkey_rx,
            applied_hotkeys_sig,
            ipc_tx,
            ipc_snapshot,
        }
    }

    fn show_main_window(&mut self, ctx: &egui::Context) {
        self.show_tray_popup = false;
        self.window_visible = true;
        self.tray_hide_remaining = 0;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        ctx.request_repaint();
    }

    fn mark_config_dirty(&mut self) {
        if self.config.device_manager.auto_start_ui != self.last_autostart_flag {
            if set_ui_autostart_enabled(self.config.device_manager.auto_start_ui, None).is_ok() {
                self.last_autostart_flag = self.config.device_manager.auto_start_ui;
            }
        }
        let hk_sig = serde_json::to_string(&self.config.device_manager.hotkeys).unwrap_or_default();
        if hk_sig != self.applied_hotkeys_sig {
            self.applied_hotkeys_sig = hk_sig;
            self.hotkey_mgr
                .update_bindings(self.config.device_manager.hotkeys.clone());
        }
        self.config_dirty = true;
        let _ = save_config(&self.config);
    }

    fn handle_tray_events(&mut self, ctx: &egui::Context) {
        if self.show_event_raw != 0 {
            use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
            use windows::Win32::System::Threading::WaitForSingleObject;
            let ev = HANDLE(self.show_event_raw as *mut _);
            if unsafe { WaitForSingleObject(ev, 0) } == WAIT_OBJECT_0 {
                self.show_main_window(ctx);
            }
        }
        while let Ok(hk_act) = self.hotkey_rx.try_recv() {
            let _ = self.ipc_tx.send(IpcRequest::ExecuteHotkey(hk_act));
        }

        let Some(tray) = &self.tray else {
            return;
        };
        let actions = tray.poll_actions();
        for act in actions {
            match act {
                TrayAction::ToggleMiniMixer => {
                    self.show_tray_popup = !self.show_tray_popup;
                }
                TrayAction::OpenMainWindow => {
                    self.show_main_window(ctx);
                }
                TrayAction::ToggleMasterMute => {
                    let m = &mut self.config.channels[ChannelId::Master.index()].muted;
                    *m = !*m;
                    self.mark_config_dirty();
                }
                TrayAction::ToggleMicMute => {
                    let m = &mut self.config.channels[ChannelId::Mic.index()].muted;
                    *m = !*m;
                    self.mark_config_dirty();
                }
                TrayAction::Quit => {
                    self.should_quit = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }
}

impl eframe::App for SonicCoreApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_tray_events(ctx);
        if self.tray_hide_remaining > 0 && !self.window_visible {
            self.tray_hide_remaining -= 1;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            ctx.request_repaint();
        } else if !self.window_visible {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Intercept window close -> minimize cleanly to tray unless Quit clicked
        if ctx.input(|i| i.viewport().close_requested()) && !self.should_quit {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            self.window_visible = false;
        }

        // Sync snapshot from IPC thread without rubber-banding active slider drags
        let pointer_down = ctx.input(|i| i.pointer.any_down());
        if let Ok(mut snap) = self.ipc_snapshot.try_lock() {
            self.service_online = snap.service_online;
            self.telemetry = snap.telemetry.clone();
            if !self.config_dirty
                && !pointer_down
                && self.last_config_push.elapsed() >= Duration::from_millis(220)
            {
                if let Some(mut svc_cfg) = snap.config_from_service.take() {
                    svc_cfg.device_manager.auto_start_ui = self.last_autostart_flag;
                    let hk_sig = serde_json::to_string(&svc_cfg.device_manager.hotkeys)
                        .unwrap_or_default();
                    if hk_sig != self.applied_hotkeys_sig {
                        self.applied_hotkeys_sig = hk_sig;
                        self.hotkey_mgr
                            .update_bindings(svc_cfg.device_manager.hotkeys.clone());
                    }
                    self.config = svc_cfg;
                }
            }
        }

        // Throttled config push to service (~40 Hz max while dragging sliders)
        if self.config_dirty && self.last_config_push.elapsed() >= Duration::from_millis(25) {
            self.config_dirty = false;
            self.last_config_push = Instant::now();
            let _ = self.ipc_tx.send(IpcRequest::UpdateConfig(self.config.clone()));
        }

        // Render compact tray mini-mixer popup if toggled
        if self.show_tray_popup {
            let mut popup_actions = Vec::new();
            let popup_id = ViewportId::from_hash_of("soniccore_tray_popup");
            let builder = ViewportBuilder::default()
                .with_title("SonicCore Mini")
                .with_inner_size([320.0, 340.0])
                .with_decorations(false)
                .with_always_on_top()
                .with_resizable(false);

            ctx.show_viewport_immediate(popup_id, builder, |popup_ui, _| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(BG_PANEL))
                    .show(popup_ui, |ui| {
                        render_tray_popup(ui, &mut self.config, &self.telemetry, &mut popup_actions);
                    });
            });

            for act in popup_actions {
                match act {
                    TrayPopupAction::ConfigChanged => self.mark_config_dirty(),
                    TrayPopupAction::OpenMainWindow => {
                        self.show_main_window(&ctx);
                    }
                    TrayPopupAction::ClosePopup => self.show_tray_popup = false,
                }
            }
        }

        let t = texts(self.config.language);

        // TOP NAVIGATION HEADER (adaptive wrapping for both compact & widescreen layouts)
        egui::Panel::top("top_nav")
            .frame(egui::Frame::NONE.fill(BG_MAIN).inner_margin(egui::Margin::symmetric(14, 10)))
            .show(ui, |ui| {
                // Brand, Status & Right Controls row
                ui.horizontal_wrapped(|ui| {
                    let (logo_r, _) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
                    paint_icon(ui.painter(), logo_r, IconKind::BrandWave, channel_color(ChannelId::Master));
                    ui.label(
                        RichText::new("SonicCore")
                            .strong()
                            .size(16.0)
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);

                    let (svc_col, svc_txt) = if self.service_online {
                        (Color32::from_rgb(74, 222, 128), t.service_online)
                    } else {
                        (Color32::from_rgb(248, 113, 113), t.service_offline)
                    };
                    ui.colored_label(svc_col, format!("● {svc_txt}"));

                    if !self.service_online {
                        if ui.small_button("Start Engine").clicked() {
                            launch_background_engine();
                        }
                    } else {
                        let (drv_col, drv_txt) = if self.telemetry.driver_connected {
                            (Color32::from_rgb(56, 189, 248), t.driver_online)
                        } else {
                            (Color32::from_rgb(251, 191, 36), t.driver_missing)
                        };
                        ui.colored_label(drv_col, format!("• {drv_txt}"));
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "({:.1} ms | DSP {:.1}%)",
                                    self.telemetry.latency_ms, self.telemetry.cpu_dsp_percent
                                ))
                                .size(11.0)
                                .color(TEXT_MUTED),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                        if let Some(ref out_err) = self.telemetry.output_stream_error {
                            let short_err = if out_err.chars().count() > 38 {
                                let p: String = out_err.chars().take(38).collect();
                                format!("⚠ {p}…")
                            } else {
                                format!("⚠ {out_err}")
                            };
                            ui.colored_label(Color32::from_rgb(248, 113, 113), short_err)
                                .on_hover_text(out_err);
                        }
                        let game_default = self.telemetry.devices.iter().any(|d| {
                            d.is_soniccore_virtual
                                && d.virtual_endpoint == Some(VirtualEndpoint::Game)
                                && d.is_default
                        });
                        if !game_default && self.telemetry.driver_connected {
                            if ui.small_button(t.set_win_default).clicked() {
                                let _ = self.ipc_tx.send(IpcRequest::SetVirtualDefaults);
                            }
                        }
                    }

                    if let Some(ref game) = self.telemetry.active_game_profile {
                        ui.colored_label(
                            channel_color(ChannelId::Game),
                            format!("[{game}]"),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let next_lang_lbl = match self.config.language {
                            Language::Ru => "RU",
                            Language::En => "EN",
                        };
                        if ui.button(next_lang_lbl).clicked() {
                            self.config.language = match self.config.language {
                                Language::Ru => Language::En,
                                Language::En => Language::Ru,
                            };
                            self.mark_config_dirty();
                        }

                        let dm_sel = self.active_tab == ActiveTab::DeviceManager;
                        let dm_btn = egui::Button::new(
                            RichText::new(t.device_manager).size(12.5).color(TEXT_PRIMARY),
                        )
                        .fill(if dm_sel { ACCENT_INDIGO } else { BG_ELEVATED });
                        if ui.add(dm_btn).clicked() {
                            self.active_tab = if dm_sel {
                                ActiveTab::Mixer
                            } else {
                                ActiveTab::DeviceManager
                            };
                        }
                    });
                });

                ui.add_space(6.0);

                // Adaptive wrapping Tab Strip (never clips tabs off narrow screens)
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    let mixer_sel = self.active_tab == ActiveTab::Mixer;
                    let mixer_btn = egui::Button::new(
                        RichText::new(t.tab_mixer)
                            .strong()
                            .size(13.0)
                            .color(if mixer_sel { Color32::WHITE } else { TEXT_PRIMARY }),
                    )
                    .fill(if mixer_sel { ACCENT_INDIGO } else { BG_ELEVATED })
                    .stroke(egui::Stroke::new(1.0, BORDER_SUBTLE));
                    if ui.add(mixer_btn).clicked() {
                        self.active_tab = ActiveTab::Mixer;
                    }

                    for &ch in &ChannelId::VIRTUAL_CHANNELS {
                        let sel = self.active_tab == ActiveTab::Channel(ch);
                        let col = channel_color(ch);
                        let lbl = channel_title(self.config.language, ch);
                        let btn = egui::Button::new(
                            RichText::new(lbl)
                                .strong()
                                .size(13.0)
                                .color(if sel { Color32::BLACK } else { TEXT_PRIMARY }),
                        )
                        .fill(if sel { col } else { BG_ELEVATED })
                        .stroke(egui::Stroke::new(
                            1.0,
                            if sel { col } else { col.gamma_multiply(0.35) },
                        ));
                        if ui.add(btn).clicked() {
                            self.active_tab = ActiveTab::Channel(ch);
                        }
                    }
                });
            });

        // MAIN CONTENT PANEL
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG_MAIN).inner_margin(egui::Margin::symmetric(16, 8)))
            .show(ui, |ui| match self.active_tab {
                ActiveTab::Mixer => {
                    let mut actions = Vec::new();
                    render_mixer_view(ui, &mut self.config, &self.telemetry, &mut actions);
                    for act in actions {
                        match act {
                            MixerAction::ConfigChanged => self.mark_config_dirty(),
                            MixerAction::OpenChannelTab(ch) => {
                                self.active_tab = ActiveTab::Channel(ch);
                            }
                            MixerAction::RouteApp {
                                pid,
                                exe_name,
                                target,
                                pin_rule,
                            } => {
                                let _ = self.ipc_tx.send(IpcRequest::RouteApp {
                                    pid,
                                    exe_name,
                                    target,
                                    pin_rule,
                                });
                            }
                            MixerAction::ApplyPreset { channel, preset_id } => {
                                self.config.apply_preset(channel, &preset_id);
                                self.mark_config_dirty();
                                let _ = self.ipc_tx.send(IpcRequest::ApplyPreset {
                                    channel,
                                    preset_id,
                                });
                            }
                        }
                    }
                }
                ActiveTab::Channel(ch) => {
                    let mut actions = Vec::new();
                    render_channel_view(
                        ui,
                        ch,
                        &mut self.config,
                        &self.telemetry,
                        &mut self.channel_state,
                        &mut actions,
                    );
                    for act in actions {
                        match act {
                            ChannelAction::ConfigChanged => self.mark_config_dirty(),
                            ChannelAction::ApplyPreset(preset_id) => {
                                self.config.apply_preset(ch, &preset_id);
                                self.mark_config_dirty();
                                let _ = self.ipc_tx.send(IpcRequest::ApplyPreset {
                                    channel: ch,
                                    preset_id,
                                });
                            }
                            ChannelAction::SavePreset(preset) => {
                                self.config.user_presets.push(preset.clone());
                                self.config.apply_preset(ch, &preset.id);
                                self.mark_config_dirty();
                                let _ = self.ipc_tx.send(IpcRequest::SaveUserPreset(preset));
                            }
                            ChannelAction::DeletePreset(id) => {
                                self.config.user_presets.retain(|p| p.id != id);
                                self.mark_config_dirty();
                                let _ = self.ipc_tx.send(IpcRequest::DeleteUserPreset(id));
                            }
                            ChannelAction::ToggleFavorite(pid) => {
                                self.config.toggle_favorite(ch, &pid);
                                self.mark_config_dirty();
                                let _ = self.ipc_tx.send(IpcRequest::ToggleFavorite {
                                    channel: ch,
                                    preset_id: pid,
                                });
                            }
                            ChannelAction::PlayTestSample(sample_id) => {
                                let _ = self.ipc_tx.send(IpcRequest::PlayTestSample {
                                    channel: ch,
                                    sample_id,
                                });
                            }
                            ChannelAction::ToggleMicLoopback { start_rec, play } => {
                                let _ = self.ipc_tx.send(IpcRequest::ToggleMicLoopback {
                                    start_recording: start_rec,
                                    play_recording: play,
                                });
                            }
                            ChannelAction::TriggerAutoGate => {
                                let _ = self.ipc_tx.send(IpcRequest::TriggerAutoGateCalibration(ch));
                            }
                        }
                    }
                }
                ActiveTab::DeviceManager => {
                    let mut actions = Vec::new();
                    render_device_manager(
                        ui,
                        &mut self.config,
                        &self.telemetry,
                        &mut self.dm_state,
                        &mut actions,
                    );
                    for act in actions {
                        match act {
                            DeviceManagerAction::ConfigChanged => self.mark_config_dirty(),
                            DeviceManagerAction::Close => self.active_tab = ActiveTab::Mixer,
                            DeviceManagerAction::RefreshDevices => {
                                let _ = self.ipc_tx.send(IpcRequest::RefreshDevices);
                            }
                        }
                    }
                }
            });

        // Smooth animation & telemetry refresh rate when visible, minimal wakeups when hidden in tray
        if self.window_visible || self.show_tray_popup {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

fn ipc_worker_loop(
    rx: Receiver<IpcRequest>,
    snap: Arc<Mutex<SharedIpcSnapshot>>,
    ctx: egui::Context,
) {
    let _com = ComGuard::init_mta();
    let mut cached_devices: Vec<AudioDeviceInfo> = Vec::new();
    let mut cached_cfg: Option<SonicCoreConfig> = None;
    let mut last_user_sessions: Vec<AudioSessionInfo> = Vec::new();
    let mut last_sess_poll = Instant::now() - Duration::from_secs(5);

    loop {
        let mut force_sess_refresh = false;
        while let Ok(req) = rx.try_recv() {
            if let IpcRequest::RouteApp { pid, exe_name, target, .. } = &req {
                if let Some(ref cfg) = cached_cfg {
                    let targets = resolve_targets(&cached_devices, cfg);
                    let is_cap = last_user_sessions
                        .iter()
                        .find(|s| s.pid == *pid && (*target == Some(VirtualEndpoint::Mic)) == s.is_capture)
                        .or_else(|| last_user_sessions.iter().find(|s| s.pid == *pid))
                        .map(|s| s.is_capture)
                        .unwrap_or(*target == Some(VirtualEndpoint::Mic));
                    let dev_id = target.and_then(|ep| targets.virtual_endpoints[ep.index()].as_deref());
                    let _ = set_app_audio_endpoint(*pid, is_cap, dev_id);
                    for s in &last_user_sessions {
                        if s.pid != *pid && s.exe_name == *exe_name && s.is_capture == is_cap {
                            let _ = set_app_audio_endpoint(s.pid, is_cap, dev_id);
                        }
                    }
                    force_sess_refresh = true;
                }
            }
            let _ = send_ipc_request(&req);
        }

        // Enumerate & enforce desktop Session 1 audio sessions (invisible to Session 0 LocalSystem service)
        if force_sess_refresh || last_sess_poll.elapsed() >= Duration::from_millis(750) {
            last_sess_poll = Instant::now();
            if let Ok(sess) = enumerate_audio_sessions() {
                if let Some(ref cfg) = cached_cfg {
                    let targets = resolve_targets(&cached_devices, cfg);
                    for s in &sess {
                        if let Some(rule) = cfg.routing_rules.iter().find(|r| r.pinned && r.exe_name == s.exe_name) {
                            let is_cap = rule.target == VirtualEndpoint::Mic;
                            if s.is_capture == is_cap && s.routed_to != Some(rule.target) {
                                if let Some(dev_id) = &targets.virtual_endpoints[rule.target.index()] {
                                    let _ = set_app_audio_endpoint(s.pid, is_cap, Some(dev_id));
                                }
                            }
                        }
                    }
                }
                last_user_sessions = sess.clone();
                if let Ok(mut g) = snap.lock() {
                    g.telemetry.sessions = sess.clone();
                }
                let _ = send_ipc_request(&IpcRequest::SyncUserSessions(sess));
            }
        }

        match send_ipc_request(&IpcRequest::GetState) {
            Ok(IpcResponse::State { config, mut telemetry }) => {
                cached_devices = telemetry.devices.clone();
                cached_cfg = Some((*config).clone());
                if telemetry.sessions.is_empty() && !last_user_sessions.is_empty() {
                    telemetry.sessions = last_user_sessions.clone();
                }
                if let Ok(mut g) = snap.lock() {
                    g.service_online = true;
                    g.config_from_service = Some(*config);
                    g.telemetry = *telemetry;
                    g.last_error = None;
                }
                ctx.request_repaint();
            }
            Ok(_) => {}
            Err(e) => {
                if let Ok(mut g) = snap.lock() {
                    g.service_online = false;
                    g.last_error = Some(e.to_string());
                }
            }
        }

        std::thread::sleep(Duration::from_millis(50));
    }
}

fn launch_background_engine() {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if let Ok(exe) = std::env::current_exe() {
        let svc_exe = exe.with_file_name("soniccore-service.exe");
        if svc_exe.exists() {
            // Try SCM first, fallback to headless console background process
            let sc_ok = std::process::Command::new("sc")
                .args(["start", "SonicCoreSvc"])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .is_ok_and(|s| s.success());
            if !sc_ok {
                let _ = std::process::Command::new(svc_exe)
                    .arg("--console")
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
            }
        }
    }
}

// Keep Vec2 import cleanly used if needed
#[allow(dead_code)]
fn _pad_size() -> Vec2 {
    Vec2::ZERO
}
