// SPDX-License-Identifier: GPL-2.0-or-later

//! Takes games from a browser in the same network.
//!
//! The address holds a code, so that only somebody who sees the phone can send something.
//! The server runs only while the app shows that address.

use std::{
    error::Error,
    fs::{self, File},
    hash::{BuildHasher, RandomState},
    io::{self, BufRead, BufReader, Read, Write},
    net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use serde::Serialize;

use crate::{library, unpack};
use nscript_host::{translate, translate_with};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

/// The port that is tried first, so that the address is easy to type.
const PORT: u16 = 8080;
/// Without letters and digits that look alike.
const CODE_LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
const CODE_LEN: usize = 6;
/// So many wrong codes are no mistake any more.
const MAX_WRONG: u32 = 100;
const MAX_CONNECTIONS: usize = 16;
const PATIENCE: Duration = Duration::from_secs(60);
/// The longest first line or header.
const MAX_LINE: u64 = 16 * 1024;
const MAX_HEADERS: usize = 100;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    /// What to type into the browser. `None` without a network.
    pub address: Option<String>,
    /// Whether a browser has opened the page.
    pub is_connected: bool,
    pub is_receiving: bool,
    pub done: u64,
    pub total: u64,
    /// The file that is coming.
    pub file: String,
    /// The games that have come since the start.
    pub games: Vec<String>,
    pub error: Option<String>,
}

struct Shared {
    code: String,
    games: PathBuf,
    state: Mutex<Kept>,
}

#[derive(Default)]
struct Kept {
    state: State,
    /// The folder that is being filled.
    incoming: Option<PathBuf>,
    /// The name for a game without a title.
    name: String,
    wrong_codes: u32,
    connections: usize,
    has_stopped: bool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Kept> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The server. It stops when this is dropped.
pub struct Receiver {
    shared: Arc<Shared>,
    port: u16,
}

impl Receiver {
    pub fn start(games: PathBuf) -> io::Result<Self> {
        let any = Ipv4Addr::UNSPECIFIED;
        let listener = TcpListener::bind((any, PORT)).or_else(|_| TcpListener::bind((any, 0)))?;
        let port = listener.local_addr()?.port();
        let shared = Arc::new(Shared {
            code: code(),
            games,
            state: Mutex::default(),
        });
        let for_thread = Arc::clone(&shared);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut kept = for_thread.lock();
                if kept.has_stopped {
                    break;
                }
                let Ok(stream) = stream else { continue };
                if kept.connections >= MAX_CONNECTIONS {
                    continue;
                }
                kept.connections += 1;
                drop(kept);
                let shared = Arc::clone(&for_thread);
                thread::spawn(move || {
                    // A broken connection is reported by the browser.
                    _ = answer(&shared, &stream);
                    _ = stream.shutdown(Shutdown::Both);
                    shared.lock().connections -= 1;
                });
            }
        });
        Ok(Self { shared, port })
    }

    pub fn state(&self) -> State {
        let mut state = self.shared.lock().state.clone();
        // The phone can join another network while the page is open.
        let code = &self.shared.code;
        state.address = own_address().map(|ip| format!("http://{ip}:{}/{code}", self.port));
        state
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        let mut kept = self.shared.lock();
        kept.has_stopped = true;
        if let Some(folder) = kept.incoming.take() {
            _ = fs::remove_dir_all(folder);
        }
        drop(kept);
        // Wakes the thread up, so that it sees that it is over.
        _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
    }
}

/// The address of the phone in its network.
fn own_address() -> Option<IpAddr> {
    // This sends nothing. It only asks the system which way it would go.
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

fn code() -> String {
    // The standard library makes its keys from the random numbers of the system.
    let mut number = RandomState::new().hash_one("code");
    let len = CODE_LETTERS.len() as u64;
    let letters = (0..CODE_LEN).map(|_| {
        let letter = CODE_LETTERS[(number % len) as usize];
        number /= len;
        char::from(letter)
    });
    letters.collect()
}

fn answer(shared: &Shared, stream: &TcpStream) -> Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let mut input = BufReader::with_capacity(1 << 16, stream);
    let first = line(&mut input)?;
    let mut parts = first.split(' ');
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut len = 0;
    for _ in 0..MAX_HEADERS {
        let header = line(&mut input)?;
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            len = value.trim().parse()?;
        }
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let place = path.strip_prefix('/').unwrap_or(path);
    let (code, action) = place.split_once('/').unwrap_or((place, ""));
    {
        let mut kept = shared.lock();
        if kept.has_stopped || kept.wrong_codes > MAX_WRONG {
            return reply(
                stream,
                "403 Forbidden",
                "text/plain",
                translate("Open the page in the app again."),
            );
        }
        if code != shared.code {
            // Browsers ask for this by themselves.
            if path != "/favicon.ico" {
                kept.wrong_codes += 1;
            }
            drop(kept);
            let text = translate("Please type the whole address that the app shows.");
            return reply(stream, "404 Not Found", "text/plain", text);
        }
        kept.state.is_connected = true;
    }
    if method == "GET" && action.is_empty() {
        let page = include_str!("receiver.html");
        return reply(stream, "200 OK", "text/html", page);
    }
    if method != "PUT" {
        return reply(stream, "405 Method Not Allowed", "text/plain", "");
    }
    match carry_out(shared, action, query, &mut input.take(len), len) {
        Ok(text) => reply(stream, "200 OK", "text/plain", &text),
        Err(e) => {
            let mut kept = shared.lock();
            kept.state.is_receiving = false;
            kept.state.error = Some(e.to_string());
            if let Some(folder) = kept.incoming.take() {
                _ = fs::remove_dir_all(folder);
            }
            drop(kept);
            reply(stream, "400 Bad Request", "text/plain", &e.to_string())
        }
    }
}

fn line(input: &mut impl BufRead) -> Result<String> {
    let mut line = Vec::new();
    input.take(MAX_LINE).read_until(b'\n', &mut line)?;
    if line.pop() != Some(b'\n') {
        return Err("line too long".into());
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    Ok(String::from_utf8(line)?)
}

fn reply(mut stream: &TcpStream, status: &str, kind: &str, text: &str) -> Result<()> {
    let len = text.len();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {len}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(text.as_bytes())?;
    Ok(())
}

fn carry_out(
    shared: &Shared,
    action: &str,
    query: &str,
    body: &mut dyn Read,
    len: u64,
) -> Result<String> {
    let value = |name: &str| {
        let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
        pairs
            .find(|(n, _)| *n == name)
            .map(|(_, value)| percent_decode(value))
    };
    match action {
        "begin" => {
            let folder = library::new_incoming(&shared.games)?;
            let mut kept = shared.lock();
            if let Some(old) = kept.incoming.replace(folder) {
                _ = fs::remove_dir_all(old);
            }
            kept.name.clear();
            kept.state.is_receiving = true;
            kept.state.error = None;
            kept.state.done = 0;
            kept.state.total = value("total").and_then(|v| v.parse().ok()).unwrap_or(0);
            Ok(String::new())
        }
        "file" | "archive" => {
            let name = value("path").ok_or_else(|| translate("The file has no name."))?;
            let folder = shared
                .lock()
                .incoming
                .clone()
                .ok_or_else(|| translate("Please start again."))?;
            {
                let mut kept = shared.lock();
                if kept.name.is_empty() {
                    let first = name.split('/').next().unwrap_or(&name);
                    let first = match action {
                        "archive" => first.rsplit_once('.').map_or(first, |(name, _)| name),
                        _ => first,
                    };
                    kept.name = first.to_owned();
                }
                kept.state.file.clone_from(&name);
            }
            let is_archive = action == "archive";
            let path = match is_archive {
                true => folder.join(".archive"),
                false => unpack::place(&folder, &name)
                    .ok_or_else(|| translate_with("Unsafe file name: {}", &name))?,
            };
            receive(shared, body, len, &path)?;
            if is_archive {
                let archive = File::open(&path)?;
                // Its data stays until the file is closed.
                _ = fs::remove_file(&path);
                shared.lock().state.done = 0;
                unpack::unpack(archive, &folder, &mut |done, total| {
                    let mut kept = shared.lock();
                    (kept.state.done, kept.state.total) = (done, total);
                    !kept.has_stopped
                })?;
            }
            Ok(String::new())
        }
        "end" => {
            let (folder, name) = {
                let mut kept = shared.lock();
                let folder = kept
                    .incoming
                    .take()
                    .ok_or_else(|| translate("Please start again."))?;
                (folder, kept.name.clone())
            };
            let result = library::adopt(&folder, &shared.games, &name);
            let id = result.inspect_err(|_| _ = fs::remove_dir_all(&folder))?;
            let mut kept = shared.lock();
            kept.state.is_receiving = false;
            kept.state.games.push(id.clone());
            Ok(id)
        }
        _ => Err("unknown action".into()),
    }
}

fn receive(shared: &Shared, body: &mut dyn Read, len: u64, path: &Path) -> Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = File::create(path)?;
    let mut buffer = vec![0; 1 << 16];
    let mut received = 0;
    loop {
        let count = body.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        file.write_all(&buffer[..count])?;
        received += count as u64;
        let mut kept = shared.lock();
        kept.state.done += count as u64;
        if kept.has_stopped {
            return Err(translate("The app was closed.").into());
        }
    }
    match received == len {
        true => Ok(()),
        false => Err(translate("The connection broke.").into()),
    }
}

fn percent_decode(text: &str) -> String {
    let mut out = Vec::new();
    let mut rest = text.as_bytes();
    while let [byte, after @ ..] = rest {
        rest = after;
        let code = after.get(..2).filter(|_| *byte == b'%');
        let code = code.and_then(|code| str::from_utf8(code).ok());
        match code.and_then(|code| u8::from_str_radix(code, 16).ok()) {
            Some(decoded) => {
                out.push(decoded);
                rest = &after[2..];
            }
            None => out.push(*byte),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::{SCRIPT, temporary};

    fn request(receiver: &Receiver, method: &str, path: &str, body: &[u8]) -> String {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, receiver.port)).unwrap();
        let head = format!(
            "{method} {path} HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn a_folder_comes() {
        let games = temporary("receiver");
        let receiver = Receiver::start(games.clone()).unwrap();
        let code = receiver.shared.code.clone();
        assert!(request(&receiver, "GET", "/", b"").starts_with("HTTP/1.1 404"));
        assert!(request(&receiver, "PUT", "/wrong/begin", b"").starts_with("HTTP/1.1 404"));
        assert!(!receiver.state().is_connected);
        assert!(request(&receiver, "GET", &format!("/{code}"), b"").contains("<title"));
        assert!(receiver.state().is_connected);

        let put =
            |path: &str, body: &[u8]| request(&receiver, "PUT", &format!("/{code}{path}"), body);
        assert!(put("/file?path=0.txt", b"x").starts_with("HTTP/1.1 400"));
        put("/begin?total=99", b"");
        let bad = put("/file?path=..%2F..%2Fx", b"x");
        assert!(bad.starts_with("HTTP/1.1 400"));
        put("/begin?total=99", b"");
        assert!(put("/file?path=My%20game/0.txt", SCRIPT.as_bytes()).starts_with("HTTP/1.1 200"));
        put("/file?path=My%20game/%E6%9C%88.txt", b"x");
        assert!(put("/end", b"").ends_with("A  test"));
        assert_eq!(receiver.state().games, ["A  test"]);
        assert!(games.join("A  test/月.txt").exists());
        put("/begin?total=1", b"");
        drop(receiver);
        assert_eq!(fs::read_dir(&games).unwrap().count(), 1);
        fs::remove_dir_all(games).unwrap();
    }

    #[test]
    fn percent() {
        assert_eq!(percent_decode("a%20b%E6%9C%88%2"), "a b月%2");
        assert_eq!(code().len(), CODE_LEN);
    }
}
