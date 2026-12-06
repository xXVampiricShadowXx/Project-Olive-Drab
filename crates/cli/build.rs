// SPDX-License-Identifier: AGPL-3.0-or-later
//! Builds the replay viewer, crates/viewer, for WebAssembly, so that every
//! replay page can carry it (see src/replay.rs).
//!
//! It calls rustc itself: the viewer has no dependencies, and a second
//! cargo inside this build would wait for the lock this one holds. It runs
//! the `rustc` on the path, not one named by an environment variable such
//! as RUSTC, so that nothing in the environment can choose the program it
//! runs. Under rustup that is the same toolchain as the build's, and the
//! repository's rust-toolchain.toml asks rustup for the WebAssembly target.

use std::env;
use std::path::PathBuf;
use std::process::{Command, exit};

fn main() {
    let viewer = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../viewer/src");
    println!("cargo::rerun-if-changed={}", viewer.display());
    let Some(out) = env::var_os("OUT_DIR").map(PathBuf::from) else {
        eprintln!("Cargo did not say where to put the replay viewer (OUT_DIR).");
        exit(1);
    };
    let built = Command::new("rustc")
        .args([
            "--edition=2024",
            "--crate-type=cdylib",
            "--crate-name=olive_drab_viewer",
            "--target=wasm32-unknown-unknown",
            "-Copt-level=z",
            "-Clto",
            "-Ccodegen-units=1",
            "-Cpanic=abort",
            "-Cstrip=symbols",
        ])
        .arg(viewer.join("lib.rs"))
        .arg("-o")
        .arg(out.join("viewer.wasm"))
        .status();
    match built {
        Ok(status) if status.success() => {}
        Ok(_) => {
            eprintln!(
                "Could not build the replay viewer for WebAssembly. If rustc says the \
                 wasm32-unknown-unknown target may not be installed, run \
                 `rustup target add wasm32-unknown-unknown`."
            );
            exit(1);
        }
        Err(e) => {
            eprintln!("Could not run rustc to build the replay viewer: {e}");
            exit(1);
        }
    }
}
