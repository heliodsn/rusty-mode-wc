use thiserror::Error;

use crate::metrics::{MetricKind, MetricSample, MetricUnit};

#[derive(Debug, Error, PartialEq)]
pub enum ProtocolError {
    #[error("valor de métrica inválido (não finito ou negativo): {0}")]
    InvalidMetricValue(f32),
    #[error("payload_size ({payload_size}) é menor que o mínimo exigido ({min_required})")]
    PayloadTooSmall {
        payload_size: usize,
        min_required: usize,
    },
}

/// Modo de exibição no display numérico do watercooler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
    CpuTemp,
    GpuTemp,
    CpuUsage,
    GpuUsage,
    RamUsage,
}

impl From<MetricKind> for DisplayMode {
    fn from(kind: MetricKind) -> Self {
        match kind {
            MetricKind::CpuTemp => Self::CpuTemp,
            MetricKind::GpuTemp => Self::GpuTemp,
            MetricKind::CpuUsage => Self::CpuUsage,
            MetricKind::GpuUsage => Self::GpuUsage,
            MetricKind::RamUsage => Self::RamUsage,
        }
    }
}

impl DisplayMode {
    /// Byte provisório de modo/canal usado apenas pelo encoder genérico de teste.
    pub fn provisional_mode_byte(self) -> u8 {
        match self {
            Self::CpuTemp => 0x01,
            Self::GpuTemp => 0x02,
            Self::CpuUsage => 0x03,
            Self::GpuUsage => 0x04,
            Self::RamUsage => 0x05,
        }
    }
}

/// Quadro lógico já normalizado pronto para ser serializado no formato binário do display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayFrame {
    pub mode: DisplayMode,
    pub value: u8,
    pub unit: MetricUnit,
}

impl DisplayFrame {
    pub fn from_sample(sample: &MetricSample) -> Result<Self, ProtocolError> {
        if !sample.value.is_finite() || sample.value < 0.0 {
            return Err(ProtocolError::InvalidMetricValue(sample.value));
        }

        let max_val = match sample.unit {
            MetricUnit::Percent => 100.0,
            MetricUnit::Celsius => 199.0,
        };

        let clamped = sample.value.clamp(0.0, max_val).round() as u8;

        Ok(Self {
            mode: DisplayMode::from(sample.kind),
            value: clamped,
            unit: sample.unit,
        })
    }
}

/// Estratégia de checksum usada no framing do relatório HID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChecksumStrategy {
    None,
    SumMod256,
    Xor,
}

impl ChecksumStrategy {
    pub fn compute(self, bytes: &[u8]) -> Option<u8> {
        match self {
            Self::None => None,
            Self::SumMod256 => {
                let sum = bytes.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
                Some(sum)
            }
            Self::Xor => {
                let xor = bytes.iter().fold(0u8, |acc, &b| acc ^ b);
                Some(xor)
            }
        }
    }
}

/// Parâmetros de framing do protocolo HID.
///
/// Após capturar os pacotes reais com USBPcap/Wireshark, ajuste estes campos
/// ou implemente um `PacketEncoder` específico do controlador descoberto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolSpec {
    pub report_id: u8,
    pub payload_size: usize,
    pub header: Vec<u8>,
    pub checksum: ChecksumStrategy,
}

impl ProtocolSpec {
    pub fn provisional(report_id: u8, payload_size: usize) -> Self {
        Self {
            report_id,
            payload_size,
            // TODO(usbpcap): substituir pelo cabeçalho real capturado no Wireshark.
            header: vec![0xAA, 0x55],
            checksum: ChecksumStrategy::SumMod256,
        }
    }
}

/// Pacote pronto para envio via `hidapi`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidPacket {
    pub report_id: u8,
    pub payload: Vec<u8>,
}

impl HidPacket {
    /// Retorna o buffer no formato esperado por `hidapi::HidDevice::write`,
    /// onde o primeiro byte é obrigatoriamente o Report ID.
    pub fn as_hidapi_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(1 + self.payload.len());
        buf.push(self.report_id);
        buf.extend_from_slice(&self.payload);
        buf
    }

    /// Formata o pacote em hexadecimal legível para logs e `--dry-run`.
    pub fn format_hex(&self) -> String {
        let payload_hex = self
            .payload
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!("RID={:02X} | {}", self.report_id, payload_hex)
    }
}

/// Trait plugável de serialização de `DisplayFrame` em `HidPacket`.
pub trait PacketEncoder {
    fn encode(&self, frame: &DisplayFrame) -> Result<HidPacket, ProtocolError>;
}

/// Conjunto completo de telemetria no formato original do `SendTemp.exe`
/// (documentado em `Jaimedsf/risemode-temp` e confirmado na captura USBPcap):
///
/// - `payload[0]` (byte 1 no `WriteFile`): valor principal exibido no visor (CPU °C ou métrica ativa)
/// - `payload[1]` (byte 2): temperatura da GPU (°C)
/// - `payload[2]` (byte 3): uso da CPU (%)
/// - `payload[3]` (byte 4): uso da RAM (%)
/// - `payload[4]` (byte 5): temperatura da placa-mãe (°C)
/// - `payload[5]` (byte 6): uso da GPU (%)
/// - `payload[6..=7]`: zeros
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TelemetryReport {
    pub primary_value: u8,
    pub gpu_temp: u8,
    pub cpu_usage: u8,
    pub ram_usage: u8,
    pub mobo_temp: u8,
    pub gpu_usage: u8,
}

/// Encoder para o controlador Rise Mode / Mancer `VID=0xAA88 / PID=0x8666`.
///
/// Protocolo validado via USBPcap, rotina `--test-display` e engenharia reversa
/// comunitária (`Jaimedsf/risemode-temp`):
/// - Transferência: HID Interrupt OUT (`endpoint 0x02`), Report ID `0x00`, 8 bytes, sem checksum.
/// - Apenas o **Byte 0** é exibido nos visores de 2 dígitos (`0..=99`), mas os demais slots
///   (`1..=5`) seguem o layout do `SendTemp.exe` para compatibilidade com outras revisões OEM.
/// - O controlador responde no endpoint IN `0x82` com o complemento bit-a-bit (`!b`) dos 8 bytes.
#[derive(Debug, Clone)]
pub struct RiseModeAa88Encoder {
    report_id: u8,
}

impl RiseModeAa88Encoder {
    pub const PAYLOAD_SIZE: usize = 8;
    pub const MAX_DISPLAY_VALUE: u8 = 99;

    pub fn new(report_id: u8) -> Self {
        Self { report_id }
    }

    pub fn encode_telemetry(&self, report: &TelemetryReport) -> HidPacket {
        let clamp = |v: u8| v.min(Self::MAX_DISPLAY_VALUE);
        let payload = vec![
            clamp(report.primary_value),
            report.gpu_temp.min(199),
            report.cpu_usage.min(100),
            report.ram_usage.min(100),
            report.mobo_temp.min(199),
            report.gpu_usage.min(100),
            0x00,
            0x00,
        ];
        HidPacket {
            report_id: self.report_id,
            payload,
        }
    }
}

impl Default for RiseModeAa88Encoder {
    fn default() -> Self {
        Self::new(0x00)
    }
}

impl PacketEncoder for RiseModeAa88Encoder {
    fn encode(&self, frame: &DisplayFrame) -> Result<HidPacket, ProtocolError> {
        Ok(self.encode_telemetry(&TelemetryReport {
            primary_value: frame.value,
            ..Default::default()
        }))
    }
}

/// Encoder provisório genérico (mantido para testes de framing configurável).
/// do watercooler Rise Mode ainda está sendo capturado via USBPcap.
///
/// Layout provisório do payload:
/// - `[0..header.len()]`: cabeçalho fixo (ex.: `AA 55`)
/// - `[header.len()]`: byte do modo (`01`=CPU°C, `02`=GPU°C, `03`=CPU%, `04`=GPU%)
/// - `[header.len() + 1]`: valor inteiro (`0..=199` ou `0..=100`)
/// - bytes intermediários preenchidos com `0x00`
/// - último byte: checksum (quando `checksum != ChecksumStrategy::None`)
#[derive(Debug, Clone)]
pub struct RiseModeProvisionalEncoder {
    spec: ProtocolSpec,
}

impl RiseModeProvisionalEncoder {
    pub fn new(spec: ProtocolSpec) -> Self {
        Self { spec }
    }
}

impl PacketEncoder for RiseModeProvisionalEncoder {
    fn encode(&self, frame: &DisplayFrame) -> Result<HidPacket, ProtocolError> {
        let checksum_len = usize::from(self.spec.checksum != ChecksumStrategy::None);
        let min_required = self.spec.header.len() + 2 + checksum_len;

        if self.spec.payload_size < min_required {
            return Err(ProtocolError::PayloadTooSmall {
                payload_size: self.spec.payload_size,
                min_required,
            });
        }

        let mut payload = vec![0u8; self.spec.payload_size];
        let h_len = self.spec.header.len();
        payload[..h_len].copy_from_slice(&self.spec.header);
        payload[h_len] = frame.mode.provisional_mode_byte();
        payload[h_len + 1] = frame.value;

        if let Some(csum) = self
            .spec
            .checksum
            .compute(&payload[..self.spec.payload_size - 1])
        {
            payload[self.spec.payload_size - 1] = csum;
        }

        Ok(HidPacket {
            report_id: self.spec.report_id,
            payload,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_clamps_and_rounds_values() {
        let sample = MetricSample::new(MetricKind::CpuTemp, 62.6, "test");
        let frame = DisplayFrame::from_sample(&sample).expect("amostra válida");
        assert_eq!(frame.mode, DisplayMode::CpuTemp);
        assert_eq!(frame.value, 63);
        assert_eq!(frame.unit, MetricUnit::Celsius);

        let over_pct = MetricSample::new(MetricKind::GpuUsage, 115.0, "test");
        let frame_pct = DisplayFrame::from_sample(&over_pct).expect("porcentagem válida");
        assert_eq!(frame_pct.value, 100);
        assert_eq!(frame_pct.unit, MetricUnit::Percent);
    }

    #[test]
    fn frame_rejects_negative_and_nan() {
        let neg = MetricSample::new(MetricKind::CpuTemp, -1.0, "test");
        assert!(DisplayFrame::from_sample(&neg).is_err());

        let nan = MetricSample::new(MetricKind::GpuTemp, f32::NAN, "test");
        assert!(DisplayFrame::from_sample(&nan).is_err());
    }

    #[test]
    fn checksum_strategies_work() {
        let data = [0xAA, 0x55, 0x01, 0x3C];
        assert_eq!(ChecksumStrategy::None.compute(&data), None);
        assert_eq!(
            ChecksumStrategy::SumMod256.compute(&data),
            Some(0xAAu8.wrapping_add(0x55).wrapping_add(0x01).wrapping_add(0x3C))
        );
        assert_eq!(
            ChecksumStrategy::Xor.compute(&data),
            Some(0xAA ^ 0x55 ^ 0x01 ^ 0x3C)
        );
    }

    #[test]
    fn provisional_encoder_builds_expected_packet() {
        let spec = ProtocolSpec::provisional(0x00, 8);
        let encoder = RiseModeProvisionalEncoder::new(spec);
        let sample = MetricSample::new(MetricKind::CpuTemp, 60.0, "test");
        let frame = DisplayFrame::from_sample(&sample).unwrap();

        let packet = encoder.encode(&frame).unwrap();
        assert_eq!(packet.report_id, 0x00);
        assert_eq!(packet.payload.len(), 8);
        assert_eq!(packet.payload[0], 0xAA);
        assert_eq!(packet.payload[1], 0x55);
        assert_eq!(packet.payload[2], 0x01); // CpuTemp
        assert_eq!(packet.payload[3], 60); // 0x3C
        assert_eq!(packet.payload[4..7], [0x00, 0x00, 0x00]);
        let expected_sum = 0xAAu8.wrapping_add(0x55).wrapping_add(0x01).wrapping_add(60);
        assert_eq!(packet.payload[7], expected_sum);

        let raw = packet.as_hidapi_bytes();
        assert_eq!(raw.len(), 9);
        assert_eq!(raw[0], 0x00);
        assert!(packet.format_hex().starts_with("RID=00 | AA 55 01 3C"));
    }

    #[test]
    fn encoder_rejects_too_small_payload() {
        let spec = ProtocolSpec::provisional(0x00, 3);
        let encoder = RiseModeProvisionalEncoder::new(spec);
        let sample = MetricSample::new(MetricKind::GpuUsage, 42.0, "test");
        let frame = DisplayFrame::from_sample(&sample).unwrap();

        assert!(matches!(
            encoder.encode(&frame),
            Err(ProtocolError::PayloadTooSmall { .. })
        ));
    }

    #[test]
    fn aa88_encoder_matches_verified_8_byte_layout_and_clamps_to_99() {
        let encoder = RiseModeAa88Encoder::default();

        let sample = MetricSample::new(MetricKind::CpuTemp, 49.0, "test");
        let frame = DisplayFrame::from_sample(&sample).unwrap();
        let packet = encoder.encode(&frame).unwrap();
        assert_eq!(packet.report_id, 0x00);
        assert_eq!(packet.payload, vec![0x31, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
        assert_eq!(packet.as_hidapi_bytes().len(), 9);

        let full_usage = MetricSample::new(MetricKind::CpuUsage, 100.0, "test");
        let full_frame = DisplayFrame::from_sample(&full_usage).unwrap();
        let full_packet = encoder.encode(&full_frame).unwrap();
        assert_eq!(full_packet.payload[0], 99);

        let full = encoder.encode_telemetry(&TelemetryReport {
            primary_value: 49,
            gpu_temp: 77,
            cpu_usage: 35,
            ram_usage: 62,
            mobo_temp: 44,
            gpu_usage: 88,
        });
        assert_eq!(full.payload, vec![49, 77, 35, 62, 44, 88, 0, 0]);
    }
}
