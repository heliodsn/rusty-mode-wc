use std::path::{Path, PathBuf};

pub const AUTOSTART_NAME: &str = "rusty-mode-wc";
pub const REG_RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutostartStatus {
    Disabled,
    NormalUser,
    AdminTask,
    Both,
}

impl AutostartStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Desativada",
            Self::NormalUser => "Ativa (modo normal — Registro Run)",
            Self::AdminTask => "Ativa (Administrador — Agendador de Tarefas)",
            Self::Both => "Ativa (Administrador + Registro Run)",
        }
    }
}

pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn build_autostart_args(config_path: Option<&Path>) -> String {
    match config_path {
        Some(cfg) => format!("--tray --config \"{}\"", cfg.display()),
        None => "--tray".to_string(),
    }
}

pub fn build_run_command(exe_path: &Path, args: &str) -> String {
    format!("\"{}\" {}", exe_path.display(), args)
}

/// Codifica texto como UTF-16LE com BOM (`0xFF 0xFE`), formato exigido pelo
/// `schtasks.exe /Create /XML` do Windows.
pub fn encode_utf16le_with_bom(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(2 + text.len() * 2);
    out.push(0xFF);
    out.push(0xFE);
    for unit in text.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

/// Gera o XML (UTF-16) do Agendador de Tarefas do Windows para iniciar o aplicativo em
/// Modo Administrador (`HighestAvailable`) no logon do usuário atual, sem limite de 72h
/// e sem bloqueio em bateria.
pub fn build_task_xml(
    exe_path: &Path,
    args: &str,
    working_dir: &Path,
    user_id: Option<&str>,
) -> String {
    let cmd_xml = escape_xml(&exe_path.to_string_lossy());
    let args_xml = escape_xml(args);
    let cwd_xml = escape_xml(&working_dir.to_string_lossy());

    let trigger_user = match user_id {
        Some(u) if !u.trim().is_empty() => {
            format!("\r\n      <UserId>{}</UserId>", escape_xml(u.trim()))
        }
        _ => String::new(),
    };
    let principal_user = match user_id {
        Some(u) if !u.trim().is_empty() => {
            format!("      <UserId>{}</UserId>\r\n", escape_xml(u.trim()))
        }
        _ => String::new(),
    };

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
  <RegistrationInfo>\r\n\
    <Description>Inicia o display USB HID Rise Mode (rusty-mode-wc) na bandeja do sistema.</Description>\r\n\
  </RegistrationInfo>\r\n\
  <Triggers>\r\n\
    <LogonTrigger>\r\n\
      <Enabled>true</Enabled>{trigger_user}\r\n\
    </LogonTrigger>\r\n\
  </Triggers>\r\n\
  <Principals>\r\n\
    <Principal id=\"Author\">\r\n\
{principal_user}\
      <LogonType>InteractiveToken</LogonType>\r\n\
      <RunLevel>HighestAvailable</RunLevel>\r\n\
    </Principal>\r\n\
  </Principals>\r\n\
  <Settings>\r\n\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\n\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n\
    <AllowHardTerminate>true</AllowHardTerminate>\r\n\
    <StartWhenAvailable>true</StartWhenAvailable>\r\n\
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>\r\n\
    <IdleSettings>\r\n\
      <StopOnIdleEnd>false</StopOnIdleEnd>\r\n\
      <RestartOnIdle>false</RestartOnIdle>\r\n\
    </IdleSettings>\r\n\
    <AllowStartOnDemand>true</AllowStartOnDemand>\r\n\
    <Enabled>true</Enabled>\r\n\
    <Hidden>false</Hidden>\r\n\
    <RunOnlyIfIdle>false</RunOnlyIfIdle>\r\n\
    <WakeToRun>false</WakeToRun>\r\n\
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\r\n\
    <Priority>7</Priority>\r\n\
  </Settings>\r\n\
  <Actions Context=\"Author\">\r\n\
    <Exec>\r\n\
      <Command>{cmd_xml}</Command>\r\n\
      <Arguments>{args_xml}</Arguments>\r\n\
      <WorkingDirectory>{cwd_xml}</WorkingDirectory>\r\n\
    </Exec>\r\n\
  </Actions>\r\n\
</Task>\r\n"
    )
}

#[cfg(windows)]
mod imp {
    use std::fs;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Output};

    use super::*;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CP_OEMCP: u32 = 1;

    #[link(name = "kernel32")]
    extern "system" {
        fn MultiByteToWideChar(
            code_page: u32,
            dw_flags: u32,
            lp_multi_byte_str: *const u8,
            cb_multi_byte: i32,
            lp_wide_char_str: *mut u16,
            cch_wide_char: i32,
        ) -> i32;
    }

    /// Decodifica a saída de utilitários de console do Windows (`schtasks.exe`, `reg.exe`),
    /// que escrevem na página de código OEM do sistema (ex.: CP850 em PT-BR).
    pub(crate) fn decode_console_output(bytes: &[u8]) -> String {
        if bytes.is_empty() {
            return String::new();
        }
        if let Ok(utf8) = std::str::from_utf8(bytes) {
            return utf8.trim().to_string();
        }
        let Ok(len_i32) = i32::try_from(bytes.len()) else {
            return String::from_utf8_lossy(bytes).trim().to_string();
        };
        unsafe {
            let needed = MultiByteToWideChar(
                CP_OEMCP,
                0,
                bytes.as_ptr(),
                len_i32,
                std::ptr::null_mut(),
                0,
            );
            if needed <= 0 {
                return String::from_utf8_lossy(bytes).trim().to_string();
            }
            let mut wide = vec![0u16; needed as usize];
            let written = MultiByteToWideChar(
                CP_OEMCP,
                0,
                bytes.as_ptr(),
                len_i32,
                wide.as_mut_ptr(),
                needed,
            );
            if written <= 0 {
                return String::from_utf8_lossy(bytes).trim().to_string();
            }
            String::from_utf16_lossy(&wide[..written as usize])
                .trim()
                .to_string()
        }
    }

    fn current_windows_user_id() -> Option<String> {
        let user = std::env::var("USERNAME").ok()?;
        if user.trim().is_empty() {
            return None;
        }
        match std::env::var("USERDOMAIN") {
            Ok(domain) if !domain.trim().is_empty() => Some(format!("{}\\{}", domain.trim(), user.trim())),
            _ => Some(user.trim().to_string()),
        }
    }

    fn run_hidden(program: &str, args: &[&str]) -> Result<Output, String> {
        Command::new(program)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("falha ao executar '{program}': {e}"))
    }

    fn has_registry_entry() -> bool {
        run_hidden("reg.exe", &["query", REG_RUN_KEY, "/v", AUTOSTART_NAME])
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn has_scheduled_task() -> bool {
        run_hidden("schtasks.exe", &["/Query", "/TN", AUTOSTART_NAME])
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn delete_registry_entry() -> Result<(), String> {
        if !has_registry_entry() {
            return Ok(());
        }
        let out = run_hidden(
            "reg.exe",
            &["delete", REG_RUN_KEY, "/v", AUTOSTART_NAME, "/f"],
        )?;
        if out.status.success() {
            Ok(())
        } else {
            let err = decode_console_output(&out.stderr);
            Err(format!(
                "não foi possível remover entrada do Registro ({err})"
            ))
        }
    }

    fn delete_scheduled_task() -> Result<(), String> {
        if !has_scheduled_task() {
            return Ok(());
        }
        let out = run_hidden(
            "schtasks.exe",
            &["/Delete", "/F", "/TN", AUTOSTART_NAME],
        )?;
        if out.status.success() {
            Ok(())
        } else {
            let err = decode_console_output(&out.stderr);
            Err(format!(
                "não foi possível remover a tarefa agendada '{AUTOSTART_NAME}' (abra como Administrador ou remova em taskschd.msc): {err}"
            ))
        }
    }

    fn absolutize(path: &Path) -> PathBuf {
        if path.is_absolute() {
            path.to_path_buf()
        } else if let Ok(cwd) = std::env::current_dir() {
            cwd.join(path)
        } else {
            path.to_path_buf()
        }
    }

    pub fn query_autostart_status() -> AutostartStatus {
        match (has_registry_entry(), has_scheduled_task()) {
            (false, false) => AutostartStatus::Disabled,
            (true, false) => AutostartStatus::NormalUser,
            (false, true) => AutostartStatus::AdminTask,
            (true, true) => AutostartStatus::Both,
        }
    }

    pub fn enable_autostart(as_admin: bool, config_path: Option<&Path>) -> Result<String, String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("não foi possível localizar o executável atual: {e}"))?;
        let working_dir = std::env::current_dir()
            .ok()
            .or_else(|| exe.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let abs_cfg = config_path.map(absolutize);
        let args = build_autostart_args(abs_cfg.as_deref());

        if as_admin {
            let _ = delete_registry_entry();
            let user_id = current_windows_user_id();
            let xml = build_task_xml(&exe, &args, &working_dir, user_id.as_deref());
            let xml_bytes = encode_utf16le_with_bom(&xml);
            let tmp_xml = std::env::temp_dir().join("rusty-mode-wc-autostart.xml");
            fs::write(&tmp_xml, &xml_bytes)
                .map_err(|e| format!("falha ao gravar XML temporário da tarefa: {e}"))?;

            let tmp_str = tmp_xml.to_string_lossy().to_string();
            let out = run_hidden(
                "schtasks.exe",
                &["/Create", "/F", "/TN", AUTOSTART_NAME, "/XML", &tmp_str],
            );
            let _ = fs::remove_file(&tmp_xml);

            let out = out?;
            if !out.status.success() {
                let stderr = decode_console_output(&out.stderr);
                let stdout = decode_console_output(&out.stdout);
                let detail = if !stderr.is_empty() { stderr } else { stdout };
                return Err(format!(
                    "falha ao criar tarefa agendada em Modo Administrador: {detail}"
                ));
            }

            Ok(format!(
                "Inicialização automática ativada em Modo Administrador (Agendador de Tarefas: \"{AUTOSTART_NAME}\").\n\n\
                 Executável: {}\n\
                 Argumentos: {args}\n\n\
                 Observação: tarefas agendadas com privilégio elevado podem ser gerenciadas por este botão ou pelo Agendador de Tarefas (taskschd.msc).",
                exe.display()
            ))
        } else {
            let _ = delete_scheduled_task();
            let cmd = build_run_command(&exe, &args);
            let out = run_hidden(
                "reg.exe",
                &[
                    "add",
                    REG_RUN_KEY,
                    "/v",
                    AUTOSTART_NAME,
                    "/t",
                    "REG_SZ",
                    "/d",
                    &cmd,
                    "/f",
                ],
            )?;
            if !out.status.success() {
                let stderr = decode_console_output(&out.stderr);
                return Err(format!(
                    "falha ao gravar no Registro do Windows: {stderr}"
                ));
            }

            Ok(format!(
                "Inicialização automática ativada em modo normal (Registro HKCU\\...\\Run).\n\n\
                 Comando: {cmd}\n\n\
                 Você pode desativá-la por este botão ou em \"Inicialização do Windows...\"."
            ))
        }
    }

    pub fn disable_autostart() -> Result<(), String> {
        let reg_res = delete_registry_entry();
        let task_res = delete_scheduled_task();
        reg_res?;
        task_res?;
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn query_autostart_status() -> AutostartStatus {
        AutostartStatus::Disabled
    }

    pub fn enable_autostart(_as_admin: bool, _config_path: Option<&Path>) -> Result<String, String> {
        Err("inicialização automática disponível apenas no Windows".to_string())
    }

    pub fn disable_autostart() -> Result<(), String> {
        Ok(())
    }
}

pub use imp::{disable_autostart, enable_autostart, query_autostart_status};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_xml_special_chars() {
        assert_eq!(
            escape_xml(r#"C:\A&B\<test>\"x"'y'"#),
            r"C:\A&amp;B\&lt;test&gt;\&quot;x&quot;&apos;y&apos;"
        );
    }

    #[test]
    fn builds_run_command_with_quoted_exe_and_config() {
        let exe = Path::new(r"C:\_ GITs\rusty-mode-wc\target\release\rusty-mode-wc-gui.exe");
        let cfg = Path::new(r"C:\_ GITs\rusty-mode-wc\config.toml");
        let args = build_autostart_args(Some(cfg));
        assert_eq!(args, r#"--tray --config "C:\_ GITs\rusty-mode-wc\config.toml""#);

        let cmd = build_run_command(exe, &args);
        assert_eq!(
            cmd,
            r#""C:\_ GITs\rusty-mode-wc\target\release\rusty-mode-wc-gui.exe" --tray --config "C:\_ GITs\rusty-mode-wc\config.toml""#
        );
    }

    #[test]
    fn builds_task_xml_with_utf16_highest_available_and_user_id() {
        let exe = Path::new(r"C:\_ GITs\rusty-mode-wc\rusty-mode-wc-gui.exe");
        let cwd = Path::new(r"C:\_ GITs\rusty-mode-wc");
        let xml = build_task_xml(
            exe,
            r#"--tray --config "C:\_ GITs\rusty-mode-wc\config.toml""#,
            cwd,
            Some(r"PC\Helio"),
        );

        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-16\"?>"));
        assert!(xml.contains("<UserId>PC\\Helio</UserId>"));
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(xml.contains("<Command>C:\\_ GITs\\rusty-mode-wc\\rusty-mode-wc-gui.exe</Command>"));
        assert!(xml.contains("<WorkingDirectory>C:\\_ GITs\\rusty-mode-wc</WorkingDirectory>"));
        assert!(xml.contains("&quot;C:\\_ GITs\\rusty-mode-wc\\config.toml&quot;"));

        let encoded = encode_utf16le_with_bom(&xml);
        assert_eq!(&encoded[0..2], &[0xFF, 0xFE]);
        let units: Vec<u16> = encoded[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(String::from_utf16(&units).unwrap(), xml);
    }

    #[cfg(windows)]
    #[test]
    fn decodes_oem_console_bytes_without_replacement_chars() {
        // Bytes CP850 para "não" (0x6E, 0xC6, 0x6F) não são UTF-8 válido;
        // MultiByteToWideChar(CP_OEMCP) deve decodificar sem gerar U+FFFD.
        let decoded = imp::decode_console_output(b"n\xC6o");
        assert!(!decoded.contains('\u{FFFD}'));
        assert!(!decoded.is_empty());
    }
}
