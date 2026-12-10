---
title: Shipping a Zero-Dependency Live Reload Server
date: 2026-12-07
summary: Writing an RFC 6455 WebSocket server in 200 lines of standard Rust.
publish: true
---

When you build developer tools, compile time is a feature. Skipping heavy async runtimes lets a static site generator compile in under half a second and run anywhere without external libraries.

## Handshake & Framing

Every WebSocket upgrade is just an HTTP 101 response with a SHA-1 + Base64 accept header. Once upgraded, pushing a reload event is a single 8-byte text frame.

```rust
fn ws_text_frame(msg: &str) -> Vec<u8> {
    let payload = msg.as_bytes();
    let mut frame = vec![0x81, payload.len() as u8];
    frame.extend_from_slice(payload);
    frame
}
```

> [note] Keep dev tooling tiny so you can read the entire codebase in ten minutes.
