# The iPhone app

purlis's client on a phone (#9910, milestone M82 · Phone inbox; the spec is
[`docs/phone-inbox.md`](../docs/phone-inbox.md)). It is a thin native shell that shows the window's
own interface from its bundle, and a bridge to the client protocol's Rust. It pairs with a computer
(#9911) and shows an empty inbox. The live link to a home (#9912) comes next.
[`TRIAL.md`](TRIAL.md) is what the trial that came before it found (#9761).

| Where | What |
|---|---|
| `web/` | The page. It is built from the window's own theme, stylesheet and component families in `app/src`, with an entry and a layout of its own |
| `bridge/` | The Rust that Swift calls: functions over `crates/client-protocol`, and the phone's own copy of the pairing link (`pairing.rs`, `link.rs`, `websocket.rs`), tested against the home's own end. A Cargo workspace of its own, so the desktop's build, lint and tests never reach it |
| `App/` | The Swift shell: one web view over the page in the bundle, a closed list of questions the page may ask (`Bridge.swift`), the camera that reads a pairing code (`Scanner.swift`), the keys (`Keys.swift`) and the pairing's connection (`Pairer.swift`) |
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
- Its content policy allows no connection, and no script but the bundle's. The network is the
  native half's, never the page's.

## Pairing

As ADR 0136 §4 has it. The page asks `pair`; Swift scans the code (`Scanner.swift`), and Rust reads
it, so the pairing code stays in Rust, and a code naming an address outside a private network is
refused before a key is made. Swift then makes a key set for that computer and keeps it aside
before it connects (`Keys.swift`): the link key in the Keychain, on this device only, and the
device and signing keys in the Secure Enclave, the signing key usable only after the phone's
unlock. Swift carries the connection with Network's TCP, never over a cellular network
(`Pairer.swift`); every byte on it is Rust's `Pairing`: the WebSocket upgrade, the hello, Noise
`XKpsk0` and the sealed frames. The page hears the six digits only once the computer waits for
them, then `paired` or why not. Only a pairing that pairs takes the place of the one the phone
had; one that does not forgets its own key set, unless the phone introduced itself and the
connection ended before the computer said, when the set is kept for #9912's ordinary link to find
out (ADR 0136 §4, step 10). Remove pairing forgets it on the phone; the computer
keeps its record until the person removes it there, and the signed removal over the link is
#9912's.
- Nothing the page keeps outlives the app's run.

## Licences

`build.sh` writes the notices of every crate and npm package the app ships into the bundle, as
`web/THIRD-PARTY-NOTICES` (`node tools/third-party-notices.mjs --phone`). A package with no
licence text stops the build.
