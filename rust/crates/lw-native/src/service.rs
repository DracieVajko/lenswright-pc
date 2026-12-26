//! Windows service: the server runs from boot, also when nobody is signed in.
//!
//! Security: it runs as LocalService, an account without rights on this PC,
//! not as SYSTEM. Its data is in %ProgramData%\Lenswright and only that
//! account and administrators may write there, because engines in that folder
//! are executed. It listens on this PC only, like the desktop app.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::Context;
use windows_service::service::{
    ServiceAccess, ServiceAction, ServiceActionType, ServiceControl, ServiceControlAccept,
    ServiceErrorControl, ServiceExitCode, ServiceFailureActions, ServiceFailureResetPeriod,
    ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

use crate::Config;

const NAME: &str = "Lenswright";
const ACCOUNT: &str = r"NT AUTHORITY\LocalService";

pub fn data_dir() -> PathBuf {
    std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
        .join("Lenswright")
}

fn manager(access: ServiceManagerAccess) -> anyhow::Result<ServiceManager> {
    ServiceManager::local_computer(None::<&str>, access)
        .context("cannot reach the Windows services (run this as administrator)")
}

/// Create the data folder with rights for the service and administrators.
fn prepare_data_dir() -> anyhow::Result<()> {
    let dir = data_dir();
    std::fs::create_dir_all(dir.join("models"))?;
    // Well-known ids, because account names are translated.
    let output = lw_engine::quiet("icacls")
        .arg(&dir)
        .args(["/inheritance:r", "/grant:r"])
        .args(["*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F"])
        .args(["*S-1-5-19:(OI)(CI)M", "/Q"])
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "cannot set the rights of {}",
        dir.display()
    );
    Ok(())
}

/// Register (or refresh) the service and start it.
pub fn install() -> anyhow::Result<()> {
    let manager = manager(ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)?;
    prepare_data_dir()?;
    let info = ServiceInfo {
        name: NAME.into(),
        display_name: "Lenswright".into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: std::env::current_exe()?,
        launch_arguments: vec![
            "--service".into(),
            "--data-dir".into(),
            data_dir().into(),
            "--models".into(),
            data_dir().join("models").into(),
        ],
        dependencies: vec![],
        account_name: Some(ACCOUNT.into()),
        account_password: None,
    };
    let access = ServiceAccess::CHANGE_CONFIG | ServiceAccess::START | ServiceAccess::QUERY_STATUS;
    let service = match manager.open_service(NAME, access) {
        Ok(service) => {
            service.change_config(&info)?;
            service
        }
        Err(_) => manager
            .create_service(&info, access)
            .context("cannot create the service")?,
    };
    service.set_description("Local AI server of Lenswright, reachable from this PC only.")?;
    let restart = ServiceAction {
        action_type: ServiceActionType::Restart,
        delay: Duration::from_secs(30),
    };
    service.update_failure_actions(ServiceFailureActions {
        reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(3600)),
        reboot_msg: None,
        command: None,
        actions: Some(vec![restart.clone(), restart.clone(), restart]),
    })?;
    if service.query_status()?.current_state == ServiceState::Stopped {
        service
            .start::<&str>(&[])
            .context("the service was installed but did not start")?;
    }
    println!("The service {NAME} is installed and running.");
    Ok(())
}

pub fn uninstall() -> anyhow::Result<()> {
    let manager = manager(ServiceManagerAccess::CONNECT)?;
    let access = ServiceAccess::STOP | ServiceAccess::DELETE | ServiceAccess::QUERY_STATUS;
    let Ok(service) = manager.open_service(NAME, access) else {
        println!("The service {NAME} is not installed.");
        return Ok(());
    };
    if service.query_status()?.current_state != ServiceState::Stopped {
        let _ = service.stop();
        for _ in 0..40 {
            if service.query_status()?.current_state == ServiceState::Stopped {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    service.delete()?;
    println!(
        "The service {NAME} was removed. Its data stays in {}.",
        data_dir().display()
    );
    Ok(())
}

static CONFIG: Mutex<Option<Config>> = Mutex::new(None);

windows_service::define_windows_service!(service_entry, service_main);

/// Hand this process over to Windows. Returns when the service stops.
pub fn dispatch(config: Config) -> anyhow::Result<()> {
    *CONFIG.lock().unwrap() = Some(config);
    windows_service::service_dispatcher::start(NAME, service_entry)
        .context("--service is only for Windows itself; install it with --install-service")
}

fn service_main(_arguments: Vec<OsString>) {
    if let Err(error) = serve() {
        tracing::error!("the service stopped: {error:#}");
    }
}

fn serve() -> anyhow::Result<()> {
    let config = CONFIG
        .lock()
        .unwrap()
        .take()
        .context("the service has no configuration")?;
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let stop = Mutex::new(Some(stop));
    let status = service_control_handler::register(NAME, move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            if let Some(stop) = stop.lock().unwrap().take() {
                let _ = stop.send(());
            }
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    })?;
    let report = |state: ServiceState, code: u32| {
        status.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: if state == ServiceState::Running {
                ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
            } else {
                ServiceControlAccept::empty()
            },
            exit_code: if code == 0 {
                ServiceExitCode::Win32(0)
            } else {
                ServiceExitCode::ServiceSpecific(code)
            },
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        })
    };
    report(ServiceState::Running, 0)?;
    let result = tokio::runtime::Runtime::new()?.block_on(crate::run(config, async {
        let _ = stopped.await;
    }));
    report(ServiceState::Stopped, u32::from(result.is_err()))?;
    result
}
