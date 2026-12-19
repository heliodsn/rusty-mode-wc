use crate::autostart::AutostartStatus;
use crate::config::{DisplaySourceMode, UiLanguage};

/// Catálogo completo de textos traduzidos da interface gráfica (`PT-BR` e `English`).
pub struct Strings {
    pub main_title: &'static str,
    pub admin_banner_text: &'static str,
    pub btn_restart_admin: &'static str,

    pub grp_status: &'static str,
    pub status_initializing: &'static str,
    pub status_connecting_hid: &'static str,
    pub status_ok: &'static str,
    pub status_warning_prefix: &'static str,
    pub status_endpoint_active_prefix: &'static str,
    pub hid_connected_prefix: &'static str,
    pub hid_disconnected_prefix: &'static str,

    pub grp_source: &'static str,
    pub radio_cpu_temp: &'static str,
    pub radio_gpu_temp: &'static str,
    pub radio_cpu_usage: &'static str,
    pub radio_gpu_usage: &'static str,
    pub radio_ram_usage: &'static str,
    pub radio_url: &'static str,
    pub radio_endpoint: &'static str,
    pub radio_manual: &'static str,

    pub btn_apply: &'static str,
    pub btn_hide: &'static str,
    pub btn_quit: &'static str,

    pub tray_initializing_tip: &'static str,
    pub tray_open_window: &'static str,
    pub tray_settings: &'static str,
    pub tray_help: &'static str,
    pub tray_exit: &'static str,

    pub settings_title: &'static str,
    pub grp_url: &'static str,
    pub lbl_url: &'static str,
    pub lbl_url_every: &'static str,
    pub grp_endpoint: &'static str,
    pub check_endpoint: &'static str,
    pub lbl_port: &'static str,
    pub endpoint_hint_body_word: &'static str,
    pub endpoint_hint_or_word: &'static str,
    pub grp_perf: &'static str,
    pub lbl_poll: &'static str,
    pub lbl_language: &'static str,
    pub check_static_icon: &'static str,
    pub grp_startup: &'static str,
    pub btn_startup_apps: &'static str,
    pub btn_task_scheduler: &'static str,
    pub lbl_status_prefix: &'static str,
    pub btn_close: &'static str,

    pub help_title_prefix: &'static str,
    pub btn_open_repo: &'static str,
    pub help_text: &'static str,

    pub dialog_config_error_title: &'static str,
    pub err_invalid_manual: &'static str,
    pub err_invalid_url_secs: &'static str,
    pub err_invalid_port: &'static str,
    pub err_invalid_poll_ms: &'static str,
    pub err_locate_exe: &'static str,
    pub err_restart_admin: &'static str,
    pub err_open_browser: &'static str,
    pub err_open_startup_apps: &'static str,
    pub err_open_task_scheduler: &'static str,

    pub autostart_dialog_title: &'static str,
    pub autostart_removed_msg: &'static str,
    pub autostart_non_admin_title: &'static str,
    pub autostart_non_admin_warning: &'static str,
    pub autostart_enabled_admin_title_prefix: &'static str,
    pub autostart_enabled_normal_title_prefix: &'static str,
    pub autostart_status_disabled: &'static str,
    pub autostart_status_normal: &'static str,
    pub autostart_status_admin: &'static str,
    pub autostart_status_both: &'static str,
    pub autostart_btn_remove: &'static str,
    pub autostart_btn_upgrade_admin: &'static str,
    pub autostart_btn_switch_normal: &'static str,
    pub autostart_btn_add_admin: &'static str,
    pub autostart_btn_add_normal: &'static str,
}

const HELP_TEXT_PT_BR: &str = concat!(
    "RUSTY-MODE-WC v",
    env!("CARGO_PKG_VERSION"),
    " — GUIA RÁPIDO (RESUMO DO README)\r\n",
    "============================================================\r\n",
    "Versão: ",
    env!("CARGO_PKG_VERSION"),
    "  ·  Repositório: ",
    env!("CARGO_PKG_REPOSITORY"),
    "\r\n\r\n",
    "O QUE É ESTE SOFTWARE\r\n",
    "Utilitário local em Rust para Windows que envia métricas ao display numérico USB HID\r\n",
    "de watercoolers Rise Mode (0xAA88:0x8666), substituindo o SendTemp.exe original sem\r\n",
    "embutir drivers de kernel vulneráveis (como o WinRing0).\r\n\r\n",
    "POR QUE É PRECISO MODO ADMINISTRADOR PARA TEMPERATURA DA CPU?\r\n",
    "No Windows x64, programas comuns em user-space não podem executar RDMSR nem ler o\r\n",
    "barramento SMN/PCI da CPU diretamente:\r\n",
    "• Softwares legados embutiam o driver WinRing0 (CVE-2020-14979), que antivírus colocam\r\n",
    "  em quarentena por expor acesso arbitrário ao hardware.\r\n",
    "• Este utilitário usa o driver assinado PawnIO (instalado à parte via\r\n",
    "  'winget install namazso.PawnIO') com módulos assinados em modules/.\r\n",
    "• A chamada pawnio_open exige processo elevado; sem Administrador ela retorna\r\n",
    "  E_ACCESSDENIED (0x80070005). Se usar HWiNFO (Shared Memory) ou LibreHardwareMonitor\r\n",
    "  (servidor HTTP local em 127.0.0.1:8085), o modo Admin não é exigido por este app.\r\n\r\n",
    "MÉTRICAS SUPORTADAS E ORIGEM DOS DADOS\r\n",
    "• Temperatura da CPU (°C): PawnIO (AMD Zen via AMDFamily17.bin / Intel via IntelMSR.bin),\r\n",
    "  com fallback para WMI ACPI, HWiNFO e LibreHardwareMonitor.\r\n",
    "• Temperatura da GPU (°C): NVIDIA via nvml.dll (AMD/Intel usam HWiNFO ou LHM).\r\n",
    "• % de uso da CPU: universal via GetSystemTimes.\r\n",
    "• % de uso da GPU: NVIDIA via nvml.dll ou fallback universal WDDM via PDH.\r\n",
    "• % de uso da RAM: universal via GlobalMemoryStatusEx.\r\n\r\n",
    "MODOS EXTRAS E CONFIGURAÇÕES (ÍCONE DE ENGRENAGEM)\r\n",
    "• Número manual (0–99): fixa um número escolhido no visor.\r\n",
    "• Link HTTP/HTTPS: consulta periodicamente uma URL que retorne um número.\r\n",
    "• Endpoint HTTP local (somente 127.0.0.1): outros programas podem atualizar o visor\r\n",
    "  com POST/GET em http://127.0.0.1:<porta>/value (corpo: 42 ou {\"value\": 42}).\r\n",
    "• Cadência das leituras internas: intervalo em ms (mínimo 100 ms).\r\n",
    "• Idioma: alterna toda a interface entre Português (BR) e English.\r\n",
    "• Manter ícones fixos: mantém os ícones da bandeja, barra de título e barra de tarefas\r\n",
    "  estáticos em '42' sem redesenhar bitmaps a cada atualização (flag CLI: --static-icon).\r\n",
    "• Inicialização automática: registra no mesmo modo em que o app está aberto (Agendador\r\n",
    "  de Tarefas em Modo Administrador ou Registro HKCU Run em modo normal).\r\n\r\n",
    "COMPORTAMENTO E LIMITAÇÕES DO DISPLAY (0xAA88:0x8666)\r\n",
    "• Exibe apenas 2 dígitos inteiros (0..=99). Valores >= 100 ficam em 99.\r\n",
    "• O logo RISE e o texto 'Temp °C' são fixos; não há suporte a letras nem máscaras\r\n",
    "  diretas de 7 segmentos.\r\n",
    "• O microcontrolador suaviza transições numéricas gradualmente.\r\n",
    "• Transporte: HID Interrupt OUT, Report ID 0x00, 8 bytes, sem checksum (compatível com\r\n",
    "  o layout de telemetria do SendTemp.exe: CPU°C, GPU°C, CPU%, RAM%, mobo°C, GPU%, 0, 0).\r\n",
    "  Nesta revisão do display apenas o primeiro byte altera os dígitos; não há controle\r\n",
    "  de brilho no protocolo.\r\n\r\n",
    "ERRO 0x00000020 (DISPOSITIVO EM USO)\r\n",
    "Se o display aparecer desconectado, feche o software original da Rise Mode e finalize\r\n",
    "o processo SendTemp.exe no Gerenciador de Tarefas.\r\n\r\n",
    "LIMITAÇÕES CONHECIDAS\r\n",
    "• Validado em hardware real com AMD Ryzen + GPU NVIDIA + Rise Mode 0xAA88:0x8666.\r\n",
    "• CPU Intel (IntelMSR.bin) e fallback PDH WDDM ainda aguardam validação em hardware\r\n",
    "  físico dessas plataformas; temperatura nativa de GPU AMD/Intel não implementada.\r\n",
    "• Em AMD SMN, a aquisição do mutex \\BaseNamedObjects\\Access_PCI ainda é ponto de\r\n",
    "  melhoria caso outro monitor SMN seja usado em paralelo.\r\n",
    "• Ao mover o executável portátil, leve a pasta modules/. Em modo instalado, a\r\n",
    "  configuração é salva em %APPDATA%\\rusty-mode-wc\\config.toml.\r\n",
    "• Os módulos PawnIO.Modules v0.2.12 seguem a licença LGPL-2.1 (modules/COPYING).\r\n\r\n",
    "FONTES E REFERÊNCIAS PRINCIPAIS\r\n",
    "• PawnIO / PawnIO.Modules: https://pawnio.eu/ e github.com/namazso/PawnIO.Modules\r\n",
    "• Engenharia reversa OEM: github.com/Jaimedsf/risemode-temp\r\n",
    "• Driver Linux experimental: github.com/evozniak/risemode-driver\r\n",
    "• Discussão liquidctl: github.com/liquidctl/liquidctl/issues/781\r\n",
    "• Captura USB: Wireshark + USBPcap (docs/captura-usbpcap.md)"
);

const HELP_TEXT_EN: &str = concat!(
    "RUSTY-MODE-WC v",
    env!("CARGO_PKG_VERSION"),
    " — QUICK GUIDE (README SUMMARY)\r\n",
    "============================================================\r\n",
    "Version: ",
    env!("CARGO_PKG_VERSION"),
    "  ·  Repository: ",
    env!("CARGO_PKG_REPOSITORY"),
    "\r\n\r\n",
    "WHAT THIS SOFTWARE DOES\r\n",
    "Local Rust utility for Windows that sends hardware metrics to the USB HID numeric\r\n",
    "display on Rise Mode watercoolers (0xAA88:0x8666), replacing the original SendTemp.exe\r\n",
    "without embedding vulnerable kernel drivers (such as WinRing0).\r\n\r\n",
    "WHY IS ADMINISTRATOR MODE REQUIRED FOR CPU TEMPERATURE?\r\n",
    "On Windows x64, regular user-space apps cannot execute RDMSR or read the CPU SMN/PCI\r\n",
    "bus directly:\r\n",
    "• Legacy tools bundled the WinRing0 driver (CVE-2020-14979), which antivirus engines\r\n",
    "  quarantine because it exposes arbitrary hardware access.\r\n",
    "• This utility uses the signed PawnIO driver (installed separately via\r\n",
    "  'winget install namazso.PawnIO') together with signed modules in modules/.\r\n",
    "• pawnio_open requires an elevated process; without Administrator privileges it returns\r\n",
    "  E_ACCESSDENIED (0x80070005). If you instead use HWiNFO (Shared Memory) or\r\n",
    "  LibreHardwareMonitor (local HTTP server at 127.0.0.1:8085), Admin mode is not needed.\r\n\r\n",
    "SUPPORTED METRICS & DATA SOURCES\r\n",
    "• CPU Temperature (°C): PawnIO (AMD Zen via AMDFamily17.bin / Intel via IntelMSR.bin),\r\n",
    "  with fallbacks to WMI ACPI, HWiNFO, and LibreHardwareMonitor.\r\n",
    "• GPU Temperature (°C): NVIDIA via nvml.dll (AMD/Intel GPUs use HWiNFO or LHM).\r\n",
    "• CPU Usage (%): universal via GetSystemTimes.\r\n",
    "• GPU Usage (%): NVIDIA via nvml.dll or universal WDDM fallback via PDH.\r\n",
    "• RAM Usage (%): universal via GlobalMemoryStatusEx.\r\n\r\n",
    "EXTRA MODES & SETTINGS (GEAR ICON)\r\n",
    "• Manual number (0–99): keeps a fixed value on the display.\r\n",
    "• HTTP/HTTPS Link: periodically polls a URL that returns a number.\r\n",
    "• Local HTTP Endpoint (127.0.0.1 only): external tools can push values via\r\n",
    "  POST/GET http://127.0.0.1:<port>/value (body: 42 or {\"value\": 42}).\r\n",
    "• Polling interval: internal sensor cadence in ms (minimum 100 ms).\r\n",
    "• Language: switches the entire interface between Português (BR) and English.\r\n",
    "• Keep icons static: keeps tray, title bar, and taskbar icons fixed at '42' without\r\n",
    "  re-rendering GDI bitmaps on each update (CLI flag: --static-icon).\r\n",
    "• Windows Autostart: registers in the same privilege mode currently running (Task\r\n",
    "  Scheduler for Administrator mode, or HKCU Run Registry key for normal mode).\r\n\r\n",
    "DISPLAY BEHAVIOR & LIMITATIONS (0xAA88:0x8666)\r\n",
    "• Displays 2 integer digits only (0..=99). Values >= 100 are clamped to 99.\r\n",
    "• The RISE logo and 'Temp °C' label are fixed; letters and raw 7-segment masks are\r\n",
    "  not supported by this firmware.\r\n",
    "• The microcontroller smoothly interpolates numeric transitions.\r\n",
    "• Transport: HID Interrupt OUT, Report ID 0x00, 8 bytes, no checksum (compatible with\r\n",
    "  SendTemp.exe telemetry layout: CPU°C, GPU°C, CPU%, RAM%, mobo°C, GPU%, 0, 0).\r\n",
    "  On this display revision only byte 0 updates the digits; there is no brightness byte.\r\n\r\n",
    "ERROR 0x00000020 (DEVICE IN USE)\r\n",
    "If the display stays disconnected, close the official Rise Mode app and terminate\r\n",
    "SendTemp.exe in Task Manager.\r\n\r\n",
    "KNOWN LIMITATIONS\r\n",
    "• Verified on physical hardware with AMD Ryzen + NVIDIA GPU + Rise Mode 0xAA88:0x8666.\r\n",
    "• Intel CPU (IntelMSR.bin) and WDDM PDH fallback await validation on physical hardware;\r\n",
    "  native AMD/Intel GPU temperature APIs are not implemented (use HWiNFO or LHM).\r\n",
    "• On AMD SMN, acquiring \\BaseNamedObjects\\Access_PCI mutex is a planned improvement\r\n",
    "  when running alongside other SMN monitors.\r\n",
    "• Keep the modules/ folder alongside the portable .exe. When installed, settings are\r\n",
    "  saved to %APPDATA%\\rusty-mode-wc\\config.toml.\r\n",
    "• Signed PawnIO.Modules v0.2.12 binaries are licensed under LGPL-2.1 (modules/COPYING).\r\n\r\n",
    "MAIN SOURCES & REFERENCES\r\n",
    "• PawnIO / PawnIO.Modules: https://pawnio.eu/ and github.com/namazso/PawnIO.Modules\r\n",
    "• OEM reverse engineering: github.com/Jaimedsf/risemode-temp\r\n",
    "• Experimental Linux driver: github.com/evozniak/risemode-driver\r\n",
    "• liquidctl issue: github.com/liquidctl/liquidctl/issues/781\r\n",
    "• USB capture: Wireshark + USBPcap (docs/captura-usbpcap.md)"
);

static PT_BR: Strings = Strings {
    main_title: "Rise Mode Display — rusty-mode-wc",
    admin_banner_text: "⚠ CPU Temp requer Modo Administrador.",
    btn_restart_admin: "Reiniciar como Admin",

    grp_status: "Status atual",
    status_initializing: "Inicializando...",
    status_connecting_hid: "Conectando ao display USB HID...",
    status_ok: "Tudo operando normalmente.",
    status_warning_prefix: "Aviso:",
    status_endpoint_active_prefix: "Endpoint ativo em",
    hid_connected_prefix: "Conectado",
    hid_disconnected_prefix: "HID desconectado",

    grp_source: "O que exibir no display (2 dígitos inteiros, 0–99)",
    radio_cpu_temp: "Temperatura da CPU (°C)",
    radio_gpu_temp: "Temperatura da GPU (°C)",
    radio_cpu_usage: "% de uso da CPU",
    radio_gpu_usage: "% de uso da GPU",
    radio_ram_usage: "% de uso da RAM",
    radio_url: "Link HTTP/HTTPS",
    radio_endpoint: "Endpoint HTTP local",
    radio_manual: "Manual (0–99):",

    btn_apply: "Aplicar e salvar",
    btn_hide: "Ocultar na bandeja",
    btn_quit: "Sair",

    tray_initializing_tip: "Rise Mode Display — inicializando...",
    tray_open_window: "Abrir janela",
    tray_settings: "Configurações...",
    tray_help: "Ajuda / Sobre...",
    tray_exit: "Sair",

    settings_title: "Configurações — Rise Mode Display",
    grp_url: "Link HTTP/HTTPS",
    lbl_url: "URL (se retornar um número):",
    lbl_url_every: "a cada",
    grp_endpoint: "Endpoint HTTP local (recebe push)",
    check_endpoint: "Ativar endpoint local",
    lbl_port: "Porta:",
    endpoint_hint_body_word: "corpo",
    endpoint_hint_or_word: "ou",
    grp_perf: "Desempenho, idioma e leituras internas",
    lbl_poll: "Cadência de atualização (ms, mín. 100):",
    lbl_language: "Idioma / Language:",
    check_static_icon: "Manter ícones fixos",
    grp_startup: "Inicialização automática do Windows",
    btn_startup_apps: "Inicialização do Windows...",
    btn_task_scheduler: "Agendador de Tarefas...",
    lbl_status_prefix: "Status:",
    btn_close: "Fechar",

    help_title_prefix: "Ajuda — Rise Mode Display",
    btn_open_repo: "Abrir repositório / README",
    help_text: HELP_TEXT_PT_BR,

    dialog_config_error_title: "Rise Mode Display — Configuração",
    err_invalid_manual: "Informe um número manual válido entre 0 e 99.",
    err_invalid_url_secs: "O intervalo da URL deve ser um número >= 1 segundo.",
    err_invalid_port: "A porta do endpoint deve estar entre 1 e 65535.",
    err_invalid_poll_ms: "A cadência das leituras internas deve ser >= 100 ms.",
    err_locate_exe: "Não foi possível localizar o executável",
    err_restart_admin: "Não foi possível reiniciar como Administrador (código ShellExecute",
    err_open_browser: "Não foi possível abrir o navegador em",
    err_open_startup_apps: "Não foi possível abrir as configurações de inicialização do Windows (código",
    err_open_task_scheduler: "Não foi possível abrir o Agendador de Tarefas (código",

    autostart_dialog_title: "Inicialização automática",
    autostart_removed_msg: "Aplicativo removido da inicialização automática do Windows.",
    autostart_non_admin_title: "Inicialização automática — Modo normal",
    autostart_non_admin_warning:
        "O aplicativo não está aberto em Modo Administrador.\n\n\
         Ele será incluído na inicialização automática do Windows em modo normal (sem privilégios de Administrador). \
         Nesse modo, a Temperatura da CPU via PawnIO não funcionará até reiniciar como Administrador.\n\n\
         Para iniciar automaticamente já como Administrador, reinicie o aplicativo como Admin antes de ativar esta opção.\n\n\
         Deseja incluir na inicialização em modo normal mesmo assim?",
    autostart_enabled_admin_title_prefix: "Inicialização automática ativada em Modo Administrador (Agendador de Tarefas: \"rusty-mode-wc\").",
    autostart_enabled_normal_title_prefix: "Inicialização automática ativada em modo normal (Registro HKCU\\...\\Run).",
    autostart_status_disabled: "Desativada",
    autostart_status_normal: "Ativa (modo normal — Registro Run)",
    autostart_status_admin: "Ativa (Administrador — Agendador de Tarefas)",
    autostart_status_both: "Ativa (Administrador + Registro Run)",
    autostart_btn_remove: "Remover da inicialização",
    autostart_btn_upgrade_admin: "Atualizar p/ Admin na inicializ.",
    autostart_btn_switch_normal: "Trocar p/ modo normal",
    autostart_btn_add_admin: "Incluir na inicialização (Admin)",
    autostart_btn_add_normal: "Incluir na inicialização",
};

static EN: Strings = Strings {
    main_title: "Rise Mode Display — rusty-mode-wc",
    admin_banner_text: "⚠ CPU Temp requires Administrator Mode.",
    btn_restart_admin: "Restart as Admin",

    grp_status: "Current Status",
    status_initializing: "Initializing...",
    status_connecting_hid: "Connecting to USB HID display...",
    status_ok: "All systems operating normally.",
    status_warning_prefix: "Warning:",
    status_endpoint_active_prefix: "Endpoint active at",
    hid_connected_prefix: "Connected",
    hid_disconnected_prefix: "HID disconnected",

    grp_source: "Display Output (2 integer digits, 0–99)",
    radio_cpu_temp: "CPU Temperature (°C)",
    radio_gpu_temp: "GPU Temperature (°C)",
    radio_cpu_usage: "CPU Usage (%)",
    radio_gpu_usage: "GPU Usage (%)",
    radio_ram_usage: "RAM Usage (%)",
    radio_url: "HTTP/HTTPS Link",
    radio_endpoint: "Local HTTP Endpoint",
    radio_manual: "Manual (0–99):",

    btn_apply: "Apply & Save",
    btn_hide: "Hide to Tray",
    btn_quit: "Exit",

    tray_initializing_tip: "Rise Mode Display — initializing...",
    tray_open_window: "Open Window",
    tray_settings: "Settings...",
    tray_help: "Help / About...",
    tray_exit: "Exit",

    settings_title: "Settings — Rise Mode Display",
    grp_url: "HTTP/HTTPS Link",
    lbl_url: "URL (if it returns a number):",
    lbl_url_every: "every",
    grp_endpoint: "Local HTTP Endpoint (push receiver)",
    check_endpoint: "Enable local endpoint",
    lbl_port: "Port:",
    endpoint_hint_body_word: "body",
    endpoint_hint_or_word: "or",
    grp_perf: "Performance, Language & Internal Polling",
    lbl_poll: "Polling interval (ms, min. 100):",
    lbl_language: "Idioma / Language:",
    check_static_icon: "Keep icons static",
    grp_startup: "Windows Autostart",
    btn_startup_apps: "Windows Startup Apps...",
    btn_task_scheduler: "Task Scheduler...",
    lbl_status_prefix: "Status:",
    btn_close: "Close",

    help_title_prefix: "Help — Rise Mode Display",
    btn_open_repo: "Open Repository / README",
    help_text: HELP_TEXT_EN,

    dialog_config_error_title: "Rise Mode Display — Configuration",
    err_invalid_manual: "Enter a valid manual number between 0 and 99.",
    err_invalid_url_secs: "URL interval must be >= 1 second.",
    err_invalid_port: "Endpoint port must be between 1 and 65535.",
    err_invalid_poll_ms: "Internal polling interval must be >= 100 ms.",
    err_locate_exe: "Could not locate executable",
    err_restart_admin: "Could not restart as Administrator (ShellExecute code",
    err_open_browser: "Could not open browser at",
    err_open_startup_apps: "Could not open Windows Startup Apps settings (code",
    err_open_task_scheduler: "Could not open Task Scheduler (code",

    autostart_dialog_title: "Windows Autostart",
    autostart_removed_msg: "Application removed from Windows autostart.",
    autostart_non_admin_title: "Windows Autostart — Normal Mode",
    autostart_non_admin_warning:
        "The application is not running in Administrator Mode.\n\n\
         It will be added to Windows autostart in normal mode (without Administrator privileges). \
         In this mode, CPU Temperature via PawnIO will not work until restarted as Administrator.\n\n\
         To start automatically as Administrator, restart the app as Admin before enabling this option.\n\n\
         Add to autostart in normal mode anyway?",
    autostart_enabled_admin_title_prefix: "Autostart enabled in Administrator Mode (Task Scheduler: \"rusty-mode-wc\").",
    autostart_enabled_normal_title_prefix: "Autostart enabled in normal mode (HKCU\\...\\Run Registry).",
    autostart_status_disabled: "Disabled",
    autostart_status_normal: "Active (normal mode — Run Registry)",
    autostart_status_admin: "Active (Administrator — Task Scheduler)",
    autostart_status_both: "Active (Administrator + Run Registry)",
    autostart_btn_remove: "Remove from autostart",
    autostart_btn_upgrade_admin: "Upgrade to Admin autostart",
    autostart_btn_switch_normal: "Switch to normal mode",
    autostart_btn_add_admin: "Add to autostart (Admin)",
    autostart_btn_add_normal: "Add to autostart",
};

pub fn strings(lang: UiLanguage) -> &'static Strings {
    match lang {
        UiLanguage::PtBr => &PT_BR,
        UiLanguage::En => &EN,
    }
}

pub fn mode_label(lang: UiLanguage, mode: DisplaySourceMode) -> &'static str {
    let tr = strings(lang);
    match mode {
        DisplaySourceMode::CpuTemp => match lang {
            UiLanguage::PtBr => "CPU Temp (°C)",
            UiLanguage::En => "CPU Temp (°C)",
        },
        DisplaySourceMode::GpuTemp => match lang {
            UiLanguage::PtBr => "GPU Temp (°C)",
            UiLanguage::En => "GPU Temp (°C)",
        },
        DisplaySourceMode::CpuUsage => match lang {
            UiLanguage::PtBr => "CPU Uso (%)",
            UiLanguage::En => "CPU Usage (%)",
        },
        DisplaySourceMode::GpuUsage => match lang {
            UiLanguage::PtBr => "GPU Uso (%)",
            UiLanguage::En => "GPU Usage (%)",
        },
        DisplaySourceMode::RamUsage => match lang {
            UiLanguage::PtBr => "RAM Uso (%)",
            UiLanguage::En => "RAM Usage (%)",
        },
        DisplaySourceMode::Manual => match lang {
            UiLanguage::PtBr => "Manual",
            UiLanguage::En => "Manual",
        },
        DisplaySourceMode::Url => tr.radio_url,
        DisplaySourceMode::Endpoint => tr.radio_endpoint,
    }
}

pub fn autostart_status_label(lang: UiLanguage, status: AutostartStatus) -> &'static str {
    let tr = strings(lang);
    match status {
        AutostartStatus::Disabled => tr.autostart_status_disabled,
        AutostartStatus::NormalUser => tr.autostart_status_normal,
        AutostartStatus::AdminTask => tr.autostart_status_admin,
        AutostartStatus::Both => tr.autostart_status_both,
    }
}

pub fn autostart_button_label(
    lang: UiLanguage,
    status: AutostartStatus,
    is_admin: bool,
) -> &'static str {
    let tr = strings(lang);
    match (status, is_admin) {
        (AutostartStatus::AdminTask, true)
        | (AutostartStatus::NormalUser, false)
        | (AutostartStatus::Both, _) => tr.autostart_btn_remove,
        (AutostartStatus::NormalUser, true) => tr.autostart_btn_upgrade_admin,
        (AutostartStatus::AdminTask, false) => tr.autostart_btn_switch_normal,
        (AutostartStatus::Disabled, true) => tr.autostart_btn_add_admin,
        (AutostartStatus::Disabled, false) => tr.autostart_btn_add_normal,
    }
}

pub fn startup_shortcut_button_label(lang: UiLanguage, status: AutostartStatus) -> &'static str {
    let tr = strings(lang);
    match status {
        AutostartStatus::AdminTask | AutostartStatus::Both => tr.btn_task_scheduler,
        AutostartStatus::Disabled | AutostartStatus::NormalUser => tr.btn_startup_apps,
    }
}

pub fn format_endpoint_hint(lang: UiLanguage, port: u16) -> String {
    let tr = strings(lang);
    format!(
        "POST/GET http://127.0.0.1:{port}/value  ({}: 42 {} {{\"value\":42}})",
        tr.endpoint_hint_body_word, tr.endpoint_hint_or_word
    )
}

pub fn format_source_label(lang: UiLanguage, raw: &str) -> String {
    if lang == UiLanguage::PtBr {
        return raw.to_string();
    }
    if raw == "inicializando" {
        return "initializing".to_string();
    }
    if let Some(rest) = raw.strip_prefix("aguardando push em ") {
        return format!("waiting for push at {rest}");
    }
    raw.to_string()
}

pub fn format_hid_status(lang: UiLanguage, connected: bool, vid: u16, pid: u16, raw_msg: &str) -> String {
    let tr = strings(lang);
    if connected {
        return format!("{} (0x{:04X}:0x{:04X})", tr.hid_connected_prefix, vid, pid);
    }
    if lang == UiLanguage::PtBr {
        return raw_msg.to_string();
    }
    if raw_msg.starts_with("Conectando") {
        return tr.status_connecting_hid.to_string();
    }
    if let Some(rest) = raw_msg.strip_prefix("HID desconectado: ") {
        return format!("{}: {rest}", tr.hid_disconnected_prefix);
    }
    if let Some(rest) = raw_msg.strip_prefix("Falha ao enviar para HID: ") {
        return format!("HID write failed: {rest}");
    }
    raw_msg.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_languages_include_version_and_repo_in_help() {
        let ver = env!("CARGO_PKG_VERSION");
        let repo = env!("CARGO_PKG_REPOSITORY");

        let pt = strings(UiLanguage::PtBr);
        assert!(pt.help_text.contains(ver));
        assert!(pt.help_text.contains(repo));
        assert_eq!(pt.btn_apply, "Aplicar e salvar");

        let en = strings(UiLanguage::En);
        assert!(en.help_text.contains(ver));
        assert!(en.help_text.contains(repo));
        assert_eq!(en.btn_apply, "Apply & Save");
    }

    #[test]
    fn autostart_labels_match_language_and_admin_state() {
        assert_eq!(
            autostart_button_label(UiLanguage::En, AutostartStatus::Disabled, true),
            "Add to autostart (Admin)"
        );
        assert_eq!(
            autostart_button_label(UiLanguage::PtBr, AutostartStatus::AdminTask, true),
            "Remover da inicialização"
        );
        assert_eq!(
            autostart_status_label(UiLanguage::En, AutostartStatus::Disabled),
            "Disabled"
        );
        assert_eq!(
            startup_shortcut_button_label(UiLanguage::PtBr, AutostartStatus::AdminTask),
            "Agendador de Tarefas..."
        );
        assert_eq!(
            startup_shortcut_button_label(UiLanguage::En, AutostartStatus::AdminTask),
            "Task Scheduler..."
        );
        assert_eq!(
            startup_shortcut_button_label(UiLanguage::PtBr, AutostartStatus::NormalUser),
            "Inicialização do Windows..."
        );
    }
}
