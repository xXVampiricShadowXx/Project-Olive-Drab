// SPDX-License-Identifier: AGPL-3.0-or-later
//! A world's seats: each player's place in it, on one side for good, and
//! the invite codes and tokens that take them.
//!
//! The host invites a player to a seat with an **invite code**, such as
//! `QF7M-2KXD-9TWB`, which works once. A client that joins with it gets
//! a **token** in return, which takes the seat again on any later
//! connection. The world keeps only a digest of each token (SHA-256), so
//! its folder holds nothing a stranger could join with but the invite
//! codes not used yet.
//!
//! A seat's side never changes: nothing here can move a seat to the
//! other side. A seat commands some of its side's units, such as one
//! company's, or all of them.
//!
//! The seats are in the world's `seats.toml`:
//!
//! ```toml
//! [[seat]]
//! name = "A Company"
//! side = "nato"
//! units = ["N1", "N2", "N3"]
//! player = "Alex"
//! token_sha256 = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
//!
//! [[seat]]
//! name = "Russia 1"
//! side = "russia"
//! invite = "QF7M-2KXD-9TWB"
//! ```

use std::io::Read;
use std::path::Path;

use olive_drab_sim::field::Scenario;
use olive_drab_sim::units::Side;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::folder::{SEATS_FILE, replace};
use crate::{Error, Result};

/// The letters of an invite code: Crockford's base 32, which leaves out
/// I, L, O and U, so that no two look alike.
const CODE_LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// An invite code's letters: twelve, five bits each.
const CODE_LEN: usize = 12;
/// The longest player's name a seat keeps.
const NAME_MAX: usize = 40;
/// The largest seats file a world reads, in bytes: far more than the
/// seats of any world take.
const MAX_FILE: usize = 1 << 20;

/// One seat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seat {
    pub name: String,
    pub side: Side,
    /// The units it commands; empty for every unit of its side.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<String>,
    /// The player's name, as their client gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player: Option<String>,
    /// The invite code that takes the seat, until someone uses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite: Option<String>,
    /// The digest of the token that takes the seat again, once the
    /// invite code is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_sha256: Option<String>,
}

impl Seat {
    /// Whether the seat commands this unit of its side.
    pub fn commands(&self, unit: &str) -> bool {
        self.units.is_empty() || self.units.iter().any(|u| u == unit)
    }

    /// Who sits in it, or whether it waits for someone.
    pub fn state(&self) -> String {
        match (&self.player, &self.invite) {
            (_, Some(code)) => format!("invite code {code}, not used yet"),
            (Some(player), None) => format!("taken by {player}"),
            (None, None) => "taken".into(),
        }
    }
}

/// A world's seats.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seats {
    #[serde(default, rename = "seat")]
    pub seats: Vec<Seat>,
}

impl Seats {
    /// Reads a world's seats; none if it has no seats file yet.
    pub fn load(folder: &Path) -> Result<Seats> {
        let path = folder.join(SEATS_FILE);
        let file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Seats::default()),
            Err(e) => {
                return Err(Error::new(format!(
                    "could not read {}: {e}",
                    path.display()
                )));
            }
        };
        // Read one byte past the limit, and no more, to tell a file
        // that is too big from one that just fits.
        let mut text = String::new();
        file.take(MAX_FILE as u64 + 1)
            .read_to_string(&mut text)
            .map_err(|e| Error::new(format!("could not read {}: {e}", path.display())))?;
        if text.len() > MAX_FILE {
            return Err(Error::new(format!(
                "{} is too big to be a seats file: over {} KiB",
                path.display(),
                MAX_FILE >> 10
            )));
        }
        let seats: Seats =
            toml::from_str(&text).map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
        for (i, seat) in seats.seats.iter().enumerate() {
            if seats.seats[..i].iter().any(|s| s.name == seat.name) {
                return Err(Error::new(format!(
                    "{}: two seats are called \"{}\"",
                    path.display(),
                    seat.name
                )));
            }
            if let Some(code) = &seat.invite
                && read_code(code).as_deref() != Some(code.as_str())
            {
                return Err(Error::new(format!(
                    "{}: seat \"{}\": \"{code}\" is not an invite code",
                    path.display(),
                    seat.name
                )));
            }
        }
        Ok(seats)
    }

    /// Writes the seats into a world's folder.
    pub fn save(&self, folder: &Path) -> Result<()> {
        let text = format!(
            "# The seats of an Olive Drab world: each player's place in it, on\n\
             # one side for good. An invite code takes a seat once; the player's\n\
             # client then keeps a token, of which this file keeps only a digest.\n\
             # `olive-drab world invite` adds a seat, or gives one a new code.\n\n\
             {}",
            toml::to_string(self).map_err(|e| Error::new(e.to_string()))?
        );
        replace(&folder.join(SEATS_FILE), &text)
    }

    /// Checks the seats against the world's scenario: each seat's units
    /// are units of its side.
    pub fn check(&self, scenario: &Scenario) -> Result<()> {
        for seat in &self.seats {
            for unit in &seat.units {
                if !scenario
                    .units
                    .iter()
                    .any(|u| u.id == *unit && u.side == seat.side)
                {
                    return Err(Error::new(format!(
                        "seat \"{}\": {} has no unit called {unit}",
                        seat.name, seat.side
                    )));
                }
            }
        }
        Ok(())
    }

    /// Adds a seat on `side` for `units`, or for all of its side's units
    /// if none are named, with a new invite code. Without a name, it is
    /// called after its side, such as `NATO 2`. Returns the seat's place
    /// and its invite code.
    pub fn add(
        &mut self,
        side: Side,
        units: Vec<String>,
        name: Option<String>,
    ) -> Result<(usize, String)> {
        let name = match name {
            Some(name) => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return Err(Error::new("a seat's name cannot be empty"));
                }
                if self.seats.iter().any(|s| s.name == name) {
                    return Err(Error::new(format!(
                        "there is a seat called \"{name}\" already"
                    )));
                }
                name
            }
            None => (1..)
                .map(|n| format!("{side} {n}"))
                .find(|n| self.seats.iter().all(|s| s.name != *n))
                .expect("some number is free"),
        };
        let code = self.fresh_code()?;
        self.seats.push(Seat {
            name,
            side,
            units,
            player: None,
            invite: Some(code.clone()),
            token_sha256: None,
        });
        Ok((self.seats.len() - 1, code))
    }

    /// Gives a seat a new invite code, for a player who lost their token
    /// or for a new player. Its old code and token stop working.
    pub fn reopen(&mut self, name: &str) -> Result<String> {
        let code = self.fresh_code()?;
        let seat = self
            .seats
            .iter_mut()
            .find(|s| s.name == name)
            .ok_or_else(|| Error::new(format!("there is no seat called \"{name}\"")))?;
        seat.invite = Some(code.clone());
        seat.token_sha256 = None;
        Ok(code)
    }

    /// Takes the seat an invite code is for, for a player: the code is
    /// used up, and the seat gets a new token. Returns the seat's place
    /// and the token, or `None` if no seat has that code.
    pub fn claim(&mut self, code: &str, player: Option<&str>) -> Result<Option<(usize, String)>> {
        let Some(code) = read_code(code) else {
            return Ok(None);
        };
        let Some(i) = self
            .seats
            .iter()
            .position(|s| s.invite.as_deref() == Some(code.as_str()))
        else {
            return Ok(None);
        };
        let token = new_token()?;
        let seat = &mut self.seats[i];
        seat.invite = None;
        seat.token_sha256 = Some(digest(&token));
        if let Some(player) = player.map(player_name).filter(|p| !p.is_empty()) {
            seat.player = Some(player);
        }
        Ok(Some((i, token)))
    }

    /// The seat a token takes, if any.
    pub fn by_token(&self, token: &str) -> Option<usize> {
        let d = digest(token.trim());
        self.seats
            .iter()
            .position(|s| s.token_sha256.as_deref() == Some(d.as_str()))
    }

    /// A new invite code, unlike any of the seats'.
    fn fresh_code(&self) -> Result<String> {
        loop {
            let code = invite_code()?;
            if self
                .seats
                .iter()
                .all(|s| s.invite.as_deref() != Some(code.as_str()))
            {
                return Ok(code);
            }
        }
    }
}

/// Random bytes from the system.
fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes)
        .map_err(|e| Error::new(format!("could not get random numbers: {e}")))?;
    Ok(bytes)
}

/// A new invite code: twelve letters of Crockford's base 32, in three
/// groups, such as `QF7M-2KXD-9TWB`: 60 random bits.
pub fn invite_code() -> Result<String> {
    let n = u64::from_le_bytes(random::<8>()?);
    let mut code = String::with_capacity(CODE_LEN + 2);
    for i in 0..CODE_LEN {
        if i > 0 && i % 4 == 0 {
            code.push('-');
        }
        let five = (n >> (5 * i)) & 31;
        code.push(char::from(CODE_LETTERS[five as usize]));
    }
    Ok(code)
}

/// Reads an invite code as a person might type it: in any case, with or
/// without the dashes, and with I or L for 1 and O for 0. Returns it as
/// the world writes it, or `None` if it cannot be one.
pub fn read_code(text: &str) -> Option<String> {
    let mut letters = Vec::new();
    for c in text.trim().chars() {
        let c = match c.to_ascii_uppercase() {
            '-' | ' ' => continue,
            'I' | 'L' => '1',
            'O' => '0',
            c if c.is_ascii() && CODE_LETTERS.contains(&(c as u8)) => c,
            _ => return None,
        };
        letters.push(c);
    }
    if letters.len() != CODE_LEN {
        return None;
    }
    let mut code = String::with_capacity(CODE_LEN + 2);
    for (i, c) in letters.into_iter().enumerate() {
        if i > 0 && i % 4 == 0 {
            code.push('-');
        }
        code.push(c);
    }
    Some(code)
}

/// A new token: 32 random bytes, as 64 hexadecimal digits.
fn new_token() -> Result<String> {
    Ok(hex(&random::<32>()?))
}

/// A token's SHA-256 digest, as hexadecimal digits: what the world keeps
/// of it.
pub fn digest(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A player's name as a seat keeps it: without control characters, and
/// at most [`NAME_MAX`] characters.
pub fn player_name(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(NAME_MAX)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_codes_are_random_and_read_as_typed() {
        let a = invite_code().expect("a code");
        let b = invite_code().expect("a code");
        assert_ne!(a, b);
        assert_eq!(a.len(), 14);
        assert_eq!(read_code(&a).as_deref(), Some(a.as_str()));
        assert_eq!(
            read_code(" qf7m 2kxd 9twb ").as_deref(),
            Some("QF7M-2KXD-9TWB")
        );
        assert_eq!(read_code("QF7M2KXD9TWB").as_deref(), Some("QF7M-2KXD-9TWB"));
        assert_eq!(
            read_code("oil0-0000-0000").as_deref(),
            Some("0110-0000-0000")
        );
        assert_eq!(read_code("QF7M-2KXD-9TW"), None);
        assert_eq!(read_code("QF7M-2KXD-9TWU"), None);
        assert_eq!(read_code("QF7M-2KXD-9TWB-0"), None);
    }

    #[test]
    fn an_invite_code_takes_a_seat_once_and_its_token_takes_it_again() {
        let mut seats = Seats::default();
        let (i, code) = seats
            .add(
                Side::Nato,
                vec!["N1".into(), "N2".into()],
                Some("A Company".into()),
            )
            .expect("added");
        let (j, other) = seats.add(Side::Russia, Vec::new(), None).expect("added");
        assert_eq!(seats.seats[j].name, "Russia 1");
        assert!(seats.seats[i].commands("N2") && !seats.seats[i].commands("N3"));
        assert!(seats.seats[j].commands("R7"));

        let typed = code.to_lowercase().replace('-', " ");
        let (seat, token) = seats
            .claim(&typed, Some("  Alex\u{1b}[31m  "))
            .expect("claimed")
            .expect("a seat");
        assert_eq!(seat, i);
        assert_eq!(seats.seats[i].player.as_deref(), Some("Alex[31m"));
        assert_eq!(seats.seats[i].invite, None);
        assert_eq!(seats.seats[i].token_sha256, Some(digest(&token)));
        assert_eq!(seats.by_token(&token), Some(i));
        assert_eq!(seats.claim(&code, None).expect("no error"), None, "used up");
        assert_eq!(seats.by_token("not a token"), None);
        assert_eq!(seats.by_token(&other), None, "a code is not a token");

        // A new code for the seat ends its token.
        let again = seats.reopen("A Company").expect("reopened");
        assert_eq!(seats.by_token(&token), None);
        assert_ne!(again, code);
        assert!(seats.reopen("B Company").is_err());
        assert!(
            seats
                .add(Side::Nato, Vec::new(), Some("A Company".into()))
                .is_err()
        );
    }

    #[test]
    fn seats_come_back_as_saved_and_a_huge_file_is_refused() {
        let folder =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-scratch/server/seats");
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("a scratch folder");
        assert_eq!(Seats::load(&folder).expect("no file yet"), Seats::default());

        let mut seats = Seats::default();
        seats
            .add(Side::Nato, vec!["N1".into()], Some("A Company".into()))
            .expect("added");
        seats.add(Side::Russia, Vec::new(), None).expect("added");
        seats.save(&folder).expect("saved");
        assert_eq!(Seats::load(&folder).expect("read back"), seats);

        // A file that just fits is read; one byte more is refused.
        let comment = |bytes: usize| format!("#{}\n", "x".repeat(bytes - 2));
        std::fs::write(folder.join(SEATS_FILE), comment(MAX_FILE)).expect("written");
        assert_eq!(Seats::load(&folder).expect("fits"), Seats::default());
        std::fs::write(folder.join(SEATS_FILE), comment(MAX_FILE + 1)).expect("written");
        let e = Seats::load(&folder).expect_err("too big");
        assert!(e.to_string().contains("too big to be a seats file"), "{e}");
    }
}
