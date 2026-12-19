use crate::metrics::{MetricError, MetricKind, MetricSample, MetricsProvider};

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::process::Command;
    use std::ptr;
    use std::thread;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_sys::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
        PDH_MORE_DATA,
    };
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    use super::*;

    type NvmlReturn = i32;
    type NvmlDevice = *mut c_void;
    const NVML_SUCCESS: NvmlReturn = 0;
    const NVML_TEMPERATURE_GPU: u32 = 0;

    #[repr(C)]
    #[derive(Default)]
    struct NvmlUtilization {
        gpu: u32,
        memory: u32,
    }

    type FnNvmlInit = unsafe extern "C" fn() -> NvmlReturn;
    type FnNvmlShutdown = unsafe extern "C" fn() -> NvmlReturn;
    type FnNvmlDeviceGetHandleByIndex =
        unsafe extern "C" fn(index: u32, device: *mut NvmlDevice) -> NvmlReturn;
    type FnNvmlDeviceGetTemperature =
        unsafe extern "C" fn(device: NvmlDevice, sensor_type: u32, temp: *mut u32) -> NvmlReturn;
    type FnNvmlDeviceGetUtilizationRates =
        unsafe extern "C" fn(device: NvmlDevice, utilization: *mut NvmlUtilization) -> NvmlReturn;

    #[derive(Clone, Copy)]
    struct CpuTimesSnapshot {
        idle: u64,
        kernel: u64,
        user: u64,
    }

    struct NvmlSession {
        module: HMODULE,
        shutdown: FnNvmlShutdown,
        get_handle: FnNvmlDeviceGetHandleByIndex,
        get_temp: FnNvmlDeviceGetTemperature,
        get_util: FnNvmlDeviceGetUtilizationRates,
    }

    impl NvmlSession {
        fn load() -> Result<Self, String> {
            let candidates = [
                "C:\\Windows\\System32\\nvml.dll",
                "C:\\Program Files\\NVIDIA Corporation\\NVSMI\\nvml.dll",
                "nvml.dll",
            ];

            let mut module: HMODULE = ptr::null_mut();
            for path in candidates {
                let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
                // SAFETY: string NUL-terminated válida passada para LoadLibraryW.
                let loaded = unsafe { LoadLibraryW(wide.as_ptr()) };
                if !loaded.is_null() {
                    module = loaded;
                    break;
                }
            }

            if module.is_null() {
                return Err("nvml.dll não encontrada (driver NVIDIA ausente)".to_string());
            }

            unsafe {
                let init: FnNvmlInit = load_proc(module, b"nvmlInit_v2\0")
                    .or_else(|_| load_proc(module, b"nvmlInit\0"))
                    .map_err(|e| {
                        FreeLibrary(module);
                        e
                    })?;
                let shutdown: FnNvmlShutdown = load_proc(module, b"nvmlShutdown\0").map_err(|e| {
                    FreeLibrary(module);
                    e
                })?;
                let get_handle: FnNvmlDeviceGetHandleByIndex =
                    load_proc(module, b"nvmlDeviceGetHandleByIndex_v2\0")
                        .or_else(|_| load_proc(module, b"nvmlDeviceGetHandleByIndex\0"))
                        .map_err(|e| {
                            FreeLibrary(module);
                            e
                        })?;
                let get_temp: FnNvmlDeviceGetTemperature =
                    load_proc(module, b"nvmlDeviceGetTemperature\0").map_err(|e| {
                        FreeLibrary(module);
                        e
                    })?;
                let get_util: FnNvmlDeviceGetUtilizationRates =
                    load_proc(module, b"nvmlDeviceGetUtilizationRates\0").map_err(|e| {
                        FreeLibrary(module);
                        e
                    })?;

                let rc = init();
                if rc != NVML_SUCCESS {
                    FreeLibrary(module);
                    return Err(format!("nvmlInit falhou com código {rc}"));
                }

                Ok(Self {
                    module,
                    shutdown,
                    get_handle,
                    get_temp,
                    get_util,
                })
            }
        }

        fn read_gpu_metrics(&self) -> Result<(u32, u32), String> {
            unsafe {
                let mut device: NvmlDevice = ptr::null_mut();
                let rc = (self.get_handle)(0, &mut device);
                if rc != NVML_SUCCESS || device.is_null() {
                    return Err(format!("nvmlDeviceGetHandleByIndex falhou (código {rc})"));
                }

                let mut temp: u32 = 0;
                let rc_temp = (self.get_temp)(device, NVML_TEMPERATURE_GPU, &mut temp);
                if rc_temp != NVML_SUCCESS {
                    return Err(format!("nvmlDeviceGetTemperature falhou (código {rc_temp})"));
                }

                let mut util = NvmlUtilization::default();
                let rc_util = (self.get_util)(device, &mut util);
                if rc_util != NVML_SUCCESS {
                    return Err(format!(
                        "nvmlDeviceGetUtilizationRates falhou (código {rc_util})"
                    ));
                }

                Ok((temp, util.gpu))
            }
        }
    }

    impl Drop for NvmlSession {
        fn drop(&mut self) {
            unsafe {
                let _ = (self.shutdown)();
                FreeLibrary(self.module);
            }
        }
    }

    unsafe fn load_proc<T>(module: HMODULE, name: &[u8]) -> Result<T, String> {
        let sym = GetProcAddress(module, name.as_ptr()).ok_or_else(|| {
            let label = String::from_utf8_lossy(name);
            format!("símbolo '{label}' ausente em nvml.dll")
        })?;
        Ok(std::mem::transmute_copy(&sym))
    }

    fn read_system_times() -> Result<CpuTimesSnapshot, String> {
        let mut idle = Default::default();
        let mut kernel = Default::default();
        let mut user = Default::default();

        // SAFETY: ponteiros válidos para FILETIME.
        let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
        if ok == 0 {
            return Err("GetSystemTimes retornou erro".to_string());
        }

        let to_u64 = |ft: windows_sys::Win32::Foundation::FILETIME| -> u64 {
            ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
        };

        Ok(CpuTimesSnapshot {
            idle: to_u64(idle),
            kernel: to_u64(kernel),
            user: to_u64(user),
        })
    }

    fn compute_cpu_usage_pct(prev: CpuTimesSnapshot, curr: CpuTimesSnapshot) -> Option<f32> {
        let idle_delta = curr.idle.saturating_sub(prev.idle);
        let kernel_delta = curr.kernel.saturating_sub(prev.kernel);
        let user_delta = curr.user.saturating_sub(prev.user);
        let total = kernel_delta.saturating_add(user_delta);
        if total == 0 {
            return None;
        }
        let busy = total.saturating_sub(idle_delta);
        Some(((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32)
    }

    /// Tenta ler temperatura via WMI ACPI (`MSAcpi_ThermalZoneTemperature`) em tenths of Kelvin.
    fn try_read_acpi_cpu_temp() -> Result<f32, String> {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let output = Command::new("powershell")
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature -ErrorAction Stop | Select-Object -First 1 -ExpandProperty CurrentTemperature",
            ])
            .output()
            .map_err(|e| format!("falha ao consultar WMI ACPI: {e}"))?;

        if !output.status.success() {
            return Err("MSAcpi_ThermalZoneTemperature não disponível nesta placa-mãe".to_string());
        }

        let text = String::from_utf8_lossy(&output.stdout);
        let raw_dk: f32 = text
            .trim()
            .parse()
            .map_err(|_| "retorno WMI ACPI vazio ou inválido".to_string())?;
        let celsius = (raw_dk / 10.0) - 273.15;
        if !(0.0..=150.0).contains(&celsius) {
            return Err(format!("temperatura ACPI fora da faixa: {celsius:.1}°C"));
        }
        Ok(celsius)
    }

    struct PdhGpuUsageSession {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
        primed: bool,
    }

    impl PdhGpuUsageSession {
        fn open() -> Result<Self, String> {
            unsafe {
                let mut query: PDH_HQUERY = ptr::null_mut();
                let rc = PdhOpenQueryW(ptr::null(), 0, &mut query);
                if rc != 0 || query.is_null() {
                    return Err(format!("PdhOpenQueryW falhou (0x{rc:08X})"));
                }

                let path: Vec<u16> = "\\GPU Engine(*engtype_3D)\\Utilization Percentage"
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();

                let mut counter: PDH_HCOUNTER = ptr::null_mut();
                let rc_add = PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter);
                if rc_add != 0 || counter.is_null() {
                    PdhCloseQuery(query);
                    return Err(format!("PdhAddEnglishCounterW falhou (0x{rc_add:08X})"));
                }

                let _ = PdhCollectQueryData(query);
                Ok(Self {
                    query,
                    counter,
                    primed: false,
                })
            }
        }

        fn read_usage_pct(&mut self) -> Result<f32, String> {
            unsafe {
                if !self.primed {
                    thread::sleep(Duration::from_millis(200));
                    self.primed = true;
                }

                let rc = PdhCollectQueryData(self.query);
                if rc != 0 {
                    return Err(format!("PdhCollectQueryData falhou (0x{rc:08X})"));
                }

                let mut buf_size: u32 = 0;
                let mut item_count: u32 = 0;
                let rc_size = PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut buf_size,
                    &mut item_count,
                    ptr::null_mut(),
                );

                if rc_size != PDH_MORE_DATA && rc_size != 0 {
                    return Err(format!(
                        "PdhGetFormattedCounterArrayW(size) falhou (0x{rc_size:08X})"
                    ));
                }

                if buf_size == 0 {
                    return Ok(0.0);
                }

                let elem_size = std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
                let cap = (buf_size as usize).div_ceil(elem_size);
                let mut items: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> =
                    vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); cap];

                let rc_data = PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut buf_size,
                    &mut item_count,
                    items.as_mut_ptr(),
                );

                if rc_data != 0 {
                    return Err(format!(
                        "PdhGetFormattedCounterArrayW(data) falhou (0x{rc_data:08X})"
                    ));
                }

                let mut sum = 0.0f64;
                for item in items.iter().take(item_count as usize) {
                    if item.FmtValue.CStatus == 0 {
                        let v = item.FmtValue.Anonymous.doubleValue;
                        if v.is_finite() && v > 0.0 {
                            sum += v;
                        }
                    }
                }

                Ok(sum.clamp(0.0, 100.0) as f32)
            }
        }
    }

    impl Drop for PdhGpuUsageSession {
        fn drop(&mut self) {
            unsafe {
                let _ = PdhCloseQuery(self.query);
            }
        }
    }

    /// Provider nativo Windows 100% user-space (sem WinRing0).
    #[derive(Default)]
    pub struct NativeWindowsProvider {
        prev_cpu: Option<CpuTimesSnapshot>,
        nvml: Option<Result<NvmlSession, String>>,
        pdh_gpu: Option<Result<PdhGpuUsageSession, String>>,
        acpi_supported: Option<bool>,
    }

    impl NativeWindowsProvider {
        pub fn new() -> Self {
            Self::default()
        }

        fn read_cpu_usage(&mut self) -> Result<MetricSample, MetricError> {
            let prev = match self.prev_cpu {
                Some(p) => p,
                None => {
                    let first = read_system_times().map_err(|detail| MetricError::Unavailable {
                        provider: self.name(),
                        detail,
                    })?;
                    thread::sleep(Duration::from_millis(200));
                    first
                }
            };

            let curr = read_system_times().map_err(|detail| MetricError::Unavailable {
                provider: self.name(),
                detail,
            })?;
            self.prev_cpu = Some(curr);

            let pct = compute_cpu_usage_pct(prev, curr).unwrap_or(0.0);
            Ok(MetricSample::new(MetricKind::CpuUsage, pct, self.name()))
        }

        fn ensure_nvml(&mut self) -> Result<&NvmlSession, MetricError> {
            if self.nvml.is_none() {
                self.nvml = Some(NvmlSession::load());
            }
            match self.nvml.as_ref().expect("nvml inicializado") {
                Ok(session) => Ok(session),
                Err(detail) => Err(MetricError::Unavailable {
                    provider: self.name(),
                    detail: detail.clone(),
                }),
            }
        }
    }

    impl MetricsProvider for NativeWindowsProvider {
        fn name(&self) -> &'static str {
            "native_windows"
        }

        fn read_metric(&mut self, kind: MetricKind) -> Result<MetricSample, MetricError> {
            match kind {
                MetricKind::CpuUsage => self.read_cpu_usage(),
                MetricKind::RamUsage => {
                    let mut mem = MEMORYSTATUSEX {
                        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                        ..Default::default()
                    };
                    let ok = unsafe { GlobalMemoryStatusEx(&mut mem) };
                    if ok == 0 {
                        return Err(MetricError::Unavailable {
                            provider: self.name(),
                            detail: "GlobalMemoryStatusEx falhou".to_string(),
                        });
                    }
                    Ok(MetricSample::new(
                        MetricKind::RamUsage,
                        mem.dwMemoryLoad as f32,
                        "win32:mem",
                    ))
                }
                MetricKind::GpuTemp => {
                    let session = self.ensure_nvml()?;
                    let (temp, _) =
                        session
                            .read_gpu_metrics()
                            .map_err(|detail| MetricError::Unavailable {
                                provider: self.name(),
                                detail,
                            })?;
                    Ok(MetricSample::new(MetricKind::GpuTemp, temp as f32, "nvml"))
                }
                MetricKind::GpuUsage => {
                    if let Ok(session) = self.ensure_nvml() {
                        if let Ok((_, util)) = session.read_gpu_metrics() {
                            return Ok(MetricSample::new(MetricKind::GpuUsage, util as f32, "nvml"));
                        }
                    }

                    // Fallback universal WDDM (funciona em NVIDIA, AMD e Intel)
                    let provider_name = self.name();
                    if self.pdh_gpu.is_none() {
                        self.pdh_gpu = Some(PdhGpuUsageSession::open());
                    }
                    match self.pdh_gpu.as_mut().expect("pdh inicializado") {
                        Ok(pdh) => {
                            let pct = pdh.read_usage_pct().map_err(|detail| {
                                MetricError::Unavailable {
                                    provider: provider_name,
                                    detail,
                                }
                            })?;
                            Ok(MetricSample::new(MetricKind::GpuUsage, pct, "pdh:gpu_3d"))
                        }
                        Err(detail) => Err(MetricError::Unavailable {
                            provider: provider_name,
                            detail: detail.clone(),
                        }),
                    }
                }
                MetricKind::CpuTemp => {
                    if self.acpi_supported == Some(false) {
                        return Err(MetricError::Unsupported {
                            metric: kind,
                            provider: self.name(),
                            hint: "placa-mãe não expõe CPU temp via WMI ACPI; use LibreHardwareMonitor ou HWiNFO",
                        });
                    }
                    match try_read_acpi_cpu_temp() {
                        Ok(temp) => {
                            self.acpi_supported = Some(true);
                            Ok(MetricSample::new(MetricKind::CpuTemp, temp, "wmi_acpi"))
                        }
                        Err(detail) => {
                            self.acpi_supported = Some(false);
                            Err(MetricError::Unavailable {
                                provider: self.name(),
                                detail,
                            })
                        }
                    }
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    #[derive(Debug, Default)]
    pub struct NativeWindowsProvider;

    impl NativeWindowsProvider {
        pub fn new() -> Self {
            Self
        }
    }

    impl MetricsProvider for NativeWindowsProvider {
        fn name(&self) -> &'static str {
            "native_windows"
        }

        fn read_metric(&mut self, kind: MetricKind) -> Result<MetricSample, MetricError> {
            Err(MetricError::Unsupported {
                metric: kind,
                provider: self.name(),
                hint: "provider nativo disponível apenas no Windows",
            })
        }
    }
}

pub use imp::NativeWindowsProvider;
