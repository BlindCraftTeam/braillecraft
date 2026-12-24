//! An embosser on the network (plan line D11, BrailleCraft's own addition; re/spec/D11-network-embossers.md): the
//! job's bytes sent over a plain TCP connection, as a port would get them ("raw" printing, port 9100 unless the setup
//! says another). An embosser takes its data only as fast as it embosses, so a job can wait for minutes on paper;
//! nothing here waits without asking `keep` every POLL whether to go on, so a window can stay live and cancel.

use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};

use crate::emboss_out::Failure;

/// The port of raw network printing, a new setup's.
pub const DEFAULT_PORT: u16 = 9100;
/// How often a wait asks whether to go on.
const POLL: Duration = Duration::from_millis(50);
/// How long each of the embosser's addresses is given to answer.
const CONNECT: Duration = Duration::from_secs(10);
/// How long the embosser is given to close its end once it has the whole job.
const LINGER: Duration = Duration::from_secs(3);

/// The most handed over at once. Windows takes a write of any size while its buffer has room, and a job it has taken
/// whole can no longer be cancelled.
const PIECE: usize = 16 * 1024;

/// Asked while waiting; false gives the job up (Failure::Cancelled).
pub type Keep<'a> = &'a mut dyn FnMut() -> bool;

/// An open connection to a network embosser.
#[derive(Debug)]
pub struct Connection {
    stream: TcpStream,
    host: String,
    port: u16,
}

impl Connection {
    /// Connects to `host` (a name or an address; an IPv6 address with or without its brackets). The name is looked up
    /// and the connection made on a thread of their own, as either can take many seconds.
    pub fn open(host: &str, port: u16, keep: Keep) -> Result<Connection, Failure> {
        let host = host.trim().trim_start_matches('[').trim_end_matches(']').to_string();
        let failed = |why: String| Failure::Network { host: host.clone(), port, why };
        let (tx, rx) = channel();
        let name = host.clone();
        std::thread::spawn(move || {
            let connect = || {
                let mut last = std::io::Error::new(ErrorKind::NotFound, "the name has no address");
                for address in (name.as_str(), port).to_socket_addrs()? {
                    match TcpStream::connect_timeout(&address, CONNECT) {
                        Ok(s) => return Ok(s),
                        Err(e) => last = e,
                    }
                }
                Err(last)
            };
            let _ = tx.send(connect());
        });
        loop {
            match rx.recv_timeout(POLL) {
                Ok(Ok(stream)) => {
                    stream.set_nonblocking(true).map_err(|e| failed(e.to_string()))?;
                    return Ok(Connection { stream, host, port });
                }
                Ok(Err(e)) => return Err(failed(e.to_string())),
                Err(RecvTimeoutError::Timeout) if keep() => {}
                Err(RecvTimeoutError::Timeout) => return Err(Failure::Cancelled),
                Err(RecvTimeoutError::Disconnected) => return Err(failed("the connection could not be made".into())),
            }
        }
    }

    fn failed(&self, why: impl ToString) -> Failure {
        Failure::Network { host: self.host.clone(), port: self.port, why: why.to_string() }
    }

    /// Writes all of `bytes`, waiting while the embosser takes no more.
    pub fn write(&mut self, bytes: &[u8], keep: Keep) -> Result<(), Failure> {
        let mut at = 0;
        while at < bytes.len() {
            self.discard();
            match self.stream.write(&bytes[at..bytes.len().min(at + PIECE)]) {
                Ok(0) => return Err(self.failed("the embosser closed the connection")),
                Ok(n) => at += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if !keep() {
                        return Err(Failure::Cancelled);
                    }
                    std::thread::sleep(POLL);
                }
                Err(e) => return Err(self.failed(e)),
            }
        }
        Ok(())
    }

    /// Ends the job: says no more is coming, and gives the embosser LINGER to close its end. What the system still
    /// holds then goes on being sent after the connection is let go.
    pub fn finish(mut self, keep: Keep) -> Result<(), Failure> {
        self.stream.shutdown(Shutdown::Write).map_err(|e| self.failed(e))?;
        let until = Instant::now() + LINGER;
        while !self.discard() && Instant::now() < until && keep() {
            std::thread::sleep(POLL);
        }
        Ok(())
    }

    /// Reads and drops what the embosser has said (status bytes): a connection closed with something unread is cut
    /// off, and the end of the job with it. Answers whether the embosser has closed its end.
    fn discard(&mut self) -> bool {
        let mut buf = [0u8; 512];
        loop {
            match self.stream.read(&mut buf) {
                Ok(0) => return true,
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return e.kind() != ErrorKind::WouldBlock,
            }
        }
    }
}

/// The port number typed in a setup: 1 to 65535, or DEFAULT_PORT when the field is empty.
pub fn parse_port(text: &str) -> Option<u16> {
    match text.trim() {
        "" => Some(DEFAULT_PORT),
        t => t.parse().ok().filter(|p| *p > 0),
    }
}

/// What is wrong with the address and port typed in a setup that sends to the network, as the message OK shows; None
/// when they can be used.
pub fn setup_error(host: &str, port: &str) -> Option<&'static str> {
    if host.trim().is_empty() {
        Some("Please type the embosser's network address, such as 192.168.1.50.")
    } else if parse_port(port).is_none() {
        Some("The network port must be a number from 1 to 65535. Most embossers use 9100.")
    } else {
        None
    }
}

/// "tcp://host" or "tcp://host:port", the way the MCP server's emboss tool names a network embosser.
pub fn parse_url(text: &str) -> Option<(String, u16)> {
    let rest = text.trim().strip_prefix("tcp://")?.trim_end_matches('/');
    let (host, port) = match rest.rfind(':') {
        // An IPv6 address holds colons of its own, so its port comes after the closing bracket.
        Some(at) if !rest[at..].contains(']') && (rest.starts_with('[') || rest.matches(':').count() == 1) => (&rest[..at], parse_port(&rest[at + 1..])?),
        _ => (rest, DEFAULT_PORT),
    };
    (!host.is_empty()).then(|| (host.to_string(), port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emboss_out::{send, Output, Target};
    use std::net::TcpListener;

    /// An embosser on this computer: takes one connection, says `answer`, and gives all it was sent.
    fn embosser(answer: &'static [u8]) -> (u16, std::thread::JoinHandle<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let got = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.write_all(answer).unwrap();
            let mut all = Vec::new();
            s.read_to_end(&mut all).unwrap();
            all
        });
        (port, got)
    }

    #[test]
    fn a_job_arrives_whole_as_a_file_would_hold_it() {
        // Every byte value, and more than a connection takes at once.
        let job: Vec<u8> = (0..3_000_000u32).map(|n| (n % 256) as u8).collect();
        let (port, got) = embosser(b"");
        send(&Target::Network { host: "127.0.0.1".into(), port }, "t", &job).unwrap();
        assert!(got.join().unwrap() == job);
        // A page at a time, to an embosser that answers with status bytes.
        let (port, got) = embosser(b"\x06ready");
        let keep: Keep = &mut || true;
        let mut out = Output::open_with(&Target::Network { host: " localhost ".into(), port }, "t", keep).unwrap();
        for piece in [&b"\x1bD start"[..], b"page 1\r\n\x0c", b"page 2\r\n\x0c", b"end"] {
            out.write_with(piece, keep).unwrap();
        }
        out.finish_with(keep).unwrap();
        assert_eq!(got.join().unwrap(), b"\x1bD startpage 1\r\n\x0cpage 2\r\n\x0cend");
    }

    #[test]
    fn an_embosser_that_cannot_be_reached_is_said() {
        // A port that was free a moment ago, with nothing listening.
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let e = send(&Target::Network { host: "127.0.0.1".into(), port }, "t", b"a").unwrap_err();
        assert!(matches!(&e, Failure::Network { host, .. } if host == "127.0.0.1"), "{e:?}");
        assert!(e.message().contains(&format!("127.0.0.1, port {port}")), "{}", e.message());
    }

    #[test]
    fn a_job_waiting_on_the_embosser_can_be_cancelled() {
        // Connected, but nothing is ever read: the system's buffers fill and the write waits.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut asked = 0;
        let mut out = Output::open_with(&Target::Network { host: "127.0.0.1".into(), port }, "t", &mut || true).unwrap();
        let r = out.write_with(&vec![0u8; 64 << 20], &mut || {
            asked += 1;
            asked < 3
        });
        assert_eq!((r, asked), (Err(Failure::Cancelled), 3));
    }

    #[test]
    fn addresses_and_ports_are_read() {
        assert_eq!((parse_port(""), parse_port(" 9101 "), parse_port("0"), parse_port("70000"), parse_port("x")), (Some(9100), Some(9101), None, None, None));
        assert!(setup_error(" ", "9100").unwrap().contains("address") && setup_error("h", "99999").unwrap().contains("65535"));
        assert_eq!(setup_error("embosser.local", ""), None);
        let at = |t: &str| parse_url(t);
        assert_eq!(at("tcp://192.168.1.50"), Some(("192.168.1.50".into(), 9100)));
        assert_eq!(at("tcp://embosser.local:9101/"), Some(("embosser.local".into(), 9101)));
        assert_eq!(at("tcp://[fe80::1]:9101"), Some(("[fe80::1]".into(), 9101)));
        assert_eq!(at("tcp://[fe80::1]"), Some(("[fe80::1]".into(), 9100)));
        assert_eq!(at("tcp://fe80::1"), Some(("fe80::1".into(), 9100)));
        assert_eq!((at("com1"), at("tcp://"), at("tcp://h:x")), (None, None, None));
    }
}
