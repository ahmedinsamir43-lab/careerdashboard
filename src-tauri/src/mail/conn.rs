//! Verbindungsaufbau für IMAP/SMTP: TLS (rustls, Webpki-Wurzeln) zu festen Anbieter-Hosts; Klartext
//! nur für die Testattrappe auf 127.0.0.1. Zeitlimits gegen hängende Server, Größenlimits beim Lesen.

use crate::error::{AppError, AppResult};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

pub const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_LINE: usize = 64 * 1024;

pub trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

#[derive(Clone, Debug)]
pub enum Endpoint {
    /// Direktes TLS (IMAPS 993)
    Tls { host: &'static str, port: u16 },
    /// Klartext, danach STARTTLS (SMTP 587)
    StartTls { host: &'static str, port: u16 },
    /// Nur Testattrappe (Loopback, kein TLS)
    Plain(SocketAddr),
}

#[allow(deprecated)] // ring-Provider wie bei ureq; aws-lc-rs bräuchte zusätzlich CMake/NASM im Windows-Build
fn tls_config() -> Arc<rustls::ClientConfig> {
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("TLS-Standardversionen")
        .with_root_certificates(roots)
        .with_no_client_auth();
    Arc::new(cfg)
}

pub fn tcp(host: &str, port: u16) -> AppResult<TcpStream> {
    let addrs: Vec<SocketAddr> = (host, port).to_socket_addrs().map_err(|e| AppError::Internal(format!("{host} nicht erreichbar: {e}")))?.collect();
    let mut last = None;
    for a in addrs {
        match TcpStream::connect_timeout(&a, TIMEOUT) {
            Ok(s) => {
                s.set_read_timeout(Some(TIMEOUT))?;
                s.set_write_timeout(Some(TIMEOUT))?;
                return Ok(s);
            }
            Err(e) => last = Some(e),
        }
    }
    Err(AppError::Internal(format!("{host}:{port} nicht erreichbar{}", last.map(|e| format!(": {e}")).unwrap_or_default())))
}

pub fn wrap_tls(host: &'static str, sock: TcpStream) -> AppResult<Box<dyn Stream>> {
    let name = rustls::pki_types::ServerName::try_from(host).map_err(|e| AppError::Internal(e.to_string()))?;
    let conn = rustls::ClientConnection::new(tls_config(), name).map_err(|e| AppError::Internal(format!("TLS: {e}")))?;
    Ok(Box::new(rustls::StreamOwned::new(conn, sock)))
}

pub fn open(ep: &Endpoint) -> AppResult<Box<dyn Stream>> {
    crate::demo::guard()?;
    match ep {
        Endpoint::Tls { host, port } => wrap_tls(host, tcp(host, *port)?),
        Endpoint::StartTls { host, port } => Ok(Box::new(tcp(host, *port)?)),
        Endpoint::Plain(a) => {
            if !a.ip().is_loopback() {
                return Err(AppError::Internal("Klartext nur für die lokale Testattrappe".into()));
            }
            let s = TcpStream::connect_timeout(a, TIMEOUT)?;
            s.set_read_timeout(Some(TIMEOUT))?;
            Ok(Box::new(s))
        }
    }
}

/// Zeilenweises Lesen mit Längengrenze.
pub fn read_line<R: BufRead>(r: &mut R) -> AppResult<Vec<u8>> {
    let mut line = Vec::new();
    let n = r.by_ref().take(MAX_LINE as u64).read_until(b'\n', &mut line).map_err(|e| AppError::Internal(format!("Verbindung unterbrochen: {e}")))?;
    if n == 0 {
        return Err(AppError::Internal("Verbindung vom Server geschlossen".into()));
    }
    if !line.ends_with(b"\n") {
        return Err(AppError::Internal("Serverantwort zu lang".into()));
    }
    Ok(line)
}

pub fn read_exact<R: BufRead>(r: &mut R, n: usize) -> AppResult<Vec<u8>> {
    let mut buf = vec![0u8; n];
    r.read_exact(&mut buf).map_err(|e| AppError::Internal(format!("Verbindung unterbrochen: {e}")))?;
    Ok(buf)
}

pub fn write_all(r: &mut BufReader<Box<dyn Stream>>, data: &[u8]) -> AppResult<()> {
    let w = r.get_mut();
    w.write_all(data).and_then(|_| w.flush()).map_err(|e| AppError::Internal(format!("Senden fehlgeschlagen: {e}")))
}
