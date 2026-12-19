use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::protocol::RiseModeAa88Encoder;

/// Limita e arredonda um número para o intervalo do visor de 2 dígitos (`0..=99`).
pub fn clamp_display_value(val: f64) -> Option<u8> {
    if !val.is_finite() {
        return None;
    }
    Some(val.round().clamp(0.0, RiseModeAa88Encoder::MAX_DISPLAY_VALUE as f64) as u8)
}

/// Interpreta uma resposta textual ou JSON simples e devolve um inteiro `0..=99`.
///
/// Aceita:
/// - Número puro: `"48"`, `" 48.6 "`, `"48,4"`, `"48°C"`, `"48%"`
/// - JSON simples com campo `"value"`: `{"value": 42}` ou `{"value": "42.5"}`
///
/// Rejeita HTML ou texto arbitrário que não represente um número.
pub fn parse_numeric_payload(raw: &str) -> Option<u8> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(num) = parse_plain_number(trimmed) {
        return clamp_display_value(num);
    }

    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        if let Some(val) = extract_json_value_field(trimmed) {
            return parse_plain_number(&val).and_then(clamp_display_value);
        }
    }

    None
}

fn parse_plain_number(s: &str) -> Option<f64> {
    let mut cleaned = s.trim();
    // Remove sufixos comuns de unidade quando o texto é essencialmente um número.
    for suffix in ["°C", "°c", "°F", "°f", "°", "%", "C", "c"] {
        if let Some(stripped) = cleaned.strip_suffix(suffix) {
            cleaned = stripped.trim();
            break;
        }
    }

    if cleaned.is_empty() {
        return None;
    }

    let normalized = cleaned.replace(',', ".");
    // Só aceita caracteres numéricos estritos (sem texto/HTML misturado).
    let mut has_digit = false;
    let mut has_dot = false;
    for (i, ch) in normalized.chars().enumerate() {
        if ch.is_ascii_digit() {
            has_digit = true;
        } else if ch == '.' && !has_dot {
            has_dot = true;
        } else if (ch == '-' || ch == '+') && i == 0 {
            continue;
        } else {
            return None;
        }
    }

    if !has_digit {
        return None;
    }
    normalized.parse::<f64>().ok()
}

fn extract_json_value_field(json: &str) -> Option<String> {
    let key_idx = json.find("\"value\"")?;
    let after_key = &json[key_idx + "\"value\"".len()..];
    let after_colon = after_key.trim_start().strip_prefix(':')?.trim_start();

    if let Some(rest) = after_colon.strip_prefix('"') {
        let end = rest.find('"')?;
        Some(rest[..end].to_string())
    } else {
        let end = after_colon
            .find(|c: char| matches!(c, ',' | '}' | ' ' | '\t' | '\r' | '\n'))
            .unwrap_or(after_colon.len());
        let token = after_colon[..end].trim();
        if token.is_empty() {
            None
        } else {
            Some(token.to_string())
        }
    }
}

/// Busca uma URL `http://` ou `https://` usando WinHTTP nativo do Windows
/// (TLS 1.2/1.3, sem crates extras) e extrai o número inteiro `0..=99`.
#[cfg(windows)]
pub fn fetch_url_number(url: &str) -> Result<u8, String> {
    let body = fetch_url_body_winhttp(url)?;
    parse_numeric_payload(&body).ok_or_else(|| {
        let preview: String = body.trim().chars().take(60).collect();
        format!("a resposta da URL não é um número válido: '{preview}'")
    })
}

#[cfg(not(windows))]
pub fn fetch_url_number(_url: &str) -> Result<u8, String> {
    Err("busca HTTP/HTTPS via WinHTTP disponível apenas no Windows".to_string())
}

#[cfg(windows)]
fn fetch_url_body_winhttp(url: &str) -> Result<String, String> {
    use std::ptr;

    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetTimeouts, URL_COMPONENTS,
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_INTERNET_SCHEME_HTTPS,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    };

    const MAX_BODY_BYTES: usize = 64 * 1024;

    let trimmed = url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("a URL deve começar com http:// ou https://".to_string());
    }

    let wide_url: Vec<u16> = trimmed.encode_utf16().collect();
    let mut host_buf = vec![0u16; 256];
    let mut path_buf = vec![0u16; 2048];
    let mut extra_buf = vec![0u16; 2048];

    let mut comps = URL_COMPONENTS {
        dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
        lpszHostName: host_buf.as_mut_ptr(),
        dwHostNameLength: host_buf.len() as u32,
        lpszUrlPath: path_buf.as_mut_ptr(),
        dwUrlPathLength: path_buf.len() as u32,
        lpszExtraInfo: extra_buf.as_mut_ptr(),
        dwExtraInfoLength: extra_buf.len() as u32,
        ..Default::default()
    };

    let cracked = unsafe { WinHttpCrackUrl(wide_url.as_ptr(), wide_url.len() as u32, 0, &mut comps) };
    if cracked == 0 {
        return Err("URL inválida ou malformada".to_string());
    }

    let host = String::from_utf16_lossy(&host_buf[..comps.dwHostNameLength as usize]);
    let mut object = String::from_utf16_lossy(&path_buf[..comps.dwUrlPathLength as usize]);
    if object.is_empty() {
        object.push('/');
    }
    if comps.dwExtraInfoLength > 0 {
        object.push_str(&String::from_utf16_lossy(
            &extra_buf[..comps.dwExtraInfoLength as usize],
        ));
    }

    let is_https = comps.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
    let port = comps.nPort;

    let agent_w: Vec<u16> = "rusty-mode-wc/0.1\0".encode_utf16().collect();
    let host_w: Vec<u16> = host.encode_utf16().chain(std::iter::once(0)).collect();
    let verb_w: Vec<u16> = "GET\0".encode_utf16().collect();
    let obj_w: Vec<u16> = object.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let session = WinHttpOpen(
            agent_w.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen falhou".to_string());
        }

        let _ = WinHttpSetTimeouts(session, 3000, 3000, 3000, 5000);

        let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return Err(format!("falha ao conectar em '{host}:{port}'"));
        }

        let flags = if is_https { WINHTTP_FLAG_SECURE } else { 0 };
        let request = WinHttpOpenRequest(
            connect,
            verb_w.as_ptr(),
            obj_w.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            flags,
        );
        if request.is_null() {
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return Err("WinHttpOpenRequest falhou".to_string());
        }

        let sent = WinHttpSendRequest(request, ptr::null(), 0, ptr::null(), 0, 0, 0);
        if sent == 0 || WinHttpReceiveResponse(request, ptr::null_mut()) == 0 {
            WinHttpCloseHandle(request);
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return Err(format!("falha na requisição HTTP para '{trimmed}'"));
        }

        let mut status_code: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        let queried = WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&mut status_code as *mut u32).cast(),
            &mut status_len,
            ptr::null_mut(),
        );
        if queried != 0 && !(200..=299).contains(&status_code) {
            WinHttpCloseHandle(request);
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return Err(format!("servidor retornou HTTP {status_code}"));
        }

        let mut body = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(request, &mut avail) == 0 || avail == 0 {
                break;
            }
            let remaining = MAX_BODY_BYTES.saturating_sub(body.len());
            if remaining == 0 {
                break;
            }
            let to_read = (avail as usize).min(remaining).min(4096) as u32;
            let mut chunk = vec![0u8; to_read as usize];
            let mut read_bytes: u32 = 0;
            if WinHttpReadData(request, chunk.as_mut_ptr().cast(), to_read, &mut read_bytes) == 0
                || read_bytes == 0
            {
                break;
            }
            body.extend_from_slice(&chunk[..read_bytes as usize]);
        }

        WinHttpCloseHandle(request);
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);

        Ok(String::from_utf8_lossy(&body).into_owned())
    }
}

/// Estado resumido devolvido por `GET /status` no endpoint HTTP local.
#[derive(Debug, Clone, Default)]
pub struct EndpointStatusSnapshot {
    pub mode: String,
    pub value: Option<u8>,
    pub source: String,
    pub hid_connected: bool,
}

/// Evento enviado pelo servidor HTTP local quando outro software empurra um número.
#[derive(Debug, Clone, Copy)]
pub struct PushValueEvent {
    pub value: u8,
}

/// Servidor HTTP loopback (`127.0.0.1:<porta>`) para que outros softwares enviem
/// um número e atualizem o display imediatamente.
///
/// Rotas suportadas:
/// - `POST`/`PUT`/`GET` `/value` (corpo `"42"`, `{"value": 42}` ou query `?v=42` / `?value=42`)
/// - `POST`/`PUT`/`GET` `/value/<numero>` (ex.: `/value/65`)
/// - `GET` `/status`
pub struct PushEndpointServer {
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl PushEndpointServer {
    pub fn start(
        port: u16,
        on_value: Sender<PushValueEvent>,
        status_provider: Arc<dyn Fn() -> EndpointStatusSnapshot + Send + Sync>,
    ) -> Result<Self, String> {
        let addr = format!("127.0.0.1:{port}");
        let listener = TcpListener::bind(&addr)
            .map_err(|e| format!("falha ao abrir endpoint em http://{addr}: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("falha ao configurar socket não bloqueante: {e}"))?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);

        let handle = thread::spawn(move || {
            while !stop_flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(1000)));
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(1000)));
                        let _ = stream.set_nonblocking(false);
                        handle_http_connection(&mut stream, &on_value, status_provider.as_ref());
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(40));
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        });

        Ok(Self {
            port,
            stop,
            handle: Some(handle),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for PushEndpointServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn handle_http_connection(
    stream: &mut TcpStream,
    on_value: &Sender<PushValueEvent>,
    status_provider: &(dyn Fn() -> EndpointStatusSnapshot + Send + Sync),
) {
    const MAX_REQ_BYTES: usize = 16 * 1024;
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 1024];

    let header_end = loop {
        match stream.read(&mut tmp) {
            Ok(0) => return,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = find_header_end(&buf) {
                    break pos;
                }
                if buf.len() > MAX_REQ_BYTES {
                    write_json_response(
                        stream,
                        "413 Payload Too Large",
                        r#"{"ok":false,"error":"requisicao muito grande"}"#,
                    );
                    return;
                }
            }
            Err(_) => return,
        }
    };

    let header_text = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let content_length = parse_content_length(&header_text).min(MAX_REQ_BYTES);
    let body_start = header_end + 4;
    while buf.len() < body_start + content_length {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.len() > body_start + MAX_REQ_BYTES {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    let body_end = (body_start + content_length).min(buf.len());
    let body = String::from_utf8_lossy(&buf[body_start..body_end]);

    let first_line = header_text.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");

    if method == "OPTIONS" {
        write_json_response(stream, "204 No Content", "");
        return;
    }

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target, ""),
    };

    if method == "GET" && (path == "/" || path == "/status") {
        let st = status_provider();
        let val_json = match st.value {
            Some(v) => v.to_string(),
            None => "null".to_string(),
        };
        let escaped_source = st.source.replace('\\', "\\\\").replace('"', "\\\"");
        let escaped_mode = st.mode.replace('\\', "\\\\").replace('"', "\\\"");
        let json = format!(
            r#"{{"ok":true,"mode":"{escaped_mode}","value":{val_json},"source":"{escaped_source}","hid_connected":{}}}"#,
            st.hid_connected
        );
        write_json_response(stream, "200 OK", &json);
        return;
    }

    if !matches!(method, "GET" | "POST" | "PUT") {
        write_json_response(
            stream,
            "405 Method Not Allowed",
            r#"{"ok":false,"error":"metodo nao suportado"}"#,
        );
        return;
    }

    let parsed = if let Some(raw_seg) = path.strip_prefix("/value/") {
        parse_numeric_payload(raw_seg)
    } else if path == "/value" {
        extract_query_param(query, "v")
            .or_else(|| extract_query_param(query, "value"))
            .and_then(|q| parse_numeric_payload(&q))
            .or_else(|| parse_numeric_payload(&body))
    } else {
        write_json_response(
            stream,
            "404 Not Found",
            r#"{"ok":false,"error":"use /value, /value/<numero> ou /status"}"#,
        );
        return;
    };

    match parsed {
        Some(value) => {
            let _ = on_value.send(PushValueEvent { value });
            let json = format!(r#"{{"ok":true,"value":{value}}}"#);
            write_json_response(stream, "200 OK", &json);
        }
        None => {
            write_json_response(
                stream,
                "400 Bad Request",
                r#"{"ok":false,"error":"envie um numero (ex.: 42 ou {\"value\":42})"}"#,
            );
        }
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn parse_content_length(headers: &str) -> usize {
    for line in headers.lines().skip(1) {
        if let Some((name, val)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                return val.trim().parse::<usize>().unwrap_or(0);
            }
        }
    }
    0
}

fn extract_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn write_json_response(stream: &mut TcpStream, status: &str, json: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",
        json.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_json_numeric_payloads() {
        assert_eq!(parse_numeric_payload("48"), Some(48));
        assert_eq!(parse_numeric_payload(" 48.6 "), Some(49));
        assert_eq!(parse_numeric_payload("48,4 °C"), Some(48));
        assert_eq!(parse_numeric_payload("100%"), Some(99));
        assert_eq!(parse_numeric_payload("-5"), Some(0));
        assert_eq!(parse_numeric_payload(r#"{"value": 63}"#), Some(63));
        assert_eq!(parse_numeric_payload(r#"{"value":"72.8"}"#), Some(73));
    }

    #[test]
    fn rejects_non_numeric_html_and_text() {
        assert_eq!(parse_numeric_payload(""), None);
        assert_eq!(parse_numeric_payload("<html>404 Not Found</html>"), None);
        assert_eq!(parse_numeric_payload("temp=45"), None);
        assert_eq!(parse_numeric_payload(r#"{"other": 42}"#), None);
    }

    #[test]
    fn endpoint_accepts_push_and_status() {
        let (tx, rx) = std::sync::mpsc::channel();
        let status_fn = Arc::new(|| EndpointStatusSnapshot {
            mode: "endpoint".to_string(),
            value: Some(55),
            source: "endpoint".to_string(),
            hid_connected: true,
        });

        // Porta efêmera 0? Usa bind direto para testar em faixa local ou porta fixa alta.
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let _srv = PushEndpointServer::start(port, tx, status_fn).expect("endpoint inicia");

        let mut c1 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c1.write_all(b"POST /value HTTP/1.1\r\nHost: localhost\r\nContent-Length: 2\r\n\r\n71")
            .unwrap();
        let mut r1 = String::new();
        c1.read_to_string(&mut r1).unwrap();
        assert!(r1.contains("200 OK"));
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap().value, 71);

        let mut c2 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c2.write_all(b"GET /value/38 HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut r2 = String::new();
        c2.read_to_string(&mut r2).unwrap();
        assert!(r2.contains("200 OK"));
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap().value, 38);

        let mut c3 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c3.write_all(b"GET /status HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut r3 = String::new();
        c3.read_to_string(&mut r3).unwrap();
        assert!(r3.contains(r#""value":55"#));
    }
}
