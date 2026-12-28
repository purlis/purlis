# What the iPhone trial found (#9761)

A record. The trial's sample inbox, timing probes, Secure Enclave probe and run script were taken
out when the app became a part of the repository (#9910); what they measured is kept here.

**GO, with changes.** One web interface can run inside a thin iPhone app, show an inbox from sample
data, and call the client protocol's Rust. The changes are listed under [Before it
ships](#before-it-ships).

Measured in two runs, on 2026-12-17 and 2026-12-18: an iPhone 17 simulator on iOS 26.5, Xcode 26.6,
on an Apple M4 Pro with other work running (load 21 at the start of both). **Nothing has run on a real iPhone**, so the times and the key's hardware
are still to be checked on one.

## What was shown

| Question | Answer | Seen |
|---|---|---|
| Does the window's interface draw in the app, from its bundle? | Yes | The theme, stylesheet, and button, card, badge and list families, at 402 points wide, with no overflow sideways |
| Can the page reach Rust? | Yes | Page to Swift to Rust and back. Rust read the page's sample snapshot: 3 asks, 60 chats |
| Can a key the app cannot read sign for Rust? | Yes | A Secure Enclave key signed in 0.31 and 0.36 ms, and Rust verified it and refused changed bytes. A simulator stands in for the hardware |
| Do Apple's signatures and Rust's check agree? | Yes | On a Mac, 500 of 500 verified, and 500 of 500 over changed bytes refused |
| Does the Noise XK link build for iOS? | It compiles | `purlis-session-protocol` passes `cargo check` for the simulator, unchanged. No link was made |
| Does it scroll? | Yes | By script, about 2,950 points in 241 frames: median 17 ms, worst 33 ms, the same in both runs. Real swipes reach the end of 60 rows |
| Can a finger hit the targets? | Yes | 64 targets, the smallest 44 points. A real press on Allow once works, and so does one on the last row |
| Is a screen reader told of the rows? | Yes | Each row is an element named by its words, such as "Chat 60". VoiceOver itself was not tried |

| Size | KB |
|---|---|
| App bundle | 1,656 |
| The page in it | 808 |
| The program in it, with the Rust | 832 |
| Zipped | 504 |

| Start, from the process to the page drawn | First run, ms | Second run, ms |
|---|---|---|
| First start after the install | 2,093 | 1,585 |
| The five after it | 900 to 966, and one of 2,364 | 895 to 912 |

About 500 ms of a usual start is the web view starting and loading the page.

## Still open

- **The press test has not passed yet, and the page is not at fault.** It failed in both runs on how
  it looked for words. In the second, the elements saved at the failure show the last row in focus
  and the line "Opened chat 59", which is that row's id, so the press worked. The page had written
  the line as two pieces of text, and WebKit on iOS makes an element of each, so no one element held
  the words the test asked for. The page now writes such a line as one string. That fix is type-checked
  and built, and has not been run on a simulator.
- Not tried: the keyboard, coming back from the background, larger text sizes, a key that needs
  Face ID, and anything on a real iPhone.

## App Store review

From the [guidelines](https://developer.apple.com/app-store/review/guidelines/), read on 2026-12-17.
Nothing in them rules the app out. Apple decides each case.

- **2.1(a), the demo.** A demo mode in place of a demo account needs Apple's approval beforehand, and
  must show the app's "full features and functionality". A fixed inbox is not enough.
- **4.2, more than a website.** The app must go beyond "a repackaged website". Its own layout, the
  key and Face ID, the QR scan and notifications are what answer this.
- **4.2.3(i), works on its own.** The app needs purlis on a computer. The demo is the answer, and
  this is the main risk.
- **2.5.2, no code from elsewhere.** The trial meets it: the page is served from the bundle, the web
  view goes to no other address, and the page may make no connection. A home must only ever send
  data, never HTML or script.
- **4.2.7, remote desktops.** The read-only terminal screen should be drawn from text, so the app
  mirrors no desktop.
- **5.1.1(i) and 5.1.2(i), privacy.** A privacy policy in the store and in the app, and a clear
  notice and permission where personal data goes to a third party's AI.
- **Encryption.** Noise is not the system's own encryption, so the export questions need an answer
  before the first upload.

## Before it ships

1. A ruling on generated `unsafe` (below).
2. A run on a real iPhone: start, scrolling, the Secure Enclave and a key behind Face ID.
3. The network in Rust, not in the page, so the page's policy can go on allowing no connection.
4. The page drawn sooner, or a launch screen in the theme's ground, to cover a first start of about two seconds.
5. Licence notices for the app's crates and packages, as the desktop app has.
6. A CI job for `ios/`. None builds it today. Until `tools/ci-scope.mjs` names the folder, a
   change here runs every desktop job.

### The `unsafe` that UniFFI generates

- **Where it is.** In `ios/bridge` alone, in code that UniFFI 0.33's macros write as it compiles:
  `uniffi::setup_scaffolding!()`, five `#[uniffi::export]` functions, and the derives on
  `SnapshotRead` and `BridgeError`, all in `ios/bridge/src/lib.rs`. No `unsafe` is in a source file.
- **How much.** Expanded, it is 51 `unsafe extern "C"` functions, 14 `unsafe impl`s and 71
  `#[unsafe(no_mangle)]` exports. It grows with each function and type exported.
- **What checks it today.** Nothing. `seven_unsafe_blocks.rs` reads the text of the `.rs` files under
  `crates/` and `app/src-tauri/`: it does not read `ios/`, and would not see a macro's output.
  `unsafe_code = "deny"` is set in `ios/Cargo.toml` and does not report it either.
- **What a ruling could name.** UniFFI's macros, in the one crate `ios/bridge`, with that guard
  reading `ios/` too so that no `unsafe` is written there by hand.

## What the next work needs

**The phone layout (#9763).** The families work as they are, and these are the gaps:

- The window's controls are at most 32 points tall. The trial raised them to 44 by hand, where the
  families need a size for touch.
- The window's text is 14 points at its root. The trial used 17, and did not follow the phone's
  own text size.
- Four more screens: an answer card, a report, a read-only diff and a masked terminal screen. The
  diff and the terminal bring the two largest libraries, so the page's 808 KB will grow.
- Lines with a value in them written as one string, so a reader is not told them in pieces.
- A layout for the keyboard, hover-only hints, and moving between screens by touch.
- A place in `app/src` for the screens, with stories at phone width. The trial's are in `ios/web`.

**The demo (#9773).** The trial has the sample inbox, the mark and a page that can send nothing. It
still needs:

- A stand-in home that answers as a real one does, so every screen works: an answer, a reply, a
  message, a stop and a start, a report, a diff and a terminal screen. It speaks the client
  protocol, so the screens do not know which home they have.
- Outcomes besides success, such as one answered elsewhere or too old.
- A way in before pairing, and a way back to it.
- Apple's approval of the demo, asked for before the first review.

So #9773 follows #9763, and grows with each screen.
