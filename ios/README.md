# The iPhone app

purlis's client on a phone (#9910, milestone M82 · Phone inbox; the spec is
[`docs/phone-inbox.md`](../docs/phone-inbox.md)). It is a thin native shell that shows the window's
own interface from its bundle, and a bridge to the client protocol's Rust. It pairs with a computer
(#9911), then shows what that computer waits on, live, and sends the person's answers, messages
and stops (#9912).
[`TRIAL.md`](TRIAL.md) is what the trial that came before it found (#9761). The full app it grows
into is designed in [`docs/phone-app-design.md`](../docs/phone-app-design.md) (#9915).

| Where | What |
|---|---|
| `web/` | The page. It is built from the window's own theme, stylesheet and component families in `app/src`, with an entry and a layout of its own |
| `bridge/` | The Rust that Swift calls: functions over `crates/client-protocol`, the phone's own copy of the pairing link (`pairing.rs`, `link.rs`, `websocket.rs`) and of a paired phone's link (`phone_link.rs`), and its client of the home (`client.rs`), each tested against the home's own end; and this phone's own Usage data (`usage_data.rs`). A Cargo workspace of its own, so the desktop's build, lint and tests never reach it |
| `App/` | The Swift shell: one web view over the page in the bundle, a closed list of questions the page may ask (`Bridge.swift`), the camera that reads a pairing code (`Scanner.swift`), the keys (`Keys.swift`), the pairing's connection (`Pairer.swift`), the live link (`Linker.swift`), and Usage data's folder and HTTP client (`UsageData.swift`) |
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
`build.sh aarch64-apple-ios` builds the library for a real iPhone. The project names no team, and
CI builds for the simulator alone; [Try it on your own iPhone](#try-it-on-your-own-iphone) signs it
with yours.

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
device and approval keys in the Secure Enclave, the approval key usable only after Face ID or Touch
ID, and never after the passcode in its place. A phone with neither set up makes no approval key, and
pairs as reading only. Swift carries the connection with Network's TCP, never over a cellular network
(`Pairer.swift`); every byte on it is Rust's `Pairing`: the WebSocket upgrade, the hello, Noise
`XKpsk0` and the sealed frames. The page hears the six digits only once the computer waits for
them, then `paired` or why not. Only a pairing that pairs takes the place of the one the phone
had, and one with the same computer takes the old record's place there too; one that does not forgets its own key set, unless the phone introduced itself and the
connection ended before the computer said, when the set is kept for #9912's ordinary link to find
out (ADR 0136 §4, step 10). A pairing that pairs, and Remove pairing, forget every other key set
kept aside for that computer, so a removed pairing never comes back. Keychain items are updated in
place.
- Nothing the page keeps outlives the app's run.

## The live link

As ADR 0135 and ADR 0136 §3 and §6 have it (#9912). While the app is in front, `Linker.swift` keeps
a connection to the computer, at the address it pinned and, every other try, by its Bonjour name;
after a lost link it tries again, waiting longer each time up to half a minute. Every byte on it is
Rust's `Client`: the WebSocket asking for `purlis-phone.1`, the hello, Noise `XK` to the key pinned
at pairing, the device key's signature over the handshake (no unlock), then the client protocol.

- **The view.** Rust follows from the cursor it read to, applies each change, and hands the page
  the whole snapshot each time it moves. While the computer cannot be reached, the page keeps the
  last one and the layout says so, and offers only what allows nothing (below). A link that hears nothing for 30 seconds
  is taken as gone.
- **A short switch to another app keeps the link** (#10363), for 25 seconds at most. iOS gives an app
  that asks for it about 30 seconds in the background and promises none, so the link is also closed
  as iOS ends the time early. While behind, the computer is heard and its pings answered, but
  nothing is sent by itself, and the page is told what came once the app is in front. A screen
  watched ends as the app leaves the front. After the close, coming back connects again and goes on
  from the cursor. iOS tells an app nothing of the lock itself: the link is closed as iOS says the
  phone's protected files are about to lock, which comes some time after.
- **An action.** The page names what it acts on; Rust makes the action from its own view, so the
  words the unlock asks for, and the bytes the approval key signs, are the computer's. An Allow, a
  start, a message and Remove pairing ask for Face ID or Touch ID; a Deny and a stop do not. Each action
  keeps its id until its outcome comes, and goes again under it on the next link, once the
  computer has had its settle time. An Allow, a message, a stop and Remove pairing are made only
  while the computer is reached, and one with no outcome after five minutes, linked or not, is
  dropped and the page told: an Allow is never queued (ADR 0135 §4, ruled in #9775).
- **What the phone approves with** (ADR 0136 as amended 2026-12-26). `Biometrics.swift` looks at how
  Face ID or Touch ID stands and asks for it; Rust's `approval.rs` says from the computer's snapshot
  which key signs, which one goes, and why the phone is reading only. A phone paired before approval
  keys makes a new one as the person chooses **Continue**, and signs with the old one until someone
  presses **Use this key** at the computer. A key that ended with the enrolled face or fingerprints is
  reported to the computer, and the phone pairs again.
- **A Deny or a reply is kept for a day** (#9765). Made with or without signal, it waits for its
  outcome for up to 24 hours by the phone's clock, through a close of the app: Rust says what it
  keeps, and Swift writes it in a Keychain item of the pairing's key set (`<key set>/kept`, on
  this device only, never synced), so removing the pairing on the phone deletes it, and a computer
  that says it no longer knows the phone empties it. It is sent on the next link the app makes
  while in front. It names its ask and the digest it was shown with, so the computer lands it only
  on that ask as it was read, and once, by its id; one ask has at most one answer waiting. Where
  it waited for a link, what it came to is kept as long, so the Inbox's *Answers sent later* says
  it after the app opens again: sent, already answered (and where), changed, gone, or not sent
  within 24 hours.
- **Remove pairing** sends the signed `remove_this_phone` where the computer is reached, then
  forgets the pairing here. The page says whether the computer removed the phone, could not be
  reached (or gave no outcome in 15 seconds), or was reached and did not confirm it; in the last
  two, the computer keeps the phone until the person removes it there.
- **A pairing that introduced itself and heard nothing** is tried on an ordinary link where the
  phone has no pairing for that computer (ADR 0136 §4, step 10), and becomes the pairing if it is
  let in, when the phone shows it as paired and offers Remove pairing. It never takes the place of
  a pairing the phone has, and none is tried while a pairing is under way, whose own key set is
  kept aside until it pairs. Such a phone never heard its own device id, so it reads but cannot
  act until it pairs again, and its Remove pairing says the computer did not confirm it.
- **A close at the link's first message** may be another computer at the address or a link cut
  short, so it is tried again, by address and Bonjour name in turn; only three in a row say the
  computer no longer takes this phone's key. A pairing whose link key is gone says so.
- **Not yet:** a chat's report, changes and screen (#9913), starting a chat, replies and marks.

## Settings

The computer button at the top of a tab opens Settings (#10101, `app/src/phone/Settings.tsx`): each
paired computer with how it stands and its own **Remove pairing**, **Add a computer**, the theme,
and the app's version and client protocol.

- **The phone may be paired with several computers, and this version links to one**, the first it
  was paired with; showing them all together is #10097. Settings says which. Removing that one goes
  on to the next; removing another leaves the link as it is. A computer not linked now is not told,
  so Settings says to remove the phone there too.
- **A pairing stays until it is removed.** A code for a paired computer under the same key pairs it
  again in its place and under its name; under another key it is refused before anything is made or
  sent (`Keys.pair`, `Pairer.pair`). The computers are kept in order by a counter, not the clock.
- **A removal says it is done only once all the phone kept of the pairing is deleted.** Otherwise
  the computer stays listed, to be removed again. What waited for that computer's answer is told
  that no one can say what came of it.
- **The theme** is kept in the app's defaults (`Look.swift`). *Same as the phone* is Purlis in the
  iPhone's light or dark; a named theme is drawn dark.
- **Not yet:** notifications and quiet on this phone (#9767).

## Usage data

The phone asks for itself whether it may send Usage data, and sends for itself (#10713, ADR 0083 as
amended 2027-01-01). No computer is told of it or needed for it.

- **Rust decides and Swift carries.** `bridge/src/usage_data.rs` holds the crate the computer uses,
  `purlis-usage-data`. `App/UsageData.swift` gives it a folder that is in no backup and the system's
  HTTP client, and looks for a send that is due while the app is in front.
- **Settings shows it, on or off, and opens its page** (`app/src/phone/UsageDataPage.tsx`, #10714): the
  answer, what waits and every send as its exact bytes, and the ID to have it deleted. That page is
  also reached with no computer in reach, and with none paired once an answer was given.
- **The page asks four things** (`Bridge.swift`): what is held, to keep an answer, and to count that
  changes were opened or that the person got stuck.
- **A build that can send** is for a real iPhone, in Xcode's **Release** configuration, over a Rust
  library built with the key: `PURLIS_USAGE_DATA_KEY` set for `sh ios/build.sh aarch64-apple-ios`. No
  workflow builds one yet. The key's rules are in
  [`docs/updating.md`](../docs/updating.md), and the same guard stops this build while the privacy
  notice is unfinished. Every other build, the simulator's included, does not ask and cannot send.
- **What the App Store is told** is in [`docs/phone-app-store.md`](../docs/phone-app-store.md).

## Try it on your own iPhone

You need a Mac with Xcode, an iPhone with Face ID or Touch ID set up, a free or paid Apple developer account
signed in to Xcode (Xcode > Settings > Accounts), and purlis on the same Mac or another computer
on the same Wi-Fi network as the phone.

1. **Build what Xcode takes in**, for a real iPhone: `npm ci` in `app/`, then
   `rustup target add aarch64-apple-ios` once, then `sh ios/build.sh aarch64-apple-ios`.
2. **Open `ios/Purlis.xcodeproj`.** Choose the **Purlis** target, then **Signing & Capabilities**.
   Keep **Automatically manage signing** on, and choose your own team under **Team**. With a free
   account, change **Bundle Identifier** to one of your own, such as `dev.purlis.phone.yourname`:
   `dev.purlis.phone` is taken.
3. **Connect the iPhone** by cable, unlock it, and choose it as the run destination at the top of
   the window. The first time, turn on **Developer Mode** on the phone (Settings > Privacy &
   Security > Developer Mode) and restart it as it asks.
4. **Press Run** (⌘R). With a free account, the phone first refuses an app from an untrusted
   developer: trust yours in Settings > General > VPN & Device Management, then run again.
5. **On the computer, open purlis's Settings > Phones**, turn on **Let phones connect**, choose the Wi-Fi network under **Network**, and
   choose **Pair a phone**.
6. **On the phone, choose Scan pairing code**, allow the camera and the local network when asked,
   scan the code, use Face ID or Touch ID when asked, and type the six digits the phone shows into the computer.
   Once, before typing them, lock the phone or switch to another app and come back: the digits
   still pair it, and the next step follows.
7. **The phone shows the computer's Inbox.** Make a chat ask for something on the computer: the
   ask appears on the phone without reopening the app. Open it and press **Allow once** (the phone
   asks for Face ID or Touch ID) or **Deny**, and the chat goes on once. Open a running chat to
   send it a message (after Face ID or Touch ID) or stop it.
8. **Turn Wi-Fi off on the phone, or quit purlis on the computer:** the Inbox says the computer
   can't be reached and offers no answer, and comes back by itself once it can.
9. **Switch to another app and come back** (#10363). A simulator shows none of this:
   - Back within 20 seconds, an open chat is as it was, with no word that the computer can't be
     reached, and has what the chat said meanwhile.
   - Back after a minute, it connects again and goes on.
   - Lock the phone with the app open, and see on the computer when the phone was last linked: the
     link ends within 25 seconds.
   - From a chat's **Screen**, the app switcher shows the cover, and coming back shows that the
     screen has stopped, with **Follow it again**.
10. **The computer button at the top of a tab, then Remove pairing**
   removes the phone on the computer too, after Face ID or Touch ID.
11. **What only a real iPhone shows of approvals** (ADR 0136 as amended 2026-12-26). Try it on one with
   Face ID, and on one with Touch ID:
   - The prompt offers no passcode.
   - After five failed tries the phone says it is reading only, with Allow off and Deny there. Lock the
     iPhone, unlock it with its passcode and come back: Allow is back.
   - Turn Face ID off for purlis in the phone's Settings: the line says so, with **Open Settings**.
   - Change the enrolled face, or add a fingerprint, then try an Allow: the phone says that it changed
     and offers **Pair again**. Pair it: the computer still lists one phone. Try an alternate appearance
     too, and note whether it does the same.
   - On a phone paired with an earlier build, choose **Continue** on the Inbox: one prompt, then the
     phone waits. Press **Use this key** on the computer: the phone goes on with no further step.

Run `sh ios/build.sh aarch64-apple-ios` again after each change to the page or the Rust. To go back
to the simulator, run `sh ios/build.sh` (or `sh ios/test.sh`).

## Licences

`build.sh` writes the notices of every crate and npm package the app ships into the bundle, as
`web/THIRD-PARTY-NOTICES` (`node tools/third-party-notices.mjs --phone`). A package with no
licence text stops the build.
