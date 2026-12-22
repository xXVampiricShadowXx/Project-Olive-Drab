// SPDX-License-Identifier: AGPL-3.0-or-later
//! The server over the network: how it greets clients, seats them,
//! refuses them, takes their orders, saves what it takes, and says what
//! an order would do.

mod common;

use std::collections::BTreeSet;
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

use common::{scenario_path, scratch};
use olive_drab_server::client::{Client, Join};
use olive_drab_server::folder::{self, JOURNAL_FILE, NewWorld, real_now};
use olive_drab_server::protocol::{Preview, Starts, TAKES, ToClient, Unit};
use olive_drab_server::seats::Seats;
use olive_drab_server::serve::{Save, Server, Setup};
use olive_drab_sim::field::journal::{self, Line};
use olive_drab_sim::field::scenario::{ActionKind, AfterContact, OrderText};
use olive_drab_sim::units::Side;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::{Message, WebSocket};

/// Makes a world in `folder`, its clock begun just now, playing the
/// Sejny contact test at a minute of world time each second.
fn make(folder: &Path) {
    folder::make(&NewWorld {
        scenario: &scenario_path("sejny-contact.toml"),
        folder,
        speed: 60,
        began: real_now().floor() as i64,
        scripted: Some(Vec::new()),
    })
    .expect("the world is made");
}

/// Serves the world in `folder`, saving into it, at a free port.
fn serve(folder: &Path) -> Server {
    let caught = folder::catch_up(folder, false, real_now(), true).expect("it opens");
    let journal = caught.saved.journal().expect("its journal");
    Server::start(
        Setup {
            began: caught.saved.began() as f64,
            speed: caught.saved.speed(),
            world: caught.world,
            seats: Seats::load(folder).expect("its seats"),
            save: Some(Save {
                folder: folder.to_path_buf(),
                journal,
            }),
        },
        "127.0.0.1:0",
    )
    .expect("it serves")
}

/// A connection that says only what a test tells it to.
fn raw(server: &Server) -> WebSocket<TcpStream> {
    let stream = TcpStream::connect(server.addr()).expect("it connects");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a timeout");
    let url = format!("ws://{}/", server.addr());
    tungstenite::client(url.as_str(), stream)
        .expect("a WebSocket")
        .0
}

/// Sends a message as it is, and returns the server's answer.
fn say(ws: &mut WebSocket<TcpStream>, text: &str) -> ToClient {
    ws.send(Message::text(text)).expect("sent");
    hear(ws)
}

fn hear(ws: &mut WebSocket<TcpStream>) -> ToClient {
    loop {
        match ws.read().expect("an answer") {
            Message::Text(t) => return serde_json::from_str(t.as_str()).expect("it reads"),
            Message::Close(_) => panic!("closed without an answer"),
            _ => {}
        }
    }
}

/// Reads on to the close frame, and gives its code and reason.
fn close_frame(ws: &mut WebSocket<TcpStream>) -> (CloseCode, String) {
    loop {
        match ws.read() {
            Ok(Message::Close(Some(frame))) => {
                return (frame.code, frame.reason.as_str().to_string());
            }
            Ok(Message::Close(None)) => panic!("closed without a code"),
            Ok(_) => {}
            Err(e) => panic!("no close frame: {e}"),
        }
    }
}

fn refusal(message: ToClient) -> String {
    match message {
        ToClient::Refused { reason } => reason,
        other => panic!("not refused: {other:?}"),
    }
}

/// The next answer to an order, passing over updates.
fn answer(client: &mut Client) -> ToClient {
    loop {
        match client.next(Duration::from_secs(10)).expect("a message") {
            Some((m @ (ToClient::OrderTaken { .. } | ToClient::OrderRefused { .. }), _)) => {
                return m;
            }
            Some((ToClient::Refused { reason }, _)) => panic!("refused: {reason}"),
            Some(_) => {}
            None => panic!("no answer"),
        }
    }
}

fn refused_order(client: &mut Client, reference: u64, order: OrderText) -> String {
    client.order(reference, order).expect("sent");
    match answer(client) {
        ToClient::OrderRefused {
            reference: r,
            reason,
        } => {
            assert_eq!(r, reference);
            reason
        }
        other => panic!("not refused: {other:?}"),
    }
}

/// Asks what an order would do, and waits for the answer: the preview, or
/// why there is none.
fn ask(client: &mut Client, reference: u64, order: &OrderText) -> Result<Preview, String> {
    client.preview(reference, order.clone()).expect("sent");
    loop {
        match client.next(Duration::from_secs(30)).expect("a message") {
            Some((
                ToClient::Preview {
                    reference: r,
                    preview,
                },
                _,
            )) => {
                assert_eq!(r, reference);
                return Ok(*preview);
            }
            Some((
                ToClient::PreviewRefused {
                    reference: r,
                    reason,
                },
                _,
            )) => {
                assert_eq!(r, reference);
                return Err(reason);
            }
            Some((ToClient::Refused { reason }, _)) => panic!("refused: {reason}"),
            Some(_) => {}
            None => panic!("no answer"),
        }
    }
}

/// The unit, once an update shows it on its way.
fn on_its_way(client: &mut Client, unit: &str) -> Unit {
    loop {
        match client.next(Duration::from_secs(10)).expect("a message") {
            Some((ToClient::Update(update), _)) => {
                let mut units = update.units.into_iter();
                if let Some(u) = units.find(|u| u.id == unit && u.route.is_some()) {
                    return u;
                }
            }
            Some((ToClient::Refused { reason }, _)) => panic!("refused: {reason}"),
            Some(_) => {}
            None => panic!("{unit} never set off"),
        }
    }
}

/// The orders in a world's journal: the unit each is for.
fn saved_orders(folder: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(folder.join(JOURNAL_FILE)).expect("a journal");
    journal::read(&text)
        .expect("it reads")
        .into_iter()
        .filter_map(|l| match l {
            Line::Order { order, .. } => Some(order.unit),
            Line::Check { .. } => None,
        })
        .collect()
}

#[test]
fn a_client_must_greet_the_server_in_its_protocol_then_join() {
    let folder = scratch("greet");
    make(&folder);
    let server = serve(&folder);

    let mut ws = raw(&server);
    let reason = refusal(say(
        &mut ws,
        r#"{"type":"hello","protocol":2,"client":"x"}"#,
    ));
    assert_eq!(
        reason,
        "this server speaks protocol 1, and the client speaks 2"
    );
    // The close frame says why too, for a client that reads it first.
    assert_eq!(close_frame(&mut ws), (CloseCode::Policy, reason));

    let mut ws = raw(&server);
    let reason = refusal(say(&mut ws, r#"{"type":"join","invite":"QF7M-2KXD-9TWB"}"#));
    assert_eq!(reason, "say hello first");

    let mut ws = raw(&server);
    let reason = refusal(say(&mut ws, "not json"));
    assert!(
        reason.starts_with("could not read the message: "),
        "{reason}"
    );

    let mut ws = raw(&server);
    match say(&mut ws, r#"{"type":"hello","protocol":1,"client":"x"}"#) {
        ToClient::Welcome {
            protocol,
            world,
            takes,
            ..
        } => {
            assert_eq!((protocol, world.as_str()), (1, "Sejny, contact test"));
            assert_eq!(takes, TAKES);
        }
        other => panic!("{other:?}"),
    }
    let reason = refusal(say(
        &mut ws,
        r#"{"type":"order","ref":1,"order":{"unit":"N1","action":"hold"}}"#,
    ));
    assert_eq!(reason, "join a seat first");

    let mut ws = raw(&server);
    say(&mut ws, r#"{"type":"hello","protocol":1,"client":"x"}"#);
    let reason = refusal(say(&mut ws, r#"{"type":"join","invite":"QF7M-2KXD-9TWB"}"#));
    assert!(
        reason.starts_with("that invite code is not one of this world's"),
        "{reason}"
    );
    server.stop().expect("it stops");
}

#[test]
fn an_invite_code_takes_a_seat_once_and_its_token_takes_it_again() {
    let folder = scratch("seats");
    make(&folder);
    let mut seats = Seats::default();
    let (_, code) = seats
        .add(
            Side::Nato,
            vec!["N1".into()],
            Some("1st platoon's seat".into()),
        )
        .expect("a seat");
    seats.save(&folder).expect("saved");
    let server = serve(&folder);
    let address = format!("ws://{}", server.addr());

    let mut first = Client::connect(&address, "test").expect("it connects");
    assert_eq!(first.world, "Sejny, contact test");
    let seated = first
        .join(Join::Invite(code.to_lowercase()), Some("Alex"), 0)
        .expect("seated");
    assert_eq!(seated.seat.name, "1st platoon's seat");
    assert_eq!(
        (seated.seat.side, seated.seat.units.clone()),
        (Side::Nato, vec!["N1".to_string()])
    );
    let token = seated.token.clone().expect("a token");
    // The snapshot: NATO's own units, and its first log entries.
    let snapshot = &seated.snapshot;
    assert_eq!(snapshot.side.side, Side::Nato);
    assert!(snapshot.view.units.iter().all(|u| u.id.starts_with('N')));
    assert_eq!(snapshot.log.first().map(|e| e.seq), Some(1));
    assert!(snapshot.log.len() >= 2, "{:?}", snapshot.log);
    // The folder keeps the token's digest, and the code is used up.
    let saved = Seats::load(&folder).expect("its seats");
    assert_eq!(saved.seats[0].player.as_deref(), Some("Alex"));
    assert_eq!(saved.seats[0].invite, None);
    let text = std::fs::read_to_string(folder.join("seats.toml")).expect("a file");
    assert!(!text.contains(&token), "the token itself is not kept");

    let mut again = Client::connect(&address, "test").expect("it connects");
    let e = again
        .join(Join::Invite(code), None, 0)
        .expect_err("refused")
        .to_string();
    assert!(e.contains("it was used already"), "{e}");

    // The token takes the seat again, and the older connection goes.
    let mut second = Client::connect(&address, "test").expect("it connects");
    let back = second
        .join(Join::Token(token.clone()), None, 1)
        .expect("seated again");
    assert_eq!(back.token, None);
    assert_eq!(back.snapshot.log.first().map(|e| e.seq), Some(2));
    loop {
        match first.next(Duration::from_secs(10)) {
            Ok(Some((ToClient::Refused { reason }, _))) => {
                assert_eq!(reason, "a newer connection took this seat");
                break;
            }
            Ok(Some(_)) => {}
            other => panic!("{:?}", other.map(|m| m.map(|(_, t)| t))),
        }
    }
    let notes: Vec<String> = server.notes().try_iter().collect();
    assert!(
        notes.iter().any(|n| n.starts_with("Alex took the seat 1st platoon's seat (NATO), from 127.0.0.1:")),
        "{notes:?}"
    );

    // When the server stops, a seated client hears so, and the close
    // frame says it went away, so that the client may come back later.
    let mut third = raw(&server);
    say(&mut third, r#"{"type":"hello","protocol":1,"client":"x"}"#);
    let join = serde_json::json!({"type": "join", "token": token, "log_after": 2}).to_string();
    assert!(matches!(say(&mut third, &join), ToClient::Seated { .. }));
    server.stop().expect("it stops");
    let reason = loop {
        if let ToClient::Refused { reason } = hear(&mut third) {
            break reason;
        }
    };
    assert_eq!(reason, "the server stopped");
    assert_eq!(close_frame(&mut third), (CloseCode::Away, reason));
}

#[test]
fn a_seat_orders_only_its_own_units_and_the_world_saves_each_order() {
    let folder = scratch("orders");
    make(&folder);
    let mut seats = Seats::default();
    let (_, one) = seats
        .add(Side::Nato, vec!["N1".into()], None)
        .expect("a seat");
    let (_, all) = seats.add(Side::Nato, Vec::new(), None).expect("a seat");
    seats.save(&folder).expect("saved");
    let server = serve(&folder);
    let address = format!("ws://{}", server.addr());
    let mut platoon = Client::connect(&address, "test").expect("it connects");
    platoon.join(Join::Invite(one), None, 0).expect("seated");
    let mut company = Client::connect(&address, "test").expect("it connects");
    company.join(Join::Invite(all), None, 0).expect("seated");

    let mut order = OrderText::new("N1", ActionKind::Move);
    order.to = Some("FE 5371 9758".into());
    platoon.order(7, order).expect("sent");
    match answer(&mut platoon) {
        ToClient::OrderTaken { reference, order } => {
            assert_eq!((reference, order.as_str()), (7, "N1-1"));
        }
        other => panic!("{other:?}"),
    }

    // A unit the seat doesn't command is refused in the same words,
    // whether it is its side's, the enemy's, or nobody's.
    for unit in ["N2", "R1", "X9"] {
        let reason = refused_order(&mut platoon, 8, OrderText::new(unit, ActionKind::Hold));
        assert_eq!(reason, format!("{unit} is not one of this seat's units"));
    }
    for unit in ["R1", "X9"] {
        let reason = refused_order(&mut company, 9, OrderText::new(unit, ActionKind::Hold));
        assert_eq!(reason, format!("NATO has no unit called {unit}"));
    }
    // An order may not name itself: whether a name was taken would say
    // something of the enemy's orders.
    let mut named = OrderText::new("N2", ActionKind::Hold);
    named.id = Some("R1-1".into());
    let reason = refused_order(&mut company, 10, named);
    assert!(
        reason.starts_with("an order may not carry an id"),
        "{reason}"
    );
    let mut leave = OrderText::new("N3", ActionKind::Leave);
    leave.by = Some("the south edge".into());
    let reason = refused_order(&mut company, 11, leave);
    assert!(reason.contains("not one of its side's ways"), "{reason}");
    assert!(!reason.to_lowercase().contains("russia"), "{reason}");

    company
        .order(12, OrderText::new("N2", ActionKind::Observe))
        .expect("sent");
    assert!(matches!(answer(&mut company), ToClient::OrderTaken { .. }));
    server.stop().expect("it stops");

    // The journal holds both orders taken, and the world plays them
    // again when it resumes.
    assert_eq!(saved_orders(&folder), ["N1", "N2"]);
    let caught = folder::catch_up(&folder, false, real_now(), false).expect("it resumes");
    assert!(
        caught.notes.iter().any(|n| n.contains(": 2 orders, and ")),
        "{:?}",
        caught.notes
    );
}

#[test]
fn a_seat_asks_what_an_order_would_do_and_the_order_then_does_it() {
    let folder = scratch("previews");
    make(&folder);
    let mut seats = Seats::default();
    let (_, one) = seats
        .add(Side::Nato, vec!["N1".into()], None)
        .expect("a seat");
    seats.save(&folder).expect("saved");
    let server = serve(&folder);
    let address = format!("ws://{}", server.addr());
    let mut client = Client::connect(&address, "test").expect("it connects");
    let seated = client.join(Join::Invite(one), None, 0).expect("seated");
    assert_eq!(seated.takes, TAKES);

    let mut order = OrderText::new("N1", ActionKind::Move);
    order.to = Some("FE 5300 9700".into());
    order.after_contact = Some(AfterContact::Wait);
    let preview = ask(&mut client, 1, &order).expect("a preview");
    assert_eq!((preview.starts, preview.starts_at), (Starts::Now, None));
    assert_eq!((preview.comes_back, preview.there), (None, false));
    let planned = preview.route.expect("a route");
    assert_eq!(planned.to.grid, "FE 5300 9700");
    assert!(planned.length_m > 100.0, "{planned:?}");
    assert!(!planned.ground.is_empty(), "{planned:?}");
    // Nobody has seen an enemy yet, so there is none to get away from.
    assert_eq!(planned.passes, []);
    let first = planned.points.first().expect("a start");
    assert_eq!(first[..], [0.0, preview.from.x, preview.from.y]);

    // The order takes the very way the preview showed.
    client.order(2, order).expect("sent");
    assert!(matches!(answer(&mut client), ToClient::OrderTaken { .. }));
    let unit = on_its_way(&mut client, "N1");
    let route = unit.route.expect("a route");
    assert_eq!(route.to, planned.to);
    let set_off = route.points[0][0];
    assert_eq!(
        f64::from(route.arrives) - set_off,
        f64::from(planned.takes_s)
    );
    assert_eq!(route.points.len(), planned.points.len());
    for (went, shown) in route.points.iter().zip(&planned.points) {
        assert!((went[0] - set_off - shown[0]).abs() < 0.01, "{went:?}");
        assert_eq!(went[1..], shown[1..]);
    }
    assert_eq!(unit.after_contact, Some(AfterContact::Wait));

    server.stop().expect("it stops");
    // Only the order itself went into the journal.
    assert_eq!(saved_orders(&folder), ["N1"]);
}

#[test]
fn a_question_is_refused_for_what_its_order_would_be_refused_for() {
    let folder = scratch("questions-refused");
    make(&folder);
    let mut seats = Seats::default();
    let (_, code) = seats
        .add(Side::Nato, vec!["N1".into()], None)
        .expect("a seat");
    seats.save(&folder).expect("saved");
    let server = serve(&folder);
    let address = format!("ws://{}", server.addr());
    let mut client = Client::connect(&address, "test").expect("it connects");
    client.join(Join::Invite(code), None, 0).expect("seated");

    let mut named = OrderText::new("N1", ActionKind::Hold);
    named.id = Some("N1-9".into());
    let mut off_the_map = OrderText::new("N1", ActionKind::Move);
    off_the_map.to = Some("FE 0000 0000".into());
    let mut no_way = OrderText::new("N1", ActionKind::Leave);
    no_way.by = Some("the south edge".into());
    let mut standing = OrderText::new("N1", ActionKind::Hold);
    standing.after_contact = Some(AfterContact::GoOn);
    let mut instructed = OrderText::new("N1", ActionKind::Instruct);
    instructed.to = Some("FE 5300 9700".into());
    let wrong = [
        OrderText::new("N2", ActionKind::Hold),
        OrderText::new("R1", ActionKind::Hold),
        OrderText::new("X9", ActionKind::Hold),
        named,
        OrderText::new("N1", ActionKind::Move),
        off_the_map,
        no_way,
        standing,
        instructed,
    ];
    for order in wrong {
        let asked = ask(&mut client, 1, &order).expect_err("refused");
        let given = refused_order(&mut client, 2, order.clone());
        assert_eq!(asked, given, "{order:?}");
        assert!(!asked.to_lowercase().contains("russia"), "{asked}");
    }

    // Asked too much at once, the server answers each question once, turns
    // the rest away, and still takes orders.
    let many = 10..50;
    for reference in many.clone() {
        client
            .preview(reference, OrderText::new("N1", ActionKind::Hold))
            .expect("sent");
    }
    let mut left: BTreeSet<u64> = many.collect();
    let (mut shown, mut too_many) = (0, 0);
    while !left.is_empty() {
        let (message, _) = client
            .next(Duration::from_secs(30))
            .expect("a message")
            .expect("an answer");
        let reference = match message {
            ToClient::Preview { reference, .. } => {
                shown += 1;
                reference
            }
            ToClient::PreviewRefused { reference, reason } => {
                match reason.as_str() {
                    "too many questions at once: wait a moment" => too_many += 1,
                    "a newer question took its place" => {}
                    other => panic!("{other}"),
                }
                reference
            }
            ToClient::Refused { reason } => panic!("refused: {reason}"),
            _ => continue,
        };
        assert!(left.remove(&reference), "{reference} was answered twice");
    }
    assert!(shown > 0 && too_many > 0, "{shown} shown, {too_many} not");
    client
        .order(60, OrderText::new("N1", ActionKind::Hold))
        .expect("sent");
    assert!(matches!(answer(&mut client), ToClient::OrderTaken { .. }));
    server.stop().expect("it stops");
    assert_eq!(saved_orders(&folder), ["N1"]);
}
