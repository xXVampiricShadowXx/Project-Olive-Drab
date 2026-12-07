// SPDX-License-Identifier: AGPL-3.0-or-later
//! The viewer's side of the page: the WebAssembly functions the loader in
//! `replay.html` calls, and the page's functions the viewer calls.
//!
//! Rust counts both as unsafe code: an exported function has a fixed name
//! that nothing else may take, and Rust can't check the page's functions.
//! This is the only file that allows it, and it does nothing else unsafe.
//! The page writes text for the viewer into the buffer `input` hands it,
//! and reads the viewer's changes straight from its memory during `apply`.

#![allow(unsafe_code)]

use std::cell::RefCell;

use crate::App;

#[link(wasm_import_module = "env")]
unsafe extern "C" {
    /// Applies a batch of changes: `len` bytes of text at `ptr`.
    safe fn apply(ptr: usize, len: usize);
    /// Asks for `frame` on the next animation frame.
    safe fn request_frame();
    /// The page's clock, in milliseconds.
    safe fn now() -> f64;
    /// Reports a failure: `len` bytes of text at `ptr`.
    safe fn fail(ptr: usize, len: usize);
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn send(ops: &str) {
    if !ops.is_empty() {
        apply(ops.as_ptr() as usize, ops.len());
    }
}

fn report(message: &str) {
    fail(message.as_ptr() as usize, message.len());
}

/// The text the page wrote into the input buffer.
fn input_text(len: usize) -> String {
    INPUT.with_borrow(|b| String::from_utf8_lossy(&b[..len.min(b.len())]).into_owned())
}

/// Runs `f` on the viewer, then sends the page its changes and asks for a
/// frame if one is wanted. The viewer is not borrowed while the page runs.
fn run(f: impl FnOnce(&mut App)) {
    let (ops, frame) = APP.with_borrow_mut(|app| match app {
        Some(app) => {
            f(app);
            (app.take_ops(), app.wants_frame())
        }
        None => (String::new(), false),
    });
    send(&ops);
    if frame {
        request_frame();
    }
}

/// Room for `len` bytes of text, which the page writes before it calls
/// `init` or `act`.
#[unsafe(no_mangle)]
pub extern "C" fn input(len: usize) -> *mut u8 {
    INPUT.with_borrow_mut(|b| {
        b.clear();
        b.resize(len, 0);
        b.as_mut_ptr()
    })
}

/// Starts the viewer on the replay's data, `len` bytes in the input
/// buffer, with the map box `width` by `height` CSS pixels.
#[unsafe(no_mangle)]
pub extern "C" fn init(len: usize, width: f64, height: f64) {
    std::panic::set_hook(Box::new(|info| {
        report(&format!("The replay viewer failed: {info}"))
    }));
    match App::new(&input_text(len), width, height) {
        Ok(mut app) => {
            let ops = app.take_ops();
            APP.with_borrow_mut(|a| *a = Some(app));
            send(&ops);
        }
        Err(e) => report(&format!("The replay's data could not be read: {e}")),
    }
}

/// A click or key, named in `len` bytes of the input buffer: see
/// [`App::act`].
#[unsafe(no_mangle)]
pub extern "C" fn act(len: usize) {
    let action = input_text(len);
    let at = now();
    run(|app| app.act(&action, at));
}

#[unsafe(no_mangle)]
pub extern "C" fn frame(at: f64) {
    run(|app| app.frame(at));
}

#[unsafe(no_mangle)]
pub extern "C" fn scrub(t: f64) {
    run(|app| app.scrub(t));
}

#[unsafe(no_mangle)]
pub extern "C" fn speed(speed: f64) {
    run(|app| app.set_speed(speed));
}

#[unsafe(no_mangle)]
pub extern "C" fn pointer(kind: u32, id: i32, x: f64, y: f64) {
    run(|app| app.pointer(kind, id, x, y));
}

#[unsafe(no_mangle)]
pub extern "C" fn wheel(dy: f64, x: f64, y: f64) {
    run(|app| app.wheel(dy, x, y));
}

#[unsafe(no_mangle)]
pub extern "C" fn resize(width: f64, height: f64) {
    run(|app| app.resize(width, height));
}
