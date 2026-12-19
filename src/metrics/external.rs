use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use crate::metrics::{MetricError, MetricKind, MetricSample, MetricsProvider};

/// Adaptador local para o servidor HTTP JSON do LibreHardwareMonitor (`data.json`).
///
/// Lê somente via HTTP loopback em user-space, sem embutir drivers de kernel.
#[derive(Debug, Clone)]
pub struct LibreHardwareMonitorProvider {
    endpoint: String,
}

impl LibreHardwareMonitorProvider {
    pub const DEFAULT_ENDPOINT: &'static str = "http://127.0.0.1:8085/data.json";

    pub fn new(endpoint: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
        }
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }
}

impl MetricsProvider for LibreHardwareMonitorProvider {
    fn name(&self) -> &'static str {
        "libre_hardware_monitor"
    }

    fn read_metric(&mut self, kind: MetricKind) -> Result<MetricSample, MetricError> {
        let body = fetch_local_http_json(&self.endpoint).map_err(|detail| {
            MetricError::Unavailable {
                provider: self.name(),
                detail,
            }
        })?;

        parse_lhm_metric_from_json(&body, kind).ok_or_else(|| MetricError::Unavailable {
            provider: self.name(),
            detail: format!("sensor para '{}' não encontrado em {}", kind, self.endpoint),
        })
    }
}

fn fetch_local_http_json(url: &str) -> Result<String, String> {
    let without_scheme = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("apenas URLs http:// locais são suportadas: '{url}'"))?;

    let (host_port, path) = match without_scheme.split_once('/') {
        Some((hp, rest)) => (hp, format!("/{rest}")),
        None => (without_scheme, "/data.json".to_string()),
    };

    let addr: std::net::SocketAddr = host_port
        .parse()
        .ok()
        .or_else(|| {
            // Aceita "localhost:8085" resolvendo para loopback
            let (host, port) = host_port.split_once(':')?;
            if host.eq_ignore_ascii_case("localhost") {
                format!("127.0.0.1:{port}").parse().ok()
            } else {
                None
            }
        })
        .ok_or_else(|| format!("endereço local inválido em '{url}'"))?;

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(250))
        .map_err(|e| format!("LibreHardwareMonitor Web Server inacessível em {host_port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1000)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\nAccept: application/json\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("falha ao enviar requisição HTTP local: {e}"))?;

    let mut raw = Vec::with_capacity(32 * 1024);
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("falha ao ler resposta do LibreHardwareMonitor: {e}"))?;

    let text = String::from_utf8_lossy(&raw);
    let (headers, body) = text
        .split_once("\r\n\r\n")
        .or_else(|| text.split_once("\n\n"))
        .ok_or_else(|| "resposta HTTP inválida (sem separador de cabeçalho)".to_string())?;

    if !headers.starts_with("HTTP/1.1 200") && !headers.starts_with("HTTP/1.0 200") {
        let first_line = headers.lines().next().unwrap_or("HTTP desconhecido");
        return Err(format!("resposta HTTP inesperada: {first_line}"));
    }

    Ok(body.to_string())
}

/// Representa um sensor achatado da árvore JSON do LibreHardwareMonitor.
#[derive(Debug, Clone)]
struct LhmSensor {
    sensor_id: String,
    sensor_type: String,
    text: String,
    value_str: String,
}

/// Extrai a métrica desejada de uma resposta JSON do LibreHardwareMonitor.
pub fn parse_lhm_metric_from_json(json: &str, kind: MetricKind) -> Option<MetricSample> {
    let root = JsonParser::new(json).parse_value().ok()?;
    let mut sensors = Vec::new();
    collect_lhm_sensors(&root, &mut sensors);

    let candidate = match kind {
        MetricKind::CpuTemp => pick_best_sensor(
            &sensors,
            |s| is_cpu_sensor(s) && is_temp_sensor(s),
            &["cpu package", "core (tctl/tdie)", "tctl/tdie", "cpu core", "package"],
        ),
        MetricKind::GpuTemp => pick_best_sensor(
            &sensors,
            |s| is_gpu_sensor(s) && is_temp_sensor(s),
            &["gpu core", "gpu", "edge"],
        ),
        MetricKind::CpuUsage => pick_best_sensor(
            &sensors,
            |s| is_cpu_sensor(s) && is_load_sensor(s),
            &["cpu total", "total"],
        ),
        MetricKind::GpuUsage => pick_best_sensor(
            &sensors,
            |s| is_gpu_sensor(s) && is_load_sensor(s),
            &["gpu core", "d3d 3d", "gpu"],
        ),
        MetricKind::RamUsage => pick_best_sensor(
            &sensors,
            |s| s.sensor_id.to_ascii_lowercase().contains("/ram/") && is_load_sensor(s),
            &["memory"],
        ),
    }?;

    let val = parse_sensor_number(&candidate.value_str)?;
    Some(MetricSample::new(
        kind,
        val,
        format!("lhm:{}", candidate.text),
    ))
}

fn collect_lhm_sensors(val: &JsonVal, out: &mut Vec<LhmSensor>) {
    if let Some(obj) = val.as_object() {
        let sensor_id = obj_str(obj, "SensorId").unwrap_or_default();
        let sensor_type = obj_str(obj, "Type").unwrap_or_default();
        let text = obj_str(obj, "Text").unwrap_or_default();
        let value_str = obj_str(obj, "Value").unwrap_or_default();

        if !sensor_id.is_empty() && !value_str.is_empty() {
            out.push(LhmSensor {
                sensor_id,
                sensor_type,
                text,
                value_str,
            });
        }

        if let Some(children) = obj_get(obj, "Children").and_then(|v| v.as_array()) {
            for child in children {
                collect_lhm_sensors(child, out);
            }
        }
    } else if let Some(arr) = val.as_array() {
        for item in arr {
            collect_lhm_sensors(item, out);
        }
    }
}

fn is_cpu_sensor(s: &LhmSensor) -> bool {
    let id = s.sensor_id.to_ascii_lowercase();
    id.contains("cpu")
}

fn is_gpu_sensor(s: &LhmSensor) -> bool {
    let id = s.sensor_id.to_ascii_lowercase();
    id.contains("gpu")
}

fn is_temp_sensor(s: &LhmSensor) -> bool {
    s.sensor_type.eq_ignore_ascii_case("Temperature")
        || s.sensor_id.to_ascii_lowercase().contains("/temperature/")
}

fn is_load_sensor(s: &LhmSensor) -> bool {
    s.sensor_type.eq_ignore_ascii_case("Load")
        || s.sensor_id.to_ascii_lowercase().contains("/load/")
}

fn pick_best_sensor<'a>(
    sensors: &'a [LhmSensor],
    predicate: impl Fn(&LhmSensor) -> bool,
    preferred_names: &[&str],
) -> Option<&'a LhmSensor> {
    let filtered: Vec<&LhmSensor> = sensors
        .iter()
        .filter(|s| predicate(s) && parse_sensor_number(&s.value_str).is_some())
        .collect();

    for pref in preferred_names {
        if let Some(found) = filtered
            .iter()
            .find(|s| s.text.to_ascii_lowercase().contains(pref))
        {
            return Some(*found);
        }
    }

    filtered.into_iter().next()
}

/// Faz parsing de strings como `"48,5 °C"`, `"73.2 °C"` ou `"19,0 %"`.
fn parse_sensor_number(s: &str) -> Option<f32> {
    let mut cleaned = String::new();
    let mut seen_digit = false;
    let mut seen_dot = false;

    for ch in s.trim().chars() {
        if ch.is_ascii_digit() {
            cleaned.push(ch);
            seen_digit = true;
        } else if (ch == '.' || ch == ',') && !seen_dot {
            cleaned.push('.');
            seen_dot = true;
        } else if ch == '-' && !seen_digit && cleaned.is_empty() {
            cleaned.push(ch);
        } else if seen_digit {
            break;
        }
    }

    if !seen_digit {
        return None;
    }
    cleaned.parse::<f32>().ok()
}

// --- Parser JSON minimalista e seguro (zero dependências extras) ---

#[derive(Debug)]
enum JsonVal {
    Null,
    Bool,
    Num,
    Str(String),
    Array(Vec<JsonVal>),
    Object(Vec<(String, JsonVal)>),
}

impl JsonVal {
    fn as_object(&self) -> Option<&[(String, JsonVal)]> {
        match self {
            Self::Object(pairs) => Some(pairs),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[JsonVal]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }
}

fn obj_get<'a>(obj: &'a [(String, JsonVal)], key: &str) -> Option<&'a JsonVal> {
    obj.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn obj_str(obj: &[(String, JsonVal)], key: &str) -> Option<String> {
    obj_get(obj, key)
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<JsonVal, ()> {
        match self.peek().ok_or(())? {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => self.parse_string().map(JsonVal::Str),
            b't' => self.consume_literal(b"true").map(|_| JsonVal::Bool),
            b'f' => self.consume_literal(b"false").map(|_| JsonVal::Bool),
            b'n' => self.consume_literal(b"null").map(|_| JsonVal::Null),
            b'-' | b'0'..=b'9' => self.skip_number().map(|_| JsonVal::Num),
            _ => Err(()),
        }
    }

    fn consume_literal(&mut self, lit: &[u8]) -> Result<(), ()> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(())
        }
    }

    fn skip_number(&mut self) -> Result<(), ()> {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                self.pos += 1;
            } else {
                break;
            }
        }
        Ok(())
    }

    fn parse_string(&mut self) -> Result<String, ()> {
        if self.bytes.get(self.pos) != Some(&b'"') {
            return Err(());
        }
        self.pos += 1;
        let start = self.pos;
        let mut out = String::new();
        let mut copied_up_to = start;

        while let Some(&b) = self.bytes.get(self.pos) {
            if b == b'"' {
                out.push_str(std::str::from_utf8(&self.bytes[copied_up_to..self.pos]).map_err(|_| ())?);
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                out.push_str(std::str::from_utf8(&self.bytes[copied_up_to..self.pos]).map_err(|_| ())?);
                self.pos += 1;
                let esc = *self.bytes.get(self.pos).ok_or(())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = self.bytes.get(self.pos..self.pos + 4).ok_or(())?;
                        let hex_str = std::str::from_utf8(hex).map_err(|_| ())?;
                        let code = u16::from_str_radix(hex_str, 16).map_err(|_| ())?;
                        if let Some(ch) = char::from_u32(code as u32) {
                            out.push(ch);
                        }
                        self.pos += 4;
                    }
                    _ => return Err(()),
                }
                copied_up_to = self.pos;
            } else {
                self.pos += 1;
            }
        }
        Err(())
    }

    fn parse_array(&mut self) -> Result<JsonVal, ()> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            match self.peek().ok_or(())? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Ok(JsonVal::Array(items));
                }
                _ => return Err(()),
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonVal, ()> {
        self.pos += 1; // '{'
        let mut pairs = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Object(pairs));
        }
        loop {
            if self.peek() != Some(b'"') {
                return Err(());
            }
            let key = self.parse_string()?;
            if self.peek() != Some(b':') {
                return Err(());
            }
            self.pos += 1;
            let value = self.parse_value()?;
            pairs.push((key, value));
            match self.peek().ok_or(())? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Ok(JsonVal::Object(pairs));
                }
                _ => return Err(()),
            }
        }
    }
}

// --- Adaptador local para HWiNFO Shared Memory (Global\HWiNFO_SENS_SM2) ---

/// Adaptador local para leitura de sensores expostos pelo HWiNFO (Shared Memory).
///
/// Faz apenas leitura user-space via `OpenFileMappingW` + `MapViewOfFile`, sem
/// embutir nenhum driver de kernel no binário.
#[derive(Debug, Clone)]
pub struct HwInfoProvider {
    source_name: String,
}

impl HwInfoProvider {
    pub const DEFAULT_SOURCE: &'static str = "Global\\HWiNFO_SENS_SM2";

    pub fn new(source_name: impl Into<String>) -> Self {
        Self {
            source_name: source_name.into(),
        }
    }

    pub fn source_name(&self) -> &str {
        &self.source_name
    }
}

const HWINFO_MAGIC: u32 = 0x5369_5748; // "HWiS" em little-endian
const HWINFO_READING_TEMP: u32 = 1;
const HWINFO_READING_USAGE: u32 = 7;

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct HwInfoHeader {
    signature: u32,
    version: u32,
    revision: u32,
    poll_time: i64,
    offset_sensor: u32,
    size_sensor: u32,
    num_sensors: u32,
    offset_reading: u32,
    size_reading: u32,
    num_readings: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct HwInfoSensorElement {
    sensor_id: u32,
    sensor_inst: u32,
    name_orig: [u8; 128],
    name_user: [u8; 128],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct HwInfoReadingElement {
    reading_type: u32,
    sensor_index: u32,
    reading_id: u32,
    label_orig: [u8; 128],
    label_user: [u8; 128],
    unit: [u8; 16],
    value: f64,
    value_min: f64,
    value_max: f64,
    value_avg: f64,
}

fn cstr_bytes(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).trim().to_string()
}

/// Faz parsing de um snapshot binário de memória compartilhada do HWiNFO (`HWiNFO_SENS_SM2`).
pub fn parse_hwinfo_snapshot(data: &[u8], kind: MetricKind) -> Option<MetricSample> {
    if data.len() < std::mem::size_of::<HwInfoHeader>() {
        return None;
    }

    // SAFETY: tamanho verificado e struct repr(C, packed).
    let header = unsafe { std::ptr::read_unaligned(data.as_ptr() as *const HwInfoHeader) };
    if header.signature != HWINFO_MAGIC {
        return None;
    }

    let sensor_size = header.size_sensor as usize;
    let reading_size = header.size_reading as usize;
    if sensor_size < std::mem::size_of::<HwInfoSensorElement>()
        || reading_size < std::mem::size_of::<HwInfoReadingElement>()
    {
        return None;
    }

    let mut sensors = Vec::with_capacity(header.num_sensors as usize);
    for i in 0..header.num_sensors as usize {
        let off = header.offset_sensor as usize + i * sensor_size;
        if off + std::mem::size_of::<HwInfoSensorElement>() > data.len() {
            break;
        }
        let elem = unsafe {
            std::ptr::read_unaligned(data[off..].as_ptr() as *const HwInfoSensorElement)
        };
        let name = cstr_bytes(&elem.name_orig);
        sensors.push(name);
    }

    struct Candidate {
        label: String,
        value: f32,
    }
    let mut candidates = Vec::new();

    for i in 0..header.num_readings as usize {
        let off = header.offset_reading as usize + i * reading_size;
        if off + std::mem::size_of::<HwInfoReadingElement>() > data.len() {
            break;
        }
        let elem = unsafe {
            std::ptr::read_unaligned(data[off..].as_ptr() as *const HwInfoReadingElement)
        };
        let sensor_name = sensors
            .get(elem.sensor_index as usize)
            .map(String::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let label = cstr_bytes(&elem.label_orig);
        let label_low = label.to_ascii_lowercase();
        let value = elem.value as f32;
        if !value.is_finite() {
            continue;
        }

        let matched = match kind {
            MetricKind::CpuTemp => {
                elem.reading_type == HWINFO_READING_TEMP
                    && (sensor_name.contains("cpu")
                        || sensor_name.contains("ryzen")
                        || sensor_name.contains("intel")
                        || label_low.contains("cpu")
                        || label_low.contains("tctl/tdie"))
            }
            MetricKind::GpuTemp => {
                elem.reading_type == HWINFO_READING_TEMP
                    && (sensor_name.contains("gpu")
                        || sensor_name.contains("nvidia")
                        || sensor_name.contains("radeon")
                        || label_low.contains("gpu"))
            }
            MetricKind::CpuUsage => {
                elem.reading_type == HWINFO_READING_USAGE
                    && (sensor_name.contains("cpu") || label_low.contains("cpu"))
            }
            MetricKind::GpuUsage => {
                elem.reading_type == HWINFO_READING_USAGE
                    && (sensor_name.contains("gpu")
                        || sensor_name.contains("nvidia")
                        || sensor_name.contains("radeon")
                        || label_low.contains("gpu"))
            }
            MetricKind::RamUsage => {
                elem.reading_type == HWINFO_READING_USAGE
                    && (label_low.contains("physical memory load")
                        || label_low.contains("memory load"))
            }
        };

        if matched {
            candidates.push(Candidate { label, value });
        }
    }

    let preferred: &[&str] = match kind {
        MetricKind::CpuTemp => &["cpu (tctl/tdie)", "cpu package", "tctl/tdie", "cpu"],
        MetricKind::GpuTemp => &["gpu temperature", "gpu core", "gpu"],
        MetricKind::CpuUsage => &["total cpu usage", "cpu total", "cpu usage"],
        MetricKind::GpuUsage => &["gpu core load", "gpu utilization", "d3d"],
        MetricKind::RamUsage => &["physical memory load", "memory load"],
    };

    for pref in preferred {
        if let Some(c) = candidates
            .iter()
            .find(|c| c.label.to_ascii_lowercase().contains(pref))
        {
            return Some(MetricSample::new(kind, c.value, format!("hwinfo:{}", c.label)));
        }
    }

    candidates
        .into_iter()
        .next()
        .map(|c| MetricSample::new(kind, c.value, format!("hwinfo:{}", c.label)))
}

#[cfg(windows)]
fn read_hwinfo_shared_memory(source_name: &str, kind: MetricKind) -> Result<MetricSample, String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Memory::{
        MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_READ, MEMORY_BASIC_INFORMATION,
        VirtualQuery,
    };

    let wide: Vec<u16> = source_name.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: string NUL-terminated passada para OpenFileMappingW.
    let handle = unsafe { OpenFileMappingW(FILE_MAP_READ, 0, wide.as_ptr()) };
    if handle.is_null() {
        return Err(format!(
            "memória compartilhada '{source_name}' não encontrada (HWiNFO aberto com Shared Memory ativo?)"
        ));
    }

    let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, 0) };
    if view.Value.is_null() {
        unsafe { CloseHandle(handle) };
        return Err(format!("falha ao mapear '{source_name}'"));
    }

    let mut mbi = std::mem::MaybeUninit::<MEMORY_BASIC_INFORMATION>::uninit();
    let queried = unsafe {
        VirtualQuery(
            view.Value,
            mbi.as_mut_ptr(),
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };

    let result = if queried == 0 {
        Err("VirtualQuery falhou na memória compartilhada do HWiNFO".to_string())
    } else {
        let region_size = unsafe { mbi.assume_init().RegionSize };
        let slice = unsafe { std::slice::from_raw_parts(view.Value as *const u8, region_size) };
        parse_hwinfo_snapshot(slice, kind)
            .ok_or_else(|| format!("sensor para '{kind}' não encontrado em '{source_name}'"))
    };

    unsafe {
        UnmapViewOfFile(view);
        CloseHandle(handle);
    }

    result
}

#[cfg(not(windows))]
fn read_hwinfo_shared_memory(source_name: &str, _kind: MetricKind) -> Result<MetricSample, String> {
    Err(format!(
        "Shared Memory HWiNFO ('{source_name}') disponível apenas no Windows"
    ))
}

impl MetricsProvider for HwInfoProvider {
    fn name(&self) -> &'static str {
        "hwinfo"
    }

    fn read_metric(&mut self, kind: MetricKind) -> Result<MetricSample, MetricError> {
        read_hwinfo_shared_memory(&self.source_name, kind).map_err(|detail| MetricError::Unavailable {
            provider: self.name(),
            detail,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lhm_json_tree_with_comma_and_dot_decimals() {
        let sample_json = r#"{
            "id": 0,
            "Text": "Sensor",
            "Children": [
                {
                    "Text": "AMD Ryzen 7 5700X",
                    "Children": [
                        {
                            "Text": "Temperatures",
                            "Children": [
                                {
                                    "Text": "Core (Tctl/Tdie)",
                                    "Value": "51,4 °C",
                                    "SensorId": "/amdcpu/0/temperature/2",
                                    "Type": "Temperature"
                                }
                            ]
                        },
                        {
                            "Text": "Load",
                            "Children": [
                                {
                                    "Text": "CPU Total",
                                    "Value": "24,8 %",
                                    "SensorId": "/amdcpu/0/load/0",
                                    "Type": "Load"
                                }
                            ]
                        }
                    ]
                },
                {
                    "Text": "NVIDIA GeForce RTX 2060",
                    "Children": [
                        {
                            "Text": "Temperatures",
                            "Children": [
                                {
                                    "Text": "GPU Core",
                                    "Value": "73.2 °C",
                                    "SensorId": "/nvidiagpu/0/temperature/0",
                                    "Type": "Temperature"
                                }
                            ]
                        },
                        {
                            "Text": "Load",
                            "Children": [
                                {
                                    "Text": "GPU Core",
                                    "Value": "61.0 %",
                                    "SensorId": "/nvidiagpu/0/load/0",
                                    "Type": "Load"
                                }
                            ]
                        }
                    ]
                }
            ]
        }"#;

        let cpu_t = parse_lhm_metric_from_json(sample_json, MetricKind::CpuTemp).unwrap();
        assert!((cpu_t.value - 51.4).abs() < 0.01);

        let gpu_t = parse_lhm_metric_from_json(sample_json, MetricKind::GpuTemp).unwrap();
        assert!((gpu_t.value - 73.2).abs() < 0.01);

        let cpu_u = parse_lhm_metric_from_json(sample_json, MetricKind::CpuUsage).unwrap();
        assert!((cpu_u.value - 24.8).abs() < 0.01);

        let gpu_u = parse_lhm_metric_from_json(sample_json, MetricKind::GpuUsage).unwrap();
        assert!((gpu_u.value - 61.0).abs() < 0.01);
    }

    #[test]
    fn parses_synthetic_hwinfo_shared_memory_snapshot() {
        let sensor_off = std::mem::size_of::<HwInfoHeader>();
        let sensor_sz = std::mem::size_of::<HwInfoSensorElement>();
        let reading_off = sensor_off + sensor_sz;
        let reading_sz = std::mem::size_of::<HwInfoReadingElement>();

        let header = HwInfoHeader {
            signature: HWINFO_MAGIC,
            version: 1,
            revision: 0,
            poll_time: 12345,
            offset_sensor: sensor_off as u32,
            size_sensor: sensor_sz as u32,
            num_sensors: 1,
            offset_reading: reading_off as u32,
            size_reading: reading_sz as u32,
            num_readings: 1,
        };

        let mut name_orig = [0u8; 128];
        name_orig[..7].copy_from_slice(b"CPU [#0");
        let sensor = HwInfoSensorElement {
            sensor_id: 1,
            sensor_inst: 0,
            name_orig,
            name_user: [0u8; 128],
        };

        let mut label_orig = [0u8; 128];
        label_orig[..15].copy_from_slice(b"CPU (Tctl/Tdie)");
        let mut unit = [0u8; 16];
        unit[..2].copy_from_slice(b"C\0");
        let reading = HwInfoReadingElement {
            reading_type: HWINFO_READING_TEMP,
            sensor_index: 0,
            reading_id: 1,
            label_orig,
            label_user: [0u8; 128],
            unit,
            value: 58.75,
            value_min: 40.0,
            value_max: 70.0,
            value_avg: 55.0,
        };

        let mut buf = vec![0u8; reading_off + reading_sz];
        unsafe {
            std::ptr::write_unaligned(buf.as_mut_ptr() as *mut HwInfoHeader, header);
            std::ptr::write_unaligned(
                buf[sensor_off..].as_mut_ptr() as *mut HwInfoSensorElement,
                sensor,
            );
            std::ptr::write_unaligned(
                buf[reading_off..].as_mut_ptr() as *mut HwInfoReadingElement,
                reading,
            );
        }

        let sample = parse_hwinfo_snapshot(&buf, MetricKind::CpuTemp).unwrap();
        assert!((sample.value - 58.75).abs() < 0.01);
        assert!(sample.source.contains("hwinfo:"));
    }
}
