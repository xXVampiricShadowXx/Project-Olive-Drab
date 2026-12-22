// SPDX-License-Identifier: AGPL-3.0-or-later
//! Milestone 2's gate: two bots play a Sejny day over the network, one on
//! each side, and neither gets anything its side couldn't know.
//!
//! The world is the Sejny day without its script, so that the bots
//! command everything, and with each side's names changed to carry a tag
//! of its own: `Osprey` for NATO's, `Kestrel` for Russia's. Every byte a
//! bot receives is searched for the other side's tag, the other bot's
//! purposes and the seed.

mod common;

use std::thread;

use common::{SEED, rename, scenario};
use olive_drab_server::bot::{self, Bot, Tally};
use olive_drab_server::client::{Client, Join};
use olive_drab_server::folder::real_now;
use olive_drab_server::seats::Seats;
use olive_drab_server::serve::{Server, Setup};
use olive_drab_sim::field::World;
use olive_drab_sim::units::Side;

/// World seconds to each real second: the day's fourteen hours pass in
/// fourteen seconds.
const SPEED: u32 = 3600;

/// What one bot got: its side, what it did, how many of its orders had
/// no answer when the world ended, and the text of every message.
struct Played {
    side: Side,
    tally: Tally,
    unanswered: u64,
    texts: Vec<String>,
}

fn play(address: String, code: String) -> thread::JoinHandle<Played> {
    thread::spawn(move || {
        let mut client = Client::connect(&address, "gate bot").expect("it connects");
        let seated = client
            .join(Join::Invite(code), Some("a bot"), 0)
            .expect("it takes its seat");
        let mut texts = vec![
            serde_json::to_string(&seated.seat).expect("writes"),
            serde_json::to_string(&seated.snapshot).expect("writes"),
        ];
        let mut bot = Bot::new(&seated);
        bot::play(&mut client, &mut bot, &mut |text| {
            texts.push(text.to_string())
        })
        .expect("the bot plays to the end");
        client.close();
        Played {
            side: seated.seat.side,
            tally: bot.tally.clone(),
            unanswered: bot.unanswered() as u64,
            texts,
        }
    })
}

#[test]
fn two_bots_play_a_sejny_day_over_the_network_and_neither_learns_what_it_may_not() {
    let mut day = scenario("sejny-day.toml");
    day.orders.clear();
    rename(&mut day, Side::Nato, "Osprey");
    rename(&mut day, Side::Russia, "Kestrel");
    let world = World::from_scenario(day);
    let mut seats = Seats::default();
    let (_, nato) = seats.add(Side::Nato, Vec::new(), None).expect("a seat");
    let (_, russia) = seats.add(Side::Russia, Vec::new(), None).expect("a seat");
    let server = Server::start(
        Setup {
            world,
            began: Some(real_now()),
            speed: SPEED,
            seats,
            save: None,
        },
        "127.0.0.1:0",
    )
    .expect("it serves");
    let address = format!("ws://{}", server.addr());
    let bots = [play(address.clone(), nato), play(address, russia)];
    let played: Vec<Played> = bots
        .into_iter()
        .map(|b| b.join().expect("the bot's thread"))
        .collect();
    let notes: Vec<String> = server.notes().try_iter().collect();
    server.stop().expect("it stops");

    assert_eq!(played.len(), 2);
    assert_ne!(played[0].side, played[1].side, "one bot on each side");
    for p in &played {
        let (ours, theirs, their_bot) = match p.side {
            Side::Nato => ("Osprey", "Kestrel", "Russian bot"),
            Side::Russia => ("Kestrel", "Osprey", "NATO bot"),
        };
        let all = p.texts.join("\n");
        // Nothing of the other side: its names, its bot's purposes, or
        // the seed that would let it work out the rolls.
        for word in [theirs, their_bot, &SEED.to_string()] {
            assert!(!all.contains(word), "{}'s seat got \"{word}\"", p.side);
        }
        // Its own, the fight, and the end, all in order.
        assert!(all.contains(ours), "{} got its own units", p.side);
        assert!(
            all.contains("\"label\":\"enemy 1\""),
            "{} saw an enemy",
            p.side
        );
        assert!(all.contains("Result: "), "{} got the result", p.side);
        assert_eq!(p.tally.gaps, 0, "{}'s log came in order", p.side);
        assert!(p.tally.taken > 0, "{} gave orders: {:?}", p.side, p.tally);
        // Each order got one answer, or was still on its way when the
        // world ended.
        assert_eq!(
            p.tally.orders,
            p.tally.taken + p.tally.refused + p.unanswered,
            "{}: {:?}",
            p.side,
            p.tally
        );
        // Each bot asked what its moves would do, and the server had time
        // to say so while the day ran. A question it had no answer for yet
        // went out with the world.
        assert!(
            p.tally.previews > 0 && p.tally.previews + p.tally.no_preview <= p.tally.asked,
            "{}: {:?}",
            p.side,
            p.tally
        );
        assert!(
            p.tally.contact_reports > 0,
            "{} fought: {:?}",
            p.side,
            p.tally
        );
    }
    // The host saw both bots come and go, and the day end.
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("The world has ended, at D1 22:00")),
        "{notes:?}"
    );
    assert_eq!(
        notes
            .iter()
            .filter(|n| n.contains(" took the seat "))
            .count(),
        2
    );
}
