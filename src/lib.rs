pub mod autostart;
pub mod config;
pub mod controller;
pub mod gui;
pub mod hid_client;
pub mod i18n;
pub mod interactive;
pub mod metrics;
pub mod protocol;
pub mod sources;

use thiserror::Error;

use crate::config::ConfigError;
use crate::hid_client::{HidError, HidTransport};
use crate::metrics::{MetricError, MetricKind, MetricSample, MetricsProvider};
use crate::protocol::{DisplayFrame, HidPacket, PacketEncoder, ProtocolError};

#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Metric(#[from] MetricError),
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    #[error(transparent)]
    Hid(#[from] HidError),
}

/// Resultado de um ciclo completo: leitura -> enquadramento -> envio.
#[derive(Debug, Clone)]
pub struct CycleReport {
    pub sample: MetricSample,
    pub frame: DisplayFrame,
    pub packet: HidPacket,
    pub bytes_written: usize,
}

/// Executa um ciclo único de coleta, codificação e envio ao transporte HID.
pub fn execute_cycle(
    metric: MetricKind,
    provider: &mut dyn MetricsProvider,
    encoder: &dyn PacketEncoder,
    transport: &mut dyn HidTransport,
) -> Result<CycleReport, AppError> {
    let sample = provider.read_metric(metric)?;
    let frame = DisplayFrame::from_sample(&sample)?;
    let packet = encoder.encode(&frame)?;
    let bytes_written = transport.send_packet(&packet)?;

    Ok(CycleReport {
        sample,
        frame,
        packet,
        bytes_written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid_client::{DryRunTransport, HidDeviceFilter};
    use crate::metrics::SimulatedMetricsProvider;
    use crate::protocol::{ProtocolSpec, RiseModeProvisionalEncoder};

    #[test]
    fn full_pipeline_runs_end_to_end_in_dry_run() {
        let mut provider = SimulatedMetricsProvider::new();
        let encoder = RiseModeProvisionalEncoder::new(ProtocolSpec::provisional(0x00, 64));
        let filter = HidDeviceFilter {
            vendor_id: 0x0000,
            product_id: 0x0000,
            usage_page: None,
            usage: None,
            interface_number: None,
        };
        let mut transport = DryRunTransport::new(&filter);

        let report = execute_cycle(MetricKind::CpuTemp, &mut provider, &encoder, &mut transport)
            .expect("ciclo dry-run completo deve ter sucesso");

        assert_eq!(report.sample.kind, MetricKind::CpuTemp);
        assert_eq!(report.bytes_written, 65); // 1 byte Report ID + 64 bytes payload
        assert_eq!(transport.sent_packets().len(), 1);
    }
}
