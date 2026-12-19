# Checklist de captura USBPcap + Wireshark (Engenharia Reversa)

Este guia serve para descobrir o **VID/PID**, a **interface HID** e o **formato exato do pacote** enviado pelo software original da Rise Mode para cada um dos 4 modos do display.

## Pré-requisitos

Instale o **Wireshark** (o instalador oficial já inclui a opção do **USBPcap**):

```powershell
winget install WiresharkFoundation.Wireshark
```

> Durante a instalação do Wireshark, marque a caixa **Install USBPcap**. Ao finalizar, reinicie o Windows se solicitado para ativar o driver de captura USB.

---

## Etapa 1 — Descobrir VID, PID e Interface do Watercooler

1. Rode no PowerShell:
   ```powershell
   cargo run -- --list-hid
   ```
2. Procure um dispositivo com nome parecido com **Rise Mode**, **HID**, **Digital**, **AIO**, **LCD**, **WinChipHead / CH55x**, **Microchip**, **Sonix** ou **Sinowealth**, frequentemente com `UPAGE` na faixa vendor-defined (`0xFF00` a `0xFFFF`).
3. **Se ficar em dúvida sobre qual linha é o watercooler:**
   - Opção segura sem abrir o PC: abra o **Gerenciador de Dispositivos** -> **Dispositivos de Interface Humana (HID)** -> clique com botão direito em cada *Dispositivo compatível com HID* / *Dispositivo de entrada USB* -> **Propriedades** -> aba **Detalhes** -> selecione **IDs de Hardware** (`USB\VID_XXXX&PID_YYYY`).
   - Se o cabo USB interno (header 9-pin da placa-mãe) puder ser desconectado com o PC desligado ou se você souber o hub USB em que ele está, comparar duas saídas de `--list-hid` (com/sem ele ou observando qual dispositivo some/aparece) confirma 100%.

Anote:
- `VID`: `0x____`
- `PID`: `0x____`
- `UPAGE` (Usage Page): `0x____`
- `USAGE`: `0x____`
- `IF` (Interface): `____`

---

## Etapa 2 — Preparar a captura no Wireshark

1. Feche o software original da Rise Mode antes de começar.
2. Abra o **Wireshark** como Administrador.
3. Na tela inicial, localize as interfaces **USBPcap1**, **USBPcap2**, etc.
   - Dica: clique no ícone de engrenagem ao lado de cada `USBPcapN` para ver a árvore de dispositivos conectados naquele controlador USB e descobrir qual `USBPcapN` contém o seu `VID/PID`.
4. Dê duplo clique na interface `USBPcapN` correta para iniciar a captura.
5. No campo de filtro do topo do Wireshark, filtre apenas os pacotes enviados do PC (`host`) para o dispositivo:
   ```text
   usb.transfer_type == 0x01 && usb.endpoint_address.direction == 0
   ```
   *(Se não aparecer nada, teste também o controle USB — alguns displays usam `SET_REPORT` via Control Transfer em vez de Interrupt OUT:)*
   ```text
   (usb.transfer_type == 0x01 || usb.transfer_type == 0x02) && usb.endpoint_address.direction == 0
   ```

---

## Etapa 3 — Capturar os 4 modos (mantendo capturas curtas e limpas)

Com a captura rodando, abra o software original da Rise Mode (temporariamente, apenas para a captura) e faça **4 testes curtos** de ~5 segundos cada, anotando o **número exato exibido no display** durante cada teste:

| Teste | Modo selecionado no app Rise Mode | Valor exibido no display (ex.: `47`) | Observação |
|------:|-----------------------------------|--------------------------------------|------------|
| 1 | **CPU Temp (°C)** | `___ °C` | Ideal anotar 2 valores diferentes (ex.: idle e abrindo um app) |
| 2 | **GPU Temp (°C)** | `___ °C` | Anotar o número exato no display |
| 3 | **CPU Usage (%)** | `___ %` | Anotar 2 valores diferentes para ver o byte mudando |
| 4 | **GPU Usage (%)** | `___ %` | Anotar o número exato no display |

> **Dica de ouro:** Se o display mudar de valor (ex.: de `45` para `48`), comparar 2 pacotes seguidos do mesmo modo mostra instantaneamente:
> - qual byte guarda o **valor** (em decimal direto `0x2D` -> `0x30`, BCD, ou dígitos separados `0x04 0x05` / ASCII `'4' '5'`),
> - qual byte é o **checksum** (muda junto com o valor),
> - qual byte identifica o **modo** (só muda quando você troca entre CPU Temp, GPU Temp, CPU % e GPU %).

---

## Etapa 4 — O que copiar e me enviar aqui

Para cada um dos 4 modos, clique em 2 pacotes `URB_INTERRUPT out` (ou `SET_REPORT`) destinados ao endereço USB do watercooler:

1. No painel inferior do Wireshark, expanda **HID Data** (ou **Leftover Capture Data**).
2. Clique com o botão direito em **HID Data** -> **Copy** -> **...as a Hex Stream** (ou **...as Printable Text / Hex Dump**).
3. Envie aqui no chat neste formato simples:

```text
VID/PID: 0x____ / 0x____ (UPAGE=0x____, USAGE=0x____, IF=__)
Tipo de transferência: Interrupt OUT ou Control SET_REPORT

Modo 1 - CPU Temp:
- Display mostrava 45°C -> <cole o hex aqui>
- Display mostrava 49°C -> <cole o hex aqui>

Modo 2 - GPU Temp:
- Display mostrava 52°C -> <cole o hex aqui>

Modo 3 - CPU Usage:
- Display mostrava 18% -> <cole o hex aqui>
- Display mostrava 34% -> <cole o hex aqui>

Modo 4 - GPU Usage:
- Display mostrava 12% -> <cole o hex aqui>
```

Com esses 6–8 payloads em hexadecimal, decodificamos o protocolo completo em minutos e atualizamos `src/protocol.rs` com testes unitários reais.
