# The iPhone app

purlis's client on a phone (#9910, milestone M82 · Phone inbox; the spec is
[`docs/phone-inbox.md`](../docs/phone-inbox.md)). It is a thin native shell that shows the window's
own interface from its bundle, and a bridge to the client protocol's Rust. For now it shows an
empty inbox and the client protocol it speaks. Pairing (#9911) and the live link to a home (#9912)
come next. [`TRIAL.md`](TRIAL.md) is what the trial that came before it found (#9761).

| Where | What |
|---|---|
| `web/` | The page. It is built from the window's own theme, stylesheet and component families in `app/src`, with an entry and a layout of its own |
| `bridge/` | The Rust that Swift calls: pure functions over `crates/client-protocol`. A Cargo workspace of its own, so the desktop's build, lint and tests never reach it |
| `App/` | The Swift shell: one web view over the page in the bundle, and a closed list of questions the page may ask (`Bridge.swift`) |
| `Tests/` | Unit tests of the native half: the bridge's answers, from Rust |
| `UITests/` | The app as a person meets it, on a simulator |
| `build.sh` | Makes `dist/`: the page and its licence notices, the launch screen's colour, the Rust library and the Swift that UniFFI generates |
| `test.sh` | Runs every test of the app, the last ones on a simulator of its own. CI's `ios` job runs it |
| `launch-ground.mjs` | Writes the launch screen's colour from the theme's data file, so no colour is written here |

## Build and test it

It needs a Mac with Xcode and an iOS simulator (Xcode > Settings > Components), the Rust target
`aarch64-apple-ios-sim` (`rustup target add aarch64-apple-ios-sim`), and `npm ci` run in `app/`.
Then, in Terminal:

```sh
sh ios/test.sh
```

To run it from Xcode instead, run `sh ios/build.sh` first, then open `ios/Purlis.xcodeproj`.
`build.sh aarch64-apple-ios` builds the library for a real iPhone. Signing for one is #9762: the
project names no team, and CI builds for the simulator alone.

## The C interface, and its `unsafe`

The calls between Swift and Rust are [UniFFI](https://mozilla.github.io/uniffi-rs/)'s. It
generates the C interface and the Swift, so no `unsafe` is written here. Its macros expand to
`unsafe` code inside `bridge/` alone. That is the eighth exception to the `unsafe` rule, by the
operator's ruling of 2026-12-19 (`CLAUDE.md`), and nothing wider:
`crates/purlis-core/tests/it/seven_unsafe_blocks.rs` reads every Rust file under `ios/` and fails
on `unsafe` written by hand there, and on UniFFI used by any crate but `bridge/`.

## What keeps the page in the bundle

- The page is served from the bundle under the app's own scheme, and the web view goes to no
  other address.
- Its content policy allows no connection, and no script but the bundle's. The network will be
  Rust's (#9912), never the page's.
- Nothing the page keeps outlives the app's run.

## Licences

`build.sh` writes the notices of every crate and npm package the app ships into the bundle, as
`web/THIRD-PARTY-NOTICES` (`node tools/third-party-notices.mjs --phone`). A package with no
licence text stops the build.
