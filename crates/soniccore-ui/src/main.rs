#![windows_subsystem = "windows"]

mod app;
mod theme;
mod tray;
mod views;
mod widgets;

use eframe::egui::ViewportBuilder;
use tracing_subscriber::EnvFilter;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, SetEvent, EVENT_MODIFY_STATE,
};

fn main() -> eframe::Result<()> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

    let args: Vec<String> = std::env::args().collect();
    let allow_multi = args.iter().any(|a| a == "--tab" || a == "--size" || a == "--multi-instance");
    let start_in_tray = args.iter().any(|a| a == "--tray" || a == "--minimized");
    let show_event_name: Vec<u16> = "Local\\SonicCoreUiShowEvent\0".encode_utf16().collect();

    // Prevent duplicate UI instances in normal user launches; wake existing hidden tray instance if opened again
    let mutex_name: Vec<u16> = "Local\\SonicCoreUiSingleInstance\0".encode_utf16().collect();
    let mut show_event_raw = 0_isize;
    let _mutex_guard = if allow_multi {
        None
    } else {
        let g = unsafe { CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())) };
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            if !start_in_tray {
                if let Ok(ev) = unsafe { OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(show_event_name.as_ptr())) } {
                    unsafe {
                        let _ = SetEvent(ev);
                        let _ = windows::Win32::Foundation::CloseHandle(ev);
                    }
                }
            }
            return Ok(());
        }
        if let Ok(ev) = unsafe { CreateEventW(None, false, false, PCWSTR(show_event_name.as_ptr())) } {
            show_event_raw = ev.0 as isize;
        }
        Some(g)
    };

    let mut win_w = 1120.0_f32;
    let mut win_h = 740.0_f32;
    let mut initial_tab: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--size" && i + 1 < args.len() {
            if let Some((w, h)) = args[i + 1].split_once('x') {
                if let (Ok(wv), Ok(hv)) = (w.parse::<f32>(), h.parse::<f32>()) {
                    win_w = wv.clamp(520.0, 3840.0);
                    win_h = hv.clamp(420.0, 2160.0);
                }
            }
            i += 2;
        } else if args[i] == "--tab" && i + 1 < args.len() {
            initial_tab = Some(args[i + 1].to_ascii_lowercase());
            i += 2;
        } else {
            i += 1;
        }
    }

    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("SonicCore — Native Audio Studio")
            .with_inner_size([win_w, win_h])
            .with_min_inner_size([520.0, 420.0])
            .with_visible(!start_in_tray),
        ..Default::default()
    };

    eframe::run_native(
        "SonicCore",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::SonicCoreApp::new(
                cc,
                initial_tab.as_deref(),
                start_in_tray,
                show_event_raw,
            )))
        }),
    )
}
