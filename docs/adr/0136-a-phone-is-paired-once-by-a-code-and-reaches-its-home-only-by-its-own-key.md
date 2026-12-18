# A phone is paired once by a code, and reaches its home only by its own key

Status: **accepted** (2026-12-17) by the operator. #9758, #9759 and #9760, milestone M82 (Phone inbox). It
builds on [ADR 0134](0134-a-project-has-one-home-and-every-client-attaches-to-it.md) (a home, and
a phone's scope), [ADR 0135](0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md)
(the client protocol), [ADR 0068](0068-a-chat-lives-in-charterd-and-the-app-is-its-client.md) §5
(scopes) and [ADR 0078](0078-a-runner-is-charterd-behind-a-connector-and-charters-own-keys-say-who-is-on-the-link.md)
§3 (the link). The spec is [`docs/phone-inbox.md`](../phone-inbox.md). Nothing here changes code.

The words **home**, **client**, **runner** and **relay** are ADR 0134's. This record adds three:

- the **route**, the address a home listens on for its phones;
- a **pairing code**, the one-time secret the home shows as a QR code;
- a **phone record**, what the home keeps of each paired phone.

## Where purlis is today

- **The home listens on nothing but local sockets.** `charterd.sock` admits the human scopes by a
  credential the host mints at each start (`session-protocol`'s `auth`). A chat reaches its host
  only on its plane's hook socket, with its own token.
- **The link of ADR 0078 §3 is how one device proves itself to another.** Noise with
  `25519_ChaChaPoly_BLAKE2s` through `snow`, both static keys checked against records pinned at
  pairing, the version hello bound into the prologue (`session-protocol`'s `hostlink`). Today
  only the desktop dials, with the `XX` pattern, and only a runner answers, and what it admits is
  always `remote-link`, served the session protocol.
- **Pairing exists for runners only**, vouched for by the connector's own login (SSH, `gh`).
  A phone has no such login, so it needs a pairing of its own.
- **Each scope's powers are one table** (`session-protocol`'s `grants`), checked before a host
  hears a command. ADR 0135 gives clients a protocol of their own, with a closed list of actions.

## The decision

**A phone is paired once, by scanning a code shown on the computer and typing on the computer
the number the phone then shows. It holds keys of its own, made for that one home. The home admits
it only on a route the person turned on, only by those keys, and only as the `phone` scope, which
carries the client protocol and nothing else. The home enforces every rule. The phone app
enforces none that the home relies on.**

### 1. What it defends against

| Who | What they can do | What stops them |
|---|---|---|
| **Someone on the same network** (a shared Wi-Fi, a guest on the person's private network) | Connect to the route, read and change every byte on it, replay it, flood it | Noise with both keys pinned (§3). A dialer that does not hold the home's key is refused at its first message. Before a key is proved the home reads only a bounded upgrade and hello (§5). Pairing needs the code and a number typed on the computer (§4) |
| **A chat on the home**, sandboxed, perhaps steered by what it read | Try to reach the route, read the keys or phone records, start or confirm a pairing, answer its own ask through a phone | §7: no direct path from its sandbox to the route, no read or write of the stores, no scope that pairs, and no credential on disk for `phone` |
| **A chat on a runner**, including one in a container on the same computer | Reach the home's address over the network, as any host on it can | The home refuses a route connection from any address of its own machine, and a connection from elsewhere still needs a phone's keys (§7) |
| **Someone who sees the screen** while the code is shown | Scan it, or photograph it and use it first | The code works once, for two minutes. The person types into the window the number their own phone shows. Someone else's phone shows another number, and the person's own shows none once the code is spent (§4) |
| **A phone that is lost or stolen** | Use the app, if they can unlock the phone, or take its keys off it | An Allow, a reply, a start and a send each need the phone's unlock, proved to the home (§6). A link needs a key that cannot leave the phone (§6). The person removes the phone from the computer, and its connections end at once (§8) |
| **A changed or broken phone app** | Send any frame the protocol has, in any order | The home checks every action against the scope, the closed list and the phone record when it carries it out (§6) |

**What it does not defend against**, and says so:

- **A process of the person's own user on the home that is not a sandboxed chat.** It is the
  person, as ADR 0068 §5 already reads it, and can open the window's credential. That includes a
  chat the person ran without its sandbox (ADR 0067 §7).
- **The home's operating system**, or a phone's, when it is not the person's any more.
- **A changed phone app that the person unlocks for.** The unlock proves the person was holding
  the phone. It does not prove what the app showed them. Such an app can allow whatever a phone
  may allow, each time the person unlocks for it. §6 narrows what an honest app shows, and the
  App Store's signing is what keeps a changed app off the person's phone.
- **Reading, on a phone someone else has unlocked.** What the phone may read, it reads with no
  unlock beyond the phone's own. The home records each link and each read with the device.
- **Being cut off.** Someone on the network can stop the phone reaching its home, or keep the
  route busy. The limits of §5 keep the home itself working. The phone says the home cannot be
  reached.
- **Anyone on the internet.** In the first milestone the route is on the person's private
  network only (ADR 0134 §4). A relay is a record of its own.

### 2. One scope, `phone`

- **A paired phone is the `phone` scope** (ADR 0068, amended 2026-12-17). It is not
  `remote-link`, which stays a peer host through a connector, and it never speaks the session
  protocol or the UI RPC. On an admitted link the home reads only the client protocol's magic
  (ADR 0135 §1). Any other is refused and the link ends.
- **The scope is fixed by the phone record**, never by what a peer says. A link is `phone`
  because the key it proved is a phone record's key, and for no other reason.
- **A phone link is a separate answering entry of the link**, and it has no path to
  `serve_as_a_device`. A phone is never served the session protocol, by construction and not by
  a check.
- **The `phone` scope has no credential file.** It is not among the scopes `charterd.sock`
  admits by credential (`Scope::WITH_A_CREDENTIAL`). The only way to be `phone` is to prove a
  phone record's keys on the route. So no local process, a chat's or any other, becomes `phone`
  by reading a file.
- **What it may do is ADR 0135's closed list,** and §6 says where each part is held.
- **Every action records the person and the device.** A home belongs to one person (ADR 0134 §1),
  so the person is the home's owner, and the device is the one whose keys the link proved.

### 3. The link on the route

- **The route carries the link of ADR 0078 §3 inside a WebSocket**, with the same suite, the same
  sealed frames and frame kinds, and a link version of its own for phones, so the runner link
  does not move. The link's length-prefixed frames are carried one to a WebSocket binary
  message. A WebSocket is used because the relay will need one later, so a phone has one route
  shape whichever way it reaches its home.
- **The WebSocket is held to the least it needs.** One path; one subprotocol for a phone link,
  `purlis-phone.1`, and one for pairing, `purlis-pair.1`; no extensions (no compression); no
  fragmented message; no text message; a message no larger than a sealed frame. Any other
  request on the port, or one with a body, is refused. Anything else ends the connection.
- **It is secure by Noise, not by TLS.** Both ends prove their keys against what they pinned at
  pairing, and every frame after is encrypted and authenticated. A TLS certificate on a private
  address could only be self-signed and pinned, which is a second key doing the work of the
  first. `ws://` on the route is therefore not cleartext: what crosses it is Noise.
- **A phone link uses the pattern `XK`, not `XX`.** The phone already holds the home's public key
  from pairing, so it encrypts its first message to it. A dialer that does not hold that key is
  refused at its first message, and the home never sends its static key to anyone who has not
  shown they hold it. The phone's static key comes third, encrypted, and the home looks it up in
  its phone records. A runner link keeps `XX`.
- **The prologue binds** the link's version and the home's device id, as ADR 0078's does, and also
  the subprotocol: `phone` or `pairing`. A handshake made for one can never complete as the other.
- **After the handshake, the phone proves its device key** (§6): its first sealed frame is a
  signature over the handshake hash by a key that cannot leave the phone. Until it checks, the
  home reads nothing else. A link key copied off a phone is therefore not enough to connect.
- **The home checks keys against its phone records, and nothing else.** A runner's pinned key is
  refused on the route, and a phone's key is never a peer on a runner's link.
- **The phone app's native layer holds the connection.** It runs the handshake with Apple's
  Network framework and its own copy of the link code, and passes only client protocol messages
  to the web interface. The web interface never sees a key and opens no socket.
- **The web interface is loaded from the app, never from the home** or from the network, under a
  content security policy that runs only the app's own scripts. A home sends data, never code to
  run.

### 4. Pairing

The person starts it in the window. Nothing else can (§7).

1. **The person chooses Pair a phone** in the window's settings. If the route is off, the window
   offers to turn it on first (§5).
2. **The home makes a pairing code** and keeps it in memory only: 128 random bits, one use, two
   minutes. There is one live code at a time and at most one pairing waiting to be confirmed. A
   new code, Cancel, the pairing link dropping, or two minutes passing ends both.
3. **The window shows a QR code** holding the pairing code, the home's device id, the home's
   public link key, and the route's address and port. It is a plain string starting
   `PURLIS-PAIR-1:`, not a link, so the phone's camera app hands it to no other app. It is
   scanned inside the purlis app. The code is never logged, never kept in a report and never
   written, and the window clears it once it is used, has expired or is hidden.
4. **The phone makes its keys for this home** (§8) and writes them, with what it read of the home,
   before it connects. A phone paired with two computers has separate keys for each, so the two
   cannot tell it is one phone.
5. **The pairing handshake is Noise `XKpsk0`**, the same suite, with the pairing code as its
   pre-shared key and the home's key from the QR code. A dialer without the code, or with the
   wrong home's key, is refused at its first message, before the home does any other work. A
   pairing connection is refused at its upgrade while no code is live. **The code is spent by the
   first handshake that completes**, and by nothing else, so someone who does not hold it cannot
   spend it. Failed attempts are counted, and the window says someone tried.
6. **The phone proves its keys and the unlock.** Its first sealed message carries its public device
   key and its public signing key (§6), each with a signature over the handshake hash, so it holds
   both private halves. The signing key's signature needs the phone's unlock, so pairing does too.
   A phone with no passcode set cannot make a signing key, and cannot pair. It also sends its name
   (such as *Sam's iPhone*) and the app's version.
7. **The home checks and makes the record ready, unwritten.** It mints the phone's device id
   (random, ADR 0066). It refuses a key already in a phone record, a runner definition or its
   own. It keeps the name to one line of at most 64 characters, with control and direction
   characters taken out. It then tells the phone *waiting for your computer*.
8. **Only then does the phone show a six-digit number**, made from the handshake hash by a hash
   with a label of its own and reduced to six digits without bias. The handshake hash includes
   the pairing code, so no one who saw only the traffic can make it.
9. **The person types that number into the window.** The window shows the name the phone gave,
   apart from its own words, and asks for the number on the phone. The home pairs only if the
   number matches the one it made for this handshake. A wrong number ends the pairing, and a new
   code is needed. Typing it is `local-ui`'s alone.
10. **The home writes the phone record durably, then answers *paired*.** The pairing link ends,
    and the phone opens its first ordinary `phone` link (§3). A phone that does not hear *paired*
    tries an ordinary link: if it is admitted, it is paired.

**Someone who photographs the code and uses it first** gets a pairing that waits for a number only
their phone shows, which the person never sees. The person's own phone is refused the spent code,
and says *This code has already been used. Cancel on your computer and pair again.* The window says
the same.

**A used or expired code is refused** in words the phone shows (*This code has already been used*
or *This code has expired*), and the window offers a new one.

### 5. What listens, and when

**The route is a setting the person turns on, from the window only.** It is a setting the host
acts on, so `local-ui`'s alone (ADR 0068 §5).

| State | What the home listens on |
|---|---|
| the route is off (the default) | nothing but its local sockets, as today |
| the route is on, and no phone is paired and no code is live | nothing on the network |
| the route is on, and a phone is paired or a code is live | one port, on the addresses of the one network the person chose, while the computer is on it |
| the computer has moved to another network | nothing on the network; the window asks whether to use the route on this one |
| the session host is stopped, or the computer is asleep | nothing, and the phone says the home cannot be reached |
| the window is quit, with a phone paired | the same as before: the host is a login item and keeps listening (ADR 0068 §2, amended 2026-12-17) |
| the kill switch is thrown | the same as before: a phone still sees and stops, and a start is refused (ADR 0135 §4) |
| a runner | never. A runner refuses to turn the route on (ADR 0134 §1) |

- **The person chooses a network, and the home knows it again by what does not change:** for a
  local network, its interface, its address range and the hardware address of its router; for a
  private network the person runs (such as a VPN), its interface and its address range. A
  network's name is shown, never trusted, since anyone can name a network the same.
- **The home listens on that network's addresses as they change, and on no other.** It never
  listens on every address, and never on this machine's loopback.
- **The port has a default the person can change.** The window shows the address and port. If the
  port is taken, by another program or another user's purlis on the same computer, the window
  says so and offers to change it.
- **Turning the route off closes the listener and every phone's link at once.** It removes no
  phone. Turning it on again lets them back.
- **Before a key is proved, the home reads only what it must, and bounds it:** the WebSocket
  upgrade, under a size cap; the link's version hello, which is bound into the handshake (§3);
  then the handshake's first message, which only a holder of the home's key can make. Each within
  the link's handshake time limit, at most a few at a time, and fewer from an address whose
  handshakes keep failing.

  No device name, command or other client protocol frame is read until the keys are proved. That
  is how this record reads #9759's *proves a paired key before anything else is read*: the upgrade
  and the hello are framing, read under a limit and bound into what is proved. Pairing is the one
  exception, stated in §4: there the phone's name is read once the code is proved, before any key
  is pinned.
- **The phone finds its home by the address it pinned, and by Bonjour.** The home advertises
  only while it listens, under a service name and a host name both made at random when the route
  is first turned on, never the computer's own name. The phone learns both at pairing. The
  service type says that purlis listens there, and nothing else does: a prober gets no key and no
  name (§3).

### 6. What is enforced where

**The home enforces everything.** The phone app draws the rules so the person is not surprised.

| Rule | Where it is held |
|---|---|
| Only a paired phone gets in | The route's Noise `XK` handshake, then the device key's signature over its hash (§3) |
| A phone speaks the client protocol and nothing else | A separate answering entry that reads only its magic (§2) |
| A phone may do only ADR 0135's closed list | The `phone` row of the client protocol's grants, checked before any action reaches the host's state. An unknown kind or field is refused (ADR 0135 §4) |
| No shell, terminal input, vault value, setting, rule or re-arm | There is no such action in the client protocol, and the `phone` scope reaches no other protocol |
| Some asks are answered on the computer only | ADR 0135 §5's table of ask kinds a client may answer, held in the home |
| A removed phone can do nothing | Each action re-reads the phone record when it is carried out, under the lock removal takes (§8) |
| An Allow, a reply, a start, a send and a phone's removal of itself were made by the person holding the phone | The phone's **signing key**, below |
| Every action names its person and device | The home writes them from the proved keys, never from the frame, into the event log and the kept outcome |

**A phone holds three keys for each home**, made at pairing:

- **its link key**, the X25519 key the Noise handshake needs, in the phone's Keychain;
- **its device key**, a P-256 key in the phone's Secure Enclave that never leaves it and needs no
  unlock. It signs each link's handshake hash (§3). So a link needs the phone itself, not only a
  copy of its link key;
- **its signing key**, a P-256 key in the Secure Enclave that signs only after the phone's unlock
  (Face ID, Touch ID or the passcode), with a fresh unlock for each signature.

**An Allow, a reply, a start, a send, and a phone's removal of itself each carry a signature by
the signing key.** ADR 0135 §5 says the phone asks for its unlock first. Here the home checks that
it did:

- **The phone signs the whole action**, in one canonical encoding: a fixed label, the home's
  device id, the store id, the phone's device id, the action's id and kind, every field ADR 0135
  §4 and §5 name for that kind (the ask and its digest, the chat, the run, the last turn seen,
  the words of a reply or a message), and the home's time of the last thing the phone had seen.
  The home checks the signature over exactly those bytes, and keeps its own keyed digest of the
  same bytes for ADR 0135's kept outcomes. A changed field or time under an old signature is
  refused.
- **The native layer, not the web interface, draws what the person unlocks for**: the ask's
  summary as the home sent it, and the choice. So text in a report or a diff that the web
  interface shows cannot change what the unlock is for.
- Deny, stop and mark take power away, and need no unlock. A mark can hide an ask from the
  window too, since seen and snoozed are shared (ADR 0135 §5); the window still lists what waits
  and which device marked it.

### 7. How a sandboxed chat is kept out

A sandboxed chat on the home has no direct path to the route, and any path it could find still
needs a phone's keys and the person's number. Each of these holds on its own:

1. **Its network has no way to the route.** A chat's network leaves only through what its sandbox
   gives it (ADR 0067): its proxy, the tunnels and the SOCKS port it is given, a lane or preset
   such as `localhost` or `database:<vault>`, and its browser's lane. Every one of them refuses
   the route's port on every address of this machine, by address or by a name that resolves to
   one, in IPv4, IPv6 and their mapped forms, whatever the lane, preset or allowed range says.
   ADR 0067 §5's class 3, *human powers are unreachable from a chat*, gains the route, so no
   plane, persona or preset can lift it.
2. **The home refuses a route connection from any address of its own machine.** A phone never
   connects from the computer it is paired with. This also turns away a chat in a container or on
   a runner on the same computer.
3. **It cannot read or write what decides who is a phone.** The phone records, the route's setting
   and the home's link key join class 3's denials. A chat that could write a phone record could
   add a phone.
4. **It cannot pair.** Making a code, confirming a pairing, turning the route on and removing a
   phone are `local-ui`'s, and removal also the `terminal` scope's (§8). The `chat` scope has none
   of them, and a chat cannot open `charterd.sock` (ADR 0068 §5).
5. **It cannot be `phone`.** That scope has no credential on disk (§2), and its keys are on the
   phone.

**A chat cannot answer its own ask through a phone.** The phone shows the ask to the person, and
the home records which device answered it. That is ADR 0068 §5's rule unchanged: answering is a
human scope's.

### 8. Keys: where they live, and how a phone is removed

| What | Where | Tier |
|---|---|---|
| the home's link key | as today (ADR 0078 §3) | Keyring |
| the **phone records**: each phone's device id, its name, its public link, device and signing keys, when it was paired, and when it was last seen | `<config>/phones.json` on the home | Machine, device-bound, not rebuildable |
| the **route's setting**: on or off, the network chosen, the port, the Bonjour names | `<config>/route.json` on the home | Machine, device-bound |
| a pairing code, and a pairing waiting for its number | the home's memory only, never written | none |
| the phone's link key, one per home | the phone's Keychain: usable after the first unlock since the phone started, on this device only, never synced or restored to another | (the phone) |
| the phone's device key and signing key, one each per home | the phone's Secure Enclave | (the phone) |
| what the phone pinned of its home | the phone's Keychain, on this device only | (the phone) |

Both stores on the home are recorded in `docs/plane-format.md` in the change that writes them
(ADR 0069). A restore onto another machine keeps neither, so a phone pairs again with a new
computer.

**A phone is removed** from the window's list of paired phones, by `purlis phone remove` in a
shell on the home (`terminal` scope), or by the phone itself, for its own record only and signed
(§6). A phone cannot remove another phone.

- **Removal writes first, then ends.** The home deletes the record durably, then ends every open
  link of that phone, and refuses any action of it still in flight. Admission and each action
  check the record under the same lock, so a handshake that began before the removal cannot
  finish after it.
- **What it left goes or stays as the person would expect.** A message of it still *waiting to be
  delivered* is dropped, and the chat's item says why. A chat it started keeps running: it is the
  person's chat. What it did stays in the event log with its device id. Its kept outcomes run out
  as ADR 0135 §4 says.
- **The last phone removed** closes the listener (§5), and the host is a login item only while a
  phone or a trigger remains (ADR 0068 §2).
- **A removed phone is told** *This phone is no longer paired with this computer* when its keys are
  refused, and offers to pair again. The home keeps nothing of it to say more.
- **A phone paired again is a new phone**, with a new device id and new keys.
- **The home's link key changing ends every pairing.** Each phone says so and offers to pair
  again.
- **The app deleted and installed again** wipes what is left of it in the Keychain on its first
  start, and pairs as new. The old record stays on the home, listed with when it was last seen,
  until the person removes it.

## Tests that prove each rule

Each is a test that is seen to fail first. *Home* tests run a real `purlis serve` and a stub phone
in a separate process, as ADR 0068 §4's conformance tests do. A test build may put the route on a
loopback address; a release build refuses one, and a test proves that.

| Rule | Test |
|---|---|
| Nothing listens until turned on | `a_home_with_the_route_off_listens_on_no_network_address` (lists the process's sockets) |
| Nothing listens with no phone and no code | `a_route_turned_on_with_no_phone_and_no_code_listens_on_nothing` |
| Only the chosen network | `the_route_listens_only_on_the_chosen_networks_addresses`, `a_release_build_refuses_a_loopback_route`, `moving_to_another_network_stops_the_listener_until_the_person_says` |
| Off ends every link | `turning_the_route_off_ends_every_phone_link_and_removes_no_phone` |
| A restart keeps the route | `a_home_restarted_with_the_route_on_listens_again_and_admits_its_phones` |
| The last phone closes it | `removing_the_last_phone_closes_the_listener` |
| A key is proved before anything is read | `a_dialer_without_the_homes_key_is_refused_at_its_first_message`, `an_unpaired_phone_key_is_refused_before_any_frame`, `a_link_key_without_its_device_keys_signature_is_refused` |
| Pre-key limits | `an_upgrade_with_an_origin_header_is_refused`, `an_upgrade_with_an_extension_or_unknown_subprotocol_is_refused`, `a_text_or_fragmented_message_ends_the_connection`, `an_oversized_upgrade_or_hello_is_refused`, `a_handshake_past_its_time_limit_is_ended`, `handshakes_over_the_limit_are_refused` |
| Only phone records get in | `a_runners_pinned_key_is_refused_on_the_route`, `a_phone_key_is_refused_on_a_runners_link` |
| The scope is the record's | `a_phone_link_that_opens_with_the_session_protocols_magic_is_ended`, `a_phone_link_never_reaches_the_session_protocol` |
| The closed list | `the_client_protocols_phone_grants_refuse_an_unknown_kind_or_field`, `a_phone_is_never_offered_or_granted_an_always_choice`, `a_phone_start_under_the_kill_switch_is_refused` |
| Computer-only asks | `a_phone_allow_on_a_secret_ask_is_refused_and_its_deny_lands` |
| The unlock is proved | `an_allow_reply_start_or_send_without_a_valid_signature_is_refused`, `a_deny_stop_or_mark_lands_without_one`, `a_changed_field_or_time_under_an_old_signature_is_refused`, `a_signature_for_another_home_or_store_is_refused` |
| Person and device on every action | `every_phone_action_in_the_event_log_names_the_person_and_the_device_its_keys_proved`, `a_frame_naming_another_device_id_is_refused` |
| Pairing works once | `a_pairing_code_is_spent_by_the_first_completed_handshake`, `a_dialer_without_the_code_cannot_spend_it`, `an_expired_pairing_code_is_refused`, `a_new_code_ends_the_old_and_its_waiting_pairing`, `a_pairing_not_confirmed_in_two_minutes_ends`, `a_pairing_connection_while_no_code_is_live_is_refused_at_its_upgrade` |
| Pairing words | `the_phone_says_a_used_code_was_used_and_an_expired_code_expired` |
| Pairing reaches the right home | `a_pairing_to_a_home_whose_key_is_not_in_the_code_fails_at_its_first_message` |
| Pairing needs the person's own phone | `a_wrong_number_typed_in_the_window_ends_the_pairing_and_writes_no_record`, `the_phone_shows_its_number_only_after_the_home_waits_for_it`, `typing_the_number_is_refused_to_every_scope_but_local_ui` |
| The number | `both_ends_derive_the_same_number_and_it_depends_on_the_pairing_code` |
| What the phone says of itself | `the_home_mints_the_device_id`, `a_key_already_paired_or_a_runners_or_the_homes_own_is_refused`, `a_name_with_control_or_direction_characters_is_shown_without_them` |
| Prologues differ | `a_pairing_handshake_cannot_complete_as_a_phone_link_or_the_reverse` |
| Removal ends at once | `removing_a_phone_ends_its_open_links_and_refuses_its_action_in_flight`, `a_handshake_begun_before_removal_is_refused_after_it`, `a_removed_phones_message_waiting_to_be_delivered_is_dropped_and_says_why` |
| Who may remove | `a_phone_may_remove_itself_signed_and_not_another_phone`, `removing_a_phone_is_refused_to_the_chat_scope` |
| A key change ends pairings | `a_changed_home_link_key_refuses_every_phone` |
| A chat cannot reach the route | sandbox suite, on each platform: `a_chat_cannot_reach_the_route_through_its_proxy_tunnels_socks_or_browser`, `a_chat_with_the_localhost_preset_or_an_allowed_private_range_cannot_reach_the_route`, `a_chat_cannot_reach_the_route_by_a_name_ipv6_or_a_mapped_address` |
| Not from this machine | `a_route_connection_from_an_address_of_this_machine_is_refused` |
| A chat cannot read or write the stores | sandbox suite: `a_chat_cannot_read_or_write_the_phone_records_or_the_route_setting` |
| A chat cannot pair | `making_a_pairing_code_is_refused_to_every_scope_but_local_ui` |
| No credential for `phone` | `charterd_sock_refuses_an_admission_that_names_phone` |
| A runner never listens | `a_runner_refuses_to_turn_the_route_on` |
| Bonjour | `the_home_advertises_only_while_it_listens_and_never_its_own_name` |
| Restore | `a_restore_onto_another_machine_keeps_no_phone_record_or_route` |
| Phone storage | in the app's own tests: `each_home_gets_its_own_keys`, `the_link_key_is_this_device_only_and_not_synced`, `a_reinstall_wipes_what_an_old_install_left`, `the_web_interface_runs_only_the_apps_own_scripts` |
| The Secure Enclave and the unlock | on a real iPhone, in #9761's trial: `the_device_and_signing_keys_are_in_the_secure_enclave`, `each_signature_needs_a_fresh_unlock`, `a_phone_with_no_passcode_cannot_pair` (a simulator has no Secure Enclave) |
| End to end | on a real iPhone, #9761's trial: scan, type the number, and the phone shows the inbox |

## What this costs

- A listener on the network, where purlis had none. §5 keeps what it reads before a key small.
- Three keys on the phone for each home, and a signature on five kinds of action. In return the
  unlock is a rule the home checks, not only one the app promises, and a copied key is not a
  phone.
- A phone link of its own beside the runner link: two patterns, `XK` and `XKpsk0`, beside `XX`,
  all from `snow` with one suite, and a link version for phones. The phone's native layer carries
  its own copy of the link code, so the link's recorded handshakes are replayed against it in CI.
- Typing six digits once per pairing.
- A Bonjour name on the network while the route is on. It names nothing, but it says that
  purlis listens.
- The iPhone asks the person to allow the local network the first time the app connects, and the
  computer's firewall may ask to allow `purlisd` the first time the route is turned on. The
  window says both before they appear.

## What was rejected

- **TLS with a self-signed certificate under the WebSocket.** A second key to pin that proves
  what Noise already proves. A relay with a public name may still use TLS outside the link.
- **`XX` for a phone link, as for a runner.** It sends the home's static key to anyone who
  connects, and does the home's work before the dialer has shown anything.
- **`XXpsk3` for pairing.** The code is checked only at the third message, so anyone could make
  the home work and could spend or block the code without holding it.
- **Confirming by a number the window shows.** It asks the person to notice that their own phone
  shows nothing, and one click through pairs someone else's phone.
- **Raw TCP in place of a WebSocket.** It would work on a private network, and leave the relay a
  different route shape.
- **Pairing by a typed short code.** Too few bits to be the secret itself.
- **The phone's camera handing the code to the app by a link.** Another app may claim the same
  link scheme and read the code.
- **Trusting the app's unlock prompt alone.** A changed app, or a key copied off the phone, would
  allow without it.
- **Apple's App Attest at pairing.** It would prove the app is purlis's, but checking it needs
  Apple's servers, which a home on a private network may not reach. Later, with the relay.
- **A phone as a `remote-link` peer.** That scope speaks the session protocol, whose 1.x surface
  is far wider than a phone's, and peers are runners.
- **Listening on every address, or on every network the computer joins.** A computer on a café's
  network would offer the route there.
- **Removing a phone not seen for some time, by itself.** The person sees when each was last seen
  and removes it. This may be added later.

## What changes when this is accepted

| Where | What |
|---|---|
| ADR 0068 §5 | the `phone` scope's row: the route, its keys, the client protocol; no credential file |
| ADR 0067 §5 | class 3 gains the route, the phone records and the route's setting |
| ADR 0078 §3 and §4 | a phone link of its own in a WebSocket, `XK` and `XKpsk0`; removing a phone is also `terminal`'s |
| `docs/plane-format.md` | `phones.json` and `route.json`, with their tiers, in the change that writes them |
| #9758 | the `phone` scope, the phone records, the keys, the signatures, removal |
| #9759 | the route and its listener |
| #9760 | pairing |

## Amendments

Each is a file of its own, by its date, in [`0136/`](0136/).
