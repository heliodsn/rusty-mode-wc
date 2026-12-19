use std::fmt;

/// Comandos aceitos pelo cliente interativo `--interactive`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InteractiveCommand {
    /// Substitui todo o payload de 8 bytes.
    SetAll([u8; 8]),
    /// Altera um único byte `0..=7`.
    SetByte { index: usize, value: u8 },
    /// Preenche os 8 bytes com um mesmo valor.
    Fill(u8),
    /// Soma/subtrai delta do último byte editado (com wrapping/saturating controlado).
    StepLast { delta: i16 },
    /// Reenvia o buffer atual imediatamente.
    SendNow,
    /// Ativa ou desativa o keepalive periódico a cada 1s.
    SetAutoRefresh(bool),
    /// Exibe o estado atual do buffer.
    Show,
    /// Exibe ajuda.
    Help,
    /// Encerra o cliente interativo.
    Quit,
}

/// Estado do buffer de 8 bytes no modo interativo.
#[derive(Debug, Clone)]
pub struct ProbeState {
    pub bytes: [u8; 8],
    pub last_index: usize,
    pub auto_refresh: bool,
}

impl Default for ProbeState {
    fn default() -> Self {
        Self {
            // Começa com o exemplo real capturado (48°C em 0 e 4)
            bytes: [48, 0, 0, 0, 48, 0, 0, 0],
            last_index: 0,
            auto_refresh: true,
        }
    }
}

impl ProbeState {
    pub fn apply(&mut self, cmd: InteractiveCommand) -> ProbeOutcome {
        match cmd {
            InteractiveCommand::SetAll(new_bytes) => {
                self.bytes = new_bytes;
                ProbeOutcome::SendAndPrint
            }
            InteractiveCommand::SetByte { index, value } => {
                self.bytes[index] = value;
                self.last_index = index;
                ProbeOutcome::SendAndPrint
            }
            InteractiveCommand::Fill(v) => {
                self.bytes = [v; 8];
                ProbeOutcome::SendAndPrint
            }
            InteractiveCommand::StepLast { delta } => {
                let current = self.bytes[self.last_index] as i16;
                let next = (current + delta).clamp(0, 255) as u8;
                self.bytes[self.last_index] = next;
                ProbeOutcome::SendAndPrint
            }
            InteractiveCommand::SendNow => ProbeOutcome::SendAndPrint,
            InteractiveCommand::SetAutoRefresh(enabled) => {
                self.auto_refresh = enabled;
                ProbeOutcome::InfoOnly(format!(
                    "Reenvio automático (1s): {}",
                    if enabled { "LIGADO" } else { "DESLIGADO" }
                ))
            }
            InteractiveCommand::Show => ProbeOutcome::InfoOnly(self.format_status()),
            InteractiveCommand::Help => ProbeOutcome::ShowHelp,
            InteractiveCommand::Quit => ProbeOutcome::Quit,
        }
    }

    pub fn format_status(&self) -> String {
        let hex = self
            .bytes
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        let dec = self
            .bytes
            .iter()
            .enumerate()
            .map(|(i, b)| format!("[{i}]={b}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "Buffer: {hex}\nDec   : {dec}\nÚltimo índice: {} | Keepalive 1s: {}",
            self.last_index,
            if self.auto_refresh { "ON" } else { "OFF" }
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeOutcome {
    SendAndPrint,
    InfoOnly(String),
    ShowHelp,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseCommandError(pub String);

impl fmt::Display for ParseCommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ParseCommandError {}

/// Interpreta uma linha digitada pelo usuário no modo `--interactive`.
pub fn parse_interactive_line(line: &str) -> Result<InteractiveCommand, ParseCommandError> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Ok(InteractiveCommand::SendNow);
    }

    let lower = trimmed.to_ascii_lowercase();
    match lower.as_str() {
        "q" | "quit" | "exit" | "sair" => return Ok(InteractiveCommand::Quit),
        "h" | "help" | "ajuda" | "?" => return Ok(InteractiveCommand::Help),
        "show" | "status" => return Ok(InteractiveCommand::Show),
        "send" => return Ok(InteractiveCommand::SendNow),
        "zero" | "clear" => return Ok(InteractiveCommand::Fill(0)),
        "+" | "inc" => return Ok(InteractiveCommand::StepLast { delta: 1 }),
        "-" | "dec" => return Ok(InteractiveCommand::StepLast { delta: -1 }),
        _ => {}
    }

    // Atalho "<idx>=<val>", ex.: "0=49" ou "2=0xFF"
    if let Some((left, right)) = trimmed.split_once('=') {
        let index = parse_index(left)?;
        let value = parse_u8_auto(right)?;
        return Ok(InteractiveCommand::SetByte { index, value });
    }

    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    match parts[0].to_ascii_lowercase().as_str() {
        "set" => {
            if parts.len() != 3 {
                return Err(ParseCommandError(
                    "uso: set <indice 0..7> <valor dec ou 0xHEX> (ex.: set 0 42)".to_string(),
                ));
            }
            let index = parse_index(parts[1])?;
            let value = parse_u8_auto(parts[2])?;
            return Ok(InteractiveCommand::SetByte { index, value });
        }
        "fill" => {
            if parts.len() != 2 {
                return Err(ParseCommandError(
                    "uso: fill <valor dec ou 0xHEX> (ex.: fill 55)".to_string(),
                ));
            }
            let value = parse_u8_auto(parts[1])?;
            return Ok(InteractiveCommand::Fill(value));
        }
        "auto" => {
            if parts.len() != 2 {
                return Err(ParseCommandError("uso: auto on | off".to_string()));
            }
            return match parts[1].to_ascii_lowercase().as_str() {
                "on" | "1" | "true" => Ok(InteractiveCommand::SetAutoRefresh(true)),
                "off" | "0" | "false" => Ok(InteractiveCommand::SetAutoRefresh(false)),
                other => Err(ParseCommandError(format!(
                    "valor inválido para auto ('{other}'): use 'on' ou 'off'"
                ))),
            };
        }
        _ => {}
    }

    // Caso contrário, tenta interpretar como stream hex (16 dígitos contínuos ou 8 bytes separados)
    let bytes = parse_hex_packet8(trimmed)?;
    Ok(InteractiveCommand::SetAll(bytes))
}

/// Faz parsing de um payload exato de 8 bytes em hexadecimal:
/// aceita `"31 4d 00 00 31 00 00 00"`, `"314d000031000000"` ou `"0x31 0x4d ..."`.
pub fn parse_hex_packet8(input: &str) -> Result<[u8; 8], ParseCommandError> {
    let tokens: Vec<&str> = input.split(|c: char| c.is_whitespace() || c == ',' || c == ':').filter(|t| !t.is_empty()).collect();

    if tokens.len() == 1 {
        let clean = tokens[0]
            .strip_prefix("0x")
            .or_else(|| tokens[0].strip_prefix("0X"))
            .unwrap_or(tokens[0]);
        if clean.len() == 16 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
            let mut out = [0u8; 8];
            for (i, slot) in out.iter_mut().enumerate() {
                let slice = &clean[i * 2..i * 2 + 2];
                *slot = u8::from_str_radix(slice, 16).map_err(|e| {
                    ParseCommandError(format!("byte hex inválido '{slice}': {e}"))
                })?;
            }
            return Ok(out);
        }
    }

    if tokens.len() != 8 {
        return Err(ParseCommandError(
            "comando não reconhecido. Digite 8 bytes em hex (ex.: '31 4d 00 00 31 00 00 00' ou '314d000031000000'), 'set <idx> <val>', ou 'help'.".to_string(),
        ));
    }

    let mut out = [0u8; 8];
    for (i, tok) in tokens.iter().enumerate() {
        let clean = tok
            .strip_prefix("0x")
            .or_else(|| tok.strip_prefix("0X"))
            .unwrap_or(tok);
        out[i] = u8::from_str_radix(clean, 16)
            .map_err(|e| ParseCommandError(format!("byte hex inválido '{tok}': {e}")))?;
    }
    Ok(out)
}

fn parse_index(s: &str) -> Result<usize, ParseCommandError> {
    let idx = s
        .trim()
        .parse::<usize>()
        .map_err(|_| ParseCommandError(format!("índice inválido '{s}': use 0..7")))?;
    if idx >= 8 {
        return Err(ParseCommandError(format!(
            "índice fora do intervalo ({idx}): deve estar entre 0 e 7"
        )));
    }
    Ok(idx)
}

fn parse_u8_auto(s: &str) -> Result<u8, ParseCommandError> {
    let trimmed = s.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u8::from_str_radix(hex, 16)
            .map_err(|e| ParseCommandError(format!("valor hex inválido '{trimmed}': {e}")))
    } else {
        trimmed
            .parse::<u8>()
            .map_err(|e| ParseCommandError(format!("valor decimal (0..255) inválido '{trimmed}': {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_continuous_and_spaced_hex_packets() {
        assert_eq!(
            parse_interactive_line("314d000031000000").unwrap(),
            InteractiveCommand::SetAll([0x31, 0x4D, 0, 0, 0x31, 0, 0, 0])
        );
        assert_eq!(
            parse_interactive_line("31 4d 00 00 31 00 00 00").unwrap(),
            InteractiveCommand::SetAll([0x31, 0x4D, 0, 0, 0x31, 0, 0, 0])
        );
        assert_eq!(
            parse_interactive_line("0x2F, 0x4B, 0x00, 0x00, 0x30, 0x00, 0x00, 0x00").unwrap(),
            InteractiveCommand::SetAll([0x2F, 0x4B, 0, 0, 0x30, 0, 0, 0])
        );
    }

    #[test]
    fn parses_set_shorthand_and_step_commands() {
        assert_eq!(
            parse_interactive_line("set 0 49").unwrap(),
            InteractiveCommand::SetByte {
                index: 0,
                value: 49
            }
        );
        assert_eq!(
            parse_interactive_line("2=0xFF").unwrap(),
            InteractiveCommand::SetByte {
                index: 2,
                value: 0xFF
            }
        );
        assert_eq!(
            parse_interactive_line("+").unwrap(),
            InteractiveCommand::StepLast { delta: 1 }
        );
        assert_eq!(
            parse_interactive_line("auto off").unwrap(),
            InteractiveCommand::SetAutoRefresh(false)
        );
    }

    #[test]
    fn state_updates_and_steps_last_index() {
        let mut state = ProbeState::default();
        assert_eq!(
            state.apply(InteractiveCommand::SetByte {
                index: 2,
                value: 10
            }),
            ProbeOutcome::SendAndPrint
        );
        assert_eq!(state.bytes[2], 10);
        assert_eq!(state.last_index, 2);

        state.apply(InteractiveCommand::StepLast { delta: 1 });
        assert_eq!(state.bytes[2], 11);

        state.apply(InteractiveCommand::Fill(0));
        assert_eq!(state.bytes, [0; 8]);
    }
}
