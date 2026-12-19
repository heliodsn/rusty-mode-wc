use std::path::PathBuf;

use crate::metrics::{MetricError, MetricKind, MetricSample, MetricsProvider};

/// Endereço SMN `THM_TCON_CUR_TMP` para CPUs AMD Zen (Family 17h / 19h / 1Ah).
const AMD_SMN_THM_TCON_CUR_TMP: u64 = 0x0005_9800;
const AMD_CUR_TEMP_RANGE_SEL_BIT: u32 = 1 << 19; // 0x0008_0000

/// MSRs térmicos padrão Intel x86-64.
const INTEL_MSR_TEMPERATURE_TARGET: u64 = 0x01A2;
const INTEL_MSR_PACKAGE_THERM_STATUS: u64 = 0x01B1;
const INTEL_MSR_THERM_STATUS: u64 = 0x019C;

/// Fabricante detectado via CPUID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuVendor {
    Amd,
    Intel,
    Unknown,
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub fn detect_cpu_vendor() -> CpuVendor {
    #[cfg(target_arch = "x86")]
    use std::arch::x86::__cpuid;
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::__cpuid;

    let res = __cpuid(0);
    let mut vendor = [0u8; 12];
    vendor[0..4].copy_from_slice(&res.ebx.to_le_bytes());
    vendor[4..8].copy_from_slice(&res.edx.to_le_bytes());
    vendor[8..12].copy_from_slice(&res.ecx.to_le_bytes());

    match &vendor {
        b"AuthenticAMD" => CpuVendor::Amd,
        b"GenuineIntel" => CpuVendor::Intel,
        _ => CpuVendor::Unknown,
    }
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
pub fn detect_cpu_vendor() -> CpuVendor {
    CpuVendor::Unknown
}

/// Decodifica o registrador bruto `THM_TCON_CUR_TMP` (`0x00059800`) em °C.
///
/// - Bits `[31:21]`: temperatura em passos de `0.125 °C`.
/// - Bit `19` (`CUR_TEMP_RANGE_SEL`): quando `1`, subtrai `49.0 °C`.
pub fn decode_amd_tctl_temp(raw: u32, extra_offset_c: f32) -> f32 {
    let cur_tmp = raw >> 21;
    let mut temp = (cur_tmp as f32) * 0.125;
    if (raw & AMD_CUR_TEMP_RANGE_SEL_BIT) != 0 {
        temp -= 49.0;
    }
    temp + extra_offset_c
}

/// Decodifica temperatura de pacote/núcleo Intel a partir de `IA32_TEMPERATURE_TARGET` (`0x1A2`)
/// e `IA32_PACKAGE_THERM_STATUS` (`0x1B1`) ou `IA32_THERM_STATUS` (`0x19C`).
///
/// - `target_msr` bits `[23:16]`: `TjMax` em °C (usa `100.0` se zerado).
/// - `status_msr` bit `31`: `Reading Valid` (1 = leitura válida).
/// - `status_msr` bits `[22:16]`: delta digital abaixo do `TjMax`.
pub fn decode_intel_msr_temp(target_msr: u64, status_msr: u64, extra_offset_c: f32) -> Option<f32> {
    let valid = (status_msr & (1u64 << 31)) != 0;
    if !valid {
        return None;
    }

    let tj_max_raw = ((target_msr >> 16) & 0xFF) as u32;
    let tj_max = if tj_max_raw == 0 {
        100.0
    } else {
        tj_max_raw as f32
    };

    let readout = ((status_msr >> 16) & 0x7F) as f32;
    Some((tj_max - readout) + extra_offset_c)
}

#[cfg(windows)]
mod imp {
    use std::ffi::CString;
    use std::fs;
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, FreeLibrary, HANDLE, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    use super::*;

    type HResult = i32;
    const E_ACCESSDENIED: HResult = 0x8007_0005u32 as i32;

    type FnPawnIoOpen = unsafe extern "system" fn(handle: *mut HANDLE) -> HResult;
    type FnPawnIoLoad =
        unsafe extern "system" fn(handle: HANDLE, blob: *const u8, size: usize) -> HResult;
    type FnPawnIoExecute = unsafe extern "system" fn(
        handle: HANDLE,
        name: *const i8,
        input: *const u64,
        in_size: usize,
        output: *mut u64,
        out_size: usize,
        return_size: *mut usize,
    ) -> HResult;
    type FnPawnIoClose = unsafe extern "system" fn(handle: HANDLE) -> HResult;

    struct PawnIoSession {
        dll: HMODULE,
        handle: HANDLE,
        vendor: CpuVendor,
        close_fn: FnPawnIoClose,
        execute_fn: FnPawnIoExecute,
    }

    impl PawnIoSession {
        fn open_and_load(
            lib_override: Option<&str>,
            module_override: Option<&str>,
        ) -> Result<Self, String> {
            let vendor = detect_cpu_vendor();
            let default_module_name = match vendor {
                CpuVendor::Amd => "AMDFamily17.bin",
                CpuVendor::Intel => "IntelMSR.bin",
                CpuVendor::Unknown => {
                    return Err("fabricante de CPU não suportado pelo provider PawnIO".to_string());
                }
            };

            let dll_path = resolve_pawnio_dll(lib_override)?;
            let module_path = resolve_module_file(module_override, default_module_name)?;
            let blob = fs::read(&module_path).map_err(|e| {
                format!(
                    "falha ao ler módulo PawnIO '{}': {e}",
                    module_path.display()
                )
            })?;

            let wide_dll: Vec<u16> = dll_path
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();

            // SAFETY: caminho NUL-terminated válido para LoadLibraryW.
            let dll = unsafe { LoadLibraryW(wide_dll.as_ptr()) };
            if dll.is_null() {
                return Err(format!(
                    "falha ao carregar '{}' (instale o PawnIO via `winget install namazso.PawnIO`)",
                    dll_path.display()
                ));
            }

            unsafe {
                let open_fn: FnPawnIoOpen = load_proc(dll, b"pawnio_open\0").map_err(|e| {
                    FreeLibrary(dll);
                    e
                })?;
                let load_fn: FnPawnIoLoad = load_proc(dll, b"pawnio_load\0").map_err(|e| {
                    FreeLibrary(dll);
                    e
                })?;
                let execute_fn: FnPawnIoExecute =
                    load_proc(dll, b"pawnio_execute\0").map_err(|e| {
                        FreeLibrary(dll);
                        e
                    })?;
                let close_fn: FnPawnIoClose =
                    load_proc(dll, b"pawnio_close\0").map_err(|e| {
                        FreeLibrary(dll);
                        e
                    })?;

                let mut handle: HANDLE = ptr::null_mut();
                let hr = open_fn(&mut handle);
                if hr < 0 || handle.is_null() {
                    FreeLibrary(dll);
                    if hr == E_ACCESSDENIED {
                        return Err(
                            "acesso negado ao driver PawnIO (execute o terminal como Administrador)"
                                .to_string(),
                        );
                    }
                    return Err(format!(
                        "pawnio_open falhou (HRESULT=0x{:08X}). O driver PawnIO está instalado?",
                        hr as u32
                    ));
                }

                let hr_load = load_fn(handle, blob.as_ptr(), blob.len());
                if hr_load < 0 {
                    let _ = close_fn(handle);
                    FreeLibrary(dll);
                    return Err(format!(
                        "pawnio_load falhou em '{}' (HRESULT=0x{:08X})",
                        module_path.display(),
                        hr_load as u32
                    ));
                }

                Ok(Self {
                    dll,
                    handle,
                    vendor,
                    close_fn,
                    execute_fn,
                })
            }
        }

        fn execute_single_u64(&self, ioctl_name: &str, arg: u64) -> Result<u64, String> {
            let fn_name = CString::new(ioctl_name).expect("sem NUL interno");
            let input = [arg];
            let mut output = [0u64; 1];
            let mut return_size: usize = 0;

            let hr = unsafe {
                (self.execute_fn)(
                    self.handle,
                    fn_name.as_ptr(),
                    input.as_ptr(),
                    input.len(),
                    output.as_mut_ptr(),
                    output.len(),
                    &mut return_size,
                )
            };

            if hr < 0 {
                return Err(format!(
                    "pawnio_execute({ioctl_name}) falhou (HRESULT=0x{:08X})",
                    hr as u32
                ));
            }

            if return_size < 1 {
                return Err(format!("{ioctl_name} não retornou dados"));
            }

            Ok(output[0])
        }

        fn read_cpu_temp(&self, extra_offset_c: f32) -> Result<(f32, &'static str), String> {
            match self.vendor {
                CpuVendor::Amd => {
                    let raw = self.execute_single_u64("ioctl_read_smn", AMD_SMN_THM_TCON_CUR_TMP)? as u32;
                    let temp = decode_amd_tctl_temp(raw, extra_offset_c);
                    if !(0.0..=150.0).contains(&temp) {
                        return Err(format!(
                            "leitura SMN fora da faixa esperada: {temp:.1}°C (raw=0x{raw:08X})"
                        ));
                    }
                    Ok((temp, "pawnio:amd_smn"))
                }
                CpuVendor::Intel => {
                    let target = self
                        .execute_single_u64("ioctl_read_msr", INTEL_MSR_TEMPERATURE_TARGET)
                        .unwrap_or(0);

                    let pkg_status = self
                        .execute_single_u64("ioctl_read_msr", INTEL_MSR_PACKAGE_THERM_STATUS)
                        .ok()
                        .and_then(|s| decode_intel_msr_temp(target, s, extra_offset_c));

                    let temp = match pkg_status {
                        Some(t) => t,
                        None => {
                            let core_status = self
                                .execute_single_u64("ioctl_read_msr", INTEL_MSR_THERM_STATUS)?;
                            decode_intel_msr_temp(target, core_status, extra_offset_c)
                                .ok_or_else(|| {
                                    "MSR térmico Intel não retornou leitura válida (bit 31 = 0)"
                                        .to_string()
                                })?
                        }
                    };

                    if !(0.0..=150.0).contains(&temp) {
                        return Err(format!(
                            "leitura MSR Intel fora da faixa esperada: {temp:.1}°C"
                        ));
                    }
                    Ok((temp, "pawnio:intel_msr"))
                }
                CpuVendor::Unknown => Err("CPU não suportada".to_string()),
            }
        }
    }

    impl Drop for PawnIoSession {
        fn drop(&mut self) {
            unsafe {
                let hr = (self.close_fn)(self.handle);
                if hr < 0 && !self.handle.is_null() {
                    let _ = CloseHandle(self.handle);
                }
                FreeLibrary(self.dll);
            }
        }
    }

    unsafe fn load_proc<T>(module: HMODULE, name: &[u8]) -> Result<T, String> {
        let sym = GetProcAddress(module, name.as_ptr()).ok_or_else(|| {
            let label = String::from_utf8_lossy(name);
            format!("símbolo '{label}' ausente em PawnIOLib.dll")
        })?;
        Ok(std::mem::transmute_copy(&sym))
    }

    fn resolve_pawnio_dll(override_path: Option<&str>) -> Result<PathBuf, String> {
        if let Some(p) = override_path {
            let pb = PathBuf::from(p);
            if pb.exists() {
                return Ok(pb);
            }
            return Err(format!("PawnIOLib.dll configurada não encontrada em '{p}'"));
        }

        let mut candidates = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join("PawnIOLib.dll"));
            }
        }
        candidates.push(PathBuf::from("PawnIOLib.dll"));
        candidates.push(PathBuf::from(r"C:\Program Files\PawnIO\PawnIOLib.dll"));

        for c in &candidates {
            if c.exists() {
                return Ok(c.clone());
            }
        }

        Err(
            "PawnIOLib.dll não encontrada (instale via `winget install namazso.PawnIO`)"
                .to_string(),
        )
    }

    fn resolve_module_file(override_path: Option<&str>, file_name: &str) -> Result<PathBuf, String> {
        if let Some(p) = override_path {
            let pb = PathBuf::from(p);
            if pb.exists() {
                return Ok(pb);
            }
            return Err(format!(
                "módulo PawnIO configurado não encontrado em '{p}'"
            ));
        }

        let mut candidates = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join(file_name));
                candidates.push(dir.join("modules").join(file_name));
            }
        }
        candidates.push(PathBuf::from(file_name));
        candidates.push(PathBuf::from("modules").join(file_name));
        candidates.push(PathBuf::from(r"C:\Program Files\PawnIO").join(file_name));
        candidates.push(PathBuf::from(r"C:\Program Files\PawnIO\modules").join(file_name));

        for c in &candidates {
            if c.exists() {
                return Ok(c.clone());
            }
        }

        Err(format!(
            "módulo assinado '{file_name}' não encontrado (baixe de github.com/namazso/PawnIO.Modules/releases e coloque na pasta do projeto ou configure pawnio_module_path)"
        ))
    }

    /// Provider para leitura direta da temperatura da CPU (AMD Zen ou Intel) via driver assinado `PawnIO`.
    pub struct PawnIoProvider {
        lib_path: Option<String>,
        module_path: Option<String>,
        offset_c: f32,
        session: Option<Result<PawnIoSession, String>>,
    }

    impl PawnIoProvider {
        pub fn new(
            lib_path: Option<String>,
            module_path: Option<String>,
            offset_c: f32,
        ) -> Self {
            Self {
                lib_path,
                module_path,
                offset_c,
                session: None,
            }
        }

        fn ensure_session(&mut self) -> Result<&PawnIoSession, MetricError> {
            if self.session.is_none() {
                self.session = Some(PawnIoSession::open_and_load(
                    self.lib_path.as_deref(),
                    self.module_path.as_deref(),
                ));
            }
            match self.session.as_ref().expect("sessão PawnIO inicializada") {
                Ok(s) => Ok(s),
                Err(detail) => Err(MetricError::Unavailable {
                    provider: self.name(),
                    detail: detail.clone(),
                }),
            }
        }
    }

    impl MetricsProvider for PawnIoProvider {
        fn name(&self) -> &'static str {
            "pawnio"
        }

        fn read_metric(&mut self, kind: MetricKind) -> Result<MetricSample, MetricError> {
            if kind != MetricKind::CpuTemp {
                return Err(MetricError::Unsupported {
                    metric: kind,
                    provider: self.name(),
                    hint: "PawnIoProvider lê apenas CpuTemp (AMD Zen / Intel MSR)",
                });
            }

            let offset_c = self.offset_c;
            let session = self.ensure_session()?;
            let (temp, source) = session
                .read_cpu_temp(offset_c)
                .map_err(|detail| MetricError::Unavailable {
                    provider: self.name(),
                    detail,
                })?;

            Ok(MetricSample::new(MetricKind::CpuTemp, temp, source))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub struct PawnIoProvider;

    impl PawnIoProvider {
        pub fn new(
            _lib_path: Option<String>,
            _module_path: Option<String>,
            _offset_c: f32,
        ) -> Self {
            Self
        }
    }

    impl MetricsProvider for PawnIoProvider {
        fn name(&self) -> &'static str {
            "pawnio"
        }

        fn read_metric(&mut self, kind: MetricKind) -> Result<MetricSample, MetricError> {
            Err(MetricError::Unsupported {
                metric: kind,
                provider: self.name(),
                hint: "PawnIO disponível apenas no Windows",
            })
        }
    }
}

pub use imp::PawnIoProvider;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_amd_tctl_without_range_offset() {
        // 48.5 °C => 48.5 / 0.125 = 388 => 388 << 21
        let raw = 388u32 << 21;
        let temp = decode_amd_tctl_temp(raw, 0.0);
        assert!((temp - 48.5).abs() < 0.01);
    }

    #[test]
    fn decodes_amd_tctl_with_range_sel_bit_19() {
        // (99.0 °C => 792 * 0.125 = 99.0) - 49.0 = 50.0 °C
        let raw = (792u32 << 21) | AMD_CUR_TEMP_RANGE_SEL_BIT;
        let temp = decode_amd_tctl_temp(raw, 0.0);
        assert!((temp - 50.0).abs() < 0.01);

        let with_extra = decode_amd_tctl_temp(raw, -10.0);
        assert!((with_extra - 40.0).abs() < 0.01);
    }

    #[test]
    fn decodes_intel_msr_temp_correctly() {
        // TjMax = 100°C (0x64 em bits 23:16)
        let target = 100u64 << 16;
        // Delta = 42°C em bits 22:16, bit 31 = 1 (valid) => 100 - 42 = 58°C
        let status = (1u64 << 31) | (42u64 << 16);
        let temp = decode_intel_msr_temp(target, status, 0.0).expect("leitura válida");
        assert!((temp - 58.0).abs() < 0.01);

        // Sem bit 31 (valid = 0) => None
        let invalid_status = 42u64 << 16;
        assert!(decode_intel_msr_temp(target, invalid_status, 0.0).is_none());

        // TjMax ausente (0) usa fallback 100°C
        let default_tj = decode_intel_msr_temp(0, status, 0.0).expect("fallback TjMax=100");
        assert!((default_tj - 58.0).abs() < 0.01);
    }
}
