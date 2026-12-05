//! Relay LSP between IntelliJ and haskell-language-server, setting the
//! right `languageId` on `textDocument/didOpen` (IntelliJ sends none HLS knows).

use std::env;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{Command, ExitCode, Stdio};
use std::thread;

const LANGUAGE_IDS: &[(&str, &str)] = &[(".hs", "haskell"), (".lhs", "haskell"), (".cabal", "cabal")];

/// Read one LSP message body; `None` at end of input.
fn read_message(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut length = None;
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let header = line.trim();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse::<usize>().ok();
            }
        }
    }
    let length = length.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing Content-Length"))?;
    let mut body = vec![0; length];
    input.read_exact(&mut body)?;
    Ok(Some(body))
}

fn write_message(output: &mut impl Write, body: &[u8]) -> io::Result<()> {
    write!(output, "Content-Length: {}\r\n\r\n", body.len())?;
    output.write_all(body)?;
    output.flush()
}

/// Set the languageId of a didOpen message; leave anything else untouched.
fn fix_language_id(body: Vec<u8>) -> Vec<u8> {
    let Ok(mut msg) = serde_json::from_slice::<serde_json::Value>(&body) else {
        return body;
    };
    if msg["method"] != "textDocument/didOpen" {
        return body;
    }
    let doc = &mut msg["params"]["textDocument"];
    let Some(uri) = doc["uri"].as_str() else {
        return body;
    };
    match LANGUAGE_IDS.iter().find(|(ext, _)| uri.ends_with(ext)) {
        Some((_, id)) => {
            doc["languageId"] = (*id).into();
            serde_json::to_vec(&msg).unwrap_or(body)
        }
        None => body,
    }
}

fn main() -> ExitCode {
    let mut hls = match Command::new("haskell-language-server-wrapper")
        .args(env::args_os().skip(1))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            eprintln!("hls-ij-proxy: cannot start haskell-language-server-wrapper: {e}");
            return ExitCode::FAILURE;
        }
    };

    // Server -> editor: pass through unchanged.
    let mut server_out = hls.stdout.take().expect("piped stdout");
    // Flush after every read: stdout is line-buffered and LSP bodies don't end in a newline.
    let relay_out = thread::spawn(move || -> io::Result<()> {
        let mut stdout = io::stdout().lock();
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = server_out.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            stdout.write_all(&buf[..n])?;
            stdout.flush()?;
        }
    });

    // Editor -> server: fix didOpen messages.
    let mut server_in = hls.stdin.take().expect("piped stdin");
    let mut editor_in = BufReader::new(io::stdin().lock());
    while let Ok(Some(body)) = read_message(&mut editor_in) {
        if write_message(&mut server_in, &fix_language_id(body)).is_err() {
            break;
        }
    }
    drop(server_in);

    let status = hls.wait();
    let _ = relay_out.join();
    match status {
        Ok(s) if s.success() => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_haskell_id_on_did_open() {
        let body = br#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///a/Lib.hs","languageId":"plaintext","version":1,"text":""}}}"#;
        let out: serde_json::Value = serde_json::from_slice(&fix_language_id(body.to_vec())).unwrap();
        assert_eq!(out["params"]["textDocument"]["languageId"], "haskell");
    }

    #[test]
    fn leaves_other_messages_alone() {
        let body = br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#.to_vec();
        assert_eq!(fix_language_id(body.clone()), body);
    }

    #[test]
    fn reads_framed_message() {
        let mut input = io::Cursor::new(b"Content-Length: 2\r\n\r\n{}".to_vec());
        assert_eq!(read_message(&mut input).unwrap(), Some(b"{}".to_vec()));
        assert_eq!(read_message(&mut input).unwrap(), None);
    }
}
