mod driver_setup;
mod engine;

use soniccore_common::config::config_dir;
use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tracing_subscriber::EnvFilter;
use windows_service::service::{
    ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode,
    ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

const SERVICE_NAME: &str = "SonicCoreSvc";
const SERVICE_DISPLAY_NAME: &str = "SonicCore Audio Engine Service";

fn init_logging(to_console: bool) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    if to_console {
        let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
    } else {
        let log_path = config_dir().join("soniccore-service.log");
        if let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
        {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_ansi(false)
                .with_writer(file)
                .try_init();
        }
    }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--console") {
        init_logging(true);
        tracing::info!("Starting SonicCore Service in interactive console mode");
        let shutdown = Arc::new(AtomicBool::new(false));
        let s_ctrl = Arc::clone(&shutdown);
        // Handle Ctrl+C cleanly in console mode
        let _ = unsafe {
            windows::Win32::System::Console::SetConsoleCtrlHandler(
                Some(console_ctrl_handler),
                true,
            )
        };
        CONSOLE_SHUTDOWN.get_or_init(|| s_ctrl);
        return engine::run_service_engine(shutdown);
    }

    if args.iter().any(|a| a == "--install") {
        init_logging(true);
        install_windows_service()?;
        println!("Installed Windows Service {SERVICE_NAME}");
        return Ok(());
    }

    if args.iter().any(|a| a == "--uninstall") {
        init_logging(true);
        uninstall_windows_service()?;
        println!("Uninstalled Windows Service {SERVICE_NAME}");
        return Ok(());
    }

    if let Some(pos) = args.iter().position(|a| a == "--install-driver") {
        init_logging(true);
        let inf = args
            .get(pos + 1)
            .ok_or_else(|| anyhow::anyhow!("Missing <inf_path> after --install-driver"))?;
        let reboot = driver_setup::install_virtual_driver(std::path::Path::new(inf))?;
        println!("Installed ROOT\\SonicCoreVad (reboot_required={reboot})");
        return Ok(());
    }

    if args.iter().any(|a| a == "--uninstall-driver") {
        init_logging(true);
        let removed = driver_setup::uninstall_virtual_driver()?;
        println!("Removed {removed} ROOT\\SonicCoreVad device instance(s)");
        return Ok(());
    }

    init_logging(false);
    if let Err(e) = service_dispatcher::start(SERVICE_NAME, ffi_service_main) {
        tracing::error!("Service dispatcher error (pass --console for standalone run): {e:?}");
        return Err(e.into());
    }
    Ok(())
}

static CONSOLE_SHUTDOWN: std::sync::OnceLock<Arc<AtomicBool>> = std::sync::OnceLock::new();

unsafe extern "system" fn console_ctrl_handler(_ctrl_type: u32) -> windows::core::BOOL {
    if let Some(flag) = CONSOLE_SHUTDOWN.get() {
        flag.store(true, Ordering::Relaxed);
    }
    true.into()
}

define_windows_service!(ffi_service_main, my_service_main);

fn my_service_main(_arguments: Vec<OsString>) {
    if let Err(e) = run_scm_service() {
        tracing::error!("SonicCoreSvc exited with error: {e:?}");
    }
}

fn run_scm_service() -> anyhow::Result<()> {
    let shutdown = Arc::new(AtomicBool::new(false));
    let shut_handler = Arc::clone(&shutdown);

    let event_handler = move |control_event| -> ServiceControlHandlerResult {
        match control_event {
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            ServiceControl::Stop | ServiceControl::Shutdown => {
                shut_handler.store(true, Ordering::Relaxed);
                ServiceControlHandlerResult::NoError
            }
            _ => ServiceControlHandlerResult::NotImplemented,
        }
    };

    let status_handle = service_control_handler::register(SERVICE_NAME, event_handler)?;
    status_handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Running,
        controls_accepted: ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    })?;

    let result = engine::run_service_engine(shutdown);

    let _ = status_handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Stopped,
        controls_accepted: ServiceControlAccept::empty(),
        exit_code: ServiceExitCode::Win32(if result.is_ok() { 0 } else { 1 }),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    });

    result
}

fn install_windows_service() -> anyhow::Result<()> {
    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )?;
    let exe_path = std::env::current_exe()?;
    let service_info = ServiceInfo {
        name: OsString::from(SERVICE_NAME),
        display_name: OsString::from(SERVICE_DISPLAY_NAME),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: exe_path,
        launch_arguments: vec![],
        dependencies: vec![windows_service::service::ServiceDependency::Service(
            OsString::from("AudioSrv"),
        )],
        account_name: None,
        account_password: None,
    };
    let service = manager.create_service(
        &service_info,
        ServiceAccess::CHANGE_CONFIG | ServiceAccess::START,
    )?;
    service.set_description("Low-latency native Rust audio DSP, virtual routing, and device manager for SonicCore")?;
    let _ = service.start::<&str>(&[]);
    Ok(())
}

fn uninstall_windows_service() -> anyhow::Result<()> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
    let Ok(service) = manager.open_service(
        SERVICE_NAME,
        ServiceAccess::STOP | ServiceAccess::DELETE | ServiceAccess::QUERY_STATUS,
    ) else {
        return Ok(());
    };
    let _ = service.stop();
    for _ in 0..25 {
        if let Ok(st) = service.query_status() {
            if st.current_state == ServiceState::Stopped {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = service.delete();
    Ok(())
}
