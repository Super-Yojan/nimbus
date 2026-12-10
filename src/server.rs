use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

use crate::builder;
use crate::config::SiteConfig;

const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

const RELOAD_SCRIPT: &str = r#"<script>
(() => {
  const connect = () => {
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const ws = new WebSocket(`${proto}//${location.host}/__reload`);
    ws.onmessage = (e) => {
      if (e.data === 'reload') location.reload();
    };
    ws.onclose = () => setTimeout(connect, 500);
  };
  connect();
})();
</script>
</body>"#;

/// Serves one site's build with live reload: `site` names it, else the default site (or the
/// first site built, when the default has no notes).
pub fn serve(cfg: SiteConfig, port: u16, site: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    // Initial build
    let built = builder::build(&cfg)?;
    let chosen = match site {
        Some(name) => built
            .iter()
            .find(|b| b.target.name == name)
            .ok_or_else(|| {
                if cfg.target(name).is_some() {
                    format!("Site `{name}` has no published notes to serve")
                } else {
                    format!("No site named `{name}` in site.toml")
                }
            })?,
        None => built.first().ok_or("Nothing was built")?,
    };
    let serve_dir = chosen.target.out_dir.clone();

    let clients: Arc<Mutex<Vec<TcpStream>>> = Arc::new(Mutex::new(Vec::new()));

    // Spawn file watcher thread
    let watch_cfg = cfg.clone();
    let watch_clients = Arc::clone(&clients);
    thread::spawn(move || {
        watch_loop(watch_cfg, watch_clients);
    });

    let addr = format!("0.0.0.0:{}", port);
    let listener = TcpListener::bind(&addr)?;
    println!("Serving `{}` at http://{}", serve_dir.display(), addr);
    println!(
        "Live reload active (WebSocket ws://{}/__reload). Press Ctrl+C to stop.",
        addr
    );

    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            continue;
        };
        let out_dir = serve_dir.clone();
        let clients_ref = Arc::clone(&clients);
        thread::spawn(move || {
            handle_connection(stream, &out_dir, clients_ref);
        });
    }

    Ok(())
}

fn watch_loop(cfg: SiteConfig, clients: Arc<Mutex<Vec<TcpStream>>>) {
    let mut prev = snapshot_watched(&cfg);
    loop {
        thread::sleep(Duration::from_millis(300));
        let next = snapshot_watched(&cfg);
        if next != prev {
            prev = next;
            println!("Change detected, rebuilding...");
            match SiteConfig::load(&cfg.site_dir).and_then(|c| builder::build(&c)) {
                Ok(_) => {
                    broadcast_reload(&clients);
                }
                Err(err) => {
                    eprintln!("Rebuild error: {}", err);
                }
            }
        }
    }
}

fn snapshot_watched(cfg: &SiteConfig) -> BTreeMap<PathBuf, (u64, SystemTime)> {
    let mut map = BTreeMap::new();
    record_path(&cfg.config_path(), &mut map);
    record_dir(&cfg.content_dir, &mut map);
    record_dir(&cfg.templates_dir, &mut map);
    for target in cfg.targets() {
        record_dir(&target.templates_dir, &mut map);
    }
    for dir in &cfg.static_dirs {
        record_dir(dir, &mut map);
    }
    map
}

fn record_path(path: &Path, map: &mut BTreeMap<PathBuf, (u64, SystemTime)>) {
    if let Ok(meta) = fs::metadata(path) {
        if let Ok(modified) = meta.modified() {
            map.insert(path.to_path_buf(), (meta.len(), modified));
        }
    }
}

fn record_dir(dir: &Path, map: &mut BTreeMap<PathBuf, (u64, SystemTime)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry
            .file_name()
            .to_str()
            .is_some_and(|s| s.starts_with('.'))
        {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            record_dir(&path, map);
        } else {
            record_path(&path, map);
        }
    }
}

fn broadcast_reload(clients: &Arc<Mutex<Vec<TcpStream>>>) {
    let frame = ws_text_frame("reload");
    let mut guard = clients.lock().unwrap();
    guard.retain_mut(|stream| stream.write_all(&frame).is_ok() && stream.flush().is_ok());
}

fn handle_connection(mut stream: TcpStream, out_dir: &Path, clients: Arc<Mutex<Vec<TcpStream>>>) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_path = parts.next().unwrap_or("/");

    let mut headers = BTreeMap::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    // WebSocket upgrade for /__reload
    if raw_path == "/__reload"
        && headers
            .get("upgrade")
            .map(|v| v.eq_ignore_ascii_case("websocket"))
            .unwrap_or(false)
    {
        if let Some(key) = headers.get("sec-websocket-key") {
            let accept = ws_accept_key(key);
            let response = format!(
                "HTTP/1.1 101 Switching Protocols\r\n\
                 Upgrade: websocket\r\n\
                 Connection: Upgrade\r\n\
                 Sec-WebSocket-Accept: {}\r\n\r\n",
                accept
            );
            if stream.write_all(response.as_bytes()).is_ok() {
                let _ = stream.flush();
                if let Ok(writer) = stream.try_clone() {
                    clients.lock().unwrap().push(writer);
                }
                // Keep reading until client closes the WebSocket
                let mut buf = [0u8; 64];
                while let Ok(n) = stream.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    // Close frame opcode (0x8)
                    if (buf[0] & 0x0f) == 0x08 {
                        break;
                    }
                }
            }
        }
        return;
    }

    if method != "GET" && method != "HEAD" {
        write_response(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain",
            b"Method Not Allowed",
        );
        return;
    }

    let clean_path = percent_decode(raw_path.split('?').next().unwrap_or("/"));
    let rel = clean_path.trim_start_matches('/');
    let mut file_path = out_dir.join(rel);

    if file_path.is_dir() {
        file_path = file_path.join("index.html");
    } else if !file_path.exists() {
        let html_candidate = out_dir.join(format!("{}.html", rel));
        if html_candidate.exists() {
            file_path = html_candidate;
        }
    }

    // Prevent directory traversal outside out_dir
    let Ok(canon_out) = fs::canonicalize(out_dir) else {
        write_response(
            &mut stream,
            "500 Internal Server Error",
            "text/plain",
            b"Missing output dir",
        );
        return;
    };
    let Ok(canon_file) = fs::canonicalize(&file_path) else {
        write_response(&mut stream, "404 Not Found", "text/plain", b"404 Not Found");
        return;
    };
    if !canon_file.starts_with(&canon_out) || !canon_file.is_file() {
        write_response(&mut stream, "404 Not Found", "text/plain", b"404 Not Found");
        return;
    }

    let mime = mime_type(&canon_file);
    let Ok(mut body) = fs::read(&canon_file) else {
        write_response(
            &mut stream,
            "500 Internal Server Error",
            "text/plain",
            b"Read error",
        );
        return;
    };

    // Inject live-reload script into HTML pages on the fly
    if mime.starts_with("text/html") {
        if let Ok(html) = String::from_utf8(body.clone()) {
            let injected = if html.contains("</body>") {
                html.replacen("</body>", RELOAD_SCRIPT, 1)
            } else {
                format!("{}{}", html, RELOAD_SCRIPT)
            };
            body = injected.into_bytes();
        }
    }

    if method == "HEAD" {
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            mime,
            body.len()
        );
        let _ = stream.write_all(header.as_bytes());
    } else {
        write_response(&mut stream, "200 OK", mime, &body);
    }
}

fn write_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status,
        content_type,
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn mime_type(path: &Path) -> &'static str {
    match path.extension().and_then(|s| s.to_str()).unwrap_or("") {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

fn ws_text_frame(msg: &str) -> Vec<u8> {
    let payload = msg.as_bytes();
    let mut frame = Vec::with_capacity(2 + payload.len());
    frame.push(0x81); // FIN + text frame opcode
    if payload.len() < 126 {
        frame.push(payload.len() as u8);
    } else {
        frame.push(126);
        frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    }
    frame.extend_from_slice(payload);
    frame
}

fn ws_accept_key(key: &str) -> String {
    let mut input = Vec::with_capacity(key.len() + WS_GUID.len());
    input.extend_from_slice(key.as_bytes());
    input.extend_from_slice(WS_GUID.as_bytes());
    base64_encode(&sha1(&input))
}

/// Standard FIPS 180-4 SHA-1 (used exclusively for RFC 6455 WebSocket handshake).
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6455_accept_key() {
        assert_eq!(
            ws_accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn percent_decodes_paths() {
        assert_eq!(percent_decode("/images/my%20pic.png"), "/images/my pic.png");
        assert_eq!(percent_decode("/notes/caf%C3%A9.html"), "/notes/café.html");
        assert_eq!(percent_decode("/bad%ZZpath%2"), "/bad%ZZpath%2");
    }
}
