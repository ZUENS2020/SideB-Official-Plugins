//! Single opt-in HTTPS GET. Input is a domain and a path, never a full
//! command line or URL. Pin the resolved public address. Do not follow redirects.
use super::Result;
use serde::Deserialize;
use std::{
    io::Read,
    net::{IpAddr, Ipv4Addr, ToSocketAddrs},
    path::PathBuf,
    process::{Command, Stdio},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub domain: String,
    pub path: String,
}
fn public(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_multicast()
        && !ip.is_documentation()
        && a > 0
        && a < 224
        && !(a == 100 && (64..=127).contains(&b))
        && !(a == 192 && b == 0 && c == 0)
        && !(a == 192 && b == 88 && c == 99)
        && !(a == 198 && (b == 18 || b == 19))
}
fn valid(req: &Request) -> bool {
    let host = &req.domain;
    host.len() <= 253
        && host.contains('.')
        && host.split('.').all(|p| {
            !p.is_empty()
                && p.len() <= 63
                && !p.starts_with('-')
                && !p.ends_with('-')
                && p.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
        && host
            .rsplit('.')
            .next()
            .is_some_and(|s| s.len() >= 2 && s.bytes().all(|c| c.is_ascii_lowercase()))
        && req.path.len() <= 4096
        && req.path.starts_with('/')
        && !req.path.starts_with("//")
        && req
            .path
            .bytes()
            .all(|c| c.is_ascii_graphic() && !b"\\#\"".contains(&c))
}
pub struct Response {
    pub status: u16,
    pub json: bool,
    pub plain: bool,
    pub retry_after: u64,
    pub text: String,
}
fn response(buf: Vec<u8>) -> Result<Response> {
    let n = buf
        .windows(4)
        .position(|s| s == b"\r\n\r\n")
        .ok_or("headers missing")?;
    if n > 65536 || buf.len() - n - 4 > 1048576 {
        return Err("response too large".into());
    }
    let headers = std::str::from_utf8(&buf[..n])?;
    let mut lines = headers.lines();
    let status: u16 = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or("bad HTTP status")?
        .parse()?;
    let mut json = false;
    let mut plain = false;
    let mut retry_after = 0u64;
    for (key, val) in lines.filter_map(|line| line.split_once(':')) {
        if key.eq_ignore_ascii_case("content-type") {
            let mime = val
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            plain = mime == "text/plain";
            json = mime == "application/json" || mime.ends_with("+json");
        }
        if key.eq_ignore_ascii_case("retry-after") {
            retry_after = val.trim().parse().unwrap_or(3600);
        }
    }
    Ok(Response {
        status,
        json,
        plain,
        retry_after,
        text: std::str::from_utf8(&buf[n + 4..])?.to_owned(),
    })
}
pub fn get(req: &Request) -> Result<Response> {
    if !valid(req) {
        return Err("invalid domain or path".into());
    }
    let host = &req.domain;
    let ip = (host.as_str(), 443)
        .to_socket_addrs()?
        .find_map(|s| match s.ip() {
            IpAddr::V4(ip) if public(ip) => Some(ip),
            _ => None,
        })
        .ok_or("no public IPv4 address")?;
    #[cfg(windows)]
    let tool = PathBuf::from(std::env::var_os("SystemRoot").ok_or("SystemRoot")?)
        .join("System32/curl.exe");
    #[cfg(not(windows))]
    let tool = PathBuf::from("/usr/bin/curl");
    let mut cmd = Command::new(tool);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    const LIMIT: usize = 1024 * 1024 + 65536 + 4;
    let pin = format!("{host}:443:{ip}");
    let url = format!("https://{host}{}", req.path);
    let mut p = cmd
        .args([
            "--disable",
            "--silent",
            "--include",
            "--user-agent",
            concat!(
                "SideB/",
                env!("CARGO_PKG_VERSION"),
                " (desktop; optional lyrics provider)"
            ),
            "--globoff",
            "--ipv4",
            "--noproxy",
            "*",
            "--proto",
            "=https",
            "--resolve",
            &pin,
            "--max-redirs",
            "0",
            "--connect-timeout",
            "3",
            "--max-time",
            "6",
            "--max-filesize",
            "1048576",
            "--url",
            &url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut buf = Vec::new();
    let result = p
        .stdout
        .take()
        .unwrap()
        .take((LIMIT + 4) as u64)
        .read_to_end(&mut buf);
    if result.is_err() || buf.len() > LIMIT + 3 {
        let _ = p.kill();
    }
    let status = p.wait()?;
    if !status.success() || result.is_err() || buf.len() > LIMIT {
        return Err("network request rejected".into());
    }
    response(buf)
}
#[test]
fn local_addresses_and_alternative_authorities_are_rejected() {
    for ip in [
        "0.0.0.0",
        "127.0.0.1",
        "10.20.30.4",
        "172.16.1.2",
        "192.168.1.3",
        "169.254.169.254",
        "100.64.10.1",
        "224.1.1.1",
        "198.18.1.1",
    ] {
        assert!(!public(ip.parse().unwrap()));
    }
    for path in [
        "//other",
        "/\\evil",
        "https://example.com",
        "/hello world",
        "/\n",
    ] {
        assert!(!valid(&Request {
            domain: "example.com".into(),
            path: path.into()
        }));
    }
}

#[test]
fn respects_http_status_and_retry_hint() {
    let r = response(
        b"HTTP/2 429\r\ncontent-type: application/json; charset=utf-8\r\nRetry-After: 89\r\n\r\n{}"
            .to_vec(),
    )
    .unwrap();
    assert_eq!((r.status, r.json, r.retry_after), (429, true, 89));
    let r = response(b"HTTP/1.1 302 Found\r\nLocation: /stop\r\n\r\n".to_vec()).unwrap();
    assert_eq!(r.status, 302);
    assert!(!r.json);
}
