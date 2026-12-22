// SPDX-License-Identifier: AGPL-3.0-or-later
//! A world for one player: `olive-drab solo`, which the desktop client
//! runs for a player who plays alone.
//!
//! The world has one seat, which commands every unit of the player's
//! side. The scenario's script commands the other side. If its folder
//! holds no world yet, this makes one. Then it serves the world, on this
//! computer only.
//!
//! A new world waits at its start, so that the player can look around and
//! give their first orders, until it is told to begin. From then on it
//! runs in real time like any other, and also while nothing runs it: the
//! next start catches it up.
//!
//! The program that starts this one talks with it in lines. On its output
//! come JSON objects, one a line, each a [`Said`]. On its input it takes a
//! word a line: `begin`, to start the clock of a world that waits, and
//! `quit`. When its input ends it saves the world and stops, as with
//! `quit`, so that it never outlives a client that stopped.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use olive_drab_server::folder::{self, NewWorld, Saved, WORLD_FILE, real_now};
use olive_drab_server::seats::Seats;
use olive_drab_server::serve::{Save, Server, Setup};
use olive_drab_sim::clock;
use olive_drab_sim::units::Side;
use serde::Serialize;

use crate::Failure;

/// What the player's seat is called.
const SEAT: &str = "Commander";
/// How long this waits for a word before it looks at the server again.
const POLL: Duration = Duration::from_millis(50);

/// What `solo` asks for.
#[derive(Debug, PartialEq)]
pub struct SoloArgs {
    pub folder: PathBuf,
    /// The scenario a new world plays. For a world made before, where its
    /// scenario's file is now.
    pub scenario: Option<PathBuf>,
    /// The player's side, in a new world.
    pub side: Option<Side>,
    /// World seconds to each real second, in a new world.
    pub speed: u32,
    pub accept_changes: bool,
}

/// What it tells the program that started it.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Said {
    /// It serves the world. The player joins at `address`, with the invite
    /// code, which is a new one each time.
    Serving {
        address: String,
        invite: String,
        world: String,
        side: Side,
        /// Whether the world's clock runs, or waits for `begin`.
        begun: bool,
        /// When it began, and when its clock comes to its end, in seconds
        /// since 1970, once it has begun.
        #[serde(skip_serializing_if = "Option::is_none")]
        began: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ends: Option<i64>,
    },
    /// The world's clock runs from now on.
    Begun { began: i64, ends: i64 },
    /// Something the server says, such as who took the seat: for a log,
    /// not for the player.
    Note { text: String },
    /// It stopped, with the world's clock at `at`, and everything is saved.
    Stopped { at: String },
    /// It could not go on, and stopped.
    Failed {
        reason: String,
        /// The world was made with another version of the engine, the map
        /// or the rules, and its history would play out differently now.
        /// `--accept-changes` opens it all the same.
        changed: bool,
    },
}

fn say(out: &mut impl Write, said: &Said) -> io::Result<()> {
    writeln!(
        out,
        "{}",
        serde_json::to_string(said).expect("it always writes")
    )?;
    out.flush()
}

/// `solo`: serves a world for one player, until its input says `quit` or
/// ends.
pub fn solo(args: &SoloArgs, out: &mut impl Write) -> Result<(), Failure> {
    let (tx, input) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    play(args, &input, out)
}

/// The same, with the input's lines from anywhere.
fn play(args: &SoloArgs, input: &Receiver<String>, out: &mut impl Write) -> Result<(), Failure> {
    let done = serve(args, input, out);
    if let Err(e) = &done {
        // Whoever started this may be gone, and then nobody needs it.
        let _ = say(
            out,
            &Said::Failed {
                reason: e.to_string(),
                changed: matches!(e, Failure::Changed(_)),
            },
        );
    }
    done
}

/// Makes the player's world: their side's scripted orders are left out.
fn make(args: &SoloArgs) -> Result<(), Failure> {
    let (Some(scenario), Some(side)) = (&args.scenario, args.side) else {
        return Err(Failure::Other(format!(
            "{} holds no world yet: give --scenario and --side to make one",
            args.folder.display()
        )));
    };
    folder::make(&NewWorld {
        scenario,
        folder: &args.folder,
        speed: args.speed,
        began: None,
        scripted: Some(vec![side.other()]),
    })?;
    Ok(())
}

/// The player's seat in the world, with a new invite code: the world's
/// only seat, added if it has none yet.
fn seat(args: &SoloArgs) -> Result<(Seats, Side, String), Failure> {
    let mut seats = Seats::load(&args.folder)?;
    let (side, invite) = match (seats.seats.as_slice(), args.side) {
        ([seat], _) => {
            let (side, name) = (seat.side, seat.name.clone());
            (side, seats.reopen(&name)?)
        }
        ([], Some(side)) => {
            let (_, invite) = seats.add(side, Vec::new(), Some(SEAT.into()))?;
            (side, invite)
        }
        ([], None) => {
            return Err(Failure::Other(format!(
                "{} has no seat yet: give --side to add one",
                args.folder.display()
            )));
        }
        (many, _) => {
            return Err(Failure::Other(format!(
                "{} has {} seats, so it is not a world to play alone: serve it with `olive-drab world serve`",
                args.folder.display(),
                many.len()
            )));
        }
    };
    seats.save(&args.folder)?;
    Ok((seats, side, invite))
}

fn serve(args: &SoloArgs, input: &Receiver<String>, out: &mut impl Write) -> Result<(), Failure> {
    if !args.folder.join(WORLD_FILE).exists() {
        make(args)?;
    }
    // Before anything more is read or written: another program may be
    // running the world now.
    let _lock = folder::lock(&args.folder)?;
    if let Some(scenario) = &args.scenario {
        Saved::open(&args.folder)?.plays_from(scenario)?;
    }
    let caught = folder::catch_up(&args.folder, args.accept_changes, real_now(), true)?;
    for text in caught.host_notes {
        say(out, &Said::Note { text })?;
    }
    let (seats, side, invite) = seat(args)?;
    let (saved, world) = (caught.saved, caught.world);
    let lasts = folder::lasts_s(world.scenario(), saved.speed());
    let began = saved.began();
    let name = world.name().to_string();
    let server = Server::start(
        Setup {
            world,
            began: began.map(|t| t as f64),
            speed: saved.speed(),
            seats,
            save: Some(Save {
                folder: args.folder.clone(),
                journal: saved.journal()?,
            }),
        },
        // Whatever port is free.
        "127.0.0.1:0",
    )?;
    say(
        out,
        &Said::Serving {
            address: format!("ws://{}", server.addr()),
            invite,
            world: name,
            side,
            begun: began.is_some_and(|t| t as f64 <= real_now()),
            began,
            ends: began.map(|t| t + lasts),
        },
    )?;
    // From here on, whoever started this may be gone at any time, and then
    // nothing reads what it says. Its input ends too, which stops it.
    let mut tell = |said: Said| {
        let _ = say(out, &said);
    };
    loop {
        for text in server.notes().try_iter() {
            tell(Said::Note { text });
        }
        if !server.is_running() {
            server.stop()?;
            return Err(Failure::Other("the server stopped".into()));
        }
        let word = match input.recv_timeout(POLL) {
            Ok(line) => line.trim().to_lowercase(),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        match word.as_str() {
            "" => {}
            "begin" => match server.begin() {
                Ok(began) => tell(Said::Begun {
                    began,
                    ends: began + lasts,
                }),
                Err(e) => tell(Said::Note {
                    text: format!("It can't begin: {e}."),
                }),
            },
            "quit" => break,
            other => tell(Said::Note {
                text: format!("\"{other}\" is neither begin nor quit."),
            }),
        }
    }
    let at = server.stop()?;
    tell(Said::Stopped {
        at: clock::format(at),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::mpsc::Sender;
    use std::thread::JoinHandle;
    use std::time::Instant;

    use olive_drab_server::client::{Client, Join, Seated};
    use olive_drab_server::folder::JOURNAL_FILE;
    use olive_drab_server::protocol::ToClient;
    use olive_drab_sim::field::scenario::{ActionKind, OrderText};
    use serde_json::Value;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-scratch/solo")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn scenario(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/scenarios")
            .join(name)
    }

    /// A new world on NATO's side, at a minute of world time each second.
    fn args(folder: &Path) -> SoloArgs {
        SoloArgs {
            folder: folder.to_path_buf(),
            scenario: Some(scenario("sejny-contact.toml")),
            side: Some(Side::Nato),
            speed: 60,
            accept_changes: false,
        }
    }

    /// Passes on what is written into it, a line at a time.
    struct Lines {
        to: Sender<Value>,
        line: Vec<u8>,
    }

    impl Write for Lines {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            for b in bytes {
                if *b == b'\n' {
                    let line = std::mem::take(&mut self.line);
                    let said = serde_json::from_slice(&line).expect("a line of JSON");
                    self.to
                        .send(said)
                        .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
                } else {
                    self.line.push(*b);
                }
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A solo world as the client runs it: words in, lines out.
    struct Running {
        words: Option<Sender<String>>,
        said: Receiver<Value>,
        thread: JoinHandle<Result<(), Failure>>,
    }

    impl Running {
        fn start(args: SoloArgs) -> Running {
            let (words, input) = mpsc::channel();
            let (to, said) = mpsc::channel();
            let thread = std::thread::spawn(move || {
                let mut out = Lines {
                    to,
                    line: Vec::new(),
                };
                play(&args, &input, &mut out)
            });
            Running {
                words: Some(words),
                said,
                thread,
            }
        }

        fn tell(&self, word: &str) {
            let words = self.words.as_ref().expect("its input is open");
            words.send(word.to_string()).expect("it listens");
        }

        /// The next thing it says of a kind, passing over the rest.
        fn hear(&self, kind: &str) -> Value {
            loop {
                let said = self
                    .said
                    .recv_timeout(Duration::from_secs(60))
                    .unwrap_or_else(|_| panic!("it never said {kind}"));
                if said["type"] == kind {
                    return said;
                }
                assert_ne!(said["type"], "failed", "{said}");
            }
        }

        /// Reads on to a note with these words.
        fn hear_note(&self, text: &str) {
            while self.hear("note")["text"] != text {}
        }

        /// Closes its input, and returns how it ended.
        fn close(mut self) -> (Vec<Value>, Result<(), Failure>) {
            self.words = None;
            let done = self.thread.join().expect("its thread");
            (self.said.try_iter().collect(), done)
        }
    }

    fn join(serving: &Value) -> (Client, Seated) {
        let address = serving["address"].as_str().expect("an address");
        let code = serving["invite"].as_str().expect("a code").to_string();
        let mut client = Client::connect(address, "test").expect("it connects");
        let seated = client
            .join(Join::Invite(code), Some("Alex"), 0)
            .expect("seated");
        (client, seated)
    }

    #[test]
    fn a_player_starts_a_world_alone_and_comes_back_to_it() {
        let folder = scratch("alone");
        let running = Running::start(args(&folder));
        let serving = running.hear("serving");
        assert_eq!(serving["world"], "Sejny, contact test");
        assert_eq!(serving["side"], "nato");
        assert_eq!(serving["begun"], false);
        assert_eq!(serving.get("began"), None);

        // The player takes the world's one seat, which commands the whole
        // side, and gives a first order while the clock stands.
        let (mut client, seated) = join(&serving);
        assert_eq!(
            (seated.seat.name.as_str(), seated.seat.side),
            (SEAT, Side::Nato)
        );
        assert_eq!(seated.seat.units, Vec::<String>::new());
        assert!(!seated.snapshot.view.clock.begun);
        client
            .order(1, OrderText::new("N1", ActionKind::Observe))
            .expect("sent");
        running.tell("dance");
        running.hear_note("\"dance\" is neither begin nor quit.");
        running.tell("begin");
        let begun = running.hear("begun");
        let (began, ends) = (begun["began"].as_i64(), begun["ends"].as_i64());
        assert_eq!(ends, began.map(|t| t + lasts("sejny-contact.toml")));
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            assert!(Instant::now() < until, "the clock never ran");
            if let Some((ToClient::Update(u), _)) = client.next(Duration::from_secs(1)).expect("on")
                && u.clock.begun
            {
                break;
            }
        }
        running.tell("begin");
        running.hear_note("It can't begin: the world has begun already.");
        running.tell("quit");
        running.hear("stopped");
        assert!(running.close().1.is_ok());

        // It needs no side or scenario to go on, and the seat has a new
        // code. Its world ran on, and knows the order.
        let again = Running::start(SoloArgs {
            scenario: None,
            side: None,
            ..args(&folder)
        });
        let serving = again.hear("serving");
        assert_eq!(serving["begun"], true);
        assert_eq!(serving["began"].as_i64(), began);
        assert_eq!(serving["ends"].as_i64(), ends);
        let (_, seated) = join(&serving);
        assert!(seated.snapshot.view.clock.now > seated.snapshot.world.start);
        assert!(
            seated
                .snapshot
                .log
                .iter()
                .any(|e| e.text.contains("N1-1 accepted")),
            "{:?}",
            seated.snapshot.log
        );
        // The client goes, and with it the world's input.
        let (said, done) = again.close();
        assert!(done.is_ok());
        assert_eq!(
            said.last().map(|s| s["type"].clone()),
            Some("stopped".into())
        );
    }

    #[test]
    fn it_saves_the_world_and_stops_once_whoever_started_it_is_gone() {
        let folder = scratch("gone");
        let running = Running::start(args(&folder));
        running.hear("serving");
        let Running {
            words,
            said,
            thread,
        } = running;
        // It finds nobody to hear that the world began, and serves on until
        // its input ends.
        drop(said);
        let words = words.expect("its input is open");
        words.send("begin".into()).expect("it listens");
        std::thread::sleep(4 * POLL);
        words.send("dance".into()).expect("it still listens");
        drop(words);
        let done = thread.join().expect("its thread");
        assert!(done.is_ok(), "{done:?}");

        let saved = Saved::open(&folder).expect("it opens");
        assert!(saved.began().is_some());
        let journal = std::fs::read_to_string(folder.join(JOURNAL_FILE)).expect("a journal");
        let last = journal.lines().last().expect("a line");
        assert!(last.contains("\"check\""), "it ends with no check");
    }

    /// How many real seconds a scenario lasts, at a minute of it each.
    fn lasts(name: &str) -> i64 {
        let scenario = olive_drab_sim::field::Scenario::load(&scenario(name)).expect("it loads");
        folder::lasts_s(&scenario, 60)
    }

    /// What it says when it can't go on.
    fn failed(args: SoloArgs) -> (String, bool) {
        let (said, done) = Running::start(args).close();
        assert!(done.is_err());
        let last = said.last().expect("it says why");
        assert_eq!(last["type"], "failed", "{last}");
        (
            last["reason"].as_str().expect("words").to_string(),
            last["changed"].as_bool().expect("yes or no"),
        )
    }

    #[test]
    fn a_world_that_cannot_open_says_why() {
        let folder = scratch("not-yet");
        let (reason, changed) = failed(SoloArgs {
            side: None,
            ..args(&folder)
        });
        assert!(
            reason.ends_with("give --scenario and --side to make one"),
            "{reason}"
        );
        assert!(!changed && !folder.exists());

        // A world whose first check no longer holds.
        let (said, done) = Running::start(args(&folder)).close();
        assert!(done.is_ok(), "{said:?}");
        let journal = folder.join(JOURNAL_FILE);
        let text = std::fs::read_to_string(&journal).expect("a journal");
        assert_eq!(text.lines().count(), 1, "one check");
        std::fs::write(&journal, text.replace("\"entries\":", "\"entries\":9")).expect("written");
        let (reason, changed) = failed(args(&folder));
        assert!(changed, "{reason}");
        assert!(
            reason.contains("The world's history has changed"),
            "{reason}"
        );
        let accepted = Running::start(SoloArgs {
            accept_changes: true,
            ..args(&folder)
        });
        accepted.hear("serving");
        assert!(accepted.close().1.is_ok());

        // A file with another name is another scenario.
        let (reason, _) = failed(SoloArgs {
            scenario: Some(scenario("sejny-day.toml")),
            ..args(&folder)
        });
        assert!(
            reason.ends_with("plays sejny-contact.toml, not sejny-day.toml"),
            "{reason}"
        );

        // A world with seats for others is not for one player.
        let mut seats = Seats::load(&folder).expect("its seats");
        seats.add(Side::Russia, Vec::new(), None).expect("a seat");
        seats.save(&folder).expect("saved");
        let (reason, _) = failed(args(&folder));
        assert!(reason.contains(" has 2 seats"), "{reason}");
    }
}
