// SPDX-License-Identifier: AGPL-3.0-or-later
//! A connection to a world's server, as a client makes it: the console
//! client, the bot and the tests use it.
//!
//! ```no_run
//! # use olive_drab_server::client::{Client, Join};
//! let mut client = Client::connect("ws://127.0.0.1:7820", "my-client 0.1")?;
//! let seated = client.join(Join::Invite("QF7M-2KXD-9TWB".into()), Some("Alex"), 0)?;
//! println!("{} on the {} side", seated.seat.name, seated.seat.side);
//! # Ok::<(), olive_drab_server::Error>(())
//! ```

use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use olive_drab_sim::field::scenario::OrderText;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};

use crate::protocol::{PROTOCOL, SeatInfo, Snapshot, ToClient, ToServer};
use crate::{Error, Result};

/// How long the client waits for the server's answer to `hello` and
/// `join`.
const ANSWER: Duration = Duration::from_secs(10);

/// The largest message a client takes: a snapshot with a long log is the
/// largest, at a few megabytes for a week.
const MAX_MESSAGE: usize = 64 << 20;

/// How a client takes its seat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Join {
    /// With an invite code, the first time.
    Invite(String),
    /// With the token the server gave for an invite code.
    Token(String),
}

/// A seat taken.
#[derive(Clone, Debug)]
pub struct Seated {
    pub seat: SeatInfo,
    /// The token to take the seat again with, when an invite code took
    /// it.
    pub token: Option<String>,
    pub snapshot: Snapshot,
    /// What the server takes beyond what the protocol's version began with
    /// ([`crate::protocol::TAKES`]).
    pub takes: Vec<String>,
}

/// A connection to a server.
pub struct Client {
    ws: WebSocket<TcpStream>,
    /// The world's name, from the server's welcome.
    pub world: String,
    /// What the server calls itself, such as `olive-drab 0.1.0`.
    pub server: String,
    takes: Vec<String>,
}

impl Client {
    /// Connects to a server, at an address such as `ws://100.64.0.7:7820`
    /// or `100.64.0.7:7820`, and says hello. `client` is what the client
    /// calls itself, such as `my-client 0.1`.
    pub fn connect(address: &str, client: &str) -> Result<Client> {
        let (host, port) = host_and_port(address)?;
        let addrs: Vec<_> = (host.as_str(), port)
            .to_socket_addrs()
            .map_err(|e| Error::new(format!("could not find {host}: {e}")))?
            .collect();
        let stream = TcpStream::connect(&addrs[..])
            .map_err(|e| Error::new(format!("could not connect to {address}: {e}")))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(ANSWER))?;
        let url = if host.contains(':') {
            format!("ws://[{host}]:{port}/")
        } else {
            format!("ws://{host}:{port}/")
        };
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_MESSAGE))
            .max_frame_size(Some(MAX_MESSAGE));
        let (ws, _) = tungstenite::client::client_with_config(url.as_str(), stream, Some(config))
            .map_err(|e| {
            Error::new(format!("{address} did not answer as a world's server: {e}"))
        })?;
        let mut connection = Client {
            ws,
            world: String::new(),
            server: String::new(),
            takes: Vec::new(),
        };
        connection.send(&ToServer::Hello {
            protocol: PROTOCOL,
            client: client.to_string(),
        })?;
        match connection.answer()? {
            ToClient::Welcome {
                world,
                server,
                takes,
                ..
            } => {
                connection.world = world;
                connection.server = server;
                connection.takes = takes;
                Ok(connection)
            }
            ToClient::Refused { reason } => Err(Error::new(format!("refused: {reason}"))),
            other => Err(unexpected(&other)),
        }
    }

    /// Takes a seat. `player` is the player's name, for the host's list
    /// of seats; `log_after` the number of the last log entry the client
    /// has already, 0 for the whole log.
    pub fn join(&mut self, how: Join, player: Option<&str>, log_after: u64) -> Result<Seated> {
        let (invite, token) = match how {
            Join::Invite(code) => (Some(code), None),
            Join::Token(token) => (None, Some(token)),
        };
        self.send(&ToServer::Join {
            invite,
            token,
            player: player.map(str::to_string),
            log_after,
        })?;
        let (seat, token) = match self.answer()? {
            ToClient::Seated { seat, token } => (seat, token),
            ToClient::Refused { reason } => return Err(Error::new(format!("refused: {reason}"))),
            other => return Err(unexpected(&other)),
        };
        match self.answer()? {
            ToClient::Snapshot(snapshot) => Ok(Seated {
                seat,
                token,
                snapshot: *snapshot,
                takes: self.takes.clone(),
            }),
            other => Err(unexpected(&other)),
        }
    }

    /// Sends an order for one of the seat's units. The answer, under the
    /// same `reference`, comes later among the messages.
    pub fn order(&mut self, reference: u64, order: OrderText) -> Result<()> {
        self.send(&ToServer::Order { reference, order })
    }

    /// Asks what an order would do, without giving it. The answer, under
    /// the same `reference`, comes later among the messages. Only for a
    /// server that takes `preview` ([`Seated::takes`]).
    pub fn preview(&mut self, reference: u64, order: OrderText) -> Result<()> {
        self.send(&ToServer::Preview { reference, order })
    }

    /// The next message from the server, waiting at most `wait`: the
    /// message, and its text as it came. `None` if none came in time.
    pub fn next(&mut self, wait: Duration) -> Result<Option<(ToClient, String)>> {
        self.ws
            .get_ref()
            .set_read_timeout(Some(wait.max(Duration::from_millis(1))))?;
        loop {
            match self.ws.read() {
                Ok(Message::Text(text)) => {
                    let message = serde_json::from_str(text.as_str()).map_err(|e| {
                        Error::new(format!("could not read the server's message: {e}"))
                    })?;
                    return Ok(Some((message, text.as_str().to_string())));
                }
                Ok(Message::Close(_)) => {
                    return Err(Error::new("the server closed the connection"));
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if waited(&e) => return Ok(None),
                Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
                    return Err(Error::new("the server closed the connection"));
                }
                Err(e) => return Err(Error::new(format!("the connection failed: {e}"))),
            }
        }
    }

    /// Closes the connection.
    pub fn close(mut self) {
        let _ = self.ws.close(None);
        let deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < deadline {
            match self.ws.read() {
                Ok(_) => {}
                Err(_) => break,
            }
        }
    }

    fn send(&mut self, message: &ToServer) -> Result<()> {
        let text = serde_json::to_string(message).expect("a message always writes");
        self.ws
            .send(Message::text(text))
            .map_err(|e| Error::new(format!("could not send to the server: {e}")))
    }

    /// The server's answer to `hello` or `join`.
    fn answer(&mut self) -> Result<ToClient> {
        match self.next(ANSWER)? {
            Some((message, _)) => Ok(message),
            None => Err(Error::new("the server did not answer in time")),
        }
    }
}

/// Whether a read error only means that nothing came in time.
pub(crate) fn waited(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

fn unexpected(message: &ToClient) -> Error {
    let text = serde_json::to_string(message).expect("a message always writes");
    let shown: String = text.chars().take(200).collect();
    Error::new(format!("the server sent something out of turn: {shown}"))
}

/// The host and port of an address such as `ws://host:7820/`,
/// `host:7820`, or `[::1]:7820`. Without a port, the default one.
fn host_and_port(address: &str) -> Result<(String, u16)> {
    let bad = || {
        Error::new(format!(
            "\"{address}\" is not a server's address, such as ws://100.64.0.7:7820"
        ))
    };
    let rest = address.trim();
    if rest.starts_with("wss://") {
        return Err(Error::new(
            "wss:// is not served yet: use ws:// over a private network",
        ));
    }
    let rest = rest.strip_prefix("ws://").unwrap_or(rest);
    let rest = rest.trim_end_matches('/');
    if rest.is_empty() || rest.contains('/') {
        return Err(bad());
    }
    let (host, port) = if let Some(inner) = rest.strip_prefix('[') {
        let (host, after) = inner.split_once(']').ok_or_else(bad)?;
        match after.strip_prefix(':') {
            Some(port) => (host, Some(port)),
            None if after.is_empty() => (host, None),
            None => return Err(bad()),
        }
    } else {
        match rest.rsplit_once(':') {
            Some((host, port)) if !host.contains(':') => (host, Some(port)),
            Some(_) => return Err(bad()),
            None => (rest, None),
        }
    };
    if host.is_empty() {
        return Err(bad());
    }
    let port = match port {
        Some(p) => p.parse().map_err(|_| bad())?,
        None => crate::serve::DEFAULT_PORT,
    };
    Ok((host.to_string(), port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_read_with_or_without_their_scheme() {
        let read = |a: &str| host_and_port(a).map_err(|e| e.to_string());
        assert_eq!(
            read("ws://100.64.0.7:7820"),
            Ok(("100.64.0.7".into(), 7820))
        );
        assert_eq!(read("100.64.0.7:9000/"), Ok(("100.64.0.7".into(), 9000)));
        assert_eq!(
            read("my-pc.tail1234.ts.net"),
            Ok(("my-pc.tail1234.ts.net".into(), 7820))
        );
        assert_eq!(read("ws://[::1]:7821"), Ok(("::1".into(), 7821)));
        assert_eq!(read("[fd7a::1]"), Ok(("fd7a::1".into(), 7820)));
        assert!(read("ws://host:port").is_err());
        assert!(read("ws://host/world").is_err());
        assert!(read("wss://host:7820").is_err());
        assert!(read("").is_err());
    }
}
