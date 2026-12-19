use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::config::{AppConfig, DisplaySourceMode};
use crate::hid_client::{HidApiTransport, HidDeviceFilter, HidTransport};
use crate::metrics::native::NativeWindowsProvider;
use crate::metrics::{build_provider, MetricKind, MetricUnit, MetricsProvider};
use crate::protocol::{
    DisplayFrame, DisplayMode, PacketEncoder, ProtocolSpec, RiseModeAa88Encoder,
    RiseModeProvisionalEncoder, TelemetryReport,
};
use crate::sources::{
    fetch_url_number, EndpointStatusSnapshot, PushEndpointServer, PushValueEvent,
};

#[derive(Debug, Clone)]
pub struct ControllerStatus {
    pub active_mode: DisplaySourceMode,
    pub display_value: Option<u8>,
    pub source_label: String,
    pub hid_connected: bool,
    pub hid_message: String,
    pub endpoint_running: bool,
    pub endpoint_addr: String,
    pub last_error: Option<String>,
    pub poll_interval_ms: u64,
    pub url_interval_secs: u64,
    pub endpoint_port: u16,
    pub endpoint_enabled: bool,
}

impl ControllerStatus {
    fn from_config(cfg: &AppConfig) -> Self {
        Self {
            active_mode: cfg.display.active_mode(),
            display_value: None,
            source_label: "inicializando".to_string(),
            hid_connected: false,
            hid_message: "Conectando ao dispositivo HID...".to_string(),
            endpoint_running: false,
            endpoint_addr: format!("http://127.0.0.1:{}", cfg.display.endpoint_port),
            last_error: None,
            poll_interval_ms: cfg.display.poll_interval_ms,
            url_interval_secs: cfg.display.url_interval_secs,
            endpoint_port: cfg.display.endpoint_port,
            endpoint_enabled: cfg.display.endpoint_enabled,
        }
    }
}

pub enum ControllerCommand {
    ApplyConfig(AppConfig),
    SetMode(DisplaySourceMode),
    SetManualValue(u8),
    Shutdown,
}

/// Motor em background que mantém a conexão HID, lê métricas internas / URL / endpoint HTTP
/// e atualiza o display em tempo real sem travar a interface gráfica.
pub struct DisplayController {
    tx: Sender<ControllerCommand>,
    status: Arc<Mutex<ControllerStatus>>,
    worker: Option<JoinHandle<()>>,
}

impl DisplayController {
    pub fn start(
        initial_cfg: AppConfig,
        config_path: PathBuf,
        on_update: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Self {
        let status = Arc::new(Mutex::new(ControllerStatus::from_config(&initial_cfg)));
        let status_bg = Arc::clone(&status);
        let (tx, rx) = mpsc::channel();

        let worker = thread::spawn(move || {
            run_worker(initial_cfg, config_path, rx, status_bg, on_update);
        });

        Self {
            tx,
            status,
            worker: Some(worker),
        }
    }

    pub fn send(&self, cmd: ControllerCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn snapshot(&self) -> ControllerStatus {
        self.status
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }
}

impl Drop for DisplayController {
    fn drop(&mut self) {
        let _ = self.tx.send(ControllerCommand::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn run_worker(
    mut cfg: AppConfig,
    config_path: PathBuf,
    cmd_rx: Receiver<ControllerCommand>,
    status: Arc<Mutex<ControllerStatus>>,
    on_update: Option<Arc<dyn Fn() + Send + Sync>>,
) {
    let notify = || {
        if let Some(cb) = &on_update {
            cb();
        }
    };

    let mut provider: Box<dyn MetricsProvider> = build_provider(&cfg.metrics);
    let mut aux_native = NativeWindowsProvider::new();
    let mut telemetry = TelemetryReport::default();
    let mut last_aux_refresh = Instant::now() - Duration::from_secs(60);
    let mut transport: Option<Box<dyn HidTransport>> = None;
    let mut encoder: Box<dyn PacketEncoder> = make_encoder(&cfg);

    let (push_tx, push_rx) = mpsc::channel::<PushValueEvent>();
    let (url_tx, url_rx) = mpsc::channel::<Result<(u8, String), String>>();
    let mut url_fetch_in_flight = false;

    let mut endpoint_server: Option<PushEndpointServer> = None;
    reconcile_endpoint(
        &cfg,
        &mut endpoint_server,
        &push_tx,
        &status,
    );

    let mut current_value: Option<u8> = None;
    let mut current_source = String::new();
    let mut last_internal_read = Instant::now() - Duration::from_secs(60);
    let mut last_url_read = Instant::now() - Duration::from_secs(3600);
    let mut last_hid_send = Instant::now() - Duration::from_secs(60);
    let mut last_hid_retry = Instant::now() - Duration::from_secs(60);
    let mut last_endpoint_value: Option<u8> = None;

    let mut force_refresh = true;

    loop {
        // 1. Drena comandos vindos da GUI / Tray.
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                ControllerCommand::Shutdown => return,
                ControllerCommand::SetMode(mode) => {
                    cfg.display.set_active_mode(mode);
                    if mode == DisplaySourceMode::Endpoint {
                        cfg.display.endpoint_enabled = true;
                    }
                    let _ = cfg.save_to_file(&config_path);
                    reconcile_endpoint(&cfg, &mut endpoint_server, &push_tx, &status);
                    force_refresh = true;
                    update_status_meta(&status, &cfg, endpoint_server.is_some());
                    notify();
                }
                ControllerCommand::SetManualValue(val) => {
                    let clamped = val.min(RiseModeAa88Encoder::MAX_DISPLAY_VALUE);
                    cfg.display.manual_value = clamped;
                    cfg.display.set_active_mode(DisplaySourceMode::Manual);
                    let _ = cfg.save_to_file(&config_path);
                    force_refresh = true;
                    update_status_meta(&status, &cfg, endpoint_server.is_some());
                    notify();
                }
                ControllerCommand::ApplyConfig(new_cfg) => {
                    let hid_changed = new_cfg.device != cfg.device;
                    let provider_changed = new_cfg.metrics != cfg.metrics;
                    cfg = new_cfg;
                    let _ = cfg.save_to_file(&config_path);

                    if hid_changed {
                        transport = None;
                        encoder = make_encoder(&cfg);
                        last_hid_retry = Instant::now() - Duration::from_secs(60);
                    }
                    if provider_changed {
                        provider = build_provider(&cfg.metrics);
                    }

                    reconcile_endpoint(&cfg, &mut endpoint_server, &push_tx, &status);
                    force_refresh = true;
                    update_status_meta(&status, &cfg, endpoint_server.is_some());
                    notify();
                }
            }
        }

        // 2. Drena valores empurrados pelo endpoint HTTP local (sempre atualiza imediatamente!).
        while let Ok(ev) = push_rx.try_recv() {
            let clamped = ev.value.min(RiseModeAa88Encoder::MAX_DISPLAY_VALUE);
            last_endpoint_value = Some(clamped);
            current_value = Some(clamped);
            current_source = "endpoint".to_string();
            send_value_to_hid(
                clamped,
                cfg.display.active_mode(),
                &mut transport,
                &cfg,
                encoder.as_ref(),
                &mut aux_native,
                &mut telemetry,
                &mut last_aux_refresh,
                &mut last_hid_retry,
                &status,
            );
            last_hid_send = Instant::now();
            set_status_reading(&status, Some(clamped), "endpoint", None);
            notify();
        }

        // 3. Drena resultado assíncrono de busca de URL.
        while let Ok(res) = url_rx.try_recv() {
            url_fetch_in_flight = false;
            if cfg.display.active_mode() == DisplaySourceMode::Url {
                match res {
                    Ok((val, url_used)) => {
                        current_value = Some(val);
                        current_source = format!("url:{url_used}");
                        send_value_to_hid(
                            val,
                            DisplaySourceMode::Url,
                            &mut transport,
                            &cfg,
                            encoder.as_ref(),
                            &mut aux_native,
                            &mut telemetry,
                            &mut last_aux_refresh,
                            &mut last_hid_retry,
                            &status,
                        );
                        last_hid_send = Instant::now();
                        set_status_reading(&status, Some(val), &current_source, None);
                    }
                    Err(err) => {
                        set_status_reading(&status, current_value, "url", Some(err));
                    }
                }
                notify();
            }
        }

        // 4. Coleta/envio conforme o modo ativo.
        let mode = cfg.display.active_mode();
        let now = Instant::now();

        match mode {
            DisplaySourceMode::CpuTemp
            | DisplaySourceMode::GpuTemp
            | DisplaySourceMode::CpuUsage
            | DisplaySourceMode::GpuUsage
            | DisplaySourceMode::RamUsage => {
                let interval = Duration::from_millis(cfg.display.poll_interval_ms.max(100));
                if force_refresh || now.duration_since(last_internal_read) >= interval {
                    force_refresh = false;
                    last_internal_read = now;
                    let kind = mode.as_metric().expect("modo interno tem MetricKind");
                    match provider.read_metric(kind) {
                        Ok(sample) => {
                            let val = DisplayFrame::from_sample(&sample)
                                .map(|f| f.value.min(RiseModeAa88Encoder::MAX_DISPLAY_VALUE))
                                .unwrap_or(0);
                            match kind {
                                MetricKind::GpuTemp => telemetry.gpu_temp = val,
                                MetricKind::CpuUsage => telemetry.cpu_usage = val,
                                MetricKind::RamUsage => telemetry.ram_usage = val,
                                MetricKind::GpuUsage => telemetry.gpu_usage = val,
                                MetricKind::CpuTemp => {}
                            }
                            current_value = Some(val);
                            current_source = sample.source.clone();
                            send_value_to_hid(
                                val,
                                mode,
                                &mut transport,
                                &cfg,
                                encoder.as_ref(),
                                &mut aux_native,
                                &mut telemetry,
                                &mut last_aux_refresh,
                                &mut last_hid_retry,
                                &status,
                            );
                            last_hid_send = Instant::now();
                            set_status_reading(&status, Some(val), &current_source, None);
                        }
                        Err(err) => {
                            set_status_reading(&status, current_value, &current_source, Some(err.to_string()));
                        }
                    }
                    notify();
                }
            }
            DisplaySourceMode::Manual => {
                let val = cfg.display.manual_value.min(RiseModeAa88Encoder::MAX_DISPLAY_VALUE);
                if force_refresh || now.duration_since(last_hid_send) >= Duration::from_secs(1) {
                    let changed = force_refresh || current_value != Some(val) || current_source != "manual";
                    force_refresh = false;
                    current_value = Some(val);
                    current_source = "manual".to_string();
                    send_value_to_hid(
                        val,
                        mode,
                        &mut transport,
                        &cfg,
                        encoder.as_ref(),
                        &mut aux_native,
                        &mut telemetry,
                        &mut last_aux_refresh,
                        &mut last_hid_retry,
                        &status,
                    );
                    last_hid_send = Instant::now();
                    if changed {
                        set_status_reading(&status, Some(val), "manual", None);
                        notify();
                    }
                }
            }
            DisplaySourceMode::Url => {
                let interval = Duration::from_secs(cfg.display.url_interval_secs.max(1));
                if (force_refresh || now.duration_since(last_url_read) >= interval) && !url_fetch_in_flight {
                    force_refresh = false;
                    last_url_read = now;
                    let url = cfg.display.url.trim().to_string();
                    if url.is_empty() {
                        set_status_reading(
                            &status,
                            current_value,
                            "url",
                            Some("informe uma URL http:// ou https://".to_string()),
                        );
                        notify();
                    } else {
                        url_fetch_in_flight = true;
                        let tx_done = url_tx.clone();
                        thread::spawn(move || {
                            let res = fetch_url_number(&url).map(|v| (v, url));
                            let _ = tx_done.send(res);
                        });
                    }
                }

                // Keepalive do último valor válido da URL a cada 1s.
                if let Some(val) = current_value {
                    if now.duration_since(last_hid_send) >= Duration::from_secs(1) {
                        send_value_to_hid(
                            val,
                            mode,
                            &mut transport,
                            &cfg,
                            encoder.as_ref(),
                            &mut aux_native,
                            &mut telemetry,
                            &mut last_aux_refresh,
                            &mut last_hid_retry,
                            &status,
                        );
                        last_hid_send = Instant::now();
                    }
                }
            }
            DisplaySourceMode::Endpoint => {
                if force_refresh {
                    force_refresh = false;
                    if let Some(val) = last_endpoint_value {
                        current_value = Some(val);
                        current_source = "endpoint".to_string();
                        set_status_reading(&status, Some(val), "endpoint", None);
                    } else {
                        set_status_reading(
                            &status,
                            current_value,
                            &format!("aguardando push em http://127.0.0.1:{}/value", cfg.display.endpoint_port),
                            None,
                        );
                    }
                    notify();
                }

                if let Some(val) = current_value {
                    if now.duration_since(last_hid_send) >= Duration::from_secs(1) {
                        send_value_to_hid(
                            val,
                            mode,
                            &mut transport,
                            &cfg,
                            encoder.as_ref(),
                            &mut aux_native,
                            &mut telemetry,
                            &mut last_aux_refresh,
                            &mut last_hid_retry,
                            &status,
                        );
                        last_hid_send = Instant::now();
                    }
                }
            }
        }

        // Espera curta para acordar rápido em comandos da GUI ou pushes do endpoint.
        match cmd_rx.recv_timeout(Duration::from_millis(50)) {
            Ok(ControllerCommand::Shutdown) => return,
            Ok(ControllerCommand::SetMode(mode)) => {
                cfg.display.set_active_mode(mode);
                if mode == DisplaySourceMode::Endpoint {
                    cfg.display.endpoint_enabled = true;
                }
                let _ = cfg.save_to_file(&config_path);
                reconcile_endpoint(&cfg, &mut endpoint_server, &push_tx, &status);
                force_refresh = true;
                update_status_meta(&status, &cfg, endpoint_server.is_some());
                notify();
            }
            Ok(ControllerCommand::SetManualValue(val)) => {
                let clamped = val.min(RiseModeAa88Encoder::MAX_DISPLAY_VALUE);
                cfg.display.manual_value = clamped;
                cfg.display.set_active_mode(DisplaySourceMode::Manual);
                let _ = cfg.save_to_file(&config_path);
                force_refresh = true;
                update_status_meta(&status, &cfg, endpoint_server.is_some());
                notify();
            }
            Ok(ControllerCommand::ApplyConfig(new_cfg)) => {
                let hid_changed = new_cfg.device != cfg.device;
                let provider_changed = new_cfg.metrics != cfg.metrics;
                cfg = new_cfg;
                let _ = cfg.save_to_file(&config_path);

                if hid_changed {
                    transport = None;
                    encoder = make_encoder(&cfg);
                    last_hid_retry = Instant::now() - Duration::from_secs(60);
                }
                if provider_changed {
                    provider = build_provider(&cfg.metrics);
                }

                reconcile_endpoint(&cfg, &mut endpoint_server, &push_tx, &status);
                force_refresh = true;
                update_status_meta(&status, &cfg, endpoint_server.is_some());
                notify();
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn make_encoder(cfg: &AppConfig) -> Box<dyn PacketEncoder> {
    if cfg.device.payload_size == RiseModeAa88Encoder::PAYLOAD_SIZE {
        Box::new(RiseModeAa88Encoder::new(cfg.device.report_id))
    } else {
        Box::new(RiseModeProvisionalEncoder::new(ProtocolSpec::provisional(
            cfg.device.report_id,
            cfg.device.payload_size,
        )))
    }
}

fn reconcile_endpoint(
    cfg: &AppConfig,
    server: &mut Option<PushEndpointServer>,
    push_tx: &Sender<PushValueEvent>,
    status: &Arc<Mutex<ControllerStatus>>,
) {
    let want_enabled = cfg.display.endpoint_enabled;
    let want_port = cfg.display.endpoint_port;

    let matches_current = match server {
        Some(s) => want_enabled && s.port() == want_port,
        None => !want_enabled,
    };

    if matches_current {
        return;
    }

    *server = None;

    if want_enabled {
        let status_ref = Arc::clone(status);
        let status_cb = Arc::new(move || {
            let guard = status_ref.lock().unwrap_or_else(|e| e.into_inner());
            EndpointStatusSnapshot {
                mode: guard.active_mode.label().to_string(),
                value: guard.display_value,
                source: guard.source_label.clone(),
                hid_connected: guard.hid_connected,
            }
        });

        match PushEndpointServer::start(want_port, push_tx.clone(), status_cb) {
            Ok(srv) => {
                *server = Some(srv);
                if let Ok(mut st) = status.lock() {
                    st.endpoint_running = true;
                    st.endpoint_addr = format!("http://127.0.0.1:{want_port}");
                }
            }
            Err(err) => {
                if let Ok(mut st) = status.lock() {
                    st.endpoint_running = false;
                    st.endpoint_addr = format!("http://127.0.0.1:{want_port}");
                    st.last_error = Some(err);
                }
            }
        }
    } else if let Ok(mut st) = status.lock() {
        st.endpoint_running = false;
        st.endpoint_addr = format!("http://127.0.0.1:{want_port}");
    }
}

#[allow(clippy::too_many_arguments)]
fn send_value_to_hid(
    value: u8,
    mode: DisplaySourceMode,
    transport: &mut Option<Box<dyn HidTransport>>,
    cfg: &AppConfig,
    encoder: &dyn PacketEncoder,
    aux_native: &mut NativeWindowsProvider,
    telemetry: &mut TelemetryReport,
    last_aux_refresh: &mut Instant,
    last_hid_retry: &mut Instant,
    status: &Arc<Mutex<ControllerStatus>>,
) {
    if transport.is_none() {
        if last_hid_retry.elapsed() < Duration::from_secs(2) {
            return;
        }
        *last_hid_retry = Instant::now();

        let filter = HidDeviceFilter::from(&cfg.device);
        match HidApiTransport::open(&filter) {
            Ok(t) => {
                if let Ok(mut st) = status.lock() {
                    st.hid_connected = true;
                    st.hid_message = format!(
                        "Conectado (0x{:04X}:0x{:04X})",
                        cfg.device.vendor_id, cfg.device.product_id
                    );
                }
                *transport = Some(Box::new(t));
            }
            Err(err) => {
                if let Ok(mut st) = status.lock() {
                    st.hid_connected = false;
                    st.hid_message = format!("HID desconectado: {err}");
                }
                return;
            }
        }
    }

    let unit = match mode.as_metric() {
        Some(MetricKind::CpuUsage | MetricKind::GpuUsage | MetricKind::RamUsage) => {
            MetricUnit::Percent
        }
        _ => MetricUnit::Celsius,
    };

    let primary = value.min(RiseModeAa88Encoder::MAX_DISPLAY_VALUE);
    telemetry.primary_value = primary;

    let packet = if cfg.device.payload_size == RiseModeAa88Encoder::PAYLOAD_SIZE {
        // Atualiza os slots secundários do protocolo SendTemp.exe no máx. a cada 1s.
        if last_aux_refresh.elapsed() >= Duration::from_secs(1) {
            *last_aux_refresh = Instant::now();
            if let Ok(s) = aux_native.read_metric(MetricKind::GpuTemp) {
                telemetry.gpu_temp = s.value.round().clamp(0.0, 199.0) as u8;
            }
            if let Ok(s) = aux_native.read_metric(MetricKind::CpuUsage) {
                telemetry.cpu_usage = s.value.round().clamp(0.0, 100.0) as u8;
            }
            if let Ok(s) = aux_native.read_metric(MetricKind::RamUsage) {
                telemetry.ram_usage = s.value.round().clamp(0.0, 100.0) as u8;
            }
            if let Ok(s) = aux_native.read_metric(MetricKind::GpuUsage) {
                telemetry.gpu_usage = s.value.round().clamp(0.0, 100.0) as u8;
            }
        }
        RiseModeAa88Encoder::new(cfg.device.report_id).encode_telemetry(telemetry)
    } else {
        let frame = DisplayFrame {
            mode: match mode {
                DisplaySourceMode::GpuTemp => DisplayMode::GpuTemp,
                DisplaySourceMode::CpuUsage => DisplayMode::CpuUsage,
                DisplaySourceMode::GpuUsage => DisplayMode::GpuUsage,
                DisplaySourceMode::RamUsage => DisplayMode::RamUsage,
                _ => DisplayMode::CpuTemp,
            },
            value: primary,
            unit,
        };
        match encoder.encode(&frame) {
            Ok(p) => p,
            Err(err) => {
                if let Ok(mut st) = status.lock() {
                    st.last_error = Some(err.to_string());
                }
                return;
            }
        }
    };

    let mut failed = None;
    if let Some(t) = transport.as_mut() {
        if let Err(err) = t.send_packet(&packet) {
            failed = Some(err.to_string());
        } else {
            let mut rx_buf = [0u8; 8];
            let _ = t.read_response(&mut rx_buf, 100);
        }
    }

    if let Some(err) = failed {
        *transport = None;
        if let Ok(mut st) = status.lock() {
            st.hid_connected = false;
            st.hid_message = format!("Falha ao enviar para HID: {err}");
        }
    }
}

fn update_status_meta(
    status: &Arc<Mutex<ControllerStatus>>,
    cfg: &AppConfig,
    endpoint_running: bool,
) {
    if let Ok(mut st) = status.lock() {
        st.active_mode = cfg.display.active_mode();
        st.poll_interval_ms = cfg.display.poll_interval_ms;
        st.url_interval_secs = cfg.display.url_interval_secs;
        st.endpoint_enabled = cfg.display.endpoint_enabled;
        st.endpoint_port = cfg.display.endpoint_port;
        st.endpoint_running = endpoint_running;
        st.endpoint_addr = format!("http://127.0.0.1:{}", cfg.display.endpoint_port);
    }
}

fn set_status_reading(
    status: &Arc<Mutex<ControllerStatus>>,
    value: Option<u8>,
    source: &str,
    error: Option<String>,
) {
    if let Ok(mut st) = status.lock() {
        st.display_value = value;
        st.source_label = source.to_string();
        st.last_error = error;
    }
}
