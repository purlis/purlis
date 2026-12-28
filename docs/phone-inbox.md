# The phone inbox

The spec of purlis's first client on another device (#9754, milestone
[M82 · Phone inbox](https://github.com/purlis/purlis/milestone/61)). The decisions in it were agreed
by the operator on 2026-12-16. This text is accepted when the pull request that adds it is merged.

The decision under it, that a project has one home and every client attaches to it, is
[ADR 0134](adr/0134-a-project-has-one-home-and-every-client-attaches-to-it.md). The protocol a
client speaks is a record of its own (#9755). Nothing here is built yet.

## The words

Defined in [`CONTEXT.md`](../CONTEXT.md):

- A **home** is the session host in charge of a project.
- A **client** shows a home and asks it to act: the window, a phone.
- A **runner** runs chats for a home.
- A **relay** joins outward connections between a client and a home. The first milestone has none.

## What it is for

A person who has left their computer running can see, on their phone, what waits on them, answer
it, and see what a chat did, so that work does not stand still until they are back at the desk.

## The first milestone

The phone and the computer are on the same private network: the same local network, or a private
network the person already runs. The home is the person's computer. On an iPhone, the person sees
what waits on them, answers it, reads the result, sends a message, and stops or starts a chat.

While the computer is asleep or cannot be reached, the phone says so. It does not talk to runners
and it decides nothing by itself.

## In scope

| The person | What holds |
|---|---|
| **Sees what waits on them** | The same asks as the window, in the same order and with the same **Chat state** ([ADR 0121](adr/0121-attention-what-waits-on-you-reaches-you-and-nothing-else-interrupts.md)). An ask answered or snoozed on one client shows so on the other (#9757) |
| **Answers it** | **Allow once**, **deny** or **reply**. An answer names the ask and what was shown. The first answer wins, and a later one is told who answered (#9756) |
| **Answers without signal** | A deny or a reply made with no connection is sent when one comes. Allow is not offered without a connection. It applies once, and only as the client protocol allows (#9755): the ask still open and still what was shown, and the answer not too old. Otherwise the phone says what happened instead (#9765) |
| **Marks what it has seen, or snoozes it** | Kept by the home, so every client shows it. Quiet set on a phone quiets that phone alone (#9757) |
| **Reads the result and the diff** | A chat's report and the read-only diff of its branch, as its hunks with a few lines around each, with the secrets purlis knows masked: of every chat a harness runs, however it was started, and not of a shell tab. Files are shown as they are, as on the computer. The chat's own terminal screen is followed while it is open on the phone, as masked text and read only, for the same chats. A line or a row purlis cannot be sure of is hidden by itself, and the rest is shown. Where nothing can be shown, the phone says to open it on the computer (#9763, #9918, #9917, ADR 0138, ADR 0139) |
| **Sends a message** | The phone sends a message, never keystrokes. The home delivers it where the chat takes a message: at rest, with its prompt known to be empty (ADR 0139, amended 2026-12-26). Otherwise the phone is told at once what to do on the computer. It never answers a prompt (#9764) |
| **Stops or starts a chat** | A start names what to start (such as a workspace and a persona), and the home composes it. A repeated start starts one chat (#9764) |

An ask that a phone may not answer, such as a secret, a lasting grant or a browser takeover, is
still listed. The phone says to answer it on the computer and offers no Allow.

## Out of scope

A phone never:

- opens a shell, or types into a terminal;
- is shown a vault's value, or fills or links a secret;
- changes a setting;
- makes or changes a permission rule, so no **Always** and no dispatch grant;
- re-arms after the kill switch.

The home holds every one of these, not only the phone's screens: a request from a phone that asks
for one is refused (#9758).

Later, each phone gets a preset, and some presets may do part of this
([ADR 0134, amended 2026-12-26](adr/0134/2026-12-26-what-each-phone-preset-may-decide.md)). Until
that is built, this list holds for every phone.

Also not in the first milestone: a home on a server ([its spec](server-home.md)), a relay, reaching
the computer from outside its private network, Android, one inbox across several computers, port forwarding, file upload,
moving a home, keeping the computer awake, notifications that follow where the person is, and
limits and a daily budget held by the home.

## The phone app

- It is the desktop's web interface, with its own layout at phone width. There is one interface to
  build and keep, not two (#9763).
- A thin native layer adds what a web page cannot, such as keeping the phone's key, scanning the
  pairing code and notifications. Widgets and sharing are later work.
- The app asks for Face ID, or for Touch ID on a phone that has that, before an Allow, a start or a
  send, and never for the passcode in its place. While it can't be used the phone is reading only,
  and still sends a Deny, a stop and a mark
  ([ADR 0136, amended 2026-12-26](adr/0136/2026-12-26-approvals-use-face-id-only.md)).
- A demo mode with sample data shows the app before pairing (#9773).
- iPhone first. A trial decides whether this approach holds before the rest is built on it (#9761).
  It reaches testers through TestFlight (#9762).

## Pairing and the route

- The person turns the route on. Until then the home listens on nothing (#9759).
- A phone is paired once per computer, by scanning a QR code shown on the computer and confirming
  the new device there. The code works once and expires quickly (#9760).
- Each phone has a key of its own. Paired phones are listed and can be removed, and a removed
  phone's connection ends at once. Every action records the person and the device that sent it
  (#9758).
- The connection is encrypted and both ends prove their keys before anything else is read (#9759).
- A chat in the sandbox cannot reach the route (#9759).
- A paired phone is a paired device for
  [ADR 0068](adr/0068-a-chat-lives-in-charterd-and-the-app-is-its-client.md) §2: the session host
  is then a login item, so quitting the window ends no chat, and **Stop purlis and end every
  chat** in the tray does.

## Notifications

A paired phone is told when something waits (#9767). The wake-up carries no chat text: the phone
reads what to show from its home. A notification opens the question and has no Allow or Deny of its
own (ADR 0121). With no phone paired, nothing is sent.

Sending a wake-up needs a service purlis runs, which
[ADR 0083](adr/0083-telemetry-is-one-otel-pipeline-on-the-device-and-only-the-signed-updater-calls-charter.md)
and [ADR 0078](adr/0078-a-runner-is-charterd-behind-a-connector-and-charters-own-keys-say-who-is-on-the-link.md)
do not allow today. Both are amended before that is built.

## How it is judged

The milestone is done when the sentence under _The first milestone_ is true on a real iPhone, and
each rule under _Out of scope_ is held by the host and tested. The computer also shows how long
asks waited for the person, counted there and sent nowhere (#9766), which says whether the phone
helps.
