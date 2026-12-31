// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What each client scope may do: one table, checked once (FD-27, ADR 0068 §5 as amended by
//! FD-27).
//!
//! [`crate::session::serve`] asks [`Scope::may`] about every command before any
//! [`crate::session::Host`] hears of it, and the UI RPC's hello asks it about [`Power::UiRpc`],
//! so no host can forget the check, and a host never sees a command its link may not send.
//! A command a scope is not granted is refused `not_allowed`, and the link carries on.
//!
//! | Power | `local-ui` | `terminal` | `fleet-mcp` | `approval` | `editor` | `remote-link` |
//! |---|---|---|---|---|---|---|
//! | `list` | yes | yes | yes | yes | | yes |
//! | `attach_view`, `detach_view` (a view of a hosted program), and 1.0's `attach`, `detach` | yes | yes | | | | yes |
//! | `write` | yes | yes | | | | yes |
//! | `resize` | yes | yes | | | | yes |
//! | `answer` an ask | yes | | | yes | | |
//! | `answer` an ask that elicits a secret | yes | | | | | |
//! | `stop` | yes | yes | yes | yes | | yes |
//! | `start_program`, and 1.0's `start` | yes | yes | | | | yes |
//! | `subscribe`, `unsubscribe`, and the pushed `link_down` and `link_back` a relaying host says to every subscriber (1.17) | yes | yes | yes | yes | | yes |
//! | `close` (1.2) | yes | yes | yes | yes | | yes |
//! | `readiness` (1.2) | yes | yes | yes | yes | | yes |
//! | `hold_project`, `let_go_of_project` (1.2), and the pushed `not_held` a relaying host says to the client that held the project (1.30) | yes | | | | | relayed |
//! | `stop_all` (1.5) | yes | yes | yes | yes | | yes |
//! | `kill_switch`, the switch's state (1.5) | yes | yes | yes | yes | | yes |
//! | `rearm` (1.5) | yes | | | | | relayed (#2051) |
//! | `open_at_home`, `leave_home`, `home_projects`: the projects a host is the home of, and the person's yes to one (1.131) | yes | | | | | |
//! | a start's `launch`, the window's own composed start (1.2) | yes | | | | | relayed |
//! | `deal`, `dealt_already` (1.3) | yes | | | | | relayed |
//! | `reply_heard`, and the `heard` lines pushed (1.3) | yes | | | | | relayed |
//! | a start's sandbox opt-out (`without_sandbox`) | yes | | | | | |
//! | `confine`, `let_go_of_confinement`, `change_reach`, `reach_of`, and the pushed `sandbox` (1.4); a start's `confinement`, the composed confinement named to its link (1.16), and its `alone` (1.26) | yes | | | | | relayed |
//! | a start's `launch` that names a harness, the window's composed chat | yes | | | | | |
//! | `start_program` of kind `browser`, `attach_view` of kind `browser` (1.6) | yes | | | | | relayed (1.38) |
//! | `start_saving`, `stop_saving`, `fetch_project`, `mid_turn`, and the pushed `saving` and `who_is_mid_turn` (1.7) | yes | | | | | |
//! | `record`, a write in the event log the host holds (1.8) | yes | | | | | |
//! | `board_moved`, `board` (1.10), and the pushed `home_moved` (1.136) | yes | | | | | |
//! | `prompt_of`, `type_if_empty` (1.138), whether a chat's prompt is empty, and a line typed only there | yes | | | | | |
//! | `browse`, an act of a chat's browser, and a browser's `reach` (1.11) | yes | | | | | relayed (1.38) |
//! | `programs_of` (1.13), a project's browsers among them | yes | | | | | relayed (1.67), its own window's alone; refused `programs_not_known` for a runner before 1.67 (1.68) |
//! | `which_host` and `start_came_to` (1.135), what a start whose answer was lost came to | yes | | | | | relayed, its own window's starts alone |
//! | `note_program` and a start's `note` (1.39); of a program it relays, kept by the relaying host for its own window and never sent on (1.102) | yes | | | | | |
//! | `note_strays` (1.80) | yes | | | | | |
//! | `hold` (1.85) | yes | | | | | |
//! | `hibernate` (1.96) | yes | | | | | |
//! | `quit` (1.13) | yes | | | | | |
//! | `take_back`, a relaying host naming the window a link is for, named again the confinements of the chats that window started (1.22) | | | | | | yes |
//! | `take_over`, `hand_back`, `browser_input`, `size_browser`: the person driving a browser (1.14) | yes | | | | | relayed (1.38) |
//! | `log_in`, a login purlis performs with a vault's values (1.18) | yes | | | | | relayed (1.38) |
//! | a kept login: a browser's start from one, and a `log_in` that keeps one (1.27) | yes | | | | | |
//! | `unpair`, the desktop taken out of a runner's peers (1.25) | | | | | | yes |
//! | `keep_profile`, a desktop's profile kept on its runner (1.43), `forget_profile`, taken off it (1.52), `stage_profile_settings`, its settings in batches (1.56), `kept_profiles`, the ones it keeps (1.57), and `settings_held`, what it holds of one (1.61) | | | | | | yes |
//! | `sign_in_redirect`, a sign-in's redirect handed to a login on the runner (1.59), and `start_sign_in`, `sign_in_next`, `sign_in_input`, `end_sign_in`, the runner's own sign-in run over the link (1.79) | | | | | | yes |
//! | `name_window`, the window naming itself on a link to its own host (1.31) | yes | | | | | |
//! | `link_now`, the window's Try now of its host's link to a runner (1.92) | yes | | | | | |
//! | `relay_to`, the window's link relayed by its host to a runner it keeps (1.33) | yes | | | | | |
//! | `take_code`, `give_code`, a repository's history moved over the link as a git bundle (1.34) | yes | | | | | relayed |
//! | `take_conversation`, `give_conversation`, a moving chat's conversation carried over the link (1.44) | yes | | | | | relayed |
//! | `clones_of`, the clones a host holds in a workspace of a project it keeps (1.51) | yes | | | | | relayed |
//! | `repos_held`, every repository in the projects a host keeps, with its refs (1.69) | yes | | | | | relayed |
//! | `disk_held`, how full the host's disk is and what holds it, by kind (1.142) | yes | | | | | relayed |
//! | `heads_held`, the branches and snapshots a host holds of one repository of a project it keeps (1.100) | yes | | | | | relayed |
//! | `let_folder_go`, a branch folder whose work the desktop has fetched, for the host to remove (1.141) | yes | | | | | relayed |
//! | `read_file`, a file a chat on the host printed, read for the window's light editor (1.93) | yes | | | | | relayed |
//! | `cancel_engine_download`, and the pushed `engine_download`: a browser engine's first download (1.37) | yes | | | | | |
//! | `log_end`, and the host's own event log pushed from a cursor for its device (1.41) | yes | | | | | relayed |
//! | `inspect`, `inspector_input`, `attach_view` of kind `inspector`: the person's DevTools of a browser they drive (1.45) | yes | | | | | |
//! | `hold_asks`, `answer_carried`, and the pushed `carry_answer`: a project's asks given to the host, and an accepted answer carried out (1.115) | yes | | | | | |
//! | `follow_asks`, and the pushed `asks` and `ask_changed`: the asks a host holds (1.115) | yes | | | yes | | |
//! | `phones`, `remove_phone`, and the pushed `phones_changed`: the phones paired with this host (1.116) | yes | yes | | | | |
//! | `set_route`, `pair_phone`, `confirm_phone`, `cancel_pairing`: the route phones come in on, and pairing one (1.116) | yes | | | | | |
//! | `settle_phone_key`: the person's press on a paired phone's new key (1.129) | yes | | | | | |
//! | `ask_grade`, a grade of a skill asked for from a terminal, and the pushed `grade_step` of it (1.63) | | yes | | | | |
//! | `answer_grade`, `grade_step`, and the pushed `grade_asked` and `stop_grade`: running a grade a terminal asked for (1.63) | yes | | | | | |
//! | `audit_skill_change`, a skill change at a terminal on an org's project, which the host writes in the event log (1.82) | | yes | | | | |
//! | the UI RPC: vault values, settings writes, the app's own commands | yes | | | | | |
//!
//! **Why each row is what it is.**
//!
//! - **Vault values and settings writes are `local-ui`'s alone** (V7). The session protocol has
//!   no command that reads a value or writes a setting; both are the app's commands, which ride
//!   only the UI RPC, and the UI RPC opens for `local-ui` only.
//! - **A start's `launch` is the window's alone** (1.2). It is what the window composed above
//!   its seam, the program, its words and its environment. No other scope hands the host a
//!   program and an environment to run; each starts by persona, profile and harness, which the
//!   host composes from the project's own files and this machine's profiles, with the code the
//!   window's start runs (#2171).
//! - **`close` is a stop that also forgets**, and `readiness` a read like `list`: each goes
//!   with the row it is like.
//! - **A chat's confinement is the window's alone** (1.4). The window plans a chat's proxy from
//!   the sandbox it compiled, answers its live asks and withdraws a port from it; only the
//!   window hears what a proxy refused, carried and asks about. Every answer to a sandbox ask
//!   is the window's, as it is where the proxy runs in the window. **On a runner it is the
//!   window's as its host relays it** (#2217): the runner's host starts the confinement with
//!   its own binary's proxy, pushes what that proxy does to its peer, and takes its peer's
//!   answers and withdrawn ports, which the desktop's relay sends on for its own `local-ui`
//!   client alone, and it pushes nothing of a sandbox on to any other client.
//!   **This row says which links may confine; each confinement is the links' it is named to**
//!   (#2444): a host acts on a confinement, and pushes what its proxy did, only for a link it
//!   named that confinement to, and every other is one it does not hold (ADR 0068, amended for
//!   #2444). A start's `confinement` (1.16) is in this row: it names the confinement the host
//!   composes for a chat to the link the start came on, so only a link that may confine sends
//!   one, and the desktop's relay sends it on for its window alone (ADR 0068, amended for
//!   #2407).
//! - **A launch that names a harness is the window's for its own host alone** (#2217). It is a
//!   chat the window composed with the sandbox it compiled for its own machine. A runner
//!   composes every harness chat it runs by its names (#2171), with the sandbox it compiles
//!   for itself, so it refuses one from `remote-link`; a relayed launch starts a program that
//!   names no harness, such as a shell.
//! - **Holding a project is the window's alone** (1.2): a hold says where the project is on the
//!   host's machine, and only the window, whose projects they are, says so or lets go.
//! - **Which projects a host is the home of is said by a device with full rights alone, on that
//!   host itself** (1.131, #10618; ADR 0134): opening one is the person's yes to what it
//!   contributes on that machine. It is never relayed: a runner is the home of none.
//! - **A project's numbers are dealt for the window alone** (1.3), as its holds are: `deal`
//!   and `dealt_already` go with the `hold_project` row.
//! - **"Relayed": a runner's host takes the window's own commands from its desktop's host**
//!   (ruled 2026-10-15, #2042; ADR 0078 and ADR 0068 amended). Over the link between hosts,
//!   `remote-link` may hold a project, deal its numbers, start with the window's `launch`,
//!   reply to a held project's hook lines, whose lines it is pushed, and confine a chat (#2217),
//!   whose proxy's notices it is pushed. **"Relayed" is enforced by
//!   the desktop's relay alone** (`purlis_host::Relay`), which sends these on for its own
//!   `local-ui` client only. The runner's host cannot tell a relayed command from one its peer
//!   composed, so a runner trusts its peer as it trusts the window: to compose the programs it
//!   starts and their environment, and to answer its chats' asks. That is why a runner admits
//!   one peer, the desktop that relays to it (`crate::hostlink::answer`). A runner's harness
//!   chats are started by their names, which its host composes (#2171, #2217); the relayed
//!   launch stays for a program that names no harness.
//! - **A held project's hook lines are heard and answered by the window** (1.3), on its own
//!   host or relayed. The host pushes each line to the links that hold the project, which only
//!   `local-ui` and a relayed `remote-link` may, and only they reply: a reply can carry an ask's
//!   answer.
//! - **A start marked as opting out of the sandbox is the window's alone, on every host** (ADR
//!   0078 §4, ADR 0068 amended 2026-10-15). It is refused from every other scope before the
//!   host hears of it, `remote-link` included: an opt-out is asked again on the device a chat
//!   moves to. What a relayed start runs is what the runner's trusted peer composed.
//! - **A held project's kept board is read and moved by the window's own link alone** (1.10,
//!   #2194). The kept board is what the window draws Needs you from, and its moves are the
//!   window's decisions on the lines it heard and the person's acts (an Ignore, an answer, a
//!   close). Only `local-ui` sends either; a relayed `remote-link` does not.
//! - **Taking a project's programs back, and quitting the host, are the window's alone** (1.13,
//!   #2006). What `programs_of` answers is how the window takes each chat back, the place of
//!   its confinement among it, which only the window confines; and `quit` ends every program
//!   and the host with them, which is the person's act of quitting purlis. A stop needs no
//!   human, so every other scope still has `stop` and `stop_all`. A program's note (1.39,
//!   #2025) is the window's own record of it, which it reads back as it takes the program back
//!   (a chat's browser, by its chat), so only the window keeps one.
//! - **A paired desktop asks its runner only which of its own window's programs run** (#4271,
//!   ruled 2026-11-01). So a restarted window finds the chats it started on a runner, and takes
//!   them back. The relay sends `programs_of` on for a `local-ui` client alone, and the runner
//!   answers a link between hosts only what was opened for the window that link named: never
//!   its own window's, another window's, or anything for a link that named none. A program's
//!   note stays the window's on its own host: **the desktop's relay keeps the window's note of
//!   each program it relays, and never sends it on** (1.102, #3380), so a link between hosts
//!   still keeps none. The relaying host keeps it as that window's, by the runner, the name it
//!   gives the window's link and the program, and puts it only into what that runner answers a
//!   link of that same window: notes come only from the relay the window wrote them to.
//! - **A window takes back its own runner chats' sandboxes after a re-link, and only its own**
//!   (1.22, #2511, ruled 2026-10-17). `take_back` is the desktop's relay's own word over the
//!   link between hosts, never a client's: on each link it makes for one window it names that
//!   window, and the runner names that link the confinements of the chats that window started
//!   there over the links before, made or composed for them. It names it no confinement the
//!   runner's own window made, and none made or composed for a link of another window. The
//!   window itself sends none: on its own host it takes its chats back with `programs_of`, and
//!   the desktop's relay refuses one from any client.
//! - **A browser is started and watched in the window alone** (1.6, #2012). A browser is a
//!   program started as the person, and what it shows is theirs: the pages of sites they are
//!   signed in to. No other scope starts one or attaches a view of one; a stop of one, like
//!   every stop, only removes power. **On a runner it is the window's as its host relays it**
//!   (1.38, #2050, spec #2041): a runner chat's browser runs in the runner's host, and the
//!   desktop's relay sends its start and its views on for its own `local-ui` client alone.
//! - **A chat's browser is driven through the window alone** (1.11, #2013). The window asks the
//!   person what a chat's browser may reach, starts it with that reach, and hands on each of
//!   the chat's acts with `browse`. No other scope sends an act; `remote-link` sends one only as
//!   the desktop's host relaying its window (1.38).
//! - **A browser is taken over, driven and handed back in the window alone** (1.14, #2014). What
//!   the person types into a page is theirs, and only the window, where they see the page, sends
//!   it, to its own host or relayed by it to a runner (1.38).
//! - **A login purlis performs is the window's alone** (1.18, #2016): it carries a vault's
//!   values, which only the window reads. Relayed to a runner (1.38, #2050) only as the window
//!   decided it (a runner chat's persona opted in for that pool, the desktop connected), and the
//!   runner holds the values only while the browser fills them, never storing them. **A kept
//!   login is this device's alone** (1.27, #2021): a browser opened from one, and a login that
//!   keeps one, are refused from `remote-link`, so a kept login never leaves the device it was
//!   made on.
//! - **Saving a held project is the window's alone** (1.7): the project's commits and pushes
//!   are the person's, and only the link that may save a project hears how saving it goes: what
//!   each look did and the host's question of who is mid-turn go only to the window's links that
//!   hold it, which alone answer the question. A hold relayed over a link does not carry it.
//! - **Only a human scope answers an ask, and a secret's ask only in the window** (V16, V75):
//!   `local-ui` and `approval`. Whether an ask elicits a secret is the host's to say
//!   ([`crate::session::Host::elicits_a_secret`]), and a host that does not say is taken to
//!   hold one, so `approval` is refused rather than let through.
//! - **The asks are the window's to give its own host, and a human scope's to read** (1.115,
//!   #9756, ADR 0135). The window alone knows what an ask's text is masked of, so it alone says
//!   what one shows, and it alone carries an accepted answer out on the chat's hook. A scope that
//!   may answer an ask reads them, `local-ui` and `approval`, and is offered what it may answer:
//!   a choice only the window may give is left out for any other. Neither is relayed: a runner
//!   chat's ask is held by the desktop's own host, where the window gave it, and the runner's
//!   host is asked nothing.
//! - **Phones are the person's, at their own computer** (1.116, #9758, ADR 0136 §7 and §8). The
//!   window and a terminal list them and take one out, which only removes power. Neither is
//!   relayed: a runner has no phones. No agent's scope hears of them.
//! - **Only the window lets phones in** (1.116, #9759, ADR 0136 §5 and §7): turning the route on
//!   opens this machine to a network, and pairing a phone (#9760) gives it the
//!   person's answers, so no terminal, agent or runner may do either, and neither is relayed.
//! - **`phone` is granted nothing here** (1.116, ADR 0136 §2), and so has no column: a paired
//!   phone speaks the client protocol alone, whose own table says what it may do, and no link of
//!   this protocol is ever admitted as it.
//! - **A stop needs no human** (ADR 0078 §4, ADR 0071): it only removes power. Every scope may
//!   send one but `editor`, which can make no agent act or stop (ADR 0081). `stop_all`, the
//!   kill switch, is a stop like any other, and its state a read like `list`.
//! - **Only the window writes in the event log through the host** (1.8). What it records is
//!   what the window decided (a run begun, a person's grant), and the log is the audit's source
//!   (ADR 0075): a scope that could write in it could record a person's act no person made.
//! - **Only the window re-arms** (ADR 0071, 1.5). Any agent can run a command, so a re-arm any
//!   other scope could send would put a person's power in every agent's hands. A `rearm` from
//!   another scope is refused in words saying where a re-arm is made. **A runner is re-armed by
//!   its desktop's window, through its desktop's host** (#2051, ADR 0078 §4 and ADR 0071 as
//!   amended, ruled V29b): a runner has no window of its own, so its peer's `remote-link` may
//!   re-arm it, and the desktop's host sends one only as its own window re-arms it, to the
//!   runners its stop reached, or on as it relays its window's link. No other scope of the
//!   desktop's host reaches a link.
//! - **`fleet-mcp` lists, watches events and stops.** Its clients are outside agents (HP-20),
//!   and an agent never holds a human power (V16): it does not type into, start, resize, view
//!   or answer a chat. A view of a terminal is left out until HP-20 asks for it.
//! - **`approval` answers, lists, watches and stops.** It is `charter inbox`: it never drives a
//!   chat.
//! - **`editor` has none of these commands.** Its four (`resolve`, `reveal`, `place`,
//!   `changes`) are ED-2's, and are its alone (ADR 0081).
//! - **`terminal` and `remote-link` send no `answer`, pending a ruling.** ADR 0078 lets
//!   `terminal` answer and a runner's `remote-link` carry an answer a desktop human scope sent;
//!   V75, ruled later, names only `local-ui` and `approval` as answerers. Both are refused the
//!   `answer` command until the operator rules, which fails closed; `remote-link`'s relayed
//!   `reply_heard` is the one way a hook's ask's answer reaches a runner (ruled 2026-10-15), and
//!   its relayed `change_reach` the one way a sandbox ask's answer does (#2217).
//! - **`unpair` is the paired desktop's, on its own link to the runner** (1.25, #2525). It takes
//!   that desktop out of the runner's peers as the person removes the runner (ADR 0078 §3), so
//!   only `remote-link` sends it where it is carried out, and a runner's host carries it out
//!   for the desktop the link's handshake proved, never another. No other scope is granted it,
//!   the window's included, whose own host holds no peers; and a relaying host refuses it, so it
//!   never reaches a runner but from the desktop that removes it.
//! - **`keep_profile` is the paired desktop's, on its own link to the runner** (1.43, #2049),
//!   as `unpair` is. It names a profile of the desktop's, which the runner keeps in a folder of
//!   its own with nothing of the desktop's in it, so a runner's chats can start on it. No other
//!   scope is granted it, the window's included, whose own host has its profiles already; and a
//!   relaying host refuses it, so it reaches a runner only from the desktop it is paired with.
//!   `forget_profile` (1.52, #4047), which takes one of the desktop's profiles off the runner, is
//!   granted and refused exactly as it is, and so is `kept_profiles` (1.57, #4060), which asks
//!   the names of the ones the runner keeps for that desktop, and `settings_held` (1.61, #4088),
//!   which asks the path and digest of each settings file it holds of one of them.
//! - **`sign_in_redirect` is the paired desktop's, on its own link to the runner** (1.59, #4044),
//!   as `keep_profile` is, for the sign-in that desktop started there. It reaches one login's own
//!   port and path on the runner's loopback, and nothing else there, and crosses no answer back.
//!   No other scope is granted it, the window's included, and a relaying host refuses it.
//!   `start_sign_in` (1.79) and the commands that read, type to and end that sign-in are granted
//!   and refused exactly as it is: the runner runs its own `purlis profile sign-in` of a profile
//!   it keeps for that desktop, held to that link, so a sign-in reaches the runner the link
//!   proved by its key.
//! - **`name_window` is the window's, on a link to its own host** (1.31, #2623). It names the
//!   window by the name it keeps for that link across its restarts, so its host's relay names it
//!   to a runner the same way after a restart, and the window takes back its runner chats. Only
//!   `local-ui` sends it: a name another scope gave would take the window's chats. A relaying host
//!   never sends it on, and says only a digest of it to the other host, so `remote-link` is never
//!   granted it, and a runner never learns the name.
//! - **`relay_to` is the window's alone** (1.33, #2679). It has the desktop's host link to a
//!   runner with this device's key and run the runner's connector, which is a human act (ADR
//!   0078 §2 and §4): no agent's scope reaches a link. A relaying host refuses it, so a window
//!   whose link is relayed never asks the runner to relay again.
//! - **A host's own event log is read by the window, on its own host or relayed** (1.41,
//!   #3393, ADR 0078 §7). It is the audit's source and names what each chat ran, so only the
//!   window reads it: on the desktop it reads this machine's from its own disk, and a runner's
//!   through its host's relay, from a cursor of its own for that runner's device. Nothing of a
//!   runner's log is copied into the desktop's. No other scope is pushed it.
//! - **`take_code` and `give_code` are the window's, relayed for it** (1.34, #2046). They write
//!   into a repository of a project the host holds, and read its branches back: what the window
//!   decides moves between the desktop and a runner, as holding the project is. A relaying host
//!   sends them on for a `local-ui` client alone, so `remote-link` is granted them only as the
//!   desktop's host relaying its window, never as any other client of it.
//! - **`take_conversation` and `give_conversation` are the window's, relayed for it** (1.44,
//!   #2048), for the same reason: they carry the conversation of a chat the window moves, into
//!   and out of the harness folder of a profile the host holds it on. `clones_of` (1.51,
//!   #3811) too: it names the clones a chat the window moves back may bring with it. And
//!   `repos_held` (1.69, #4569): what a chat's fresh runner holds, which the window proves it has
//!   before it lets that runner go. And `heads_held` (1.100, #7866): what a runner holds of one
//!   repository, which the window leaves out of its next send there. And `let_folder_go` (1.141,
//!   #10328): the commit the window has fetched of an ended chat's branch, for the host to judge
//!   whether that folder may go. It removes, so no other client of the runner may ask it.
//!   And `disk_held` (1.142, #10756): what holds the disk those repositories are on, by kind and
//!   size alone.
//! - **DevTools are the window's alone, on its own host** (1.45, #2028). What DevTools reach is
//!   the whole of the inspected page: its scripts, its storage, what it typed and was filled
//!   with. Only the person, driving the browser in their own window, opens them, so `inspect`,
//!   `inspector_input` and a view of DevTools are `local-ui`'s, never relayed to a runner's
//!   browser, and no other scope's: a chat's tools, the fleet's and the terminal's never reach
//!   them.
//! - **A grade asked for from a terminal is the person's, at their own terminal** (1.63, SK-61,
//!   #3241; ruled 2026-10-31). It spends their account on their own yes, so only `terminal` asks:
//!   its credential is one a chat's sandbox denies, and a peer inside a chat is refused every
//!   scope on this socket. No agent's scope, `fleet-mcp` or `approval`, spends that way, and
//!   neither does `remote-link`: a runner's terminal never spends through a desktop, nor a
//!   desktop's through a runner. The window has its own Grade button, so it is not granted the
//!   asking. **The asking asks no more than the window's own press does.** The host relays the
//!   ask, and the window runs it through the one check every press takes, the plan's consent
//!   digest, with the same caps. Only `local-ui` runs it, on its own host: a relaying host refuses
//!   all of it.
//! - **A skill change at a terminal on an org's project is audited by the host, for the
//!   terminal alone** (1.82, SK-11a, #6030; ADR 0100 as amended 2026-11-10). It is not `record`:
//!   the terminal hands the host the change, never an entry, and the host composes one of three
//!   kinds and says the terminal made it. Only `terminal` asks, whose credential a chat's sandbox
//!   denies and whose socket refuses a peer inside a chat, so nothing a chat does writes such an
//!   entry. The window audits its own changes through `record`, so it is not granted it; no
//!   agent's scope makes a person's skill change; and no link carries it: the change is made on
//!   this machine, and audited in its log.

use crate::auth::Scope;

/// One thing a scope may be granted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Power {
    /// `list`.
    List,
    /// `attach_view` and `detach_view` (and 1.0's `attach` and `detach`): a view of a hosted
    /// program, of any kind.
    View,
    /// `write`: bytes typed into a chat.
    Write,
    /// `resize`.
    Resize,
    /// `answer` an ask that elicits no secret.
    Answer,
    /// `answer` an ask that elicits a secret.
    AnswerASecret,
    /// `hold_asks` and `answer_carried` (1.115, #9756), and hearing the pushed `carry_answer`:
    /// the window giving its host a project's asks, and carrying an accepted answer out.
    HoldAsks,
    /// `follow_asks` (1.115, #9756), and hearing the pushed `asks` and `ask_changed`: reading the
    /// asks a host holds.
    FollowAsks,
    /// `phones` and `remove_phone` (1.116, #9758), and hearing the pushed `phones_changed`.
    Phones,
    /// `set_route` (1.116, #9759), and `pair_phone`, `confirm_phone` and `cancel_pairing` (#9760):
    /// the route phones come in on, and pairing one. And `settle_phone_key` (1.129): the press on
    /// a paired phone's new key.
    LetPhonesIn,
    /// `stop`.
    Stop,
    /// `start_program` (and 1.0's `start`): a hosted program of any kind.
    Start,
    /// `subscribe` and `unsubscribe`.
    Subscribe,
    /// The UI RPC: the app's own commands, vault values and settings writes among them.
    UiRpc,
    /// `hold_project` and `let_go_of_project` (1.2): where a project is on the host's machine.
    Hold,
    /// `start_saving`, `stop_saving`, `fetch_project` and `mid_turn` (1.7): whether and how the
    /// host saves a held project, and hearing the pushed `saving` and `who_is_mid_turn`. The
    /// window's alone: a relayed hold does not carry it.
    Save,
    /// A start's `launch` (1.2): a program, its words and its environment as the window composed
    /// them.
    Launch,
    /// `reply_heard` (1.3): the window's reply to a line a held project's hooks wrote.
    Heard,
    /// A chat's confinement (1.4): `confine`, `let_go_of_confinement`, `change_reach` and
    /// `reach_of`, and hearing the pushed `sandbox`.
    Confine,
    /// `rearm` (1.5): lets programs start again after the kill switch.
    Rearm,
    /// `start_program` and `attach_view` of the kind `browser` (1.6): a browser started as the
    /// person, and what it shows; `take_over`, `hand_back`, `browser_input` and `size_browser`
    /// (1.14), the person driving it; and `browse` (1.11), an act of a chat's browser, which the
    /// window hands on once it has decided the chat may have one.
    Browser,
    /// `record` (1.8): a write in the event log the host holds.
    Record,
    /// `log_in` (1.18, #2016): a login purlis performs in a browser, carrying the values from a
    /// vault. The window's, relayed by its host to a runner's browser as the window decided it
    /// (1.38, #2050).
    LogIn,
    /// A kept login (1.27, #2021): a browser's start from one, and a `log_in` that keeps one.
    /// This device's alone: never relayed, so a kept login stays where it was made.
    KeptLogin,
    /// A start that opts its chat out of the sandbox (`without_sandbox`): the window's alone.
    OptOut,
    /// A start's `launch` that names a harness (#2217): a chat the window composed with the
    /// sandbox it compiled for its own machine, taken by the window's own host alone.
    LaunchAHarness,
    /// `board_moved` and `board` (1.10), `tell_home` (1.130) and `home_masks` (1.139): what a held
    /// project's kept board holds, what its chats are answered from in the home, what that home alone
    /// masks, and the window's moves of the board.
    Board,
    /// `open_at_home`, `leave_home` and `home_projects` (1.131, #10618): which projects a host is
    /// the home of, and the person's yes to one. A device with full rights on this machine's own
    /// host: never relayed, since a runner's projects are its desktop's.
    Home,
    /// `programs_of` (1.13): a held project's programs, with what a window takes each back by,
    /// its confinement's place among them. A link between hosts is answered its window's alone
    /// (#4271).
    ProgramsOf,
    /// The window's note of each program, kept in the host by `note_program` and a start's
    /// `note` (1.39, #2025); and that a link's chats come back to it, so its ports stay (#2625);
    /// a program held still and let go on (`hold`, 1.85, #6015), and a program ended as a
    /// hibernation (`hibernate`, 1.96, #7630).
    Reattach,
    /// `quit` (1.13): the host ends every program and stops; and `stand_down` (1.128, #10478):
    /// it stops where it has none.
    Quit,
    /// `take_back` (1.22): a relaying host names the window a link is for, and is named again
    /// the confinements of the chats that window started. Never the window's own.
    TakeBack,
    /// `unpair` (1.25, #2525): the desktop on a link between hosts taken out of the runner's
    /// peers, as it removes the runner.
    Unpair,
    /// `keep_profile` (1.43, #2049): a desktop's profile kept on its runner, and
    /// `forget_profile` (1.52, #4047): one taken off it, `stage_profile_settings` (1.56,
    /// #4081): the batches of its settings, `kept_profiles` (1.57, #4060): the ones kept
    /// there, and `settings_held` (1.61, #4088): what it holds of one.
    KeepProfile,
    /// `sign_in_redirect` (1.59, #4044): a sign-in's redirect handed to a login on the runner;
    /// and `start_sign_in`, `sign_in_next`, `sign_in_input` and `end_sign_in` (1.79): the
    /// runner's own sign-in, run over the desktop's link to it.
    SignInRedirect,
    /// `name_window` (1.31, #2623): the window names itself on a link to its own host, by the
    /// name it keeps for that link. The window's alone.
    NameWindow,
    /// `link_now` (1.92, #7134): the window asks its own host to link to the runner it relays
    /// the window's link to again now. The window's alone.
    LinkNow,
    /// `relay_to` (1.33, #2679): the window's link relayed by its own host to a runner it keeps.
    RelayTo,
    /// `take_code` and `give_code` (1.34, #2046): a repository's history moved between the
    /// desktop and a runner as a git bundle; and `take_conversation` and `give_conversation`
    /// (1.44, #2048): a moving chat's conversation carried with it; and `clones_of` (1.51,
    /// #3811): the clones a host holds in a workspace; `repos_held` (1.69, #4569): every
    /// repository in the projects a host keeps; `heads_held` (1.100, #7866): what it holds of
    /// one; `let_folder_go` (1.141, #10328): a branch folder whose work is fetched, to go; and
    /// `disk_held` (1.142, #10756): how full the disk they are on is.
    Code,
    /// `inspect`, `inspector_input` and `attach_view` of the kind `inspector` (1.45, #2028): the
    /// real DevTools of a page the person drives. The window's alone, on its own host: never
    /// relayed, since what DevTools reach is the whole of the page, and never any other scope's.
    Inspect,
    /// `log_end`, and the host's own event log pushed from a cursor for its device (1.41,
    /// #3393): the window's, on its own host or relayed to a runner's.
    EventLog,
    /// `ask_grade` (1.63, SK-61): a skill's plan and its start asked for from a terminal, and
    /// hearing the grade's steps. The person's, at their terminal, and no other scope's.
    AskGrade,
    /// `answer_grade` and `grade_step` (1.63, SK-61): the window running a grade a terminal asked
    /// for, and hearing `grade_asked` and `stop_grade`.
    RunGrade,
    /// `audit_skill_change` (1.82, SK-11a): a skill change the person makes at their terminal on
    /// an org's project, written in the event log by the host. The person's, at their terminal,
    /// and no other scope's.
    AuditSkillChange,
}

impl Scope {
    /// Whether this scope is granted `power`: the table above, and nothing else.
    pub fn may(self, power: Power) -> bool {
        use Power as P;
        use Scope as S;
        match self {
            S::LocalUi => !matches!(
                power,
                P::TakeBack
                    | P::Unpair
                    | P::KeepProfile
                    | P::SignInRedirect
                    | P::AskGrade
                    | P::AuditSkillChange
            ),
            S::Terminal => matches!(
                power,
                P::List
                    | P::View
                    | P::Write
                    | P::Resize
                    | P::Stop
                    | P::Start
                    | P::Subscribe
                    | P::AskGrade
                    | P::AuditSkillChange
                    | P::Phones
            ),
            // Only the window names itself: every other scope is refused it below, as none of
            // their rows lists it.
            S::RemoteLink => matches!(
                power,
                P::List
                    | P::View
                    | P::Write
                    | P::Resize
                    | P::Stop
                    | P::Start
                    | P::Subscribe
                    | P::Hold
                    | P::Launch
                    | P::Heard
                    | P::Confine
                    | P::Browser
                    | P::LogIn
                    | P::TakeBack
                    | P::Unpair
                    | P::KeepProfile
                    | P::SignInRedirect
                    | P::Code
                    | P::Rearm
                    | P::EventLog
                    | P::ProgramsOf
            ),
            S::FleetMcp => matches!(power, P::List | P::Stop | P::Subscribe),
            S::Approval => matches!(
                power,
                P::List | P::Answer | P::FollowAsks | P::Stop | P::Subscribe
            ),
            // A phone speaks the client protocol alone (ADR 0136 §2).
            S::Editor | S::Phone => false,
        }
    }
}

#[cfg(test)]
mod tests;
