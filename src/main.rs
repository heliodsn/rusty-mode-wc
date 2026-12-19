use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use clap::Parser;

use rusty_mode_wc::config::{AppConfig, ProviderKind};
use rusty_mode_wc::hid_client::{
    format_device_table, list_hid_devices, probe_hid_path, DryRunTransport, HidApiTransport,
    HidDeviceFilter, HidTransport,
};
use rusty_mode_wc::interactive::{
    parse_hex_packet8, parse_interactive_line, ProbeOutcome, ProbeState,
};
use rusty_mode_wc::metrics::{build_provider, MetricKind};
use rusty_mode_wc::protocol::{
    HidPacket, PacketEncoder, ProtocolSpec, RiseModeAa88Encoder, RiseModeProvisionalEncoder,
};
use rusty_mode_wc::{execute_cycle, AppError};

#[derive(Debug, Parser)]
#[command(
    name = "rusty-mode-wc",
    version,
    about = "Envia métricas locais (CPU/GPU temp e uso) para o display USB HID de watercoolers Rise Mode."
)]
struct Cli {
    /// Caminho do arquivo de configuração TOML.
    #[arg(short, long, default_value = "config.toml")]
    config: PathBuf,

    /// Lista todos os dispositivos e interfaces USB HID conectados e encerra.
    #[arg(long)]
    list_hid: bool,

    /// Testa abrir um caminho HID específico (ex.: \\?\HID#VID_...) sem enviar dados.
    #[arg(long, value_name = "PATH")]
    probe_hid: Option<String>,

    /// Simula o envio sem abrir nem escrever em nenhum dispositivo USB HID.
    #[arg(long)]
    dry_run: bool,

    /// Executa apenas um ciclo de leitura/envio e encerra.
    #[arg(long)]
    once: bool,

    /// Sobrescreve a métrica configurada no arquivo TOML.
    #[arg(short, long, value_enum)]
    metric: Option<MetricKind>,

    /// Força o uso do provider simulado (útil para testar framing sem sensores reais).
    #[arg(long)]
    simulate: bool,

    /// Envia uma sequência curta de padrões de teste (11, 22, 33, 44, 55, 100) para mapear os bytes do display.
    #[arg(long)]
    test_display: bool,

    /// Abre um terminal interativo para testar e alterar os 8 bytes em tempo real.
    #[arg(short, long)]
    interactive: bool,

    /// Envia um único pacote de 8 bytes em hex (ex.: "31 4d 00 00 31 00 00 00") e lê a resposta.
    #[arg(long, value_name = "HEX")]
    send: Option<String>,

    /// Abre a interface gráfica com ícone na barra do relógio (bandeja do sistema).
    #[arg(long)]
    gui: bool,

    /// Inicia a interface gráfica já oculta na bandeja do relógio.
    #[arg(long)]
    tray: bool,

    /// Mantém os ícones da janela e da bandeja fixos no valor 42 (economiza processamento gráfico).
    #[arg(long)]
    static_icon: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    if let Err(err) = run(cli) {
        eprintln!("Erro: {err}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

fn run(cli: Cli) -> Result<(), AppError> {
    if cli.list_hid {
        let devices = list_hid_devices()?;
        println!("Dispositivos USB HID detectados ({}):\n", devices.len());
        print!("{}", format_device_table(&devices));
        println!("\nDica: identifique o VID/PID do watercooler Rise Mode (desconecte/reconecte o cabo USB interno ou compare com o Gerenciador de Dispositivos).");
        return Ok(());
    }

    if let Some(path) = cli.probe_hid.as_deref() {
        let summary = probe_hid_path(path)?;
        println!("Interface HID aberta com sucesso (somente diagnóstico):");
        print!("{}", format_device_table(&[summary]));
        return Ok(());
    }

    if cli.gui || cli.tray {
        let mut cfg = load_config(&cli)?;
        if cli.static_icon {
            cfg.display.static_icon = true;
        }
        cfg.validate(false)?;
        rusty_mode_wc::gui::run_gui(cfg, cli.config.clone(), cli.tray).map_err(|msg| {
            AppError::Config(rusty_mode_wc::config::ConfigError::Validation(msg))
        })?;
        return Ok(());
    }

    let mut cfg = load_config(&cli)?;

    if let Some(metric_override) = cli.metric {
        cfg.display.metric = metric_override;
    }
    if cli.simulate {
        cfg.metrics.provider = ProviderKind::Simulated;
    }

    cfg.validate(cli.dry_run)?;

    let mut provider = build_provider(&cfg.metrics);
    let encoder: Box<dyn PacketEncoder> = if cfg.device.payload_size == RiseModeAa88Encoder::PAYLOAD_SIZE
    {
        Box::new(RiseModeAa88Encoder::new(cfg.device.report_id))
    } else {
        let spec = ProtocolSpec::provisional(cfg.device.report_id, cfg.device.payload_size);
        Box::new(RiseModeProvisionalEncoder::new(spec))
    };
    let filter = HidDeviceFilter::from(&cfg.device);

    let mut transport: Box<dyn HidTransport> = if cli.dry_run {
        Box::new(DryRunTransport::new(&filter))
    } else {
        Box::new(HidApiTransport::open(&filter)?)
    };

    println!("Destino: {}", transport.target_description());

    if let Some(hex_raw) = cli.send.as_deref() {
        let bytes = parse_hex_packet8(hex_raw).map_err(|e| {
            AppError::Config(rusty_mode_wc::config::ConfigError::Validation(e.to_string()))
        })?;
        send_and_log(cfg.device.report_id, &bytes, transport.as_mut())?;
        return Ok(());
    }

    if cli.interactive {
        return run_interactive_repl(cfg.device.report_id, transport.as_mut());
    }

    if cli.test_display {
        return run_display_probe(cfg.device.report_id, transport.as_mut());
    }

    println!(
        "Métrica: {} | Provider: {} | Intervalo: {} ms",
        cfg.display.metric,
        provider.name(),
        cfg.display.poll_interval_ms
    );

    let interval = Duration::from_millis(cfg.display.poll_interval_ms);

    loop {
        let report = execute_cycle(
            cfg.display.metric,
            provider.as_mut(),
            encoder.as_ref(),
            transport.as_mut(),
        )?;

        println!(
            "[{}] {} = {}{} ({} bytes) | {}",
            report.sample.source,
            report.sample.kind,
            report.frame.value,
            report.sample.unit,
            report.bytes_written,
            report.packet.format_hex()
        );

        if cli.once {
            break;
        }

        thread::sleep(interval);
    }

    Ok(())
}

fn spawn_stdin_channel() -> mpsc::Receiver<Option<String>> {
    let (tx, rx) = mpsc::channel::<Option<String>>();
    thread::spawn(move || {
        let stdin = io::stdin();
        for line in stdin.lock().lines() {
            match line {
                Ok(text) => {
                    if tx.send(Some(text)).is_err() {
                        break;
                    }
                }
                Err(_) => {
                    let _ = tx.send(None);
                    break;
                }
            }
        }
        let _ = tx.send(None);
    });
    rx
}

fn send_keepalive(report_id: u8, bytes: &[u8; 8], transport: &mut dyn HidTransport) {
    let packet = HidPacket {
        report_id,
        payload: bytes.to_vec(),
    };
    if transport.send_packet(&packet).is_ok() {
        let mut rx_buf = [0u8; 8];
        let _ = transport.read_response(&mut rx_buf, 100);
    }
}

fn run_display_probe(report_id: u8, transport: &mut dyn HidTransport) -> Result<(), AppError> {
    let steps: &[(&str, [u8; 8])] = &[
        ("Byte 0 = 11 (isolado)", [11, 0, 0, 0, 0, 0, 0, 0]),
        ("Byte 1 = 22 (isolado)", [0, 22, 0, 0, 0, 0, 0, 0]),
        ("Byte 4 = 33 (isolado)", [0, 0, 0, 0, 33, 0, 0, 0]),
        ("Byte 0=44, Byte 1=55, Byte 4=66 (qual vence?)", [44, 55, 0, 0, 66, 0, 0, 0]),
        ("Byte 2 = 77 (com 0=40, 4=40)", [40, 0, 77, 0, 40, 0, 0, 0]),
        ("Byte 3 = 88 (com 0=40, 4=40)", [40, 0, 0, 88, 40, 0, 0, 0]),
        ("Byte 5 = 1 (com 0=41, 4=41)", [41, 0, 0, 0, 41, 1, 0, 0]),
        ("Byte 5 = 2 (com 0=42, 4=42)", [42, 0, 0, 0, 42, 2, 0, 0]),
        ("Byte 6 = 1 (com 0=43, 4=43)", [43, 0, 0, 0, 43, 0, 1, 0]),
        ("Byte 7 = 1 (com 0=44, 4=44)", [44, 0, 0, 0, 44, 0, 0, 1]),
        (
            "Bytes 2,3,5,6,7 = 0xFF (com 0=45, 4=45; testa ícones/segmentos ocultos)",
            [45, 0, 0xFF, 0xFF, 45, 0xFF, 0xFF, 0xFF],
        ),
        ("Valor 0 (tudo zerado: apaga ou mostra 00?)", [0, 0, 0, 0, 0, 0, 0, 0]),
        ("Valor 99 (máximo 2 dígitos)", [99, 0, 0, 0, 99, 0, 0, 0]),
        ("Valor 100 (testa 3 dígitos em 100%)", [100, 0, 0, 0, 100, 0, 0, 0]),
        ("Valor 255 (overflow de byte)", [255, 0, 0, 0, 255, 0, 0, 0]),
    ];

    println!("\n=== Rotina Guiada de Testes ({} passos) ===", steps.len());
    println!("Instruções: olhe para o display e aperte [Enter] para avançar ao próximo passo.");
    println!("Opcional: digite o que apareceu antes de apertar Enter (ex.: '11', 'nada', 'apagou') ou 'q' para sair.\n");

    let rx = spawn_stdin_channel();
    let mut results: Vec<(usize, &str, String)> = Vec::new();

    'outer: for (idx, (desc, bytes)) in steps.iter().enumerate() {
        println!("[PASSO {}/{}] {}", idx + 1, steps.len(), desc);
        send_and_log(report_id, bytes, transport)?;
        print!("  [Enter = próximo | ou anote o que viu]: ");
        let _ = io::stdout().flush();

        let mut last_tick = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(Some(line)) => {
                    let note = line.trim().to_string();
                    if note.eq_ignore_ascii_case("q") || note.eq_ignore_ascii_case("quit") {
                        println!("\nRotina interrompida pelo usuário.");
                        break 'outer;
                    }
                    results.push((
                        idx + 1,
                        *desc,
                        if note.is_empty() {
                            "(sem anotação)".to_string()
                        } else {
                            note
                        },
                    ));
                    println!();
                    break;
                }
                Ok(None) => break 'outer,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if last_tick.elapsed() >= Duration::from_secs(1) {
                        send_keepalive(report_id, bytes, transport);
                        last_tick = Instant::now();
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break 'outer,
            }
        }
    }

    if !results.is_empty() {
        println!("=== Resumo da Rotina (pode colar no chat) ===");
        for (num, desc, note) in results {
            println!("{num:02}. {desc} -> {note}");
        }
    }

    Ok(())
}

fn send_and_log(
    report_id: u8,
    bytes: &[u8; 8],
    transport: &mut dyn HidTransport,
) -> Result<(), AppError> {
    let packet = HidPacket {
        report_id,
        payload: bytes.to_vec(),
    };
    let written = transport.send_packet(&packet)?;
    let mut rx_buf = [0u8; 8];
    let read_len = transport.read_response(&mut rx_buf, 250)?;

    println!("  TX -> {}", packet.format_hex());
    if read_len > 0 {
        let rx_hex = rx_buf[..read_len]
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        println!("  RX <- {rx_hex} ({written} bytes enviados)");
    } else {
        println!("  ({written} bytes enviados; sem resposta no IN endpoint)");
    }
    Ok(())
}

fn print_interactive_help() {
    println!(
        "\nComandos disponíveis no modo interativo:\n\
         \x20 <8 bytes hex>     ex.: 31 4d 00 00 31 00 00 00  ou  314d000031000000\n\
         \x20 set <idx> <val>   altera byte 0..7 (decimal ou 0xHEX), ex.: set 0 42  ou  set 2 0xFF\n\
         \x20 <idx>=<val>       atalho curto, ex.: 0=42  ou  4=42  ou  2=0x01\n\
         \x20 fill <val>        preenche os 8 bytes com o mesmo valor (ex.: fill 0x55)\n\
         \x20 zero              zera todos os 8 bytes (00 00 00 00 00 00 00 00)\n\
         \x20 + / -             incrementa ou decrementa o último byte editado\n\
         \x20 Enter (vazio)     reenvia o buffer atual imediatamente\n\
         \x20 auto on | off     liga/desliga o reenvio keepalive a cada 1s (padrão: ON)\n\
         \x20 show              mostra o buffer atual em hex e decimal\n\
         \x20 help | quit       exibe esta ajuda ou sai\n"
    );
}

fn run_interactive_repl(
    report_id: u8,
    transport: &mut dyn HidTransport,
) -> Result<(), AppError> {
    let mut state = ProbeState::default();
    println!("\n=== Cliente Interativo HID (Rise Mode 0xAA88:0x8666) ===");
    print_interactive_help();
    println!("{}", state.format_status());
    send_and_log(report_id, &state.bytes, transport)?;

    let rx = spawn_stdin_channel();

    print!("\nhid> ");
    let _ = io::stdout().flush();

    let mut last_tick = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Some(line)) => {
                match parse_interactive_line(&line) {
                    Ok(cmd) => match state.apply(cmd) {
                        ProbeOutcome::SendAndPrint => {
                            if let Err(err) = send_and_log(report_id, &state.bytes, transport) {
                                eprintln!("Erro ao enviar: {err}");
                            }
                            last_tick = Instant::now();
                        }
                        ProbeOutcome::InfoOnly(msg) => println!("{msg}"),
                        ProbeOutcome::ShowHelp => print_interactive_help(),
                        ProbeOutcome::Quit => {
                            println!("Encerrando cliente interativo.");
                            break;
                        }
                    },
                    Err(err) => println!("Erro de sintaxe: {err}"),
                }
                print!("hid> ");
                let _ = io::stdout().flush();
            }
            Ok(None) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if state.auto_refresh && last_tick.elapsed() >= Duration::from_secs(1) {
                    send_keepalive(report_id, &state.bytes, transport);
                    last_tick = Instant::now();
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    Ok(())
}

fn load_config(cli: &Cli) -> Result<AppConfig, AppError> {
    if cli.config.exists() {
        Ok(AppConfig::from_file(&cli.config)?)
    } else if cli.dry_run {
        println!(
            "Arquivo '{}' não encontrado; usando configuração padrão em modo --dry-run.",
            cli.config.display()
        );
        Ok(AppConfig::default_dry_run(
            cli.metric.unwrap_or(MetricKind::CpuTemp),
        ))
    } else {
        Err(AppError::Config(
            rusty_mode_wc::config::ConfigError::Validation(format!(
                "arquivo '{}' não encontrado. Copie 'config.toml.example' para 'config.toml' ou use --dry-run.",
                cli.config.display()
            )),
        ))
    }
}
