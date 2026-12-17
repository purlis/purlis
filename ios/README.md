# The iPhone trial

The smallest app that answers #9761: can purlis's web interface run inside a thin iPhone app, and
call the client protocol's Rust? It shows a fixed sample inbox. It does not pair, connect or send
anything.

| Where | What |
|---|---|
| `web/` | The page. It is built from the window's own theme, stylesheet and component families in `app/src`, with an entry and a layout of its own |
| `bridge/` | The Rust that Swift calls: pure functions over `crates/client-protocol`. A Cargo workspace of its own, so the desktop's build, lint and tests never reach it |
| `App/` | The Swift shell: one web view over the page in the bundle, a closed list of questions the page may ask, and a P-256 key in the Secure Enclave or the Keychain |
| `UITests/` | Real presses and swipes on the page |
| `build.sh` | Makes `build/`: the page, the Rust library and the Swift that UniFFI generates |
| `run-trial.sh` | Builds the app, runs it on a simulator of its own and writes what it measured |

## Run it

It needs Xcode with an iOS simulator (Xcode > Settings > Components), the Rust target
`aarch64-apple-ios-sim`, and `npm ci` run in `app/`. Then, in Terminal:

```sh
sh ios/run-trial.sh
```

It writes `ios/build/results/results.txt`, with pictures beside it.

## The C interface

The calls between Swift and Rust are [UniFFI](https://mozilla.github.io/uniffi-rs/)'s. It
generates the C interface and the Swift, so no `unsafe` is written here. Its macros do expand to
`unsafe` code, inside `bridge/` alone. cbindgen was the other choice, and would have us write the
exported functions and their pointers by hand.

## What keeps the page in the bundle

- The page is served from the bundle under the app's own scheme, and the web view goes to no
  other address.
- Its content policy allows no connection, and no script but the bundle's.
