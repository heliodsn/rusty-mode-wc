#![windows_subsystem = "windows"]

use std::path::PathBuf;

use rusty_mode_wc::config::AppConfig;
use rusty_mode_wc::gui::run_gui;
use rusty_mode_wc::metrics::MetricKind;

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *const core::ffi::c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> windows_sys::Win32::Foundation::HANDLE;
}

#[cfg(windows)]
struct AppMutexGuard(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl AppMutexGuard {
    fn acquire(name: &str) -> Self {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
        Self(handle)
    }
}

#[cfg(windows)]
impl Drop for AppMutexGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

fn default_config_path() -> PathBuf {
    // 1. Modo desenvolvimento / portátil na pasta atual
    let local = PathBuf::from("config.toml");
    if local.exists() {
        return local;
    }

    // 2. Modo portátil ao lado do executável
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside = dir.join("config.toml");
            if beside.exists() {
                return beside;
            }
        }
    }

    // 3. Modo instalado (ex.: C:\Program Files\rusty-mode-wc\): usa %APPDATA%\rusty-mode-wc\config.toml
    // para permitir salvar configurações mesmo sem privilégio de Administrador.
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.trim().is_empty() {
            return PathBuf::from(appdata)
                .join("rusty-mode-wc")
                .join("config.toml");
        }
    }

    local
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("Panic em rusty-mode-wc-gui:\n{info}");
        let crash_path = std::env::temp_dir().join("rusty-mode-wc-crash.log");
        let _ = std::fs::write(&crash_path, &msg);
        show_fatal_error(&msg);
    }));

    // Mutex nomeado detectado pelo instalador Inno Setup (`AppMutex=RustyModeWcGuiMutex`)
    // para fechar o aplicativo em execução durante atualizações ou desinstalação.
    #[cfg(windows)]
    let _app_mutex = AppMutexGuard::acquire("RustyModeWcGuiMutex");

    let args: Vec<String> = std::env::args().collect();
    let start_hidden = args.iter().any(|a| a == "--tray" || a == "--minimized");
    let force_static_icon = args.iter().any(|a| a == "--static-icon");

    let config_path = find_arg_value(&args, "--config")
        .or_else(|| find_arg_value(&args, "-c"))
        .map(PathBuf::from)
        .unwrap_or_else(default_config_path);

    let mut cfg = match AppConfig::from_file(&config_path) {
        Ok(c) => c,
        Err(_) => {
            let mut fallback = AppConfig::default_dry_run(MetricKind::CpuTemp);
            fallback.device.vendor_id = 0xAA88;
            fallback.device.product_id = 0x8666;
            fallback.device.usage_page = Some(0x0001);
            fallback.device.usage = Some(0x0000);
            fallback.device.payload_size = 8;
            fallback.metrics.provider = rusty_mode_wc::config::ProviderKind::Auto;
            fallback
        }
    };
    if force_static_icon {
        cfg.display.static_icon = true;
    }

    if let Err(err) = run_gui(cfg, config_path, start_hidden) {
        show_fatal_error(&err);
    }
}

fn find_arg_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].clone())
}

#[cfg(windows)]
fn show_fatal_error(msg: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let title: Vec<u16> = "Rise Mode Display — Erro\0".encode_utf16().collect();
    let text: Vec<u16> = format!("{msg}\0").encode_utf16().collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(windows))]
fn show_fatal_error(msg: &str) {
    eprintln!("Erro: {msg}");
}
