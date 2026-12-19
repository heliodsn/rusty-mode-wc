pub mod external;
pub mod native;
pub mod pawnio;

use std::fmt;

use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::config::{MetricsConfig, ProviderKind};
use crate::metrics::external::{HwInfoProvider, LibreHardwareMonitorProvider};
use crate::metrics::native::NativeWindowsProvider;
use crate::metrics::pawnio::PawnIoProvider;

/// Métricas suportadas para exibição no display numérico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum MetricKind {
    #[value(name = "cpu_temp", alias = "cpu-temp")]
    CpuTemp,
    #[value(name = "gpu_temp", alias = "gpu-temp")]
    GpuTemp,
    #[value(name = "cpu_usage", alias = "cpu-usage")]
    CpuUsage,
    #[value(name = "gpu_usage", alias = "gpu-usage")]
    GpuUsage,
    #[value(name = "ram_usage", alias = "ram-usage")]
    RamUsage,
}

impl MetricKind {
    pub fn unit(self) -> MetricUnit {
        match self {
            Self::CpuTemp | Self::GpuTemp => MetricUnit::Celsius,
            Self::CpuUsage | Self::GpuUsage | Self::RamUsage => MetricUnit::Percent,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::CpuTemp => "CPU Temp",
            Self::GpuTemp => "GPU Temp",
            Self::CpuUsage => "CPU Usage",
            Self::GpuUsage => "GPU Usage",
            Self::RamUsage => "RAM Usage",
        }
    }
}

impl fmt::Display for MetricKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetricUnit {
    Celsius,
    Percent,
}

impl fmt::Display for MetricUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Celsius => f.write_str("°C"),
            Self::Percent => f.write_str("%"),
        }
    }
}

/// Uma leitura normalizada de métrica pronta para ir ao módulo `protocol`.
#[derive(Debug, Clone, PartialEq)]
pub struct MetricSample {
    pub kind: MetricKind,
    pub value: f32,
    pub unit: MetricUnit,
    pub source: String,
}

impl MetricSample {
    pub fn new(kind: MetricKind, value: f32, source: impl Into<String>) -> Self {
        Self {
            kind,
            value,
            unit: kind.unit(),
            source: source.into(),
        }
    }
}

#[derive(Debug, Error)]
pub enum MetricError {
    #[error("métrica '{metric}' não suportada pelo provider '{provider}': {hint}")]
    Unsupported {
        metric: MetricKind,
        provider: &'static str,
        hint: &'static str,
    },
    #[error("falha ao consultar provider '{provider}': {detail}")]
    Unavailable {
        provider: &'static str,
        detail: String,
    },
    #[error("nenhum provider conseguiu ler '{metric}': {details}")]
    AllProvidersFailed {
        metric: MetricKind,
        details: String,
    },
}

/// Interface plugável de coleta de métricas.
///
/// Mantemos toda leitura atrás desta trait para nunca depender de drivers
/// legados vulneráveis (como WinRing0) embutidos no executável.
pub trait MetricsProvider {
    fn name(&self) -> &'static str;
    fn read_metric(&mut self, kind: MetricKind) -> Result<MetricSample, MetricError>;
}

/// Encadeia múltiplos providers em ordem de prioridade (ex.: LHM/HWiNFO -> Nativo Windows).
pub struct FallbackMetricsProvider {
    providers: Vec<Box<dyn MetricsProvider>>,
}

impl FallbackMetricsProvider {
    pub fn new(providers: Vec<Box<dyn MetricsProvider>>) -> Self {
        Self { providers }
    }
}

impl MetricsProvider for FallbackMetricsProvider {
    fn name(&self) -> &'static str {
        "fallback"
    }

    fn read_metric(&mut self, kind: MetricKind) -> Result<MetricSample, MetricError> {
        let mut attempts = Vec::with_capacity(self.providers.len());

        for provider in &mut self.providers {
            match provider.read_metric(kind) {
                Ok(sample) => return Ok(sample),
                Err(err) => attempts.push(format!("{}: {err}", provider.name())),
            }
        }

        Err(MetricError::AllProvidersFailed {
            metric: kind,
            details: attempts.join(" | "),
        })
    }
}

/// Provider sintético para testes unitários e validação do fluxo em `--dry-run`.
#[derive(Debug, Default)]
pub struct SimulatedMetricsProvider {
    tick: u32,
}

impl SimulatedMetricsProvider {
    pub fn new() -> Self {
        Self { tick: 0 }
    }
}

impl MetricsProvider for SimulatedMetricsProvider {
    fn name(&self) -> &'static str {
        "simulated"
    }

    fn read_metric(&mut self, kind: MetricKind) -> Result<MetricSample, MetricError> {
        let delta = (self.tick % 10) as f32;
        self.tick = self.tick.wrapping_add(1);

        let value = match kind {
            MetricKind::CpuTemp => 48.0 + delta,
            MetricKind::GpuTemp => 55.0 + delta,
            MetricKind::CpuUsage => 20.0 + delta * 5.0,
            MetricKind::GpuUsage => 30.0 + delta * 6.0,
            MetricKind::RamUsage => 40.0 + delta * 2.0,
        };

        Ok(MetricSample::new(kind, value, self.name()))
    }
}

/// Constrói o provider de métricas conforme o `config.toml`.
pub fn build_provider(cfg: &MetricsConfig) -> Box<dyn MetricsProvider> {
    match cfg.provider {
        ProviderKind::Simulated => Box::new(SimulatedMetricsProvider::new()),
        ProviderKind::Native => Box::new(NativeWindowsProvider::new()),
        ProviderKind::Pawnio => Box::new(PawnIoProvider::new(
            cfg.pawnio_lib_path.clone(),
            cfg.pawnio_module_path.clone(),
            cfg.cpu_temp_offset_c.unwrap_or(0.0),
        )),
        ProviderKind::LibreHardwareMonitor => Box::new(LibreHardwareMonitorProvider::new(
            cfg.lhm_endpoint
                .clone()
                .unwrap_or_else(|| LibreHardwareMonitorProvider::DEFAULT_ENDPOINT.to_string()),
        )),
        ProviderKind::HwInfo => Box::new(HwInfoProvider::new(
            cfg.hwinfo_source
                .clone()
                .unwrap_or_else(|| HwInfoProvider::DEFAULT_SOURCE.to_string()),
        )),
        ProviderKind::Auto => {
            let lhm = cfg
                .lhm_endpoint
                .clone()
                .unwrap_or_else(|| LibreHardwareMonitorProvider::DEFAULT_ENDPOINT.to_string());
            let hwinfo = cfg
                .hwinfo_source
                .clone()
                .unwrap_or_else(|| HwInfoProvider::DEFAULT_SOURCE.to_string());

            let chain: Vec<Box<dyn MetricsProvider>> = vec![
                Box::new(NativeWindowsProvider::new()),
                Box::new(PawnIoProvider::new(
                    cfg.pawnio_lib_path.clone(),
                    cfg.pawnio_module_path.clone(),
                    cfg.cpu_temp_offset_c.unwrap_or(0.0),
                )),
                Box::new(HwInfoProvider::new(hwinfo)),
                Box::new(LibreHardwareMonitorProvider::new(lhm)),
            ];
            Box::new(FallbackMetricsProvider::new(chain))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct AlwaysFailingProvider;

    impl MetricsProvider for AlwaysFailingProvider {
        fn name(&self) -> &'static str {
            "failing_stub"
        }

        fn read_metric(&mut self, kind: MetricKind) -> Result<MetricSample, MetricError> {
            Err(MetricError::Unsupported {
                metric: kind,
                provider: self.name(),
                hint: "stub indisponível",
            })
        }
    }

    #[test]
    fn simulated_provider_reads_all_four_metrics() {
        let mut provider = SimulatedMetricsProvider::new();

        for kind in [
            MetricKind::CpuTemp,
            MetricKind::GpuTemp,
            MetricKind::CpuUsage,
            MetricKind::GpuUsage,
        ] {
            let sample = provider.read_metric(kind).expect("leitura simulada");
            assert_eq!(sample.kind, kind);
            assert_eq!(sample.unit, kind.unit());
            assert!(sample.value >= 0.0);
        }
    }

    #[test]
    fn fallback_provider_uses_next_available_provider() {
        let mut fallback = FallbackMetricsProvider::new(vec![
            Box::new(AlwaysFailingProvider),
            Box::new(SimulatedMetricsProvider::new()),
        ]);

        let sample = fallback
            .read_metric(MetricKind::CpuTemp)
            .expect("deve cair para o provider simulado");
        assert_eq!(sample.source, "simulated");
        assert_eq!(sample.kind, MetricKind::CpuTemp);
    }

    #[test]
    fn fallback_provider_returns_error_when_all_fail() {
        let mut fallback = FallbackMetricsProvider::new(vec![Box::new(AlwaysFailingProvider)]);

        let err = fallback
            .read_metric(MetricKind::GpuTemp)
            .expect_err("todos falharam");
        assert!(matches!(err, MetricError::AllProvidersFailed { .. }));
    }
}
