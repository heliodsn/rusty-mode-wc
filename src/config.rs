use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

use crate::metrics::MetricKind;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("falha ao ler arquivo de configuração '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("falha ao interpretar TOML em '{path}': {source}")]
    ParseFile {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("falha ao interpretar configuração TOML: {0}")]
    ParseStr(#[from] toml::de::Error),
    #[error("falha ao serializar configuração TOML: {0}")]
    Serialize(#[from] toml::ser::Error),
    #[error("configuração inválida: {0}")]
    Validation(String),
}

/// Idioma da interface gráfica.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    #[default]
    PtBr,
    En,
}

/// Origem ativa exibida no display do watercooler.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DisplaySourceMode {
    CpuTemp,
    GpuTemp,
    CpuUsage,
    GpuUsage,
    RamUsage,
    Manual,
    Url,
    Endpoint,
}

impl DisplaySourceMode {
    pub fn from_metric(kind: MetricKind) -> Self {
        match kind {
            MetricKind::CpuTemp => Self::CpuTemp,
            MetricKind::GpuTemp => Self::GpuTemp,
            MetricKind::CpuUsage => Self::CpuUsage,
            MetricKind::GpuUsage => Self::GpuUsage,
            MetricKind::RamUsage => Self::RamUsage,
        }
    }

    pub fn as_metric(self) -> Option<MetricKind> {
        match self {
            Self::CpuTemp => Some(MetricKind::CpuTemp),
            Self::GpuTemp => Some(MetricKind::GpuTemp),
            Self::CpuUsage => Some(MetricKind::CpuUsage),
            Self::GpuUsage => Some(MetricKind::GpuUsage),
            Self::RamUsage => Some(MetricKind::RamUsage),
            Self::Manual | Self::Url | Self::Endpoint => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::CpuTemp => "CPU Temp (°C)",
            Self::GpuTemp => "GPU Temp (°C)",
            Self::CpuUsage => "CPU Uso (%)",
            Self::GpuUsage => "GPU Uso (%)",
            Self::RamUsage => "RAM Uso (%)",
            Self::Manual => "Manual",
            Self::Url => "Link (URL)",
            Self::Endpoint => "Endpoint HTTP local",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppConfig {
    pub device: DeviceConfig,
    pub display: DisplayConfig,
    #[serde(default)]
    pub metrics: MetricsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceConfig {
    #[serde(
        deserialize_with = "deserialize_hex_u16",
        serialize_with = "serialize_hex_u16"
    )]
    pub vendor_id: u16,
    #[serde(
        deserialize_with = "deserialize_hex_u16",
        serialize_with = "serialize_hex_u16"
    )]
    pub product_id: u16,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_hex_u16",
        serialize_with = "serialize_opt_hex_u16"
    )]
    pub usage_page: Option<u16>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_hex_u16",
        serialize_with = "serialize_opt_hex_u16"
    )]
    pub usage: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface_number: Option<i32>,
    #[serde(
        default,
        deserialize_with = "deserialize_hex_u8",
        serialize_with = "serialize_hex_u8"
    )]
    pub report_id: u8,
    #[serde(default = "default_payload_size")]
    pub payload_size: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DisplayConfig {
    pub metric: MetricKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<DisplaySourceMode>,
    #[serde(default = "default_poll_interval_ms")]
    pub poll_interval_ms: u64,
    #[serde(default = "default_manual_value")]
    pub manual_value: u8,
    #[serde(default)]
    pub url: String,
    #[serde(default = "default_url_interval_secs")]
    pub url_interval_secs: u64,
    #[serde(default)]
    pub endpoint_enabled: bool,
    #[serde(default = "default_endpoint_port")]
    pub endpoint_port: u16,
    #[serde(default)]
    pub static_icon: bool,
    #[serde(default)]
    pub language: UiLanguage,
}

impl DisplayConfig {
    pub fn active_mode(&self) -> DisplaySourceMode {
        self.mode
            .unwrap_or_else(|| DisplaySourceMode::from_metric(self.metric))
    }

    pub fn set_active_mode(&mut self, mode: DisplaySourceMode) {
        self.mode = Some(mode);
        if let Some(metric) = mode.as_metric() {
            self.metric = metric;
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Auto,
    Native,
    Pawnio,
    LibreHardwareMonitor,
    HwInfo,
    #[default]
    Simulated,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct MetricsConfig {
    #[serde(default)]
    pub provider: ProviderKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pawnio_lib_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pawnio_module_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_temp_offset_c: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lhm_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hwinfo_source: Option<String>,
}

fn default_payload_size() -> usize {
    8
}

fn default_poll_interval_ms() -> u64 {
    1000
}

fn default_manual_value() -> u8 {
    42
}

fn default_url_interval_secs() -> u64 {
    5
}

fn default_endpoint_port() -> u16 {
    8787
}

impl AppConfig {
    pub fn from_file(path: &Path) -> Result<Self, ConfigError> {
        let content = fs::read_to_string(path).map_err(|source| ConfigError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        toml::from_str(&content).map_err(|source| ConfigError::ParseFile {
            path: path.to_path_buf(),
            source,
        })
    }

    pub fn from_toml_str(content: &str) -> Result<Self, ConfigError> {
        Ok(toml::from_str(content)?)
    }

    pub fn to_toml_pretty(&self) -> Result<String, ConfigError> {
        Ok(toml::to_string_pretty(self)?)
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), ConfigError> {
        let serialized = self.to_toml_pretty()?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|source| ConfigError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
        }
        fs::write(path, serialized).map_err(|source| ConfigError::Io {
            path: path.to_path_buf(),
            source,
        })
    }

    pub fn default_dry_run(metric: MetricKind) -> Self {
        Self {
            device: DeviceConfig {
                vendor_id: 0x0000,
                product_id: 0x0000,
                usage_page: None,
                usage: None,
                interface_number: None,
                report_id: 0x00,
                payload_size: default_payload_size(),
            },
            display: DisplayConfig {
                metric,
                mode: Some(DisplaySourceMode::from_metric(metric)),
                poll_interval_ms: default_poll_interval_ms(),
                manual_value: default_manual_value(),
                url: String::new(),
                url_interval_secs: default_url_interval_secs(),
                endpoint_enabled: false,
                endpoint_port: default_endpoint_port(),
                static_icon: false,
                language: UiLanguage::PtBr,
            },
            metrics: MetricsConfig {
                provider: ProviderKind::Simulated,
                pawnio_lib_path: None,
                pawnio_module_path: None,
                cpu_temp_offset_c: None,
                lhm_endpoint: None,
                hwinfo_source: None,
            },
        }
    }

    pub fn validate(&self, allow_placeholder_ids: bool) -> Result<(), ConfigError> {
        if !allow_placeholder_ids && (self.device.vendor_id == 0 || self.device.product_id == 0) {
            return Err(ConfigError::Validation(
                "vendor_id e product_id devem ser preenchidos antes de enviar pacotes reais (use --list-hid para descobri-los)"
                    .to_string(),
            ));
        }

        if self.device.payload_size == 0 || self.device.payload_size > 1024 {
            return Err(ConfigError::Validation(format!(
                "payload_size inválido ({}): esperado entre 1 e 1024 bytes",
                self.device.payload_size
            )));
        }

        if self.display.poll_interval_ms < 100 {
            return Err(ConfigError::Validation(format!(
                "poll_interval_ms muito baixo ({} ms): mínimo permitido é 100 ms",
                self.display.poll_interval_ms
            )));
        }

        if self.display.url_interval_secs < 1 {
            return Err(ConfigError::Validation(
                "url_interval_secs deve ser no mínimo 1 segundo".to_string(),
            ));
        }

        if self.display.endpoint_port == 0 {
            return Err(ConfigError::Validation(
                "endpoint_port deve estar entre 1 e 65535".to_string(),
            ));
        }

        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum HexOrInt {
    Str(String),
    Int(u64),
}

fn parse_u16_str(s: &str) -> Result<u16, String> {
    let trimmed = s.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u16::from_str_radix(hex, 16)
            .map_err(|e| format!("valor hexadecimal u16 inválido '{s}': {e}"))
    } else {
        trimmed
            .parse::<u16>()
            .map_err(|e| format!("valor inteiro u16 inválido '{s}': {e}"))
    }
}

fn parse_u8_str(s: &str) -> Result<u8, String> {
    let trimmed = s.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u8::from_str_radix(hex, 16).map_err(|e| format!("valor hexadecimal u8 inválido '{s}': {e}"))
    } else {
        trimmed
            .parse::<u8>()
            .map_err(|e| format!("valor inteiro u8 inválido '{s}': {e}"))
    }
}

fn deserialize_hex_u16<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    match HexOrInt::deserialize(deserializer)? {
        HexOrInt::Str(s) => parse_u16_str(&s).map_err(serde::de::Error::custom),
        HexOrInt::Int(v) => u16::try_from(v)
            .map_err(|_| serde::de::Error::custom(format!("valor u16 fora do intervalo: {v}"))),
    }
}

fn deserialize_opt_hex_u16<'de, D>(deserializer: D) -> Result<Option<u16>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<HexOrInt>::deserialize(deserializer)?;
    match opt {
        None => Ok(None),
        Some(HexOrInt::Str(s)) => parse_u16_str(&s).map(Some).map_err(serde::de::Error::custom),
        Some(HexOrInt::Int(v)) => u16::try_from(v)
            .map(Some)
            .map_err(|_| serde::de::Error::custom(format!("valor u16 fora do intervalo: {v}"))),
    }
}

fn deserialize_hex_u8<'de, D>(deserializer: D) -> Result<u8, D::Error>
where
    D: Deserializer<'de>,
{
    match HexOrInt::deserialize(deserializer)? {
        HexOrInt::Str(s) => parse_u8_str(&s).map_err(serde::de::Error::custom),
        HexOrInt::Int(v) => u8::try_from(v)
            .map_err(|_| serde::de::Error::custom(format!("valor u8 fora do intervalo: {v}"))),
    }
}

fn serialize_hex_u16<S>(value: &u16, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(&format!("0x{value:04X}"))
}

fn serialize_opt_hex_u16<S>(value: &Option<u16>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match value {
        Some(v) => serializer.serialize_some(&format!("0x{v:04X}")),
        None => serializer.serialize_none(),
    }
}

fn serialize_hex_u8<S>(value: &u8, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(&format!("0x{value:02X}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_example_config_file() {
        let example = include_str!("../config.toml.example");
        let cfg = AppConfig::from_toml_str(example).expect("config.toml.example deve ser válido");

        assert_eq!(cfg.device.vendor_id, 0xAA88);
        assert_eq!(cfg.device.product_id, 0x8666);
        assert_eq!(cfg.device.usage_page, Some(0x0001));
        assert_eq!(cfg.device.usage, Some(0x0000));
        assert_eq!(cfg.device.report_id, 0x00);
        assert_eq!(cfg.device.payload_size, 8);
        assert_eq!(cfg.display.metric, MetricKind::CpuTemp);
        assert_eq!(cfg.display.active_mode(), DisplaySourceMode::CpuTemp);
        assert_eq!(cfg.display.poll_interval_ms, 1000);
        assert_eq!(cfg.display.url_interval_secs, 5);
        assert_eq!(cfg.display.endpoint_port, 8787);
        assert!(!cfg.display.static_icon);
        assert_eq!(cfg.display.language, UiLanguage::PtBr);
        assert_eq!(cfg.metrics.provider, ProviderKind::Auto);
    }

    #[test]
    fn round_trips_config_toml_with_hex_ids_and_new_fields() {
        let mut cfg = AppConfig::default_dry_run(MetricKind::GpuTemp);
        cfg.device.vendor_id = 0xAA88;
        cfg.device.product_id = 0x8666;
        cfg.device.usage_page = Some(0x0001);
        cfg.device.usage = Some(0x0000);
        cfg.display.set_active_mode(DisplaySourceMode::Url);
        cfg.display.manual_value = 55;
        cfg.display.url = "https://example.com/temp".to_string();
        cfg.display.url_interval_secs = 10;
        cfg.display.endpoint_enabled = true;
        cfg.display.endpoint_port = 9090;
        cfg.display.static_icon = true;
        cfg.display.language = UiLanguage::En;

        let serialized = cfg.to_toml_pretty().expect("serialização TOML");
        assert!(serialized.contains("\"0xAA88\""));
        assert!(serialized.contains("\"0x8666\""));

        let parsed = AppConfig::from_toml_str(&serialized).expect("re-parse TOML");
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn parses_hex_and_decimal_device_ids() {
        let raw = r#"
[device]
vendor_id = "0x1A2B"
product_id = 4660
usage_page = "0xFF00"
usage = 1
interface_number = 0
report_id = "0x01"
payload_size = 32

[display]
metric = "gpu_usage"
poll_interval_ms = 500

[metrics]
provider = "libre_hardware_monitor"
lhm_endpoint = "http://127.0.0.1:8085/data.json"
"#;

        let cfg = AppConfig::from_toml_str(raw).expect("TOML válido");
        assert_eq!(cfg.device.vendor_id, 0x1A2B);
        assert_eq!(cfg.device.product_id, 4660);
        assert_eq!(cfg.device.usage_page, Some(0xFF00));
        assert_eq!(cfg.device.usage, Some(1));
        assert_eq!(cfg.device.interface_number, Some(0));
        assert_eq!(cfg.device.report_id, 0x01);
        assert_eq!(cfg.device.payload_size, 32);
        assert_eq!(cfg.display.metric, MetricKind::GpuUsage);
        assert_eq!(cfg.metrics.provider, ProviderKind::LibreHardwareMonitor);
        assert!(cfg.validate(false).is_ok());
    }

    #[test]
    fn rejects_zero_vid_pid_for_live_mode() {
        let cfg = AppConfig::default_dry_run(MetricKind::CpuTemp);
        assert!(cfg.validate(true).is_ok());
        assert!(cfg.validate(false).is_err());
    }

    #[test]
    fn rejects_too_fast_poll_interval() {
        let mut cfg = AppConfig::default_dry_run(MetricKind::CpuUsage);
        cfg.display.poll_interval_ms = 50;
        assert!(cfg.validate(true).is_err());
    }
}
