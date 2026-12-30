//! Just enough HTTP/1.1 for the brain and its sign-in. It is written here
//! because Stop has to cut the connection while a read is waiting, which needs
//! the socket. No redirects are followed and no connection is used twice.
use rustls::pki_types::ServerName;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// An address. Plain http is accepted for this computer only.
#[derive(Clone, Debug)]
pub struct Url {
    tls: bool,
    host: String,
    port: u16,
    path: String,
}

impl Url {
    pub fn parse(text: &str) -> Option<Self> {
        let (tls, rest) = match text.strip_prefix("https://") {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix("http://")?),
        };
        let (authority, path) = match rest.find('/') {
            Some(at) => rest.split_at(at),
            None => (rest, "/"),
        };
        if text.chars().any(|c| c.is_ascii_control() || c == ' ') || authority.contains('@') {
            return None;
        }
        let default = if tls { 443 } else { 80 };
        let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
            let (host, port) = rest.split_once(']')?;
            let port = match port.strip_prefix(':') {
                Some(port) => port.parse().ok()?,
                None if port.is_empty() => default,
                None => return None,
            };
            (host, port)
        } else {
            match authority.split_once(':') {
                Some((host, port)) => (host, port.parse().ok()?),
                None => (authority, default),
            }
        };
        let url = Self {
            tls,
            host: host.to_owned(),
            port,
            path: path.to_owned(),
        };
        (!url.host.is_empty() && (tls || url.loopback())).then_some(url)
    }

    /// `https://host/path`, from parts that were checked before. Nothing is
    /// read out of them again.
    pub fn of(host: &str, path: &str) -> Self {
        Self {
            tls: true,
            host: host.to_owned(),
            port: 443,
            path: path.to_owned(),
        }
    }

    /// Exactly 127.0.0.1 or ::1. A name such as localhost can point elsewhere.
    pub fn loopback(&self) -> bool {
        self.host
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip == Ipv4Addr::LOCALHOST || ip == Ipv6Addr::LOCALHOST)
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    /// The numbers its name stands for now.
    pub fn look_up(&self) -> io::Result<Vec<IpAddr>> {
        let found = (self.host.as_str(), self.port).to_socket_addrs()?;
        Ok(found.map(|address| address.ip()).collect())
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    fn authority(&self) -> String {
        if self.tls && self.port == 443 && !self.host.contains(':') {
            self.host.clone()
        } else if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

/// Ends an exchange from another thread.
#[derive(Default)]
pub struct Cut {
    cut: AtomicBool,
    socket: Mutex<Option<TcpStream>>,
}

impl Cut {
    pub fn cut(&self) {
        let socket = self.socket.lock().unwrap();
        self.cut.store(true, Ordering::SeqCst);
        if let Some(socket) = socket.as_ref() {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }

    pub fn is_cut(&self) -> bool {
        self.cut.load(Ordering::SeqCst)
    }

    fn hold(&self, stream: &TcpStream) -> io::Result<()> {
        let mut socket = self.socket.lock().unwrap();
        if self.cut.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        *socket = Some(stream.try_clone()?);
        Ok(())
    }
}

/// A wait for an answer that ends after some time without anything of it. What
/// counts as something of it is for whoever reads it to say, so a server that
/// only says it is there does not make the wait longer.
pub struct Silence {
    /// Since when nothing was heard, and how long that is waited for.
    wait: Mutex<(Instant, Duration)>,
    /// How long it is waited for once the answer has begun.
    begun: Duration,
    over: AtomicBool,
}

impl Silence {
    pub fn new(first: Duration, begun: Duration) -> Arc<Self> {
        Arc::new(Self {
            wait: Mutex::new((Instant::now(), first)),
            begun,
            over: AtomicBool::new(false),
        })
    }

    /// Something of the answer came. Whoever makes it is at work from then on.
    pub fn heard(&self) {
        *self.wait.lock().unwrap() = (Instant::now(), self.begun);
    }

    /// Whether the wait ended because of it.
    pub fn over(&self) -> bool {
        self.over.load(Ordering::SeqCst)
    }

    /// Whether it ended so before the answer began, sooner than it does after.
    pub fn early(&self) -> bool {
        self.over() && self.wait.lock().unwrap().1 < self.begun
    }
}

/// The socket of a request that is waited for by its [`Silence`].
struct Watched {
    socket: TcpStream,
    silence: Arc<Silence>,
}

impl Read for Watched {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let silence = &self.silence;
        let (since, most) = *silence.wait.lock().unwrap();
        let left = most.saturating_sub(since.elapsed());
        let read = if left.is_zero() {
            Err(io::ErrorKind::TimedOut.into())
        } else {
            // A Mac refuses this once the other side has reset the connection.
            // What came before that is still there to be read.
            let _ = self.socket.set_read_timeout(Some(left));
            self.socket.read(out)
        };
        if let Err(error) = &read
            && matches!(
                error.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            )
        {
            silence.over.store(true, Ordering::SeqCst);
        }
        read
    }
}

impl Write for Watched {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.socket.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}

pub struct Request<'a> {
    pub url: &'a Url,
    /// With a body it is a POST, without one a GET.
    pub body: Option<(&'a str, &'a [u8])>,
    pub bearer: Option<&'a str>,
    /// The longest silence that is waited for.
    pub patience: Duration,
}

pub struct Response {
    pub status: u16,
    /// Seconds, when the server names them.
    pub retry_after: Option<u64>,
    /// When a cap ends, in milliseconds since 1970, when the server says.
    pub reset: Option<u64>,
    /// The `Content-Type`, as it came. Empty when there was none.
    pub content_type: String,
    pub location: Option<String>,
    /// The body is compressed, which was asked not to be done.
    pub encoded: bool,
    /// All of them, their names in small letters.
    pub headers: Vec<(String, String)>,
    pub body: Box<dyn BufRead + Send>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(of, _)| of == name);
        found.map(|(_, value)| value.as_str())
    }

    /// The whole body as JSON, or null when it is not that.
    pub fn json(self) -> io::Result<serde_json::Value> {
        let mut bytes = Vec::new();
        self.body.take(1 << 20).read_to_end(&mut bytes)?;
        Ok(serde_json::from_slice(&bytes).unwrap_or_default())
    }
}

trait Duplex: Read + Write + Send {}
impl<T: Read + Write + Send> Duplex for T {}

fn tls_config() -> io::Result<Arc<rustls::ClientConfig>> {
    static CONFIG: OnceLock<Option<Arc<rustls::ClientConfig>>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let mut roots = rustls::RootCertStore::empty();
            roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
            // rustls marks ring as deprecated for lacking post-quantum key
            // exchange. Its other provider carries a licence this project does
            // not take.
            #[allow(deprecated)]
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let config = rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .ok()?
                .with_root_certificates(roots)
                .with_no_client_auth();
            Some(Arc::new(config))
        })
        .clone()
        .ok_or_else(|| io::Error::other("no TLS"))
}

/// Connects to `number` alone when it is given. Otherwise the name is looked up.
fn connect(url: &Url, number: Option<IpAddr>) -> io::Result<TcpStream> {
    let addresses: Vec<SocketAddr> = match number {
        Some(number) => vec![SocketAddr::new(number, url.port)],
        None => (url.host.as_str(), url.port).to_socket_addrs()?.collect(),
    };
    let mut failed = io::Error::from(io::ErrorKind::NotFound);
    for address in addresses {
        match TcpStream::connect_timeout(&address, Duration::from_secs(10)) {
            Ok(stream) => return Ok(stream),
            Err(error) => failed = error,
        }
    }
    Err(failed)
}

/// An exchange that failed after the request had gone out.
#[derive(Debug)]
struct Unanswered;

impl std::fmt::Display for Unanswered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("no answer came")
    }
}

impl std::error::Error for Unanswered {}

/// Whether the other side was reached before the exchange failed, so that the
/// request may have been counted there.
pub fn reached(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|inner| inner.is::<Unanswered>())
}

pub fn send(request: Request, cut: &Cut) -> io::Result<Response> {
    send_at(request, None, None, cut)
}

/// [`send`] with the answer waited for by `silence` instead of the patience of
/// the request.
pub fn send_watched(request: Request, silence: &Arc<Silence>, cut: &Cut) -> io::Result<Response> {
    exchange(request, None, &[], Some(silence), cut)
}

/// [`send`] to a number that was looked up and checked before, the name of the
/// URL still being the one TLS asks for, and saying what kinds are accepted.
pub fn send_at(
    request: Request,
    number: Option<IpAddr>,
    accept: Option<&str>,
    cut: &Cut,
) -> io::Result<Response> {
    let accept = accept.map(|kinds| ("Accept", kinds));
    exchange(request, number, accept.as_slice(), None, cut)
}

/// [`send_at`] with these headers.
pub fn send_with(
    request: Request,
    number: Option<IpAddr>,
    headers: &[(&str, &str)],
    cut: &Cut,
) -> io::Result<Response> {
    exchange(request, number, headers, None, cut)
}

fn exchange(
    request: Request,
    number: Option<IpAddr>,
    headers: &[(&str, &str)],
    silence: Option<&Arc<Silence>>,
    cut: &Cut,
) -> io::Result<Response> {
    let url = request.url;
    let socket = connect(url, number)?;
    cut.hold(&socket)?;
    socket.set_read_timeout(Some(request.patience))?;
    socket.set_write_timeout(Some(Duration::from_secs(60)))?;
    let socket: Box<dyn Duplex> = match silence {
        Some(silence) => {
            silence.wait.lock().unwrap().0 = Instant::now();
            Box::new(Watched {
                socket,
                silence: silence.clone(),
            })
        }
        None => Box::new(socket),
    };
    let mut stream: Box<dyn Duplex> = if url.tls {
        let name = ServerName::try_from(url.host.clone()).map_err(io::Error::other)?;
        let session =
            rustls::ClientConnection::new(tls_config()?, name).map_err(io::Error::other)?;
        Box::new(rustls::StreamOwned::new(session, socket))
    } else {
        socket
    };
    let method = if request.body.is_some() {
        "POST"
    } else {
        "GET"
    };
    let mut head = format!(
        "{method} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: Sandy/{}\r\nConnection: close\r\nAccept-Encoding: identity\r\n",
        url.path,
        url.authority(),
        env!("CARGO_PKG_VERSION"),
    );
    for (name, value) in headers {
        if value.chars().any(|c| c.is_ascii_control()) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(token) = request.bearer {
        if token.chars().any(|c| c.is_ascii_control()) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        head.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    if let Some((kind, body)) = request.body {
        head.push_str(&format!(
            "Content-Type: {kind}\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    if let Some((_, body)) = request.body {
        stream.write_all(body)?;
    }
    stream.flush()?;
    response(BufReader::new(stream)).map_err(|_| io::Error::other(Unanswered))
}

/// Reads the head of the answer and gives its body to read.
fn response(mut reader: BufReader<Box<dyn Duplex>>) -> io::Result<Response> {
    let status = line(&mut reader, HEAD_LINE)?
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or(io::ErrorKind::InvalidData)?;
    let (mut length, mut chunked) = (None, false);
    let (mut retry_after, mut reset) = (None, None);
    let (mut content_type, mut location, mut encoded) = (String::new(), None, false);
    let mut headers = Vec::new();
    for _ in 0..200 {
        let header = line(&mut reader, HEAD_LINE)?;
        if header.is_empty() {
            let body: Box<dyn BufRead + Send> = if chunked {
                Box::new(BufReader::new(Chunked {
                    inner: reader,
                    left: 0,
                    done: false,
                }))
            } else if let Some(length) = length {
                Box::new(reader.take(length))
            } else {
                Box::new(reader)
            };
            return Ok(Response {
                status,
                retry_after,
                reset,
                content_type,
                location,
                encoded,
                headers,
                body,
            });
        }
        if let Some((name, value)) = header.split_once(':') {
            let value = value.trim();
            let name = name.to_ascii_lowercase();
            match name.as_str() {
                "content-length" => length = value.parse::<u64>().ok(),
                "transfer-encoding" => chunked = value.eq_ignore_ascii_case("chunked"),
                "retry-after" => retry_after = value.parse().ok(),
                "x-ratelimit-reset" => reset = value.parse().ok(),
                "content-type" => content_type = value.to_owned(),
                "location" => location = Some(value.to_owned()),
                "content-encoding" => encoded = !value.eq_ignore_ascii_case("identity"),
                _ => {}
            }
            headers.push((name, value.to_owned()));
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}

/// The longest line of a header or of a chunk's size.
pub const HEAD_LINE: u64 = 64 * 1024;

/// One line without its end, at most `most` bytes long. The end of the stream
/// inside it is an error.
pub fn line(reader: &mut impl BufRead, most: u64) -> io::Result<String> {
    let mut text = String::new();
    reader.take(most).read_line(&mut text)?;
    if text.pop() != Some('\n') {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    if text.ends_with('\r') {
        text.pop();
    }
    Ok(text)
}

struct Chunked<R> {
    inner: R,
    left: u64,
    done: bool,
}

impl<R: BufRead> Read for Chunked<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.done || out.is_empty() {
            return Ok(0);
        }
        if self.left == 0 {
            let size = line(&mut self.inner, HEAD_LINE)?;
            let size = size.split(';').next().unwrap_or_default().trim();
            self.left = u64::from_str_radix(size, 16).map_err(|_| io::ErrorKind::InvalidData)?;
            if self.left == 0 {
                self.done = true;
                return Ok(0);
            }
        }
        let most = out
            .len()
            .min(usize::try_from(self.left).unwrap_or(usize::MAX));
        let read = self.inner.read(&mut out[..most])?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.left -= read as u64;
        if self.left == 0 && !line(&mut self.inner, HEAD_LINE)?.is_empty() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    // Fault: the network is gone, or the server takes the request and answers
    // nothing. Only the second can have used up one of the day's requests.
    #[test]
    fn a_request_that_went_out_is_told_from_one_that_did_not() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let there = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            while !line(&mut reader, HEAD_LINE).unwrap().is_empty() {}
        });
        let failed = |url: &str| {
            let url = Url::parse(url).unwrap();
            let request = Request {
                url: &url,
                body: None,
                bearer: None,
                patience: Duration::from_secs(5),
            };
            reached(&send(request, &Cut::default()).err().expect("no answer"))
        };
        assert!(failed(&there));
        assert!(!failed("http://127.0.0.1:1"));
    }

    // Fault: the other side sends its whole answer and resets the connection,
    // because it left a part of the request unread. What arrived still counts.
    // Linux throws it away with the connection.
    #[cfg(target_os = "macos")]
    #[test]
    fn an_answer_that_arrived_before_a_reset_is_read() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let there = format!("http://{}", listener.local_addr().unwrap());
        let whole = "a".repeat(60_000);
        let sent = whole.clone();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.read_exact(&mut [0; 20]).unwrap();
            write!(stream, "HTTP/1.1 200 OK\r\n\r\n{sent}").unwrap();
        });
        let url = Url::parse(&there).unwrap();
        let request = Request {
            url: &url,
            body: Some(("text/plain", b"not read")),
            bearer: None,
            patience: Duration::from_secs(5),
        };
        let silence = Silence::new(Duration::from_secs(5), Duration::from_secs(5));
        let mut answer = send_watched(request, &silence, &Cut::default()).unwrap();
        server.join().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let mut read = String::new();
        // How the connection ended is told after what came.
        let _ = answer.body.read_to_string(&mut read);
        assert_eq!(read.len(), whole.len());
    }

    // Misuse: a name gives another number after it was checked. What was checked
    // is dialled, and TLS still asks for the site by its name.
    #[test]
    fn a_given_number_is_dialled_and_the_name_goes_to_tls() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hello = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut bytes = [0; 4096];
            let read = stream.read(&mut bytes).unwrap();
            bytes[..read].to_vec()
        });
        // A name that no lookup gives, so only the number can lead anywhere.
        let url = Url {
            port,
            ..Url::of("nowhere.invalid", "/")
        };
        let request = Request {
            url: &url,
            body: None,
            bearer: None,
            patience: Duration::from_secs(5),
        };
        let number = Some(Ipv4Addr::LOCALHOST.into());
        assert!(send_at(request, number, None, &Cut::default()).is_err());
        // Ends the wait when the number was not dialled.
        let _ = TcpStream::connect(("127.0.0.1", port));
        let hello = hello.join().unwrap();
        assert!(hello.windows(15).any(|at| at == b"nowhere.invalid"));
    }
}
