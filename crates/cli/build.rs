// SPDX-License-Identifier: AGPL-3.0-or-later
//! Builds the replay viewer, crates/viewer, for WebAssembly, so that every
//! replay page can carry it (see src/replay.rs).
//!
//! It calls rustc itself: the viewer has no dependencies, and a second
//! cargo inside this build would wait for the lock this one holds. It runs
//! the rustc beside the cargo that compiled this script, which is the
//! build's own toolchain even when `rustc` is not on the path, or else the
//! `rustc` on the path. It does not run the compiler that the RUSTC
//! environment variable names, so that no variable read while the script
//! runs can choose the program it starts. The repository's
//! rust-toolchain.toml asks rustup for the WebAssembly target.
//!
//! The viewer's panic messages name its files by their place in the
//! repository, crates/viewer/src, and not by the folder the build ran in,
//! because replay pages get shared.

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, exit};

fn main() {
    let viewer = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../viewer/src");
    println!("cargo::rerun-if-changed={}", viewer.display());
    let Some(out) = env::var_os("OUT_DIR").map(PathBuf::from) else {
        eprintln!("Cargo did not say where to put the replay viewer (OUT_DIR).");
        exit(1);
    };
    let beside_cargo =
        Path::new(env!("CARGO")).with_file_name(format!("rustc{}", env::consts::EXE_SUFFIX));
    let rustc = if beside_cargo.is_file() {
        beside_cargo.as_path()
    } else {
        Path::new("rustc")
    };
    let mut remap = OsString::from("--remap-path-prefix=");
    remap.push(&viewer);
    remap.push("=crates/viewer/src");
    let built = Command::new(rustc)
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
        .arg(remap)
        .arg(viewer.join("lib.rs"))
        .arg("-o")
        .arg(out.join("viewer.wasm"))
        .status();
    match built {
        Ok(status) if status.success() => {}
        Ok(_) => {
            eprintln!(
                "Could not build the replay viewer for WebAssembly with {}. If it says the \
                 wasm32-unknown-unknown target may not be installed, run \
                 `rustup target add wasm32-unknown-unknown` for this build's toolchain.",
                rustc.display()
            );
            exit(1);
        }
        Err(e) => {
            eprintln!(
                "Could not run rustc to build the replay viewer: {e}. The build looks for \
                 {}, beside the cargo that runs it, and then for `rustc` on the path; it \
                 does not run the compiler that RUSTC names. Put that toolchain's rustc on \
                 the path, or install Rust with rustup (https://rustup.rs).",
                beside_cargo.display()
            );
            exit(1);
        }
    }
}
