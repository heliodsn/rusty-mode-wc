use std::ffi::CString;

use hidapi::{DeviceInfo, HidApi, HidDevice};
use thiserror::Error;

use crate::config::DeviceConfig;
use crate::protocol::HidPacket;

#[derive(Debug, Error)]
pub enum HidError {
    #[error("falha ao inicializar hidapi: {0}")]
    Init(String),
    #[error("nenhum dispositivo HID correspondeu ao filtro ({0}). Rode --list-hid para inspecionar os dispositivos conectados.")]
    DeviceNotFound(String),
    #[error("filtro ambíguo: {count} interfaces HID corresponderam ({filter}). Especifique usage_page, usage ou interface_number no config.toml.")]
    AmbiguousDevice { count: usize, filter: String },
    #[error("falha ao abrir interface HID '{path}': {detail}")]
    Open { path: String, detail: String },
    #[error("falha ao escrever relatório HID: {0}")]
    Write(String),
}

/// Resumo imutável de uma interface USB HID descoberta no sistema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidDeviceSummary {
    pub vendor_id: u16,
    pub product_id: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub interface_number: i32,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial_number: Option<String>,
    pub path: String,
}

impl HidDeviceSummary {
    fn from_device_info(info: &DeviceInfo) -> Self {
        Self {
            vendor_id: info.vendor_id(),
            product_id: info.product_id(),
            usage_page: info.usage_page(),
            usage: info.usage(),
            interface_number: info.interface_number(),
            manufacturer: info.manufacturer_string().map(ToOwned::to_owned),
            product: info.product_string().map(ToOwned::to_owned),
            serial_number: info.serial_number().map(ToOwned::to_owned),
            path: info.path().to_string_lossy().into_owned(),
        }
    }
}

/// Filtro seguro para identificar exatamente UMA interface HID alvo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidDeviceFilter {
    pub vendor_id: u16,
    pub product_id: u16,
    pub usage_page: Option<u16>,
    pub usage: Option<u16>,
    pub interface_number: Option<i32>,
}

impl From<&DeviceConfig> for HidDeviceFilter {
    fn from(cfg: &DeviceConfig) -> Self {
        Self {
            vendor_id: cfg.vendor_id,
            product_id: cfg.product_id,
            usage_page: cfg.usage_page,
            usage: cfg.usage,
            interface_number: cfg.interface_number,
        }
    }
}

impl HidDeviceFilter {
    pub fn matches(&self, dev: &HidDeviceSummary) -> bool {
        if dev.vendor_id != self.vendor_id || dev.product_id != self.product_id {
            return false;
        }
        if let Some(up) = self.usage_page {
            if dev.usage_page != up {
                return false;
            }
        }
        if let Some(u) = self.usage {
            if dev.usage != u {
                return false;
            }
        }
        if let Some(iface) = self.interface_number {
            if dev.interface_number != iface {
                return false;
            }
        }
        true
    }

    pub fn describe(&self) -> String {
        let mut parts = vec![format!(
            "VID=0x{:04X}, PID=0x{:04X}",
            self.vendor_id, self.product_id
        )];
        if let Some(up) = self.usage_page {
            parts.push(format!("usage_page=0x{up:04X}"));
        }
        if let Some(u) = self.usage {
            parts.push(format!("usage=0x{u:04X}"));
        }
        if let Some(iface) = self.interface_number {
            parts.push(format!("interface={iface}"));
        }
        parts.join(", ")
    }
}

/// Lista todas as interfaces USB HID visíveis no Windows (usado em `--list-hid`).
pub fn list_hid_devices() -> Result<Vec<HidDeviceSummary>, HidError> {
    let api = HidApi::new().map_err(|e| HidError::Init(e.to_string()))?;
    let mut devices: Vec<HidDeviceSummary> = api
        .device_list()
        .map(HidDeviceSummary::from_device_info)
        .collect();

    devices.sort_by(|a, b| {
        (
            a.vendor_id,
            a.product_id,
            a.interface_number,
            a.usage_page,
            a.usage,
        )
            .cmp(&(
                b.vendor_id,
                b.product_id,
                b.interface_number,
                b.usage_page,
                b.usage,
            ))
    });

    Ok(devices)
}

/// Tenta abrir um caminho HID específico apenas para diagnóstico (sem enviar pacotes).
pub fn probe_hid_path(path: &str) -> Result<HidDeviceSummary, HidError> {
    let api = HidApi::new().map_err(|e| HidError::Init(e.to_string()))?;
    let c_path = CString::new(path).map_err(|e| HidError::Open {
        path: path.to_string(),
        detail: format!("caminho contém byte NUL inválido: {e}"),
    })?;

    let device = api.open_path(&c_path).map_err(|e| HidError::Open {
        path: path.to_string(),
        detail: e.to_string(),
    })?;

    let info = device.get_device_info().map_err(|e| HidError::Open {
        path: path.to_string(),
        detail: e.to_string(),
    })?;

    Ok(HidDeviceSummary::from_device_info(&info))
}

/// Formata a lista de dispositivos HID em tabela legível para o terminal.
pub fn format_device_table(devices: &[HidDeviceSummary]) -> String {
    if devices.is_empty() {
        return "Nenhum dispositivo HID encontrado.".to_string();
    }

    let mut out = String::new();
    out.push_str(&format!(
        "{:<6} {:<6} {:<6} {:<6} {:<4} {:<22} {:<28} {}\n",
        "VID", "PID", "UPAGE", "USAGE", "IF", "FABRICANTE", "PRODUTO", "CAMINHO"
    ));
    out.push_str(&"-".repeat(110));
    out.push('\n');

    for d in devices {
        let mfr = d.manufacturer.as_deref().unwrap_or("-");
        let prod = d.product.as_deref().unwrap_or("-");
        out.push_str(&format!(
            "0x{:04X} 0x{:04X} 0x{:04X} 0x{:04X} {:<4} {:<22} {:<28} {}\n",
            d.vendor_id,
            d.product_id,
            d.usage_page,
            d.usage,
            d.interface_number,
            truncate(mfr, 22),
            truncate(prod, 28),
            d.path
        ));
    }

    out
}

fn truncate(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else if max_chars > 1 {
        let prefix: String = s.chars().take(max_chars - 1).collect();
        format!("{prefix}…")
    } else {
        s.chars().take(max_chars).collect()
    }
}

/// Abstração de transporte HID (permite alternar entre USB real e `--dry-run`).
pub trait HidTransport {
    fn target_description(&self) -> String;
    fn send_packet(&mut self, packet: &HidPacket) -> Result<usize, HidError>;
    fn read_response(&mut self, _buf: &mut [u8], _timeout_ms: i32) -> Result<usize, HidError> {
        Ok(0)
    }
}

/// Transporte real via `hidapi`.
pub struct HidApiTransport {
    device: HidDevice,
    description: String,
}

impl HidApiTransport {
    /// Abre exatamente uma interface HID que case com `filter`.
    ///
    /// Se houver mais de uma interface com o mesmo VID/PID (comum em dispositivos
    /// compostos no Windows), falha com `AmbiguousDevice` para evitar envio à interface errada.
    pub fn open(filter: &HidDeviceFilter) -> Result<Self, HidError> {
        let api = HidApi::new().map_err(|e| HidError::Init(e.to_string()))?;

        let matches: Vec<(HidDeviceSummary, CString)> = api
            .device_list()
            .filter_map(|info| {
                let summary = HidDeviceSummary::from_device_info(info);
                if filter.matches(&summary) {
                    Some((summary, info.path().to_owned()))
                } else {
                    None
                }
            })
            .collect();

        match matches.len() {
            0 => Err(HidError::DeviceNotFound(filter.describe())),
            1 => {
                let (summary, raw_path) = &matches[0];
                let device = api.open_path(raw_path).map_err(|e| HidError::Open {
                    path: summary.path.clone(),
                    detail: e.to_string(),
                })?;

                let description = format!(
                    "USB HID {} (produto: {}, path: {})",
                    filter.describe(),
                    summary.product.as_deref().unwrap_or("desconhecido"),
                    summary.path
                );

                Ok(Self {
                    device,
                    description,
                })
            }
            count => Err(HidError::AmbiguousDevice {
                count,
                filter: filter.describe(),
            }),
        }
    }
}

impl HidTransport for HidApiTransport {
    fn target_description(&self) -> String {
        self.description.clone()
    }

    fn send_packet(&mut self, packet: &HidPacket) -> Result<usize, HidError> {
        let bytes = packet.as_hidapi_bytes();
        self.device
            .write(&bytes)
            .map_err(|e| HidError::Write(e.to_string()))
    }

    fn read_response(&mut self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, HidError> {
        self.device
            .read_timeout(buf, timeout_ms)
            .map_err(|e| HidError::Write(format!("falha ao ler resposta HID: {e}")))
    }
}

/// Transporte seguro para `--dry-run`: não abre nem escreve em nenhum dispositivo USB.
#[derive(Debug, Default)]
pub struct DryRunTransport {
    filter_desc: String,
    sent_packets: Vec<HidPacket>,
}

impl DryRunTransport {
    pub fn new(filter: &HidDeviceFilter) -> Self {
        Self {
            filter_desc: filter.describe(),
            sent_packets: Vec::new(),
        }
    }

    pub fn sent_packets(&self) -> &[HidPacket] {
        &self.sent_packets
    }
}

impl HidTransport for DryRunTransport {
    fn target_description(&self) -> String {
        format!("DRY-RUN (nenhum pacote enviado via USB; alvo configurado: {})", self.filter_desc)
    }

    fn send_packet(&mut self, packet: &HidPacket) -> Result<usize, HidError> {
        let total_len = packet.as_hidapi_bytes().len();
        self.sent_packets.push(packet.clone());
        Ok(total_len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_device(usage_page: u16, usage: u16, iface: i32) -> HidDeviceSummary {
        HidDeviceSummary {
            vendor_id: 0x1A2B,
            product_id: 0x3C4D,
            usage_page,
            usage,
            interface_number: iface,
            manufacturer: Some("Rise Mode".to_string()),
            product: Some("AIO Digital Display".to_string()),
            serial_number: None,
            path: "\\\\?\\HID#VID_1A2B&PID_3C4D".to_string(),
        }
    }

    #[test]
    fn filter_matches_vid_pid_and_optional_selectors() {
        let dev0 = sample_device(0xFF00, 0x0001, 0);
        let dev1 = sample_device(0x0001, 0x0006, 1);

        let broad = HidDeviceFilter {
            vendor_id: 0x1A2B,
            product_id: 0x3C4D,
            usage_page: None,
            usage: None,
            interface_number: None,
        };
        assert!(broad.matches(&dev0));
        assert!(broad.matches(&dev1));

        let specific = HidDeviceFilter {
            vendor_id: 0x1A2B,
            product_id: 0x3C4D,
            usage_page: Some(0xFF00),
            usage: Some(0x0001),
            interface_number: Some(0),
        };
        assert!(specific.matches(&dev0));
        assert!(!specific.matches(&dev1));
    }

    #[test]
    fn dry_run_transport_records_packets_without_usb_io() {
        let filter = HidDeviceFilter {
            vendor_id: 0x0000,
            product_id: 0x0000,
            usage_page: None,
            usage: None,
            interface_number: None,
        };
        let mut transport = DryRunTransport::new(&filter);
        let packet = HidPacket {
            report_id: 0x00,
            payload: vec![0xAA, 0x55, 0x01, 0x3C],
        };

        let written = transport.send_packet(&packet).expect("dry-run nunca falha");
        assert_eq!(written, 5);
        assert_eq!(transport.sent_packets().len(), 1);
        assert_eq!(transport.sent_packets()[0], packet);
    }

    #[test]
    fn formats_hid_table_cleanly() {
        let empty = format_device_table(&[]);
        assert!(empty.contains("Nenhum dispositivo HID"));

        let table = format_device_table(&[sample_device(0xFF00, 0x0001, 0)]);
        assert!(table.contains("0x1A2B"));
        assert!(table.contains("0x3C4D"));
        assert!(table.contains("Rise Mode"));
    }
}
