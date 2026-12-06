// SPDX-License-Identifier: AGPL-3.0-or-later
//! The changes the viewer sends the page, in one batch of text.
//!
//! Each change is a record: a code, the id of the element it changes and
//! what to change. Fields are separated by U+001F and records by U+001E.
//! The loader in `replay.html` applies them in order:
//!
//! | Code | Fields | The loader |
//! |---|---|---|
//! | `h` | id, HTML | sets the element's HTML |
//! | `t` | id, text | sets its text |
//! | `a` | id, name, value | sets an attribute |
//! | `r` | id, name | removes an attribute |
//! | `c` | id, class, `1` or `0` | adds or removes a class |
//! | `v` | id, value | sets a form control's value |
//! | `s` | id, property, value | sets a style property |
//! | `k` | id | scrolls the log box so that the line shows |
//!
//! The viewer remembers what it last sent for each element and sends a
//! change only when it differs, until it rebuilds the elements.

use std::collections::HashMap;

/// Between the fields of a change.
pub const FIELD: char = '\u{1f}';
/// Between changes.
pub const RECORD: char = '\u{1e}';

#[derive(Default)]
pub struct Ops {
    out: String,
    /// What was last sent, by element and what it sets.
    sent: HashMap<String, String>,
}

impl Ops {
    fn push(&mut self, fields: &[&str]) {
        if !self.out.is_empty() {
            self.out.push(RECORD);
        }
        for (i, field) in fields.iter().enumerate() {
            if i > 0 {
                self.out.push(FIELD);
            }
            // A field can't hold the separators themselves.
            if field.contains([FIELD, RECORD]) {
                self.out.push_str(&field.replace([FIELD, RECORD], " "));
            } else {
                self.out.push_str(field);
            }
        }
    }

    /// Whether `value` differs from what was last sent under `key`, which
    /// it then becomes.
    fn changes(&mut self, key: String, value: &str) -> bool {
        if self.sent.get(&key).is_some_and(|v| v == value) {
            return false;
        }
        self.sent.insert(key, value.to_string());
        true
    }

    pub fn html(&mut self, id: &str, html: &str) {
        if self.changes(format!("{id}{FIELD}h"), html) {
            self.push(&["h", id, html]);
        }
    }

    pub fn text(&mut self, id: &str, text: &str) {
        if self.changes(format!("{id}{FIELD}t"), text) {
            self.push(&["t", id, text]);
        }
    }

    pub fn attr(&mut self, id: &str, name: &str, value: &str) {
        if self.changes(format!("{id}{FIELD}a{name}"), value) {
            self.push(&["a", id, name, value]);
        }
    }

    pub fn remove(&mut self, id: &str, name: &str) {
        self.sent.remove(&format!("{id}{FIELD}a{name}"));
        self.push(&["r", id, name]);
    }

    pub fn class(&mut self, id: &str, class: &str, on: bool) {
        let on = if on { "1" } else { "0" };
        if self.changes(format!("{id}{FIELD}c{class}"), on) {
            self.push(&["c", id, class, on]);
        }
    }

    pub fn value(&mut self, id: &str, value: &str) {
        if self.changes(format!("{id}{FIELD}v"), value) {
            self.push(&["v", id, value]);
        }
    }

    pub fn style(&mut self, id: &str, property: &str, value: &str) {
        if self.changes(format!("{id}{FIELD}s{property}"), value) {
            self.push(&["s", id, property, value]);
        }
    }

    pub fn keep(&mut self, id: &str) {
        self.push(&["k", id]);
    }

    /// Forgets what was sent: the elements are about to be rebuilt.
    pub fn forget(&mut self) {
        self.sent.clear();
    }

    /// The batch so far, which starts a new one.
    pub fn take(&mut self) -> String {
        std::mem::take(&mut self.out)
    }
}

/// The changes in a batch, each as its fields: how the loader reads it.
pub fn split(batch: &str) -> impl Iterator<Item = Vec<&str>> {
    batch
        .split(RECORD)
        .filter(|r| !r.is_empty())
        .map(|r| r.split(FIELD).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_are_sent() {
        let mut ops = Ops::default();
        ops.attr("u0-mk", "visibility", "visible");
        ops.attr("u0-mk", "visibility", "visible");
        ops.text("clock", "D1 08:00");
        ops.class("ev3", "later", true);
        ops.class("ev3", "later", true);
        let batch = ops.take();
        let changes: Vec<_> = split(&batch).collect();
        assert_eq!(
            changes,
            [
                vec!["a", "u0-mk", "visibility", "visible"],
                vec!["t", "clock", "D1 08:00"],
                vec!["c", "ev3", "later", "1"],
            ]
        );
        ops.attr("u0-mk", "visibility", "visible");
        assert_eq!(ops.take(), "");
        ops.forget();
        ops.attr("u0-mk", "visibility", "visible");
        assert_eq!(split(&ops.take()).count(), 1);
    }

    #[test]
    fn a_separator_in_the_data_cannot_break_a_change() {
        let mut ops = Ops::default();
        ops.text("name", "a\u{1e}b\u{1f}c");
        ops.keep("ev1");
        let batch = ops.take();
        let changes: Vec<_> = split(&batch).collect();
        assert_eq!(changes, [vec!["t", "name", "a b c"], vec!["k", "ev1"]]);
    }
}
