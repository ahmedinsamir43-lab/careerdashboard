//! Minimaler SMTP-Versand (Submission, Port 587): EHLO → STARTTLS (Pflicht) → EHLO → AUTH PLAIN →
//! MAIL/RCPT/DATA → QUIT. Wird nur für ausdrücklich freigegebene Entwürfe aufgerufen (`inbox::send_draft`).

use super::conn::{self, Endpoint, Stream};
use crate::error::{AppError, AppResult};
use base64::Engine;
use std::io::{BufRead, BufReader, Write};

/// Liest eine (ggf. mehrzeilige) Antwort und prüft den erwarteten Code.
fn reply<R: BufRead>(r: &mut R, expect: &[u16]) -> AppResult<String> {
    let mut text = String::new();
    loop {
        let line = String::from_utf8_lossy(&conn::read_line(r)?).trim_end().to_string();
        let code: u16 = line.get(..3).and_then(|c| c.parse().ok()).ok_or_else(|| AppError::Internal(format!("SMTP: unerwartete Antwort „{}“", line.chars().take(80).collect::<String>())))?;
        text.push_str(line.get(4..).unwrap_or(""));
        text.push('\n');
        if line.as_bytes().get(3) != Some(&b'-') {
            if !expect.contains(&code) {
                return Err(AppError::Internal(format!("SMTP {code}: {}", text.trim().chars().take(200).collect::<String>())));
            }
            return Ok(text);
        }
    }
}

fn send_line<W: Write>(w: &mut W, s: &str) -> AppResult<()> {
    w.write_all(format!("{s}\r\n").as_bytes()).and_then(|_| w.flush()).map_err(|e| AppError::Internal(format!("SMTP: {e}")))
}

/// Punkt-Maskierung (RFC 5321 4.5.2) und CRLF-Zeilenenden.
pub fn dot_stuff(data: &str) -> String {
    data.replace("\r\n", "\n").split('\n').map(|l| if l.starts_with('.') { format!(".{l}") } else { l.to_string() }).collect::<Vec<_>>().join("\r\n")
}

fn session(r: &mut BufReader<Box<dyn Stream>>, user: &str, pass: &str, from: &str, to: &str, message: &str) -> AppResult<()> {
    let auth = base64::engine::general_purpose::STANDARD.encode(format!("\0{user}\0{pass}"));
    send_line(r.get_mut(), &format!("AUTH PLAIN {auth}"))?;
    reply(r, &[235]).map_err(|e| AppError::Validation(format!("SMTP-Anmeldung fehlgeschlagen – Passwort bzw. „POP3/IMAP/SMTP“-Freigabe prüfen ({e})")))?;
    send_line(r.get_mut(), &format!("MAIL FROM:<{from}>"))?;
    reply(r, &[250])?;
    send_line(r.get_mut(), &format!("RCPT TO:<{to}>"))?;
    reply(r, &[250, 251])?;
    send_line(r.get_mut(), "DATA")?;
    reply(r, &[354])?;
    let body = dot_stuff(message);
    let w = r.get_mut();
    w.write_all(body.trim_end_matches("\r\n").as_bytes()).and_then(|_| w.write_all(b"\r\n.\r\n")).and_then(|_| w.flush()).map_err(|e| AppError::Internal(format!("SMTP: {e}")))?;
    reply(r, &[250])?;
    send_line(r.get_mut(), "QUIT")?;
    let _ = reply(r, &[221]);
    Ok(())
}

/// Versendet eine fertige RFC-5322-Nachricht. `from`/`to` sind vorab validiert (keine Steuerzeichen).
pub fn send(ep: &Endpoint, user: &str, pass: &str, from: &str, to: &str, message: &str) -> AppResult<()> {
    if [from, to].iter().any(|s| s.contains(['\r', '\n', '<', '>']) || !s.contains('@')) {
        return Err(AppError::Validation("Ungültige Adresse".into()));
    }
    match ep {
        Endpoint::StartTls { host, port } => {
            let sock = conn::tcp(host, *port)?;
            let mut w = sock.try_clone()?;
            let mut r = BufReader::new(sock.try_clone()?);
            reply(&mut r, &[220])?;
            send_line(&mut w, "EHLO localhost")?;
            let caps = reply(&mut r, &[250])?;
            if !caps.to_uppercase().contains("STARTTLS") {
                return Err(AppError::Internal("SMTP-Server bietet kein STARTTLS – Versand abgebrochen (keine unverschlüsselte Anmeldung)".into()));
            }
            send_line(&mut w, "STARTTLS")?;
            reply(&mut r, &[220])?;
            if !r.buffer().is_empty() {
                return Err(AppError::Internal("SMTP: unerwartete Daten vor TLS".into()));
            }
            drop(r);
            drop(w);
            let mut r = BufReader::new(conn::wrap_tls(host, sock)?);
            send_line(r.get_mut(), "EHLO localhost")?;
            reply(&mut r, &[250])?;
            session(&mut r, user, pass, from, to, message)
        }
        Endpoint::Plain(_) => {
            let mut r = BufReader::new(conn::open(ep)?);
            reply(&mut r, &[220])?;
            send_line(r.get_mut(), "EHLO localhost")?;
            reply(&mut r, &[250])?;
            session(&mut r, user, pass, from, to, message)
        }
        Endpoint::Tls { .. } => {
            let mut r = BufReader::new(conn::open(ep)?);
            reply(&mut r, &[220])?;
            send_line(r.get_mut(), "EHLO localhost")?;
            reply(&mut r, &[250])?;
            session(&mut r, user, pass, from, to, message)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dot_stuffing() {
        assert_eq!(dot_stuff("a\n.b\n..c\nd"), "a\r\n..b\r\n...c\r\nd");
    }
}
