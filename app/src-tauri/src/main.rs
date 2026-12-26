// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // First: the release build unwinds so an Objective-C exception can reach NSApplication,
    // and a Rust panic, on any thread, still ends the process (`panicend`).
    #[cfg(not(debug_assertions))]
    purlis_core::panicend::fatal();
    // Which commit this is, before the window or its session host says so to the other (#10478).
    #[cfg(unix)]
    purlis_app_lib::ownbuild::built_from(option_env!("GITHUB_SHA"));
    // Started again as the app's crash handler (#5691): serve until the app ends, and exit,
    // before anything of the app starts.
    purlis_app_lib::nativecrash::serve_if_asked();
    // Started as purlis's own wrap of a chat on Linux (#1040), the hidden `_sandbox`: become it
    // before anything of the app starts, so the program that starts a chat can wrap it. Each
    // call its supervisor refuses is told to the app as the chat's sandbox block (#2344).
    if let Some(code) =
        purlis_linux_sandbox::serve_if_asked_telling(purlis_core::sandboxblock::supervised::teller)
    {
        std::process::exit(code);
    }
    // Started again by the session host as a browser engine's keeper (#2012): keep its process
    // group and never return, before anything of the app starts.
    #[cfg(unix)]
    purlis_core::browsers::keep_if_asked();
    // Started again by the window as its session host (#1997): serve until the window closes
    // its end, before anything of the app starts. The same binary, so the Keychain sees the
    // same program and asks nothing (ADR 0068 §1, amended 2026-10-14).
    #[cfg(unix)]
    if let Some(code) = purlis_app_lib::serve_as_the_session_host_if_asked() {
        std::process::exit(code);
    }
    // Started by the service manager as the session host's login item (FD-17): serve until
    // told to quit, before anything of the app starts.
    #[cfg(unix)]
    if let Some(code) = purlis_app_lib::serve_as_a_login_item_if_asked() {
        std::process::exit(code);
    }
    // Started again as the bounded reader of a branch (FM-4, D-88h): answer one question and
    // exit, before anything of the app starts.
    if let Some(code) = purlis_core::files::serve_if_asked() {
        std::process::exit(code);
    }
    // Started by the sweep's queue as a deleting child (A4.1, #8159), where the app's binary is
    // the one running the queue: delete what the mark's record allows, and exit.
    #[cfg(unix)]
    if let Some(code) = purlis_core::sweep::child::delete_if_asked() {
        std::process::exit(code);
    }
    // Started again by git as purlis's credential helper, for a git the window runs (#752):
    // answer git from the forge account store and exit.
    if let Some(code) = purlis_core::forge::gitcredential::serve_if_asked() {
        std::process::exit(code);
    }
    // Started again by the `charter` command to write one keyring item, so the item is this
    // binary's and charter's app alone reads it without asking (ruling V90a).
    if let Some(code) = purlis_core::secrets::keyhold::serve_if_asked() {
        std::process::exit(code);
    }
    purlis_core::secrets::keyhold::this_process_is_the_app();
    purlis_app_lib::run()
}
