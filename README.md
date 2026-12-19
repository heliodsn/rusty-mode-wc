# rusty-mode-wc

Utilitário local em Rust para Windows que envia métricas de hardware para o display numérico USB HID de watercoolers **Rise Mode**, substituindo o software original (`SendTemp.exe`) **sem embutir drivers de kernel vulneráveis** (como `WinRing0`).

---

## Métricas suportadas

Todas são selecionáveis via `config.toml` ou pela flag `--metric` (`-m`):

| Métrica | Valor em CLI / TOML | Unidade | Coleta nativa (`native_windows`) | Coleta direta (`pawnio`) | Fallbacks locais |
| --- | --- | :---: | --- | --- | --- |
| Temperatura da CPU | `cpu_temp` / `cpu-temp` | `°C` | WMI ACPI `MSAcpi_ThermalZoneTemperature` *(geralmente indisponível em desktops)* | **AMD Zen (Fam. `0x17..=0x1A`)** via `AMDFamily17.bin` · **Intel** via `IntelMSR.bin` *(autodetecção via `CPUID`)* | HWiNFO (`Global\HWiNFO_SENS_SM2`) · LibreHardwareMonitor (`127.0.0.1:8085/data.json`) |
| Temperatura da GPU | `gpu_temp` / `gpu-temp` | `°C` | **NVIDIA** via `nvml.dll` | — | HWiNFO · LibreHardwareMonitor *(necessário para AMD/Intel GPU)* |
| % de uso da CPU | `cpu_usage` / `cpu-usage` | `%` | **Universal** via `GetSystemTimes` | — | HWiNFO · LibreHardwareMonitor |
| % de uso da GPU | `gpu_usage` / `gpu-usage` | `%` | **NVIDIA** via `nvml.dll` · **Fallback universal WDDM (NVIDIA/AMD/Intel)** via PDH `\GPU Engine(*engtype_3D)\Utilization Percentage` | — | HWiNFO · LibreHardwareMonitor |
| % de uso da RAM | `ram_usage` / `ram-usage` | `%` | **Universal** via `GlobalMemoryStatusEx` (`dwMemoryLoad`) | — | HWiNFO · LibreHardwareMonitor |

> **Ordem de fallback no modo `provider = "auto"`** (definida em [`src/metrics/mod.rs`](src/metrics/mod.rs)):
> `native_windows` → `pawnio` → `hwinfo` → `libre_hardware_monitor`.
>
> **Status de validação em hardware real:**
> - **Testado no hardware real (AMD Ryzen + GPU NVIDIA + display Rise Mode `0xAA88:0x8666`):** envio USB HID (`--interactive` e `--test-display`), `cpu_temp` via `PawnIO` (`AMDFamily17.bin`), `cpu_usage` (`GetSystemTimes`), `gpu_temp` (`nvml.dll`), `gpu_usage` (`nvml.dll`) e abertura da interface gráfica `rusty-mode-wc-gui`.
> - **Implementado e coberto por testes unitários, ainda sem validação em hardware físico:** `ram_usage` (`GlobalMemoryStatusEx`), envio multi-campo `TelemetryReport` nos bytes `0..=5`, leitura via `PawnIO` em CPU Intel (`IntelMSR.bin`), fallback PDH `\GPU Engine(*engtype_3D)\Utilization Percentage` sem `nvml.dll`, leitores `HWiNFO` e `LibreHardwareMonitor` (validados contra buffers/JSON sintéticos), fetcher WinHTTP de URLs externas e ícones dinâmicos `WM_SETICON` da GUI.
> - **Temperatura de GPU AMD/Intel:** as APIs nativas (`ADLX`/`IGCL`) não foram implementadas sem hardware físico para validar as structs C versionadas; nesses casos, use o fallback para HWiNFO ou LibreHardwareMonitor.

---

## Protocolo USB HID descoberto (`0xAA88:0x8666`)

Os dados abaixo foram confirmados por captura **USBPcap + Wireshark** (`usbpcap.pcapng`) e pela rotina guiada `--test-display` de 15 passos no display real:

- **Identificação USB / HID:**
  - `VID`: `0xAA88` · `PID`: `0x8666`
  - `usage_page`: `0x0001` · `usage`: `0x0000` · `interface_number`: `0`
  - Fabricante / Produto reportados pelo dispositivo: `东莞铭研电子科技` / `温度显示HID设备`
  - `bcdUSB`: `0x0110` · `bcdDevice`: `0x0100` · `bMaxPacketSize0`: `64` · `wMaxPacketSize`: `64` · `bInterval`: `10`
  - Tamanho do HID Report Descriptor: `27` bytes
  - Processo original que segurava a interface em modo exclusivo: `SendTemp.exe`
- **Transporte e framing:**
  - Endpoint `0x02` (`Interrupt OUT`), **Report ID `0x00`**, payload de **8 bytes**, **sem checksum**.
  - O dispositivo ecoa no endpoint `0x82` (`Interrupt IN`) o **complemento bit-a-bit (`!b`)** dos 8 bytes recebidos (ex.: envio `31 4D 00 00 31 00 00 00` → resposta `CE B2 FF FF CE FF FF FF`).
  - Exemplos reais capturados do `SendTemp.exe` (envio a cada ~1 s):
    - `31 4D 00 00 31 00 00 00` (CPU 49 °C, GPU 77 °C)
    - `2F 4A 00 00 2F 00 00 00` (CPU 47 °C, GPU 74 °C)
- **Mapeamento dos bytes no layout original do `SendTemp.exe`:**
  Cruzando a captura local (`usbpcap.pcapng`) com a engenharia reversa comunitária (`Jaimedsf/risemode-temp`):

  | Byte no `WriteFile` / `hidapi` | Índice em `payload` | Campo no `SendTemp.exe` | Observação nesta revisão (`0xAA88:0x8666`) |
  | :---: | :---: | --- | --- |
  | Byte 0 | *(Report ID)* | `0x00` | Report ID fixo |
  | Byte 1 | `payload[0]` | Temperatura da CPU (`°C`) | **Único byte exibido nos 2 dígitos (`0..=99`)**; `100` e `255` ficam em `99` |
  | Byte 2 | `payload[1]` | Temperatura da GPU (`°C`) | Bateu com `0x4D = 77 °C` e `0x4A = 74 °C` na captura; ignorado no visor desta revisão |
  | Byte 3 | `payload[2]` | Uso da CPU (`%`) | Ignorado no visor desta revisão |
  | Byte 4 | `payload[3]` | Uso da RAM (`%`) | Ignorado no visor desta revisão |
  | Byte 5 | `payload[4]` | Temperatura da placa-mãe (`°C`) | Bateu com `0x31 = 49 °C` / `0x30 = 48 °C` na captura quando CPU era `0x2F = 47 °C` |
  | Byte 6 | `payload[5]` | Uso da GPU (`%`) | Ignorado no visor desta revisão |
  | Bytes 7–8 | `payload[6..=7]` | `0x00` | Reservados / zeros |

  - **Sem byte de brilho:** não existe controle de brilho nesse pacote de 8 bytes (a variação aparente de intensidade observada nos testes era apenas ângulo de visão).
  - **Envio multi-campo (`TelemetryReport`):** o `RiseModeAa88Encoder::encode_telemetry` envia a métrica selecionada em `payload[0]` e preenche os slots secundários (`gpu_temp`, `cpu_usage`, `ram_usage`, `gpu_usage`) no máx. a cada 1 s pelo `controller.rs` (`mobo_temp` permanece `0` enquanto não houver sensor nativo).
  - **Suavização interna:** o microcontrolador interpola gradualmente entre o número anterior e o novo (ex.: ao saltar de `0` para `44`, passou por `17 → 26 → 35 → 44`; de `44` para `0`, passou por `27 → 18 → 12 → 09 → 00`).
  - **Indicadores fixos e ausência de letras:** o logo `RISE` e o texto `"Temp °C"` são fixos no visor. Como o firmware aceita apenas um inteiro `0..=99` (convertido internamente para dezena/unidade na tabela `0..9`), **não é possível enviar letras nem máscaras diretas de 7 segmentos**.
  - Como os dígitos mostram apenas o número enviado em `payload[0]`, o `rusty-mode-wc` permite exibir qualquer uma das 5 métricas (ou valor manual, URL ou push HTTP) nesses 2 dígitos (valores `>= 100`, como `100%`, são limitados a `99`).

---

## Estrutura do projeto

```text
rusty-mode-wc/
├── Cargo.toml                  # Manifesto Rust, dependências e profile release (opt-level = "s")
├── Cargo.lock                  # Versões exatas travadas pelo Cargo
├── build.rs                    # Compila assets/app.rc via rc.exe e embute o ícone nos binários
├── .gitignore                  # Ignora /target, config.toml, *.pcap/*.pcapng e *.log
├── config.toml.example         # Modelo de configuração (já preenchido com 0xAA88:0x8666)
├── .github/
│   └── workflows/
│       └── build-installer.yml # Workflow manual (workflow_dispatch) para gerar .zip e Setup.exe
├── assets/
│   ├── app.ico                 # Ícone estático multi-tamanho (16..256 px) do executável
│   └── app.rc                  # Resource script Win32 referenciando app.ico
├── docs/
│   └── captura-usbpcap.md      # Checklist de engenharia reversa com USBPcap + Wireshark
├── installer/
│   └── rusty-mode-wc.iss       # Script Inno Setup 6 (Atualizar/Desinstalar/Cancelar + limpeza na desinstalação)
├── modules/                    # Módulos assinados do PawnIO.Modules v0.2.12 (LGPL-2.1)
│   ├── AMDFamily17.bin         # 10 652 bytes · AMD Zen (Famílias 0x17..=0x1A) via SMN
│   ├── IntelMSR.bin            #  5 452 bytes · Intel via MSR
│   └── COPYING                 # Texto integral da licença LGPL-2.1 do PawnIO.Modules
├── scripts/
│   └── build-installer.ps1     # Gera pacote portátil (.zip), Setup.exe (Inno Setup) e SHA256SUMS.txt
└── src/
    ├── main.rs                 # CLI, loop principal, --test-display, --interactive, --gui e --tray
    ├── bin/
    │   └── gui.rs              # Binário gráfico dedicado sem janela de console (rusty-mode-wc-gui.exe)
    ├── lib.rs                  # Exportações dos módulos e orquestração execute_cycle
    ├── autostart.rs            # Inicialização automática do Windows (HKCU Run ou Agendador de Tarefas Admin)
    ├── config.rs               # Parsing, validação e gravação de config.toml (IDs hex ou decimal)
    ├── controller.rs           # Motor em background (HID, keepalive 1s, TelemetryReport, URL e endpoint)
    ├── gui.rs                  # Interface nativa Win32 (PT-BR / English), Configurações, Ajuda e ícones dinâmicos
    ├── i18n.rs                 # Traduções completas da interface gráfica (Português BR e English)
    ├── sources.rs              # Fetcher HTTP/HTTPS (WinHTTP) e servidor HTTP local (127.0.0.1)
    ├── protocol.rs             # DisplayFrame, TelemetryReport, RiseModeAa88Encoder (8 bytes) e encoder provisório
    ├── hid_client.rs           # Descoberta, --probe-hid, filtro único e transporte hidapi / dry-run
    ├── interactive.rs          # Parser e estado do cliente interativo --interactive
    └── metrics/
        ├── mod.rs              # Trait plugável MetricsProvider, FallbackMetricsProvider e simulador
        ├── native.rs           # GetSystemTimes, GlobalMemoryStatusEx, NVIDIA NVML, PDH GPU 3D e fallback WMI ACPI
        ├── pawnio.rs           # Cliente direto PawnIOLib.dll (CPU AMD SMN / Intel MSR via CPUID)
        └── external.rs         # Adaptadores locais LibreHardwareMonitor (HTTP JSON) e HWiNFO (Shared Memory)
```

### Integridade dos módulos PawnIO instalados em `modules/`

Baixados da release oficial [`namazso/PawnIO.Modules` v0.2.12](https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.12) (`release_0_2_12.zip`, licença `LGPL-2.1`):

| Arquivo | Tamanho | SHA-256 |
| --- | ---: | --- |
| `modules/AMDFamily17.bin` | 10 652 bytes | `DAE74615761B78BDF064DFB3E136252DDCC6FC727D88F14738D0E5800D427A91` |
| `modules/IntelMSR.bin` | 5 452 bytes | `30A5A302283DE1E080DFEE99E686ECA91D7E53E911095CB91A320FB961F1CE12` |
| `modules/COPYING` | 27 032 bytes | `1E7E6BAE5A5BDE32F1AE5A7C37A082D1AB03CF89354F7F936AC40BE9E39A6531` |

---

## Preparando o ambiente no Windows (do zero)

### 1. Compilador Rust e toolchain MSVC

Para compilar Rust no Windows (especialmente a crate `hidapi`, que compila código C nativo e linka com as bibliotecas HID do Windows), são necessários:

1. **Visual Studio Build Tools (MSVC)** com o workload *Desenvolvimento para desktop com C++* (`link.exe` e `cl.exe`).
2. **Windows 10/11 SDK** completo (ex.: `10.0.26100.0` — caso falte `dbghelp.lib` / `LNK1181`, instale via `winget install Microsoft.WindowsSDK.10.0.26100` ou repare pelo *Visual Studio Installer*).
3. **Rust (`rustup` + `rustc` + `cargo`)**:
   ```powershell
   winget install Rustlang.Rustup
   ```
   Feche e reabra o terminal e confira com `rustc --version` e `cargo --version`.

*(Opcional: extensão **`rust-analyzer`** no VS Code.)*

### 2. Driver assinado `PawnIO` (para temperatura da CPU)

No Windows x64, processos em *user-space* (`.exe` Rust, C# ou C++) **não** podem executar `RDMSR` nem acessar o barramento SMN/PCI da CPU diretamente. Mesmo ferramentas como o LibreHardwareMonitor precisam de um driver de kernel:

- Versões antigas usavam **`WinRing0`**, que expõe acesso arbitrário à memória/MSRs e acaba bloqueado/em quarentena (`VulnerableDriver:WinNT/Winring0`, CVE-2020-14979).
- Ferramentas modernas migraram para o **`PawnIO`**, um driver universal assinado que executa apenas módulos bytecode assinados em sandbox.

Para instalar o driver `PawnIO` uma única vez (sem nenhum app extra aberto na bandeja):

```powershell
winget install namazso.PawnIO
```

O instalador coloca `PawnIOLib.dll` em `C:\Program Files\PawnIO\PawnIOLib.dll`. Os módulos assinados (`AMDFamily17.bin` e `IntelMSR.bin`) **não** vêm no instalador do `PawnIO`, mas já estão baixados em `modules/` neste projeto (caso precise reinstalá-los no futuro, baixe em [PawnIO.Modules Releases](https://github.com/namazso/PawnIO.Modules/releases)).

> **Por que não embutir um driver `.sys` no `.exe`?** Embutir drivers legados como `WinRing0` faz o antivírus colocar o binário em quarentena — exatamente o problema do software original da Rise Mode. Com o `PawnIO` instalado no sistema (de forma análoga ao driver NVIDIA que fornece a `nvml.dll`), toda a lógica de leitura, decodificação e envio USB HID permanece dentro do `rusty-mode-wc.exe`.

### 3. (Opcional) Wireshark + USBPcap para capturar outro modelo Rise Mode

Siga o checklist em [docs/captura-usbpcap.md](docs/captura-usbpcap.md).

- Se o `winget install WiresharkFoundation.Wireshark` falhar com código `1603` por Visual C++ Redistributable desatualizado, atualize primeiro (`winget upgrade Microsoft.VCRedist.2015+.x64` ou baixe de [vc_redist.x64.exe](https://aka.ms/vs/17/release/vc_redist.x64.exe)).
- O `.msi` do `winget` não inclui o **USBPcap** embutido; prefira o instalador `.exe` oficial em [wireshark.org/download.html](https://www.wireshark.org/download.html) marcando **Install USBPcap**, ou instale o USBPcap à parte em [desowin.org/usbpcap](https://desowin.org/usbpcap/).

---

## Configuração e uso

### 1. Criar o `config.toml`

```powershell
Copy-Item config.toml.example config.toml
```

O [config.toml.example](config.toml.example) já vem preenchido com:
- `vendor_id = "0xAA88"`, `product_id = "0x8666"`, `usage_page = "0x0001"`, `usage = "0x0000"`, `report_id = "0x00"`, `payload_size = 8`
- `metric = "cpu_temp"`, `poll_interval_ms = 1000`
- `provider = "auto"` (também aceita `"pawnio"`, `"native"`, `"hwinfo"`, `"libre_hardware_monitor"` e `"simulated"`)

Chaves opcionais em `[metrics]`:
- `pawnio_lib_path` — caminho manual para `PawnIOLib.dll`
- `pawnio_module_path` — caminho manual para `AMDFamily17.bin` ou `IntelMSR.bin`
- `cpu_temp_offset_c` — offset extra em °C (padrão `0.0`; útil para CPUs Ryzen X antigas)
- `lhm_endpoint` — padrão `http://127.0.0.1:8085/data.json`
- `hwinfo_source` — padrão `Global\HWiNFO_SENS_SM2`

### 2. Liberar o dispositivo se aparecer erro `0x00000020`

A `hidapi` no Windows oculta silenciosamente qualquer interface aberta em modo exclusivo por outro processo (`ERROR_SHARING_VIOLATION` / `0x00000020`). Se o `0xAA88:0x8666` não aparecer em `--list-hid`:

1. Feche o aplicativo original da Rise Mode e finalize **`SendTemp.exe`** no Gerenciador de Tarefas.
2. Caso outro processo segure o dispositivo, descubra o `PDOName` com `pnputil /enum-devices /instanceid "HID\VID_AA88&PID_8666\7&b6243a9&0&0000" /properties`, abra o **`resmon` como Administrador** → aba **CPU** → **Identificadores Associados** e busque pelo número do objeto (ex.: `00000068`).

### 3. Executar

```powershell
# Abrir interface gráfica com ícone na barra do relógio (sem janela de console)
cargo run --bin rusty-mode-wc-gui
# (ou já iniciar oculta na bandeja do relógio / com ícones fixos em 42:)
cargo run --bin rusty-mode-wc-gui -- --tray
cargo run --bin rusty-mode-wc-gui -- --static-icon

# Descobrir dispositivos USB HID conectados
cargo run -- --list-hid

# Testar abertura de um caminho HID específico (sem enviar dados)
cargo run -- --probe-hid "\\?\HID#VID_AA88&PID_8666#7&b6243a9&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"

# Validar pipeline sem tocar na USB
cargo run -- --dry-run --once --simulate --metric cpu_temp

# Enviar métricas reais (para cpu_temp via PawnIO, abra o PowerShell como Administrador)
cargo run -- --metric cpu_temp
cargo run -- --metric gpu_temp
cargo run -- --metric cpu_usage
cargo run -- --metric gpu_usage
cargo run -- --metric ram_usage

# Rotina guiada (15 passos, avance com Enter) e cliente REPL interativo
cargo run -- --test-display
cargo run -- --interactive

# Envio único de 8 bytes em hexadecimal
cargo run -- --send "31 4D 00 00 31 00 00 00"
```

#### Exemplos de uso do Endpoint HTTP local (quando ativado na GUI)

```powershell
# Atualiza o display imediatamente para 65
Invoke-RestMethod -Method Post -Uri "http://127.0.0.1:8787/value" -Body "65"
# Ou via JSON
Invoke-RestMethod -Method Post -Uri "http://127.0.0.1:8787/value" -ContentType "application/json" -Body '{"value": 42}'
# Ou direto na rota
Invoke-RestMethod -Method Get -Uri "http://127.0.0.1:8787/value/37"
# Consultar status atual
Invoke-RestMethod -Method Get -Uri "http://127.0.0.1:8787/status"
```

### Flags da CLI (`src/main.rs`)

| Flag | Descrição |
| --- | --- |
| `-c, --config <CONFIG>` | Caminho do arquivo TOML (padrão: `config.toml`) |
| `--list-hid` | Lista todas as interfaces USB HID visíveis e encerra |
| `--probe-hid <PATH>` | Testa abrir um caminho HID específico (somente diagnóstico) |
| `--dry-run` | Simula o envio sem abrir nem escrever em nenhum dispositivo USB |
| `--once` | Executa apenas um ciclo de leitura/envio e encerra |
| `-m, --metric <METRIC>` | Sobrescreve a métrica (`cpu_temp`, `gpu_temp`, `cpu_usage`, `gpu_usage`, `ram_usage`; aliases com hífen) |
| `--simulate` | Força o uso do provider simulado |
| `--test-display` | Rotina guiada de 15 passos (avança com `Enter`, keepalive de 1 s e resumo ao final) |
| `-i, --interactive` | Abre REPL (`hid>`) com `set <idx> <val>`, `<idx>=<val>`, `fill`, `zero`, `+`/`-`, `auto on\|off`, `show`, `help`, `quit` |
| `--send <HEX>` | Envia um único pacote de 8 bytes em hex e exibe a resposta `RX` |
| `--gui` | Abre a interface gráfica nativa com ícone na bandeja do relógio |
| `--tray` | Inicia a interface gráfica já oculta na bandeja do relógio |
| `--static-icon` | Mantém os ícones da bandeja/título/barra de tarefas fixos em `42` (também configurável via `static_icon = true` no `config.toml` ou pela janela de **Configurações** aberta pelo ícone de engrenagem, que também oferece seleção de idioma **Português (BR) / English** (`language = "pt_br"` \| `"en"`), controles para **Inicialização automática do Windows** no modo atual — Admin via Agendador de Tarefas ou normal via Registro — e atalho para `ms-settings:startupapps`; a janela principal mostra um banner superior recolhível com botão **Reiniciar como Admin** quando `cpu_temp` está selecionada sem privilégio de Administrador, e traz o botão de ajuda `?` com versão e link para o repositório) |

### Testes e build otimizado

```powershell
cargo test              # Executa os testes unitários do projeto
cargo build --release   # Gera rusty-mode-wc.exe e rusty-mode-wc-gui.exe (opt-level = "s", ícone embutido)
```

> - O `build.rs` localiza o `rc.exe` do Windows SDK para embutir [`assets/app.ico`](assets/app.ico) nos executáveis; durante a execução, a GUI também atualiza dinamicamente o ícone numérico (bandeja, barra de título `ICON_SMALL` e barra de tarefas/Alt+Tab `ICON_BIG` via `WM_SETICON`), e exibe erros completos em caixa rolável/copiável dentro de **Status atual**.
> - `[profile.release]` usa `opt-level = "s"` em vez de `"z"` porque o repositório comunitário `Jaimedsf/risemode-temp` documentou falso positivo heurístico do Kaspersky em binários Rust mínimos compilados com `opt-level = "z"`.
> - Ao executar `target\release\rusty-mode-wc-gui.exe` fora da pasta do projeto, leve junto a pasta `modules/`. Se não houver `config.toml` local ou ao lado do executável, a GUI salva automaticamente em `%APPDATA%\rusty-mode-wc\config.toml` (ideal quando instalado em `C:\Program Files\rusty-mode-wc\`).

### Gerando o instalador Windows (`Setup.exe`)

- **Pelo GitHub Actions (sob demanda, sem precisar instalar Inno Setup localmente):**
  1. Abra a aba **Actions** no repositório → **Build Windows Installer** → **Run workflow**.
  2. Escolha `mode = artifact` para gerar um pacote apenas para teste (fica anexado à execução por 7 dias, sem aparecer em *Releases*), ou `mode = draft_release` para criar uma Release em rascunho invisível ao público até você publicar.
- **Localmente no Windows:**
  ```powershell
  winget install JRSoftware.InnoSetup
  .\scripts\build-installer.ps1
  ```
  Os arquivos gerados ficam em `dist/` (`rusty-mode-wc-setup-<versão>.exe`, `rusty-mode-wc-v<versão>-windows-x64-portable.zip` e `SHA256SUMS.txt`). O instalador detecta instalações anteriores oferecendo **Atualizar / Reinstalar**, **Desinstalar** ou **Cancelar**, preserva o `config.toml` em `%APPDATA%\rusty-mode-wc\` durante atualizações e limpa a inicialização automática na desinstalação.

---

## Limitações conhecidas e próximos passos

- **Privilégio de Administrador para `PawnIO`:** `pawnio_open` retorna `E_ACCESSDENIED` (`0x80070005`) se o processo não estiver elevado.
- **Concorrência no barramento PCI/SMN (AMD):** o código-fonte do [`AMDFamily17.p`](https://github.com/namazso/PawnIO.Modules/blob/0.2.12/AMDFamily17.p) recomenda adquirir o mutex `\BaseNamedObjects\Access_PCI` antes de chamar `ioctl_read_smn`; ainda não implementado em `src/metrics/pawnio.rs` (ponto de melhoria caso seja usado simultaneamente com outros monitores SMN).
- **CPU Intel e GPUs AMD/Intel:** a decodificação MSR Intel e o fallback PDH WDDM ainda precisam ser validados em hardware físico dessas plataformas; temperatura nativa de GPU AMD (`ADLX`) e Intel (`IGCL`) não está implementada (use HWiNFO ou LibreHardwareMonitor nesses casos).
- **Módulos de terceiros em `modules/`:** `AMDFamily17.bin` e `IntelMSR.bin` são distribuídos sob `LGPL-2.1` (cópia da licença em `modules/COPYING`); mantenha esse aviso caso redistribua o repositório ou binários.

---

## Fontes e referências

### Projeto PawnIO (driver assinado e módulos)
- Site oficial PawnIO: [https://pawnio.eu/](https://pawnio.eu/)
- Driver `namazso/PawnIO` (`GPL-2.0`): [https://github.com/namazso/PawnIO](https://github.com/namazso/PawnIO)
- Instalador `namazso/PawnIO.Setup` (`winget install namazso.PawnIO`): [https://github.com/namazso/PawnIO.Setup/releases](https://github.com/namazso/PawnIO.Setup/releases)
- Biblioteca C `namazso/PawnIOLib`: [https://github.com/namazso/PawnIOLib](https://github.com/namazso/PawnIOLib) *(assinaturas conferidas também no header local `C:\Program Files\PawnIO\PawnIOLib.h`)*
- Módulos `namazso/PawnIO.Modules` v0.2.12 (`LGPL-2.1`): [https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.12](https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.12)
  - [`AMDFamily17.p` (v0.2.12)](https://github.com/namazso/PawnIO.Modules/blob/0.2.12/AMDFamily17.p) — contrato de `ioctl_read_smn` (`in[0]` = offset, `out[0]` = valor lido, famílias `0x17..=0x1A`)
  - [`IntelMSR.p` (v0.2.12)](https://github.com/namazso/PawnIO.Modules/blob/0.2.12/IntelMSR.p) — contrato de `ioctl_read_msr` (`in[0]` = MSR, `out[0]` = valor lido)

### Engenharia reversa comunitária (`0xAA88:0x8666` / Rise Mode)
- `Jaimedsf/risemode-temp` (MIT, mapeamento do pacote do `SendTemp.exe` e nota de `opt-level = "s"` vs. heurística Kaspersky): [https://github.com/Jaimedsf/risemode-temp](https://github.com/Jaimedsf/risemode-temp)
- `evozniak/risemode-driver` (driver experimental em Rust para Rise Mode Aura Ice Black, `0xaa88:0x8666`): [https://github.com/evozniak/risemode-driver](https://github.com/evozniak/risemode-driver)
- Discussão `liquidctl/liquidctl#781` (OEM `东莞铭研电子科技`, Rise Mode / Mancer): [https://github.com/liquidctl/liquidctl/issues/781](https://github.com/liquidctl/liquidctl/issues/781)

### Especificações de hardware e APIs do Windows
- **AMD Zen (`THM_TCON_CUR_TMP`):** registrador SMN `0x00059800` (bits `[31:21]` × `0.125 °C`; bit `19` `CUR_TEMP_RANGE_SEL` = `−49 °C`), documentado nos guias AMD / driver Linux `k10temp`.
- **Intel SDM Vol. 4:** MSRs `IA32_TEMPERATURE_TARGET` (`0x01A2`, `TjMax` em `[23:16]`), `IA32_PACKAGE_THERM_STATUS` (`0x01B1`) e `IA32_THERM_STATUS` (`0x019C`, bit `31` = válido, delta em `[22:16]`).
- **Windows Win32 APIs (via `windows-sys` 0.61.2):** `GetSystemTimes`, `GlobalMemoryStatusEx`, `LoadLibraryW` / `GetProcAddress` / `FreeLibrary`, `OpenFileMappingW` / `MapViewOfFile` / `VirtualQuery` / `UnmapViewOfFile`, `WinHTTP`, `Shell_NotifyIconW`, `WM_SETICON` e PDH (`PdhOpenQueryW`, `PdhAddEnglishCounterW`, `PdhCollectQueryData`, `PdhGetFormattedCounterArrayW` com `\GPU Engine(*engtype_3D)\Utilization Percentage`).
- **NVIDIA NVML (`nvml.dll`):** carregamento dinâmico de `nvmlInit_v2`, `nvmlShutdown`, `nvmlDeviceGetHandleByIndex_v2`, `nvmlDeviceGetTemperature` e `nvmlDeviceGetUtilizationRates`.

### Captura USB e ferramentas de referência
- **Wireshark:** [https://www.wireshark.org/download.html](https://www.wireshark.org/download.html)
- **USBPcap:** [https://desowin.org/usbpcap/](https://desowin.org/usbpcap/)
- **Visual C++ Redistributable x64 (pré-requisito do Wireshark 5.0.1):** [https://aka.ms/vs/17/release/vc_redist.x64.exe](https://aka.ms/vs/17/release/vc_redist.x64.exe)
- **LibreHardwareMonitor:** endpoint HTTP loopback padrão `http://127.0.0.1:8085/data.json` e contexto de migração do `WinRing0` (`VulnerableDriver:WinNT/Winring0`, CVE-2020-14979) para o `PawnIO`.
- **HWiNFO:** interface de memória compartilhada `Global\HWiNFO_SENS_SM2`.

### Crates Rust utilizadas (`Cargo.toml` / `Cargo.lock`)
- `clap` `4.6.10` · `hidapi` `2.6.7` · `serde` `1.0.230` · `thiserror` `2.0.21` · `toml` `0.8.23` · `windows-sys` `0.61.2`
