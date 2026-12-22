// SPDX-License-Identifier: AGPL-3.0-or-later
//! The world server: it runs one world for its players over the network.
//!
//! The server listens for WebSocket connections and speaks the protocol
//! in [`crate::protocol`]. It runs on threads:
//!
//! - The **world's thread** owns the world. It moves the world on with
//!   the real clock, takes orders, writes them into the journal, writes
//!   the checks, and keeps a feed ([`crate::view::Feed`]) for each
//!   seated connection. Only this thread touches the world, so orders
//!   are taken, and written down, one at a time in the order they came.
//! - The **listener** takes each new connection and starts its thread.
//! - Each **connection's thread** reads its client's messages, answers
//!   `hello` itself, hands `join`, orders and previews to the world's
//!   thread, and sends the client what the other threads hand it.
//! - The **planner's thread** works previews of orders out. Finding a
//!   route across the map takes a second or two, and the world can't wait
//!   that long. So the world's thread only takes from the world what a
//!   preview needs ([`World::draft`]), and the planner does the rest. It
//!   takes the connections in turn, and of each only the newest question.
//!
//! The newest connection to a seat wins: an older one is told so, and
//! closed. A message the server cannot read, or one out of turn, gets
//! `refused`, and the connection closes. The close frame repeats the
//! reason, under the close code 1008 (policy violation), or 1001 (going
//! away) when the server stops: a client may read the close before the
//! message that came just ahead of it.
//!
//! What a seat is told comes only from its side's view
//! ([`crate::view`]), and so do the answers to its orders: an order for a
//! unit the seat does not command is refused in the same words whether
//! the unit is the enemy's or does not exist, and an order may not name
//! itself, since whether a name is taken would say something of the
//! enemy's orders.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use olive_drab_sim::clock::{self, Time};
use olive_drab_sim::field::World;
use olive_drab_sim::field::journal::Line;
use olive_drab_sim::field::preview::Draft;
use olive_drab_sim::field::scenario::OrderText;
use olive_drab_sim::units::Side;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tungstenite::{Message, WebSocket};

use crate::client::waited;
use crate::folder::{self, Journal, next_check_after, real_now, world_time};
use crate::protocol::{PROTOCOL, Preview, SeatInfo, TAKES, ToClient, ToServer};
use crate::seats::{Seat, Seats};
use crate::view::{Begins, Feed, Pace};
use crate::{Error, Result};

/// The port a server listens on unless told otherwise.
pub const DEFAULT_PORT: u16 = 7820;
/// How often the world's thread moves the world on and tells the seats
/// what changed, when nothing else wakes it.
const TICK: Duration = Duration::from_millis(50);
/// How often a seat hears from the server at least: an update with the
/// clock, if nothing else.
const HEARTBEAT: Duration = Duration::from_secs(5);
/// How long a connection's thread waits for its client before it sends
/// what the world's thread handed it.
const POLL: Duration = Duration::from_millis(20);
/// How long a new connection has to say hello and join.
const HANDSHAKE: Duration = Duration::from_secs(10);
/// How long a send to a client may take before the connection is given
/// up.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// The largest message a client may send.
const MAX_CLIENT_MESSAGE: usize = 64 << 10;
/// How many orders a seat may give in a burst, and how many a second
/// after that.
const ORDERS_BURST: f64 = 20.0;
const ORDERS_PER_SECOND: f64 = 10.0;
/// The same for previews of orders.
const PREVIEWS_BURST: f64 = 10.0;
const PREVIEWS_PER_SECOND: f64 = 5.0;

/// What a server needs to run a world.
pub struct Setup {
    /// The world, caught up to now.
    pub world: World,
    /// When the scenario's start time came, or comes, in seconds since
    /// 1970. Without it, the world stands at its start until
    /// [`Server::begin`].
    pub began: Option<f64>,
    /// World seconds to each real second.
    pub speed: u32,
    pub seats: Seats,
    /// Where to save orders, checks and seats. Without it, nothing is
    /// saved, as in tests.
    pub save: Option<Save>,
}

/// A world's folder, to save into, and its journal, open.
pub struct Save {
    pub folder: PathBuf,
    pub journal: Journal,
}

/// A seat as the host sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct SeatState {
    pub name: String,
    pub side: Side,
    /// The units it commands; empty for all of its side's.
    pub units: Vec<String>,
    /// Who sits in it, or its invite code.
    pub state: String,
    /// Whether a client holds it now.
    pub connected: bool,
}

/// A running server.
pub struct Server {
    addr: SocketAddr,
    requests: Sender<Request>,
    notes: Receiver<String>,
    world: Option<JoinHandle<Result<Time>>>,
    stopping: Arc<AtomicBool>,
}

/// A request to the world's thread.
enum Request {
    Join {
        conn: u64,
        peer: String,
        invite: Option<String>,
        token: Option<String>,
        player: Option<String>,
        log_after: u64,
        to: Sender<Out>,
    },
    Order {
        conn: u64,
        reference: u64,
        order: OrderText,
    },
    Preview {
        conn: u64,
        reference: u64,
        order: OrderText,
    },
    Gone {
        conn: u64,
    },
    Seats {
        reply: Sender<Vec<SeatState>>,
    },
    Invite {
        side: Side,
        units: Vec<String>,
        name: Option<String>,
        reply: Sender<Result<(String, String)>>,
    },
    Reopen {
        name: String,
        reply: Sender<Result<String>>,
    },
    Begin {
        reply: Sender<Result<i64>>,
    },
    Stop,
}

/// A preview for the planner to work out.
struct Question {
    conn: u64,
    reference: u64,
    draft: Draft,
    to: Sender<Out>,
}

/// What the other threads hand a connection's thread.
enum Out {
    /// A message to send.
    Text(String),
    /// The connection has its seat.
    Seated,
    /// Send `refused` with this reason, and close.
    Close(String),
    /// The server stops: send `refused` with this reason, and close as
    /// going away, so that the client may come back later.
    Stop(String),
}

/// The longest reason a close frame may carry, in bytes.
const CLOSE_REASON_BYTES: usize = 123;

/// What the server says in `welcome`.
struct Hello {
    world: String,
    server: String,
}

impl Server {
    /// Starts serving a world, listening at an address such as
    /// `0.0.0.0:7820`, or `127.0.0.1:0` for any free port.
    pub fn start(setup: Setup, listen: &str) -> Result<Server> {
        setup.seats.check(setup.world.scenario())?;
        let listener = TcpListener::bind(listen)
            .map_err(|e| Error::new(format!("could not listen at {listen}: {e}")))?;
        let addr = listener.local_addr()?;
        let (requests, inbox) = mpsc::channel();
        let (notes_to, notes) = mpsc::channel();
        let stopping = Arc::new(AtomicBool::new(false));
        let hello = Arc::new(Hello {
            world: setup.world.name().to_string(),
            server: crate::program(),
        });
        let (planner, questions) = mpsc::channel();
        thread::Builder::new()
            .name("planner".into())
            .spawn(move || plan(&questions))?;
        let live = Live::new(setup, notes_to, planner);
        let world = thread::Builder::new()
            .name("world".into())
            .spawn(move || live.run(&inbox))?;
        let (to_world, flag) = (requests.clone(), stopping.clone());
        thread::Builder::new()
            .name("listener".into())
            .spawn(move || accept(&listener, &to_world, &hello, &flag))?;
        Ok(Server {
            addr,
            requests,
            notes,
            world: Some(world),
            stopping,
        })
    }

    /// Where it listens.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The host's notes, a line each: who took a seat and who left,
    /// whom it refused, and warnings. Never anything of the world's log.
    pub fn notes(&self) -> &Receiver<String> {
        &self.notes
    }

    /// Whether the world's thread still runs. It stops only when asked
    /// to, or when it cannot save.
    pub fn is_running(&self) -> bool {
        self.world.as_ref().is_some_and(|w| !w.is_finished())
    }

    /// The seats, and who holds them.
    pub fn seats(&self) -> Result<Vec<SeatState>> {
        let (reply, answer) = mpsc::channel();
        self.ask(Request::Seats { reply })?;
        answer.recv().map_err(|_| stopped())
    }

    /// Adds a seat, and returns its name and invite code.
    pub fn invite(
        &self,
        side: Side,
        units: Vec<String>,
        name: Option<String>,
    ) -> Result<(String, String)> {
        let (reply, answer) = mpsc::channel();
        self.ask(Request::Invite {
            side,
            units,
            name,
            reply,
        })?;
        answer.recv().map_err(|_| stopped())?
    }

    /// Gives a seat a new invite code; its old token stops working.
    pub fn reopen(&self, name: &str) -> Result<String> {
        let (reply, answer) = mpsc::channel();
        self.ask(Request::Reopen {
            name: name.to_string(),
            reply,
        })?;
        answer.recv().map_err(|_| stopped())?
    }

    /// Begins the clock of a world that waits for it, or that was to begin
    /// by itself later, and returns the moment it starts, in seconds since
    /// 1970: within a second from now. It is an error once the world has
    /// begun.
    pub fn begin(&self) -> Result<i64> {
        let (reply, answer) = mpsc::channel();
        self.ask(Request::Begin { reply })?;
        answer.recv().map_err(|_| stopped())?
    }

    /// Stops the server: catches the world up, writes a check, and
    /// closes every connection. Returns the world's time when it
    /// stopped, or what stopped the world's thread, if it stopped by
    /// itself.
    pub fn stop(mut self) -> Result<Time> {
        self.halt()?.ok_or_else(stopped)
    }

    fn ask(&self, request: Request) -> Result<()> {
        self.requests.send(request).map_err(|_| stopped())
    }

    /// Stops the world's thread, if it has not stopped yet, and returns
    /// the world's time then.
    fn halt(&mut self) -> Result<Option<Time>> {
        let Some(world) = self.world.take() else {
            return Ok(None);
        };
        self.stopping.store(true, Ordering::SeqCst);
        // Wake the listener, which waits for a connection.
        let wake = match self.addr {
            SocketAddr::V4(a) if a.ip().is_unspecified() => {
                SocketAddr::from((Ipv4Addr::LOCALHOST, a.port()))
            }
            SocketAddr::V6(a) if a.ip().is_unspecified() => {
                SocketAddr::from((Ipv6Addr::LOCALHOST, a.port()))
            }
            a => a,
        };
        let _ = TcpStream::connect_timeout(&wake, Duration::from_secs(1));
        let _ = self.requests.send(Request::Stop);
        match world.join() {
            Ok(done) => done.map(Some),
            Err(_) => Err(Error::new("the world's thread failed")),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.halt();
    }
}

fn stopped() -> Error {
    Error::new("the server has stopped")
}

fn json(message: &ToClient) -> String {
    serde_json::to_string(message).expect("a message always writes")
}

/// The planner: works previews out, one at a time, until the world's
/// thread is gone. A connection keeps its turn when a newer question of
/// its takes the place of one that waits.
fn plan(questions: &Receiver<Question>) {
    let mut waiting: VecDeque<Question> = VecDeque::new();
    loop {
        if waiting.is_empty() {
            match questions.recv() {
                Ok(question) => waiting.push_back(question),
                Err(_) => return,
            }
        }
        for question in questions.try_iter() {
            match waiting.iter_mut().find(|w| w.conn == question.conn) {
                Some(older) => {
                    let older = std::mem::replace(older, question);
                    let _ = older.to.send(Out::Text(json(&ToClient::PreviewRefused {
                        reference: older.reference,
                        reason: "a newer question took its place".into(),
                    })));
                }
                None => waiting.push_back(question),
            }
        }
        if let Some(question) = waiting.pop_front() {
            let preview = Box::new(Preview::of(&question.draft));
            let _ = question.to.send(Out::Text(json(&ToClient::Preview {
                reference: question.reference,
                preview,
            })));
        }
    }
}

/// The listener: a thread for each new connection.
fn accept(
    listener: &TcpListener,
    requests: &Sender<Request>,
    hello: &Arc<Hello>,
    stopping: &AtomicBool,
) {
    let mut next = 1;
    for stream in listener.incoming() {
        if stopping.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = stream else {
            continue;
        };
        let conn = next;
        next += 1;
        let (requests, hello) = (requests.clone(), hello.clone());
        let _ = thread::Builder::new()
            .name(format!("connection {conn}"))
            .spawn(move || connection(stream, conn, &hello, &requests));
    }
}

/// Where a connection is in its life.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// Waiting for `hello`.
    Hello,
    /// Waiting for `join`.
    Join,
    /// Waiting for the world's thread to answer `join`.
    Joining,
    /// Seated: orders and updates.
    Seated,
}

/// A connection's thread.
fn connection(stream: TcpStream, conn: u64, hello: &Hello, requests: &Sender<Request>) {
    let peer = stream
        .peer_addr()
        .map_or_else(|_| "an unknown address".to_string(), |a| a.to_string());
    if stream.set_nodelay(true).is_err()
        || stream.set_read_timeout(Some(HANDSHAKE)).is_err()
        || stream.set_write_timeout(Some(WRITE_TIMEOUT)).is_err()
    {
        return;
    }
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_CLIENT_MESSAGE))
        .max_frame_size(Some(MAX_CLIENT_MESSAGE));
    let Ok(mut ws) = tungstenite::accept_with_config(stream, Some(config)) else {
        return;
    };
    if ws.get_ref().set_read_timeout(Some(POLL)).is_err() {
        return;
    }
    let (to_me, from_world) = mpsc::channel();
    let mut stage = Stage::Hello;
    let deadline = Instant::now() + HANDSHAKE;
    let closing = 'conn: loop {
        loop {
            match from_world.try_recv() {
                Ok(Out::Text(text)) => {
                    if ws.send(Message::text(text)).is_err() {
                        break 'conn None;
                    }
                }
                Ok(Out::Seated) => stage = Stage::Seated,
                Ok(Out::Close(reason)) => break 'conn Some((CloseCode::Policy, reason)),
                Ok(Out::Stop(reason)) => break 'conn Some((CloseCode::Away, reason)),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        match ws.read() {
            Ok(Message::Text(text)) => {
                let read = Read {
                    conn,
                    peer: &peer,
                    hello,
                    requests,
                    to_me: &to_me,
                };
                match read.take(&mut stage, text.as_str()) {
                    Ok(Some(answer)) => {
                        if ws.send(Message::text(answer)).is_err() {
                            break 'conn None;
                        }
                    }
                    Ok(None) => {}
                    Err(reason) => break 'conn Some((CloseCode::Policy, reason)),
                }
            }
            Ok(Message::Binary(_)) => {
                break Some((
                    CloseCode::Policy,
                    "send each message as text: one JSON object".to_string(),
                ));
            }
            Ok(Message::Close(_)) => break None,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if waited(&e) => {}
            Err(_) => break None,
        }
        if matches!(stage, Stage::Hello | Stage::Join) && Instant::now() > deadline {
            break Some((
                CloseCode::Policy,
                "say hello, then join, within ten seconds".to_string(),
            ));
        }
    };
    let frame = closing.map(|(code, reason)| {
        let frame = CloseFrame {
            code,
            reason: close_reason(&reason).into(),
        };
        let _ = ws.send(Message::text(json(&ToClient::Refused { reason })));
        frame
    });
    close(&mut ws, frame);
    let _ = requests.send(Request::Gone { conn });
}

/// A reason short enough for a close frame: cut, at a character's end,
/// to [`CLOSE_REASON_BYTES`].
fn close_reason(reason: &str) -> &str {
    let mut end = reason.len().min(CLOSE_REASON_BYTES);
    while !reason.is_char_boundary(end) {
        end -= 1;
    }
    &reason[..end]
}

/// Closes a connection, with a code and a reason if the server refused
/// it, giving the client a moment to close its end.
fn close(ws: &mut WebSocket<TcpStream>, frame: Option<CloseFrame>) {
    let _ = ws.close(frame);
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        match ws.read() {
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if waited(&e) => {}
            Err(_) => return,
        }
    }
}

/// What a connection's thread needs to take a client's message.
struct Read<'a> {
    conn: u64,
    peer: &'a str,
    hello: &'a Hello,
    requests: &'a Sender<Request>,
    to_me: &'a Sender<Out>,
}

impl Read<'_> {
    /// Takes one message from the client. Returns an answer to send at
    /// once, if any, or the reason to refuse the client and close.
    fn take(&self, stage: &mut Stage, text: &str) -> std::result::Result<Option<String>, String> {
        let message: ToServer =
            serde_json::from_str(text).map_err(|e| format!("could not read the message: {e}"))?;
        let gone = |_| "the server is stopping".to_string();
        match (*stage, message) {
            (Stage::Hello, ToServer::Hello { protocol, .. }) => {
                if protocol != PROTOCOL {
                    return Err(format!(
                        "this server speaks protocol {PROTOCOL}, and the client speaks {protocol}"
                    ));
                }
                *stage = Stage::Join;
                Ok(Some(json(&ToClient::Welcome {
                    protocol: PROTOCOL,
                    server: self.hello.server.clone(),
                    world: self.hello.world.clone(),
                    takes: TAKES.map(String::from).to_vec(),
                })))
            }
            (
                Stage::Join,
                ToServer::Join {
                    invite,
                    token,
                    player,
                    log_after,
                },
            ) => {
                self.requests
                    .send(Request::Join {
                        conn: self.conn,
                        peer: self.peer.to_string(),
                        invite,
                        token,
                        player,
                        log_after,
                        to: self.to_me.clone(),
                    })
                    .map_err(gone)?;
                *stage = Stage::Joining;
                Ok(None)
            }
            (Stage::Seated, ToServer::Order { reference, order }) => {
                self.requests
                    .send(Request::Order {
                        conn: self.conn,
                        reference,
                        order,
                    })
                    .map_err(gone)?;
                Ok(None)
            }
            (Stage::Seated, ToServer::Preview { reference, order }) => {
                self.requests
                    .send(Request::Preview {
                        conn: self.conn,
                        reference,
                        order,
                    })
                    .map_err(gone)?;
                Ok(None)
            }
            (Stage::Hello, _) => Err("say hello first".into()),
            (Stage::Join, _) => Err("join a seat first".into()),
            (Stage::Joining, _) => Err("wait for the answer to join".into()),
            (Stage::Seated, _) => Err("this connection has its seat already".into()),
        }
    }
}

/// How much of something a connection may still ask for: it fills up with
/// time.
struct Allowance {
    left: f64,
    burst: f64,
    per_second: f64,
    filled: Instant,
}

impl Allowance {
    fn new(burst: f64, per_second: f64) -> Allowance {
        Allowance {
            left: burst,
            burst,
            per_second,
            filled: Instant::now(),
        }
    }

    /// Whether it may ask for one now.
    fn has_one(&mut self) -> bool {
        let now = Instant::now();
        let filled = now.duration_since(self.filled).as_secs_f64() * self.per_second;
        self.left = (self.left + filled).min(self.burst);
        self.filled = now;
        self.left >= 1.0
    }

    fn take_one(&mut self) {
        self.left -= 1.0;
    }
}

/// A seated connection, as the world's thread keeps it.
struct Conn {
    seat: usize,
    peer: String,
    feed: Feed,
    to: Sender<Out>,
    last_sent: Instant,
    orders: Allowance,
    previews: Allowance,
}

/// Why a seat can't give an order at all, whatever the world says of it.
fn not_the_seats(seat: &Seat, order: &OrderText) -> Option<String> {
    if order.id.is_some() {
        Some("an order may not carry an id: the server names each order itself".to_string())
    } else if !seat.commands(&order.unit) {
        Some(format!("{} is not one of this seat's units", order.unit))
    } else {
        None
    }
}

/// The world's thread.
struct Live {
    world: World,
    /// When the scenario's start time came, or comes, in seconds since
    /// 1970, unless the world waits for its host.
    began: Option<f64>,
    /// Whether the host was told that it has begun, or knew.
    begun: bool,
    speed: u32,
    seats: Seats,
    save: Option<Save>,
    conns: BTreeMap<u64, Conn>,
    next_check: Time,
    /// Whether the check at the world's end is written.
    ended: bool,
    stuck: BTreeSet<String>,
    notes: Sender<String>,
    planner: Sender<Question>,
}

impl Live {
    fn new(setup: Setup, notes: Sender<String>, planner: Sender<Question>) -> Live {
        let next_check = next_check_after(setup.world.now());
        Live {
            world: setup.world,
            began: setup.began,
            begun: setup.began.is_some_and(|t| t <= real_now()),
            speed: setup.speed,
            seats: setup.seats,
            save: setup.save,
            conns: BTreeMap::new(),
            next_check,
            ended: false,
            stuck: BTreeSet::new(),
            notes,
            planner,
        }
    }

    /// Runs the world until asked to stop, and returns its time then.
    fn run(mut self, inbox: &Receiver<Request>) -> Result<Time> {
        let done = self.serve(inbox);
        let reason = match &done {
            Ok(()) => "the server stopped".to_string(),
            Err(e) => format!("the server stopped: {e}"),
        };
        for conn in self.conns.values() {
            let _ = conn.to.send(Out::Stop(reason.clone()));
        }
        done.map(|()| self.world.now())
    }

    fn serve(&mut self, inbox: &Receiver<Request>) -> Result<()> {
        self.advance();
        self.check()?;
        loop {
            match inbox.recv_timeout(TICK) {
                Ok(Request::Stop) | Err(RecvTimeoutError::Disconnected) => {
                    self.advance();
                    return self.check();
                }
                Ok(request) => self.handle(request)?,
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.tick()?;
        }
    }

    fn note(&self, text: String) {
        let _ = self.notes.send(text);
    }

    /// Moves the world on to the real time.
    fn advance(&mut self) {
        let to = world_time(self.world.scenario(), self.began, self.speed, real_now());
        self.world.advance_to(to);
    }

    /// How the world runs against the real clock now.
    fn pace(&self) -> Pace {
        let begins = match self.began.map(|t| t - real_now()) {
            None => Begins::OnceToldTo,
            Some(left) if left > 0.0 => Begins::In(left.ceil() as u32),
            Some(_) => Begins::Begun,
        };
        Pace {
            speed: self.speed,
            begins,
        }
    }

    /// Begins the world's clock on the next whole second, which is how
    /// finely the world's folder keeps the moment, so that no part of the
    /// first second is lost.
    fn begin(&mut self) -> Result<i64> {
        let began = real_now().ceil();
        if self.began.is_some_and(|t| t <= began) {
            return Err(Error::new("the world has begun already"));
        }
        if let Some(save) = &self.save {
            folder::begin(&save.folder, began as i64)?;
        }
        self.began = Some(began);
        Ok(began as i64)
    }

    /// Writes a check on the world's history into the journal, and says
    /// what is stuck in the world, each thing once.
    fn check(&mut self) -> Result<()> {
        if let Some(save) = &mut self.save {
            save.journal.check(&self.world)?;
        }
        for what in self.world.stuck() {
            if self.stuck.insert(what.clone()) {
                self.note(format!(
                    "Warning: the world is stuck: {what}. That is a fault in the engine."
                ));
            }
        }
        Ok(())
    }

    /// Moves the world on, writes a check when one is due, and tells each
    /// seat what changed.
    fn tick(&mut self) -> Result<()> {
        self.advance();
        if !self.begun && self.pace().begins == Begins::Begun {
            self.begun = true;
            self.note(format!(
                "The world has begun, at {}.",
                clock::format(self.world.start())
            ));
        }
        if self.world.now() >= self.next_check {
            self.check()?;
            self.next_check = next_check_after(self.world.now());
        }
        if self.world.has_ended() && !self.ended {
            self.ended = true;
            self.check()?;
            self.note(format!(
                "The world has ended, at {}.",
                clock::format(self.world.now())
            ));
        }
        self.send_updates();
        Ok(())
    }

    /// Sends each seat what changed for its side, or the clock if it has
    /// heard nothing for a while.
    fn send_updates(&mut self) {
        let now = Instant::now();
        let pace = self.pace();
        let mut gone = Vec::new();
        for (id, conn) in &mut self.conns {
            let update = match conn.feed.update(&self.world, pace) {
                Some(update) => Some(update),
                None if now.duration_since(conn.last_sent) >= HEARTBEAT => {
                    Some(conn.feed.heartbeat(&self.world, pace))
                }
                None => None,
            };
            if let Some(update) = update {
                if conn
                    .to
                    .send(Out::Text(json(&ToClient::Update(Box::new(update)))))
                    .is_err()
                {
                    gone.push(*id);
                }
                conn.last_sent = now;
            }
        }
        for id in gone {
            self.conns.remove(&id);
        }
    }

    fn handle(&mut self, request: Request) -> Result<()> {
        match request {
            Request::Join {
                conn,
                peer,
                invite,
                token,
                player,
                log_after,
                to,
            } => self.join(conn, peer, invite, token, player, log_after, to)?,
            Request::Order {
                conn,
                reference,
                order,
            } => self.order(conn, reference, order)?,
            Request::Preview {
                conn,
                reference,
                order,
            } => self.preview(conn, reference, order),
            Request::Gone { conn } => {
                if let Some(c) = self.conns.remove(&conn) {
                    let seat = &self.seats.seats[c.seat];
                    self.note(format!(
                        "{} left the seat {} ({}): the connection from {} closed.",
                        seat.player.as_deref().unwrap_or("Its player"),
                        seat.name,
                        seat.side,
                        c.peer
                    ));
                }
            }
            Request::Seats { reply } => {
                let _ = reply.send(self.seat_states());
            }
            Request::Invite {
                side,
                units,
                name,
                reply,
            } => {
                let done = self.invite(side, units, name);
                let _ = reply.send(done);
            }
            Request::Reopen { name, reply } => {
                let done = self.reopen(&name);
                let _ = reply.send(done);
            }
            Request::Begin { reply } => {
                let done = self.begin();
                let _ = reply.send(done);
            }
            Request::Stop => unreachable!("the loop stops first"),
        }
        Ok(())
    }

    fn save_seats(&self) -> Result<()> {
        match &self.save {
            Some(save) => self.seats.save(&save.folder),
            None => Ok(()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn join(
        &mut self,
        conn: u64,
        peer: String,
        invite: Option<String>,
        token: Option<String>,
        player: Option<String>,
        log_after: u64,
        to: Sender<Out>,
    ) -> Result<()> {
        let refuse = |reason: &str| {
            let _ = to.send(Out::Close(reason.to_string()));
        };
        let (seat, token) = match (invite, token) {
            (Some(code), None) => match self.seats.claim(&code, player.as_deref())? {
                Some((seat, token)) => {
                    self.save_seats()?;
                    (seat, Some(token))
                }
                None => {
                    refuse(
                        "that invite code is not one of this world's, or it was used already: ask the host for a new one",
                    );
                    self.note(format!(
                        "Refused {peer}: an invite code that takes no seat here."
                    ));
                    return Ok(());
                }
            },
            (None, Some(token)) => match self.seats.by_token(&token) {
                Some(seat) => {
                    let name = player
                        .as_deref()
                        .map(crate::seats::player_name)
                        .filter(|p| !p.is_empty());
                    if name.is_some() && name != self.seats.seats[seat].player {
                        self.seats.seats[seat].player = name;
                        self.save_seats()?;
                    }
                    (seat, None)
                }
                None => {
                    refuse(
                        "that token takes no seat in this world: ask the host for a new invite code",
                    );
                    self.note(format!("Refused {peer}: a token that takes no seat here."));
                    return Ok(());
                }
            },
            _ => {
                refuse("join with an invite code or a token: one of them");
                return Ok(());
            }
        };
        // The newest connection to a seat wins.
        let older: Vec<u64> = self
            .conns
            .iter()
            .filter(|(_, c)| c.seat == seat)
            .map(|(id, _)| *id)
            .collect();
        for id in older {
            if let Some(c) = self.conns.remove(&id) {
                let _ =
                    c.to.send(Out::Close("a newer connection took this seat".into()));
            }
        }
        self.advance();
        let s = &self.seats.seats[seat];
        let mut feed = Feed::new(s.side);
        let snapshot = feed.snapshot(&self.world, self.pace(), log_after);
        let info = SeatInfo {
            name: s.name.clone(),
            side: s.side,
            units: s.units.clone(),
        };
        let note = format!(
            "{} took the seat {} ({}), from {peer}.",
            s.player.as_deref().unwrap_or("Someone"),
            s.name,
            s.side
        );
        let _ = to.send(Out::Seated);
        let _ = to.send(Out::Text(json(&ToClient::Seated { seat: info, token })));
        let _ = to.send(Out::Text(json(&ToClient::Snapshot(Box::new(snapshot)))));
        self.conns.insert(
            conn,
            Conn {
                seat,
                peer,
                feed,
                to,
                last_sent: Instant::now(),
                orders: Allowance::new(ORDERS_BURST, ORDERS_PER_SECOND),
                previews: Allowance::new(PREVIEWS_BURST, PREVIEWS_PER_SECOND),
            },
        );
        self.note(note);
        Ok(())
    }

    fn order(&mut self, conn: u64, reference: u64, order: OrderText) -> Result<()> {
        let Some(c) = self.conns.get_mut(&conn) else {
            return Ok(());
        };
        let seat = &self.seats.seats[c.seat];
        let side = seat.side;
        let refusal = if c.orders.has_one() {
            not_the_seats(seat, &order)
        } else {
            Some("too many orders at once: wait a moment".to_string())
        };
        let to = c.to.clone();
        let answer = |m: ToClient| {
            let _ = to.send(Out::Text(json(&m)));
        };
        if let Some(reason) = refusal {
            answer(ToClient::OrderRefused { reference, reason });
            return Ok(());
        }
        c.orders.take_one();
        self.advance();
        match self.world.give(side, order.clone()) {
            Ok(name) => {
                if let Some(save) = &mut self.save {
                    save.journal.add(Line::Order {
                        at: self.world.now(),
                        side,
                        order,
                    })?;
                }
                answer(ToClient::OrderTaken {
                    reference,
                    order: name,
                });
                // What the order did reaches every seat at once.
                self.send_updates();
            }
            Err(e) => answer(ToClient::OrderRefused {
                reference,
                reason: e.to_string(),
            }),
        }
        Ok(())
    }

    /// Hands the planner a question about what an order would do, with what
    /// it needs of the world, or refuses it for the reason the order would
    /// be refused for.
    fn preview(&mut self, conn: u64, reference: u64, order: OrderText) {
        let Some(c) = self.conns.get_mut(&conn) else {
            return;
        };
        let seat = &self.seats.seats[c.seat];
        let side = seat.side;
        let refusal = if c.previews.has_one() {
            not_the_seats(seat, &order)
        } else {
            Some("too many questions at once: wait a moment".to_string())
        };
        let to = c.to.clone();
        let refuse = |reason: String| {
            let refused = ToClient::PreviewRefused { reference, reason };
            let _ = to.send(Out::Text(json(&refused)));
        };
        if let Some(reason) = refusal {
            refuse(reason);
            return;
        }
        c.previews.take_one();
        self.advance();
        match self.world.draft(side, order) {
            Ok(draft) => {
                let question = Question {
                    conn,
                    reference,
                    draft,
                    to: to.clone(),
                };
                if self.planner.send(question).is_err() {
                    refuse("the server can't work it out now".into());
                }
            }
            Err(e) => refuse(e.to_string()),
        }
    }

    fn seat_states(&self) -> Vec<SeatState> {
        self.seats
            .seats
            .iter()
            .enumerate()
            .map(|(i, s)| SeatState {
                name: s.name.clone(),
                side: s.side,
                units: s.units.clone(),
                state: s.state(),
                connected: self.conns.values().any(|c| c.seat == i),
            })
            .collect()
    }

    fn invite(
        &mut self,
        side: Side,
        units: Vec<String>,
        name: Option<String>,
    ) -> Result<(String, String)> {
        let mut seats = self.seats.clone();
        let (i, code) = seats.add(side, units, name)?;
        seats.check(self.world.scenario())?;
        let name = seats.seats[i].name.clone();
        self.seats = seats;
        self.save_seats()?;
        Ok((name, code))
    }

    /// Gives a seat a new invite code. Its old token stops working, and
    /// whoever holds the seat now is let go.
    fn reopen(&mut self, name: &str) -> Result<String> {
        let code = self.seats.reopen(name)?;
        self.save_seats()?;
        let seat = self
            .seats
            .seats
            .iter()
            .position(|s| s.name == name)
            .expect("reopen found it");
        let held: Vec<u64> = self
            .conns
            .iter()
            .filter(|(_, c)| c.seat == seat)
            .map(|(id, _)| *id)
            .collect();
        for id in held {
            if let Some(c) = self.conns.remove(&id) {
                let _ = c.to.send(Out::Close(
                    "the host gave this seat a new invite code".into(),
                ));
            }
        }
        Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use olive_drab_sim::field::Scenario;
    use olive_drab_sim::field::scenario::ActionKind;

    use super::*;

    #[test]
    fn the_planner_takes_connections_in_turn_and_the_newest_question_of_each() {
        let day = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/scenarios")
            .join("sejny-contact.toml");
        let world = World::from_scenario(Scenario::load(&day).expect("the scenario loads"));
        let draft = world
            .draft(Side::Nato, OrderText::new("N1", ActionKind::Hold))
            .expect("a draft");
        let (ask, questions) = mpsc::channel();
        let (to, answers) = mpsc::channel();
        for (conn, reference) in [(1, 10), (2, 20), (1, 11), (3, 30), (2, 21), (1, 12)] {
            let question = Question {
                conn,
                reference,
                draft: draft.clone(),
                to: to.clone(),
            };
            ask.send(question).expect("the planner listens");
        }
        drop((ask, to));
        plan(&questions);

        // Each question gets one answer: whether it was worked out.
        let said: Vec<(u64, bool)> = answers
            .iter()
            .map(|out| {
                let Out::Text(text) = out else {
                    panic!("not a message");
                };
                match serde_json::from_str(&text).expect("it reads") {
                    ToClient::Preview { reference, .. } => (reference, true),
                    ToClient::PreviewRefused { reference, reason } => {
                        assert_eq!(reason, "a newer question took its place");
                        (reference, false)
                    }
                    other => panic!("{other:?}"),
                }
            })
            .collect();
        assert_eq!(
            said,
            [
                (10, false),
                (20, false),
                (11, false),
                (12, true),
                (21, true),
                (30, true)
            ]
        );
    }
}
