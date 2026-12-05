window.BENCHMARK_DATA = {
  "lastUpdate": 1796457329425,
  "repoUrl": "https://github.com/purlis/purlis",
  "entries": {
    "budget run (macos-max, evidence)": [
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "7c77dd663b10efcc5d4c36122fe5e7c57b8c5d29",
          "message": "The window bench's next pane presses New shell in the empty pane New tab opens (#7737) (#8341)\n\nSince #4758 the strip's + opens a tab of one empty pane and starts nothing, so the bench's\nnext pane, which pressed New tab and waited for a terminal, timed out with 'no pane opened'\nin budget run 46326204284, in both arms. It now presses the empty pane's New shell, which\nruns $SHELL, the bench's load. A workflow-shape test holds the budget run's --grep to tests\nthat stand alone in their spec file.\n\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MYN29QX4T9RNJSAN7G3ZGA\nPurlis-Persona: steward\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T01:39:00Z",
          "tree_id": "75091876100a2c90ef99cb336548141aaf458f41",
          "url": "https://github.com/purlis/purlis/commit/7c77dd663b10efcc5d4c36122fe5e7c57b8c5d29"
        },
        "date": 1796006083518,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 40, 40, 40, 41, 41, 40, 40, 40, 38 ms; worst 49 ms; commit 7c77dd663b10efcc5d4c36122fe5e7c57b8c5d29, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 44, 43, 44, 45, 43, 40, 43, 41, 43 ms; worst 52 ms; commit 7c77dd663b10efcc5d4c36122fe5e7c57b8c5d29, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 43, 39, 39, 39, 39, 39, 39, 38, 39 ms; worst 45 ms; commit 7c77dd663b10efcc5d4c36122fe5e7c57b8c5d29, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 41, 38, 41, 39, 39, 40, 39, 39, 39 ms; worst 42 ms; commit 7c77dd663b10efcc5d4c36122fe5e7c57b8c5d29, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "c3273bcba0f552aa7ac2fb96a3e694c38e261a65",
          "message": "Remove Agent identity's unreachable setup commands (#8313) (#8338)\n\n* Remove Agent identity's unreachable setup commands (#8313)\n\nSince #8276 no window caller asks agent_identity_create, _create_cancel,\n_reopen, _create_from_address, _stand, _lines or _finish, and _finish and\n_stand still read an App's key. They are unregistered and deleted with their\nbindings, uiRpc entries, commandOrder and writeSites lines, and the fields\nonly setup drew. agent_identities and agent_identity_remove stay; removal\nstill signs the App's JWT for its page and mints no installation token.\nThe core's refused setup functions stay until the switch goes (ADR 0128,\namended 2026-11-30).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MT7XTSNHGKFK0QQ842TT38\nPurlis-Persona: steward\n\n* Agent identity: trim the last stale fixtures; the amendment names the narrowed criterion (#8313)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MT7XTSNHGKFK0QQ842TT38\nPurlis-Persona: steward\n\n* Agent identity: removal's stand asks for no access token, tested (#8313)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MT7XTSNHGKFK0QQ842TT38\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T01:51:47Z",
          "tree_id": "e3e1186222d56783747bdaf0c7142da5895b9193",
          "url": "https://github.com/purlis/purlis/commit/c3273bcba0f552aa7ac2fb96a3e694c38e261a65"
        },
        "date": 1796007747538,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 42, 41, 41, 38, 37, 41, 40, 38 ms; worst 47 ms; commit c3273bcba0f552aa7ac2fb96a3e694c38e261a65, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 46,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 48, 54, 46, 44, 47, 44, 43, 41, 46 ms; worst 56 ms; commit c3273bcba0f552aa7ac2fb96a3e694c38e261a65, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 42, 40, 39, 38, 38, 37, 37, 41 ms; worst 47 ms; commit c3273bcba0f552aa7ac2fb96a3e694c38e261a65, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 41, 41, 40, 39, 39, 41, 38, 39, 38 ms; worst 41 ms; commit c3273bcba0f552aa7ac2fb96a3e694c38e261a65, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "36d7c48b81745ee33a8b1ec3f6b2218db2d66794",
          "message": "The sign-in check runs holding Claude Code's state-file lock, so it leaves none (#8057) (#8336)\n\n* The sign-in check runs holding Claude Code's state-file lock, so it leaves none (#8057)\n\nClaude Code 2.1.332's auth status saves its first-run marks under its own\nlock and exits with the lock often still there; the next chat or keep\non the profile waited up to 10 s for it to turn stale. purlis now runs\nthe check holding that lock (its flock, then the mkdir folder, as\nkeeps do), so the check makes none, and lets go of only its own.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MV2WFJRDD8N6S5M526JW9Q\nPurlis-Persona: steward\n\n* Changelog fragment for #8057\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MV2WFJRDD8N6S5M526JW9Q\nPurlis-Persona: steward\n\n* Review fixes for #8057: the check through the keep path, one stand-in, patience tied to the stale mark\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MV2WFJRDD8N6S5M526JW9Q\nPurlis-Persona: steward\n\n* The auth status stand-in, shared by the lock tests (#8057)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MV2WFJRDD8N6S5M526JW9Q\nPurlis-Persona: steward\n\n* Review of #8336: a locked check ends short of the stale mark, the stand-in lives under tests/, signed out leaves no lock\n\n- A check holding the state file's lock is given PATIENCE_UNDER_LOCK (8 s),\n  asserted to end more than 1 s before the 10 s stale mark (Look::status_within).\n- stand_in moves to claude_wrap/tests/stand_in.rs and takes the exit code.\n- a_check_that_says_signed_out_under_the_lock_leaves_no_lock.\n- The changelog says what was measured.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MV2WFJRDD8N6S5M526JW9Q\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T01:56:19Z",
          "tree_id": "9c0cb2de3f185d3356dfc9e3c239299a40389edf",
          "url": "https://github.com/purlis/purlis/commit/36d7c48b81745ee33a8b1ec3f6b2218db2d66794"
        },
        "date": 1796008974349,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 45, 42, 41, 41, 44, 45, 41, 43, 43 ms; worst 48 ms; commit 36d7c48b81745ee33a8b1ec3f6b2218db2d66794, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 44, 45, 44, 42, 43, 44, 43, 44, 43 ms; worst 55 ms; commit 36d7c48b81745ee33a8b1ec3f6b2218db2d66794, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 40, 39, 41, 39, 40, 39, 39, 44 ms; worst 45 ms; commit 36d7c48b81745ee33a8b1ec3f6b2218db2d66794, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 42, 40, 36, 41, 38, 39, 40, 38, 41 ms; worst 42 ms; commit 36d7c48b81745ee33a8b1ec3f6b2218db2d66794, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "5bb41894f6033686a4eb747799670da28f68b9a1",
          "message": "sweep.rs holds the effort's types, Limits and the Records seam (V1.1, #8128) (#8343)\n\n* sweep: V1.1's tests, red before the module (#8128)\n\nThe unit tests of sweep's types, Limits, the Records seam and the mark id;\nthe compile test that names every type design §13 lists for V1; and the\nno-sleep lint's planted-sleep case for sweep's files. Red: the module is a stub.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: the effort's types, Limits and the Records seam (#8128)\n\ncrates/purlis-core/src/sweep.rs holds what every later ticket of map #7990\nspeaks: Asked, Mode, Scope, Folder, Trigger, BranchPolicy, Swept, Kept and\nPruneKept's mapping onto it, Removal, Because, Failure, FailWhy, Step, Mark\nand its clock-minted id, RemovedLine, the Records trait with a counting fake,\nRecovered, Cleared and Limits. prune's Asker moves here with the derivation\nof who judges (ADR 0110 §5); prune imports it. Nothing reads, removes or\nstarts a timer. Removed's line shape, trigger_request among it (D26.10), is\nrecorded in plane-format.md; nothing writes the store yet.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: review fixes (#8128)\n\nA gone folder whose task runs maps onto Kept::Task; a Removed line's id is a\nULID; the limit scan follows escapes, raw strings, char literals and strings\nacross lines (its own test, seen red without escapes); the counting fake's\ntest claims only the counting; mark ids say they sort by millisecond.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: red tests, an unreadable record or lock is an error (D26.11)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: open_marks and lock_mark answer io::Result (D26.11)\n\nAn intent record that cannot be read is an error, never \"nothing open\", and\na lock that cannot be opened is an error, never \"another holds it\": every\ncaller holds on Err and keeps the folder. The counting fake gains a failure\nmode, through which both are tested.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: prune says its kept reasons from PruneKept, one copy of the words (#8128)\n\nprune's why_kept and gone_folder answer a PruneKept, and the Kept lines are\nprinted through Kept::from, so the words live once, in sweep. The kept-reason\ntable pins every reason to today's literal, collecting each mismatch (seen red\nrow by row against mutated words). The Removed line's test pins a trigger with\na stray request and the always-written title and bytes_freed, which\nplane-format.md now says. The compile test opens unsteered, as every it test does.\nGoneNotFinished keeps folding into Unread: carrying its NotFinished would\nchange prune's words.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T03:10:10Z",
          "tree_id": "9eb01045f4f7cc3b544ca8f8617a6f51ed2195f5",
          "url": "https://github.com/purlis/purlis/commit/5bb41894f6033686a4eb747799670da28f68b9a1"
        },
        "date": 1796011974947,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 42, 40, 41, 41, 41, 42, 38, 41 ms; worst 47 ms; commit 5bb41894f6033686a4eb747799670da28f68b9a1, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 44, 44, 43, 42, 42, 44, 43, 42, 43 ms; worst 56 ms; commit 5bb41894f6033686a4eb747799670da28f68b9a1, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 43, 41, 39, 39, 39, 41, 39, 40, 38 ms; worst 45 ms; commit 5bb41894f6033686a4eb747799670da28f68b9a1, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 41, 40, 36, 40, 39, 38, 40, 39, 40 ms; worst 41 ms; commit 5bb41894f6033686a4eb747799670da28f68b9a1, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "c0e1aa734de047a6aa84606239ca6700a646c507",
          "message": "A failed links read keeps the folder: red-first tests at finished::links (#8004) (#8350)\n\n* finished::links hands its two reads to links_read, so a test can make either fail (#8004)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N5WDC3WT2ZCS80XW22AJ43\nPurlis-Persona: steward\n\n* A failed folders() or git status read in finished::links keeps the folder (#8004)\n\nEach test was seen red by a deliberate mutation: dropping the Err guard on the\nfolders() read, and dropping the unread push after a failed git status.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N5WDC3WT2ZCS80XW22AJ43\nPurlis-Persona: steward\n\n* dispatchplace: the once-per-workspace links read misses a link made after it (#8004)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N5WDC3WT2ZCS80XW22AJ43\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T03:53:44Z",
          "tree_id": "2fa9390ba4ee8bcc44fc12961fefbfb00d13a70a",
          "url": "https://github.com/purlis/purlis/commit/c0e1aa734de047a6aa84606239ca6700a646c507"
        },
        "date": 1796013771746,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 39, 44, 42, 43, 41, 41, 39, 40 ms; worst 45 ms; commit c0e1aa734de047a6aa84606239ca6700a646c507, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 47, 43, 44, 43, 46, 42, 45, 44, 44 ms; worst 52 ms; commit c0e1aa734de047a6aa84606239ca6700a646c507, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 40, 55, 38, 38, 38, 41, 39, 38 ms; worst 55 ms; commit c0e1aa734de047a6aa84606239ca6700a646c507, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 41, 38, 37, 40, 38, 39, 38, 37, 40 ms; worst 41 ms; commit c0e1aa734de047a6aa84606239ca6700a646c507, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "676542d5af4928afab9150997a94bdacdfb08345",
          "message": "Pool setup: the link strip says where a pool's link stands, its tries and round trip (#7865) (#8335)\n\n* pool status: a kept link says where it stands, and purlis pool status reads it (#7865)\n\nA kept link's Status (attempt, cause, next try, the last dial's step\ntimes, RTT from its pings), held by the window per pool and read by\na new read-only purlis pool status over the hook socket in a chat\nand the window line outside one. Typed words only: no host, user,\npath or key reaches the output.\n\nPart of #7865.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* pool status: a stopped link keeps its word, no path in a chat's refusal, a dropped link stops answering (#7865)\n\nReview fixes: a pool whose link stopped on a refusal, a changed host key or a\ngone runner still says so once the link ends; an unreadable pools file is\nrefused without its path; a link let go of during a pause stops at once; a link\nthat just ended reads as connecting; one OUTCOMES list, in steps.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* pool status: a later link clears a stopped word, a removed pool is forgotten, a chat's ask reads the window's own store (#7865)\n\nReview of #8094: a refusal or a changed host key no longer comes back once a later\nlink comes up or ends without stopping, or once the pool is removed and made again\nunder its name. The window line's answer is one function with a test, the CLI checks\nthe name with usable_pool_name itself, and the not-a-pool refusal is said once.\n\nThe hook socket's PoolStatus answer read machine::config_root(), which a fenced test\nrefuses: it reads the store the window keeps its pools in, as the other asks do.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* report diagnostics: a local file of the last 7 days' step lines, each pool's standing and last check, the link's tries and the versions, with no host or path (#7865)\n\nPart 4 of #7865. The core reads the step lines back from the app's log, keeping\nonly the contract's words, numbers and ids. A pool's standing says what the\nwindow's last doctor check found, as a cause word or 'passed'. A new ask,\nPoolStandings, on the hook socket and the window line answers every pool at once.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* report diagnostics: review fixes: the log's docs name its new reader, counts agree, the file is named as the person finds it (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* report diagnostics: the version test reads the session protocol's version, not a number of its own (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* report diagnostics: owner-only file, says where it lands and that purlis save could commit it, a step line's target only where a target is (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* pool standings: the every-kind-of-ask test counts the new ask (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: a strip under the status bar says where the pool's link stands, its try and the next, its round trip and last check, the last link folded (#7865)\n\nPart 1 of #7865, the prototype's bar C. pool_setup_standing answers the\nStanding purlis pool status prints; every word is the window's own.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: one status bar, its state from the kept link first, the link's numbers folded into it (#8335 review)\n\nThe strip is gone: PoolStatusBar takes the Standing and draws its try, the next,\nthe last try's cause, the round trip, the last check and the folded last link,\nwith one state and one Try now; Pool setup's own state only where the link says\nnothing. A step or cause it has no words for shows as itself. The standing read\nis classed Model and measured; stepWords.test.ts is a Rust reader in CI.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: the step words are held to STEP_NAMES the app exports, so the test reads no Rust and CI's files are as main has them (#8335 review)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: the bar's facts read apart, and the notice ground names the disclosure and the status cells drawn on it (#8335)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: the folded bar's baselines, from #8335's stories run (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: a made pool's refused link is turned away in the link's own cause, never not added; the bar reads the shown pool; the facts' dots sit in the gaps (#8335 re-review)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: prettier on the bar (#8335)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: the facts' gap is wide enough for its dot, and the row clips across only, so no descender is cut (#8335)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: the bar's baselines with the facts spaced, from #8335's stories run (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T03:55:48Z",
          "tree_id": "6f8294a350f2234708d4e5698e7ada478da316de",
          "url": "https://github.com/purlis/purlis/commit/676542d5af4928afab9150997a94bdacdfb08345"
        },
        "date": 1796015287212,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 41, 42, 42, 43, 41, 43, 41, 42, 39 ms; worst 48 ms; commit 676542d5af4928afab9150997a94bdacdfb08345, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 45, 42, 46, 43, 42, 41, 44, 44, 44 ms; worst 57 ms; commit 676542d5af4928afab9150997a94bdacdfb08345, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 40, 40, 37, 40, 41, 41, 43, 37 ms; worst 45 ms; commit 676542d5af4928afab9150997a94bdacdfb08345, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 40, 39, 36, 39, 39, 38, 39, 37, 42 ms; worst 42 ms; commit 676542d5af4928afab9150997a94bdacdfb08345, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "1953f6f192d397232a8752670cb4abcf2f3759a8",
          "message": "ConfirmList cuts its names at words (#7990) (#8349)\n\n* ConfirmList: a story play that every drawn name is cut at a word (red) (#7990)\n\nNamesCutAtWords opens the review list with a very long name going and\nstaying, and holds every drawn name to expectCutAtWords and every label\nto no stylesheet cut. Red on main's ConfirmList, whose names are a\nRowLabel the list's CSS ellipsis cuts inside a word.\n\ncutAtWords.testkit.ts is K0's copy of CutWords.stories' checks, byte for\nbyte, so K0's own commit adds the same file.\n\nPart of #7990\nRefs #8118\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N606C9D2Q3SY40XQ3AT8VS\nPurlis-Persona: steward\n\n* ConfirmList: each list's name room is watched by one observer (red) (#7990)\n\nW1's count for the CutRoom each list will hold: one ResizeObserver per\nlist, on its room, none on an item. Red on main's ConfirmList, which\nwatches no room.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N606C9D2Q3SY40XQ3AT8VS\nPurlis-Persona: steward\n\n* ConfirmList cuts its names at words (#7990)\n\nEach list's items sit in one CutRoom, and each name is a CutWords whose\nless is what its row's edge, its description (which never gives way),\nits Changed mark and its size take, measured with the room's measure in\nthe parts' own font. RowRoom reads the row's edge, gaps and part font\nonce per list each time the room is told a width or font, never in a\nrow (W1). The box's scrollbar gutter is held from the first, so the\nroom a name is cut to does not move as the scrollbar comes.\n\nThe heard name stays whole: the drawn words are aria-hidden beside it.\n\nPart of #7990\nRefs #8118\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N606C9D2Q3SY40XQ3AT8VS\nPurlis-Persona: steward\n\n* ConfirmList review fixes: an empty trail's gap, counts with a width told (#7990)\n\nA staying row draws its trail empty, and its gap is still taken, so the\nname's less counts it. The open's counts with the room told a width are\nrecorded (ItemRowAt 140 at 35 items, 4 a row; RowRoom 4), the fate and\nreason share one span, and the story holds a short name whole.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N606C9D2Q3SY40XQ3AT8VS\nPurlis-Persona: steward\n\n* ConfirmList's story baselines, from PR #8349's stories run 46346217887 (#7990)\n\nEvery ConfirmList picture: names cut at whole words then \"…\" where\nthey were cut inside a word, and NamesCutAtWords' own. Taken with\ntools/story-baselines-pull.mjs and reviewed.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N606C9D2Q3SY40XQ3AT8VS\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T04:16:32Z",
          "tree_id": "862868f05e96004c96369b40bee1623ee336ae07",
          "url": "https://github.com/purlis/purlis/commit/1953f6f192d397232a8752670cb4abcf2f3759a8"
        },
        "date": 1796016669016,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 42, 40, 44, 39, 41, 43, 41, 40, 41 ms; worst 49 ms; commit 1953f6f192d397232a8752670cb4abcf2f3759a8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 45, 42, 42, 45, 42, 43, 42, 45, 44 ms; worst 57 ms; commit 1953f6f192d397232a8752670cb4abcf2f3759a8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 60, 42, 39, 42, 41, 40, 40, 41, 44, 38 ms; worst 60 ms; commit 1953f6f192d397232a8752670cb4abcf2f3759a8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 37.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 39, 37, 54, 36, 36, 38, 37, 41 ms; worst 54 ms; commit 1953f6f192d397232a8752670cb4abcf2f3759a8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "b146d48988e91614cff69e292175430f13e6ec29",
          "message": "Revert \"Release macOS build: compile everything but the app lib first, then tauri build (#7851) (#8270)\" (#8387)\n\nThis reverts commit dbff16b0ff972432f881501f46e3780b9acb7156.\n\nOn main's dev build run 46275248517 the two-pass split took 255 s + 423 s\n= 678 s for the macOS (.app) compile, against 607-638 s (median about\n614 s) for the single tauri build before it. Slower, so back to one run.\n\ntools/release-features.mjs keeps tree()'s features argument, which the\nNEVER_SHIPPED canary from #8240 uses; only the build's own features are\nno longer read.\n\nRefs #7851.\n\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MHYJGS3XTWZJRHWMGA8HRN\nPurlis-Persona: steward\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T07:22:29Z",
          "tree_id": "77a0eb4d6a3e6fe8e56b75e5d5b27fa76de241b1",
          "url": "https://github.com/purlis/purlis/commit/b146d48988e91614cff69e292175430f13e6ec29"
        },
        "date": 1796028171905,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 46, 41, 39, 60, 42, 45, 40, 39, 48 ms; worst 60 ms; commit b146d48988e91614cff69e292175430f13e6ec29, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 45, 43, 45, 43, 47, 43, 41, 43, 45 ms; worst 53 ms; commit b146d48988e91614cff69e292175430f13e6ec29, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 52, 51, 48, 51, 51, 50, 47, 51, 47 ms; worst 52 ms; commit b146d48988e91614cff69e292175430f13e6ec29, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 55, 50, 48, 49, 50, 49, 51, 49, 51 ms; worst 55 ms; commit b146d48988e91614cff69e292175430f13e6ec29, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 39, 41, 41, 44, 40, 45, 41, 40, 41 ms; worst 45 ms; commit b146d48988e91614cff69e292175430f13e6ec29, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 41, 40, 38, 37, 35, 37, 38, 38, 43 ms; worst 43 ms; commit b146d48988e91614cff69e292175430f13e6ec29, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 39, 43, 42, 45, 42, 43, 42, 44 ms; worst 45 ms; commit b146d48988e91614cff69e292175430f13e6ec29, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 34, 38, 43, 41, 43, 41, 42, 40, 42 ms; worst 43 ms; commit b146d48988e91614cff69e292175430f13e6ec29, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "9366e4243467e8e49de15aa8cb9e84f59350b523",
          "message": "The store's reads stay stale at once through a clock step (#8255) (#8392)\n\nTanStack judges staleness from Date.now() against dataUpdatedAt. With\nstaleTime 0, an answer dated ahead of a wall clock stepped back looked\nfresh: a withinOneTick reader that mounted or came to the front was not\nasked for and drew nothing (H15 forbids it the held answer), and\naskRead handed back the held answer, a read from before its ask.\nstaleTime -Infinity (STALE_AT_ONCE) is stale whatever the clock says\nand sets no stale timer. Followed reads keep staleTime Infinity with\nrefetchOnMount \"always\".\n\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8NH7T76A3D0FYQCZMF27V44\nPurlis-Persona: steward\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T07:49:03Z",
          "tree_id": "86c5acaaeaf0120f9bb5f8fb4c1f45d07977c0b2",
          "url": "https://github.com/purlis/purlis/commit/9366e4243467e8e49de15aa8cb9e84f59350b523"
        },
        "date": 1796029461282,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 42, 44, 41, 40, 43, 39, 40, 39, 41 ms; worst 44 ms; commit 9366e4243467e8e49de15aa8cb9e84f59350b523, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 46, 43, 46, 44, 42, 44, 42, 43, 42 ms; worst 54 ms; commit 9366e4243467e8e49de15aa8cb9e84f59350b523, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 51, 49, 52, 67, 51, 45, 52, 52, 50 ms; worst 67 ms; commit 9366e4243467e8e49de15aa8cb9e84f59350b523, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 49, 50, 48, 50, 57, 47, 51, 49, 46 ms; worst 57 ms; commit 9366e4243467e8e49de15aa8cb9e84f59350b523, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 43, 41, 41, 38, 39, 41, 39, 39, 44 ms; worst 44 ms; commit 9366e4243467e8e49de15aa8cb9e84f59350b523, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 41, 40, 39, 40, 39, 37, 37, 39, 38 ms; worst 41 ms; commit 9366e4243467e8e49de15aa8cb9e84f59350b523, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 40, 43, 40, 46, 46, 43, 39, 44 ms; worst 46 ms; commit 9366e4243467e8e49de15aa8cb9e84f59350b523, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 36, 41, 43, 37, 43, 39, 43, 44, 42 ms; worst 58 ms; commit 9366e4243467e8e49de15aa8cb9e84f59350b523, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "98939d1d7885a991782c26e53c943e1733737c13",
          "message": "K0: phase 0's checkpoint and gate, the composed play over L1-L4 (#8126) (#8345)\n\n* K0 (#8126): the composed play over L1-L4, and phase 0's copy lint test\n\nThe play a_confirm_list_of_chosen_cut_names_opens_above_the_sticky_line_and_gives_focus_back\nin ui/list/ChosenToConfirm.stories.tsx, and phase_0_s_window_strings_pass_the_copy_lint in\ncopy.test.ts. CutWords.stories' word-cut checks move to cutAtWords.testkit.ts so both stories\nhold names to one copy.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* K0: the composed play finds a folder by its place, as titles repeat\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* K0: the composed play's rows give way as L2's sidebar rows do\n\nA row's name is handed the room giveWay leaves it beside its size, with the dense row's\ninset read from the tokens (denseRowInset, now in cutAtWords.testkit), not a guessed 56 px.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* K0: the composed play's picture is the confirm list over the list\n\nTaken with pictureNow while the dialog is up, as ConfirmList's stories do; the line that says\nhow it closed stands under the Panel, never over its rows.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* K0: the composed play's baselines, drawn by #8345's own stories run 46365369266\n\n24 pictures, Chromium and WebKit in every cell, pulled with tools/story-baselines-pull.mjs and\nreviewed: the confirm list of four chosen folders over the stuck purlis line, each name cut at a\nword.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* MUTATION (reverted next): L1's ⌘/⇧-click capture is gone, to see K0's composed play red\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* Revert the L1 mutation (seen red: run 46369987175)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* MUTATION (reverted next): L2's word cut cuts by characters, to see K0's composed play red\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* Revert the L2 mutation (seen red: run 46372338056)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* MUTATION (reverted next): L3's group line does not stick, to see K0's composed play red\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* Revert the L3 mutation (seen red: run 46375130660)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* MUTATION (reverted next): L4's ConfirmList leaves the first chosen folder out, to see K0's composed play red\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* Revert the L4 mutation (seen red: run 46378513486)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n* K0 review: the copy table is the code's words, and the play reads onAMac\n\nphase_0_s_window_strings_pass_the_copy_lint builds each Window copy row from confirmWords (sizes\nto one decimal, D26.3) and holds it to the table's words, so a reworded string is red; P2's\nnotice is read in taskBranchActs.tsx. Its comment says it refuses debt in phase 0's files. The\ncomposed play takes its toggle key from onAMac, as the list does.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8N48CCQXTZZF7QCJE7H5BG9\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T09:14:49Z",
          "tree_id": "57f5db614b7472d0a0e7b606fd2c050cf886004e",
          "url": "https://github.com/purlis/purlis/commit/98939d1d7885a991782c26e53c943e1733737c13"
        },
        "date": 1796032772907,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 42, 42, 38, 41, 44, 41, 42, 37, 45 ms; worst 58 ms; commit 98939d1d7885a991782c26e53c943e1733737c13, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 46, 44, 58, 46, 44, 43, 42, 43, 42 ms; worst 58 ms; commit 98939d1d7885a991782c26e53c943e1733737c13, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 49, 49, 48, 52, 52, 52, 50, 53, 54 ms; worst 54 ms; commit 98939d1d7885a991782c26e53c943e1733737c13, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 51, 51, 46, 52, 46, 48, 44, 52, 65 ms; worst 65 ms; commit 98939d1d7885a991782c26e53c943e1733737c13, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 42, 39, 39, 38, 40, 40, 40, 40, 39 ms; worst 47 ms; commit 98939d1d7885a991782c26e53c943e1733737c13, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 41, 41, 39, 37, 40, 38, 38, 37, 40 ms; worst 41 ms; commit 98939d1d7885a991782c26e53c943e1733737c13, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 42, 44, 43, 41, 44, 42, 44, 44, 48 ms; worst 48 ms; commit 98939d1d7885a991782c26e53c943e1733737c13, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 36, 41, 41, 38, 43, 43, 43, 43, 46 ms; worst 58 ms; commit 98939d1d7885a991782c26e53c943e1733737c13, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "d9cfded8d3276dbfaf8bc50ae716f4a862244dde",
          "message": "sweep: the schedule is a pure machine on a virtual clock, and a forge that asks nothing (#8130) (#8395)\n\n* sweep: V1.1's tests, red before the module (#8128)\n\nThe unit tests of sweep's types, Limits, the Records seam and the mark id;\nthe compile test that names every type design §13 lists for V1; and the\nno-sleep lint's planted-sleep case for sweep's files. Red: the module is a stub.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: the effort's types, Limits and the Records seam (#8128)\n\ncrates/purlis-core/src/sweep.rs holds what every later ticket of map #7990\nspeaks: Asked, Mode, Scope, Folder, Trigger, BranchPolicy, Swept, Kept and\nPruneKept's mapping onto it, Removal, Because, Failure, FailWhy, Step, Mark\nand its clock-minted id, RemovedLine, the Records trait with a counting fake,\nRecovered, Cleared and Limits. prune's Asker moves here with the derivation\nof who judges (ADR 0110 §5); prune imports it. Nothing reads, removes or\nstarts a timer. Removed's line shape, trigger_request among it (D26.10), is\nrecorded in plane-format.md; nothing writes the store yet.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: review fixes (#8128)\n\nA gone folder whose task runs maps onto Kept::Task; a Removed line's id is a\nULID; the limit scan follows escapes, raw strings, char literals and strings\nacross lines (its own test, seen red without escapes); the counting fake's\ntest claims only the counting; mark ids say they sort by millisecond.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: red tests, an unreadable record or lock is an error (D26.11)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: open_marks and lock_mark answer io::Result (D26.11)\n\nAn intent record that cannot be read is an error, never \"nothing open\", and\na lock that cannot be opened is an error, never \"another holds it\": every\ncaller holds on Err and keeps the folder. The counting fake gains a failure\nmode, through which both are tested.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: prune says its kept reasons from PruneKept, one copy of the words (#8128)\n\nprune's why_kept and gone_folder answer a PruneKept, and the Kept lines are\nprinted through Kept::from, so the words live once, in sweep. The kept-reason\ntable pins every reason to today's literal, collecting each mismatch (seen red\nrow by row against mutated words). The Removed line's test pins a trigger with\na stray request and the always-written title and bytes_freed, which\nplane-format.md now says. The compile test opens unsteered, as every it test does.\nGoneNotFinished keeps folding into Unread: carrying its NotFinished would\nchange prune's words.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: V1.2's tests, red before the reading (#8129)\n\nThe propose run across two workspaces, prune's dry run byte for byte (its\ngolden recorded from today's prune), one listing per repo, the limiter's width\nwith the tip before the judge, every git call through the checked folder,\nthe v rule, the tolerant Removed reader and the open read's ceiling k.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep::run reads in Mode::Propose; prune's dry run prints from Swept (#8129)\n\nrun reads every folder of its scope and removes nothing: each repo listed\nonce and handed to finished::own (R-055); each folder's tip, judgement and\nlinks read inside gitbroker::in_a_checked_folder with asked.isolation (R-071);\nat most the limiter's width at once, the tip before the judge (R-056). Any mode\nbut Propose and a dry prune is answered as Propose, with a warning.\npurlis worktree prune --dry-run is a front end over it, its words unchanged.\nThe tolerant readers ship first: dispatchrecord::Removed reads put_away,\nclosed_branch_kept, merged_elsewhere and any later word (R-098), and the\nversion check proposes with Because::NewerVersion on a newer store's v\n(R-105), its sentence on copy.rust.test.ts's PLACES (R-633). k = 34 (R-626).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: review fixes (#8129)\n\nA request merged into another base reads as a worktree that is gone, never as\nmerged into its own base. The version check reads any v but this build's as\nnewer and follows no link (its own test, seen red). Listed::of lends the\nrepo's list, so own borrows it. A scope's folder git does not list says its\nrepo's listing error, within prune's repo. prune's real path loses its dead\ndry-run branches. The writer grep reads a value, not a pattern.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: the broker's refusal is tested; review nits (#8129)\n\na_folder_the_broker_refuses_keeps_its_workspace_s_folders: a fake broker\nrefuses one folder of a two-repo plane in a dry prune; the refused folder is\nkept saying why, every other finished folder still there is kept because it\nmay be linked into, and a gone one is still proposed (seen red with the\nfallback removed). The judge test's wait is a bounded loop of turns, no\nclock. The link tests are unix only. The reading starts its links from\nfinished::linkable. The writer grep reads by parentheses, so a variant\npassed as an argument is a write, with its own test.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: red tests for the schedule and the cache-only forge (#8130)\n\nR-079, R-080, R-081, R-087 and R-537, before their code.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NMYN293GZJ25SG9HWZ8M08\nPurlis-Persona: steward\n\n* sweep: the schedule is a pure machine on a virtual clock, and a forge that asks nothing (#8130)\n\nsweep::Schedule (told, due, next_due, ran) on the time seam's monotonic\nmilliseconds: single flight, the open and timer triggers, every number from\nLimits, and Timestamp::as_poll_secs as the one conversion to the Poller.\nfinished::Forges::cache_only answers only from a RequestCache (always empty\nuntil phase 2's C2), so a cache-only run, the open sweep's above all, sends no\nforge request and keeps an ahead branch as AheadUnasked.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NMYN293GZJ25SG9HWZ8M08\nPurlis-Persona: steward\n\n* sweep: review fixes to the schedule (#8130)\n\nOnly a run of every workspace puts the timer off; cache only wins a merge, so\none fresh trigger cannot make the open sweep ask of every branch; a follow-up\nnames the trigger due first; as_poll_secs says it is for the Poller's dues\nalone; the RequestCache's key is said as it is; the conversion grep reads any\nimpl naming a Timestamp and a number. Each with a test seen red.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NMYN293GZJ25SG9HWZ8M08\nPurlis-Persona: steward\n\n* sweep: a merged Pending keeps every cause, and says whether the timer alone caused it (#8130)\n\nUntil B5 the sweeper starts no run the timer alone caused (R-624, D25.2). A\ntimer due first with the project opening merged in keeps Timer as its trigger\n(R-080), so Pending::timer_only tells the two apart, from the causes queue()\nmerges. Pending::new builds one cause.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NMYN293GZJ25SG9HWZ8M08\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T09:41:33Z",
          "tree_id": "ef2762fec1ce3bb5c1a8d180c7d8e6d5c693743f",
          "url": "https://github.com/purlis/purlis/commit/d9cfded8d3276dbfaf8bc50ae716f4a862244dde"
        },
        "date": 1796035068359,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 40, 42, 40, 40, 40, 41, 42, 37, 44 ms; worst 50 ms; commit d9cfded8d3276dbfaf8bc50ae716f4a862244dde, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 44, 42, 44, 44, 56, 44, 44, 43, 44 ms; worst 56 ms; commit d9cfded8d3276dbfaf8bc50ae716f4a862244dde, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 50, 45, 52, 66, 53, 45, 51, 50, 49 ms; worst 66 ms; commit d9cfded8d3276dbfaf8bc50ae716f4a862244dde, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 50, 49, 48, 51, 57, 47, 50, 49, 46 ms; worst 57 ms; commit d9cfded8d3276dbfaf8bc50ae716f4a862244dde, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 39, 38, 37, 40, 42, 38, 41, 39 ms; worst 46 ms; commit d9cfded8d3276dbfaf8bc50ae716f4a862244dde, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 42, 40, 39, 39, 39, 39, 40, 39, 41 ms; worst 42 ms; commit d9cfded8d3276dbfaf8bc50ae716f4a862244dde, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 42, 41, 43, 44, 42, 44, 40, 43 ms; worst 46 ms; commit d9cfded8d3276dbfaf8bc50ae716f4a862244dde, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 32, 39, 43, 42, 41, 39, 43, 43, 40 ms; worst 57 ms; commit d9cfded8d3276dbfaf8bc50ae716f4a862244dde, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "ed59c7e733b16ab8b88cd9525858b71bb581c2a5",
          "message": "B5 checks the two starts overlap; the relaunch test says why a launch didn't come up (#8396, #8344) (#8405)\n\n* B5 asserts the two starts were on their way at once, not a ratio of times (#8396)\n\nThe bound (the slower start at once under twice one alone) flaked at 2.06 on the remote\nDocker pool: the rig's machines share one runner's processors, and a 0.5 s start is mostly\nfixed cost, so a busy runner and a queue drew the same times (round 2 of run 46366704259:\n0.517 s and 1.036 s). B5 now watches the window's own marks of each start sent and answered\n(enginedownload) and requires both on their way at the same moment in every round: a window\nthat queues one start behind the other never has them so. A stand-in pair serialised by a\nmutex fails the measure; the times are still printed.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NV1EFKRCQN53NDQQBQMF4V\nPurlis-Persona: steward\n\n* The relaunch test says what else of the app runs when a launch does not come up (#8344)\n\nRun 46332900120's 'restarted-to-update is still there' was not a race: take_restart runs in\nsetup, before the question the launch answers, and launches 4 to 6 never reached setup. Each\nstopped at 'building' for its whole 90 s. Polling the marker would wait out the same failure.\nSo a launch that does not come up now lists the other copies of purlis-app still running\n(the single-instance socket in /tmp is one name for every copy of the build), an app SIGTERM\ndoes not end in 3 s is killed and its steps say so, and the marker check says when its launch\nnever reached setup.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NV1EFKRCQN53NDQQBQMF4V\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T10:24:49Z",
          "tree_id": "b2267a83e54262fd72fa7d0de7d5be0254ef2a11",
          "url": "https://github.com/purlis/purlis/commit/ed59c7e733b16ab8b88cd9525858b71bb581c2a5"
        },
        "date": 1796038282916,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 40, 42, 42, 40, 40, 42, 40, 39 ms; worst 47 ms; commit ed59c7e733b16ab8b88cd9525858b71bb581c2a5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 46, 44, 46, 45, 42, 43, 44, 43, 45 ms; worst 56 ms; commit ed59c7e733b16ab8b88cd9525858b71bb581c2a5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 51, 46, 53, 66, 52, 45, 52, 53, 50 ms; worst 66 ms; commit ed59c7e733b16ab8b88cd9525858b71bb581c2a5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 49, 51, 48, 50, 58, 47, 51, 51, 46 ms; worst 58 ms; commit ed59c7e733b16ab8b88cd9525858b71bb581c2a5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 42, 38, 59, 40, 38, 38, 41, 50 ms; worst 59 ms; commit ed59c7e733b16ab8b88cd9525858b71bb581c2a5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 42, 39, 38, 39, 39, 41, 39, 39, 38 ms; worst 42 ms; commit ed59c7e733b16ab8b88cd9525858b71bb581c2a5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 43, 42, 41, 43, 42, 45, 42, 41 ms; worst 45 ms; commit ed59c7e733b16ab8b88cd9525858b71bb581c2a5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 45, 40, 39, 36, 43, 43, 44, 43, 41 ms; worst 59 ms; commit ed59c7e733b16ab8b88cd9525858b71bb581c2a5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "9d01c3c672fdd809bbeef3b8b5bf723d2e9b7c5b",
          "message": "projectSwitch.cost: the testkit core says project-ready, so no switch meets the 15 s still-loading (#8106) (#8404)\n\n* projectSwitch.cost: the testkit's core says project-ready, so no switch meets the 15 s still-loading (#8106)\n\nThe testkit's core never said project-ready (#5322), so every project stayed\nloading, and 15 s after the mount App's wall-clock timer (STILL_LOADING_AFTER,\n#5323) had each row say it was still loading and offer Retry: 42 mounts more\nin whichever measured switch that moment fell in (49 where the budget is 20).\nUnder 10 parallel runs it failed 9 of 10. The core now says each project it\nopens is back, as the real one does, and no timer is left running.\n\nThe split setup of the 20- and 40-pane shapes waits for the picker and its\npane on a setup budget (BUILDING_MS): under the same load the picker came\n0.3 s to 38 s past Testing Library's 5 s, always with the asks of an idle run.\nNothing measured is read in that wait.\n\nThe PANE_ASKS comment no longer names staleTime: 0.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NNFNSY80D21EBNDZSJVPNW\nPurlis-Persona: steward\n\n* projectSwitch testkit: a guard that every project is back before a switch is measured (#8106)\n\nFrom review of #8404: the setup now checks that no rail row still draws its loading mark, so if\nthe testkit's project-ready ever stops reaching App the test fails at once, not as a flake.\nShown red with the ready removed. The comment on the ready no longer says it always follows\nthe answer (the core races it), and awayAndBack's comment says the 15 s still-loading ends\nonce the project is back.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M6C6C5TP048KRJ0GFF03FF20\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T10:51:36Z",
          "tree_id": "da56feb6e1d7dc158ba392e523d9151e3097aa6f",
          "url": "https://github.com/purlis/purlis/commit/9d01c3c672fdd809bbeef3b8b5bf723d2e9b7c5b"
        },
        "date": 1796039382623,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 44, 43, 42, 39, 41, 41, 42, 42, 42 ms; worst 47 ms; commit 9d01c3c672fdd809bbeef3b8b5bf723d2e9b7c5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 46, 43, 44, 47, 43, 43, 40, 43, 46 ms; worst 53 ms; commit 9d01c3c672fdd809bbeef3b8b5bf723d2e9b7c5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 50, 51, 49, 50, 58, 51, 51, 51, 46 ms; worst 58 ms; commit 9d01c3c672fdd809bbeef3b8b5bf723d2e9b7c5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 48, 50, 45, 51, 66, 48, 44, 50, 49 ms; worst 66 ms; commit 9d01c3c672fdd809bbeef3b8b5bf723d2e9b7c5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 40, 41, 40, 41, 40, 40, 38, 40, 38 ms; worst 48 ms; commit 9d01c3c672fdd809bbeef3b8b5bf723d2e9b7c5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 41, 41, 38, 39, 39, 42, 40, 39, 38 ms; worst 42 ms; commit 9d01c3c672fdd809bbeef3b8b5bf723d2e9b7c5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 41, 40, 43, 46, 42, 43, 43, 41, 43 ms; worst 46 ms; commit 9d01c3c672fdd809bbeef3b8b5bf723d2e9b7c5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 37, 38, 43, 60, 43, 39, 42, 43, 42 ms; worst 60 ms; commit 9d01c3c672fdd809bbeef3b8b5bf723d2e9b7c5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "8d3a10fb3ad0fa4114ac73a3b02e38541400b12b",
          "message": "Repos view V2.2: reposmodel::state() puts each folder in one state; rows keep stable ids (#8131) (#8397)\n\n* sweep: V1.1's tests, red before the module (#8128)\n\nThe unit tests of sweep's types, Limits, the Records seam and the mark id;\nthe compile test that names every type design §13 lists for V1; and the\nno-sleep lint's planted-sleep case for sweep's files. Red: the module is a stub.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: the effort's types, Limits and the Records seam (#8128)\n\ncrates/purlis-core/src/sweep.rs holds what every later ticket of map #7990\nspeaks: Asked, Mode, Scope, Folder, Trigger, BranchPolicy, Swept, Kept and\nPruneKept's mapping onto it, Removal, Because, Failure, FailWhy, Step, Mark\nand its clock-minted id, RemovedLine, the Records trait with a counting fake,\nRecovered, Cleared and Limits. prune's Asker moves here with the derivation\nof who judges (ADR 0110 §5); prune imports it. Nothing reads, removes or\nstarts a timer. Removed's line shape, trigger_request among it (D26.10), is\nrecorded in plane-format.md; nothing writes the store yet.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: review fixes (#8128)\n\nA gone folder whose task runs maps onto Kept::Task; a Removed line's id is a\nULID; the limit scan follows escapes, raw strings, char literals and strings\nacross lines (its own test, seen red without escapes); the counting fake's\ntest claims only the counting; mark ids say they sort by millisecond.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: red tests, an unreadable record or lock is an error (D26.11)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: open_marks and lock_mark answer io::Result (D26.11)\n\nAn intent record that cannot be read is an error, never \"nothing open\", and\na lock that cannot be opened is an error, never \"another holds it\": every\ncaller holds on Err and keeps the folder. The counting fake gains a failure\nmode, through which both are tested.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: prune says its kept reasons from PruneKept, one copy of the words (#8128)\n\nprune's why_kept and gone_folder answer a PruneKept, and the Kept lines are\nprinted through Kept::from, so the words live once, in sweep. The kept-reason\ntable pins every reason to today's literal, collecting each mismatch (seen red\nrow by row against mutated words). The Removed line's test pins a trigger with\na stray request and the always-written title and bytes_freed, which\nplane-format.md now says. The compile test opens unsteered, as every it test does.\nGoneNotFinished keeps folding into Unread: carrying its NotFinished would\nchange prune's words.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: V1.2's tests, red before the reading (#8129)\n\nThe propose run across two workspaces, prune's dry run byte for byte (its\ngolden recorded from today's prune), one listing per repo, the limiter's width\nwith the tip before the judge, every git call through the checked folder,\nthe v rule, the tolerant Removed reader and the open read's ceiling k.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep::run reads in Mode::Propose; prune's dry run prints from Swept (#8129)\n\nrun reads every folder of its scope and removes nothing: each repo listed\nonce and handed to finished::own (R-055); each folder's tip, judgement and\nlinks read inside gitbroker::in_a_checked_folder with asked.isolation (R-071);\nat most the limiter's width at once, the tip before the judge (R-056). Any mode\nbut Propose and a dry prune is answered as Propose, with a warning.\npurlis worktree prune --dry-run is a front end over it, its words unchanged.\nThe tolerant readers ship first: dispatchrecord::Removed reads put_away,\nclosed_branch_kept, merged_elsewhere and any later word (R-098), and the\nversion check proposes with Because::NewerVersion on a newer store's v\n(R-105), its sentence on copy.rust.test.ts's PLACES (R-633). k = 34 (R-626).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: review fixes (#8129)\n\nA request merged into another base reads as a worktree that is gone, never as\nmerged into its own base. The version check reads any v but this build's as\nnewer and follows no link (its own test, seen red). Listed::of lends the\nrepo's list, so own borrows it. A scope's folder git does not list says its\nrepo's listing error, within prune's repo. prune's real path loses its dead\ndry-run branches. The writer grep reads a value, not a pattern.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* sweep: the broker's refusal is tested; review nits (#8129)\n\na_folder_the_broker_refuses_keeps_its_workspace_s_folders: a fake broker\nrefuses one folder of a two-repo plane in a dry prune; the refused folder is\nkept saying why, every other finished folder still there is kept because it\nmay be linked into, and a gone one is still proposed (seen red with the\nfallback removed). The judge test's wait is a bounded loop of turns, no\nclock. The link tests are unix only. The reading starts its links from\nfinished::linkable. The writer grep reads by parentheses, so a variant\npassed as an argument is a write, with its own test.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MZ4WWR2S0K3EXCQ3WE8MDZ\nPurlis-Persona: steward\n\n* reposmodel: the model's types and red tests for state(), row_id and the reading fold (#8131)\n\nThe Repos view's read model (design §7.1) gets its one home in core, with stub bodies:\nstate() answers Unfinished, row_id answers None, the first-readings fold and the tally\ncount nothing. The tests name R-030, R-031, R-541, R-280, R-283, R-284, R-290 and R-291\nand fail against the stubs. purlis-core gains an optional specta feature (D28.1), and\nRepoFolders carries its rows (D28.3).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NMZ29GK1WX17035F0GA84M\nPurlis-Persona: steward\n\n* reposmodel: state() puts each folder in one state; rows keep stable ids (#8131)\n\nstate() reads a folder's facts in design §2.2's order: not read yet, then a marked or\ngone folder (never Finished in phase 1), then Finished with Held for a held one, never\ndue, then Unfinished. row_id keys a branch row by repo and branch, so Put away and a new\nfolder keep it, and a detached one by its piece. FirstReadings counts Reading { done, of }\nuntil every first reading ends; tally leaves a row not read yet out of Counts and Totals.\nThe serde snapshots of every state and Busy variant and of the 168-folder fixture model\nare committed.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NMZ29GK1WX17035F0GA84M\nPurlis-Persona: steward\n\n* reposmodel: the model reaches bindings.ts from core's own types (#8131, D28.1)\n\npurlis-app turns on purlis-core's specta feature and registers ReposModel with the\nbindings builder, so the window types the model from its one definition. Four names\nthat bindings.ts already had another type for are told apart in Rust: FolderNeedsYou,\nRowOwner, RemovedRestore and the sweep's RemovedWhy. Request and task numbers cross as\nnumbers. A typed window fixture equals core's every-state snapshot, and the release\nfeatures check pins specta as a feature that ships.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NMZ29GK1WX17035F0GA84M\nPurlis-Persona: steward\n\n* reposmodel: review fixes (#8131)\n\ntally names every Removal, so a new sub-status is a compile error rather than a silent\nmiss, and a removing row counts in the totals as any read row does, in no group count.\nThe one-definition guard covers the sweep's RemovedWhy. state() says what Held's by\ncarries until F1's held reading names the chat (D28.6).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NMZ29GK1WX17035F0GA84M\nPurlis-Persona: steward\n\n* reposmodel: the every-state rows snapshot lives beside the window's fixture (#8131)\n\nci-scope holds every test that reads across the Rust and window line to a list. The rows\nsnapshot moves to app/src/reposModel.rows.json, which the Rust test writes and the window's\ntyped fixture equals, so the vitest file reads no Rust and the file is listed in\nREAD_BY_RUST; the one-definition guard is listed as walking only code.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NMZ29GK1WX17035F0GA84M\nPurlis-Persona: steward\n\n* app: prettier leaves the generated Repos rows snapshot alone (#8131)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NMZ29GK1WX17035F0GA84M\nPurlis-Persona: steward\n\n* reposmodel: the one-definition guard sheds the shell's steering and reads each file once (#8131)\n\nEvery test in tests/it opens with purlis_core::unsteered!(); this one did not. It also read\nevery source once per type name, 45 s in CI; it now reads each file once.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NMZ29GK1WX17035F0GA84M\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T11:29:43Z",
          "tree_id": "ac1b1d97652af473243e4bff93927e687e89301d",
          "url": "https://github.com/purlis/purlis/commit/8d3a10fb3ad0fa4114ac73a3b02e38541400b12b"
        },
        "date": 1796043488389,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 39, 43, 44, 42, 44, 43, 40, 40, 42 ms; worst 47 ms; commit 8d3a10fb3ad0fa4114ac73a3b02e38541400b12b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 46, 42, 43, 42, 45, 44, 41, 42, 45 ms; worst 54 ms; commit 8d3a10fb3ad0fa4114ac73a3b02e38541400b12b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 67, 51, 53, 51, 50, 49, 48, 52, 48, 51 ms; worst 67 ms; commit 8d3a10fb3ad0fa4114ac73a3b02e38541400b12b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 55, 65, 51, 49, 51, 48, 50, 51, 49 ms; worst 65 ms; commit 8d3a10fb3ad0fa4114ac73a3b02e38541400b12b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 41, 44, 42, 43, 39, 41, 38, 38, 42 ms; worst 48 ms; commit 8d3a10fb3ad0fa4114ac73a3b02e38541400b12b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 39, 41, 38, 37, 37, 41, 40, 37 ms; worst 41 ms; commit 8d3a10fb3ad0fa4114ac73a3b02e38541400b12b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 44, 39, 44, 43, 43, 41, 44, 41, 44 ms; worst 57 ms; commit 8d3a10fb3ad0fa4114ac73a3b02e38541400b12b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 47, 41, 48, 42, 43, 41, 42, 44, 41 ms; worst 48 ms; commit 8d3a10fb3ad0fa4114ac73a3b02e38541400b12b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271",
          "message": "An approved CI-file push the forge rewrites becomes the chat's tip (#8417)\n\n* A chat's branch follows the CI-file push the person approved (#8273)\n\nThe approved push is published through the forge's API as one commit on the\nbase with the tip's tree, which the chat's clone never had, so its next push,\nits update and its steward's update-branch were all refused.\n\nAfter the press, the app now checks in the push's quarantine that the\npublished commit holds exactly the approved tip's tree, on the tip's history,\nrecords it as the chat's own tip as the route records a confirmed push, and\nmoves the chat's branch to it from the approved tip only, keeping its working\ntree. A tree that differs is never adopted or recorded.\n\nCloses #8273. Covers #8305, #8306 and #8309.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8MEQK20SQB548XYP1BY9K4K\nPurlis-Persona: steward\n\n* Add the follow module, its tests and the changelog fragment (#8273)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8MEQK20SQB548XYP1BY9K4K\nPurlis-Persona: steward\n\n* The held push tests' stand-in forges make commits with real ids (#8273)\n\npush_tip now returns the commit the forge made, as a HeadSha, so a stand-in\nanswering \"c1\" or \"new\" no longer passes for a made commit.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MEQK20SQB548XYP1BY9K4K\nPurlis-Persona: steward\n\n* The stand-in forge's commit has a message of its own, so it is never the tip itself on CI (#8273)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T11:58:10Z",
          "tree_id": "2c1c75f5a711b866c0a9cc185316965e9dc8281c",
          "url": "https://github.com/purlis/purlis/commit/3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271"
        },
        "date": 1796045449292,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 45, 42, 42, 44, 41, 43, 41, 39 ms; worst 47 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 44, 44, 46, 44, 42, 41, 43, 42, 44 ms; worst 57 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 51, 51, 50, 51, 53, 52, 50, 52, 51 ms; worst 53 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 47,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 47, 50, 44, 51, 47, 48, 45, 51, 47 ms; worst 51 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 39, 42, 41, 42, 39, 37, 37, 43 ms; worst 46 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 41, 38, 37, 39, 38, 39, 38, 39, 38 ms; worst 41 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 43, 37, 45, 39, 42, 44, 44, 41, 44 ms; worst 45 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 39, 39, 41, 43, 42, 41, 43, 45, 42 ms; worst 45 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aaron Yordanyan",
            "username": "diazoxide",
            "email": "aaron.yor@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271",
          "message": "An approved CI-file push the forge rewrites becomes the chat's tip (#8417)\n\n* A chat's branch follows the CI-file push the person approved (#8273)\n\nThe approved push is published through the forge's API as one commit on the\nbase with the tip's tree, which the chat's clone never had, so its next push,\nits update and its steward's update-branch were all refused.\n\nAfter the press, the app now checks in the push's quarantine that the\npublished commit holds exactly the approved tip's tree, on the tip's history,\nrecords it as the chat's own tip as the route records a confirmed push, and\nmoves the chat's branch to it from the approved tip only, keeping its working\ntree. A tree that differs is never adopted or recorded.\n\nCloses #8273. Covers #8305, #8306 and #8309.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8MEQK20SQB548XYP1BY9K4K\nPurlis-Persona: steward\n\n* Add the follow module, its tests and the changelog fragment (#8273)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8MEQK20SQB548XYP1BY9K4K\nPurlis-Persona: steward\n\n* The held push tests' stand-in forges make commits with real ids (#8273)\n\npush_tip now returns the commit the forge made, as a HeadSha, so a stand-in\nanswering \"c1\" or \"new\" no longer passes for a made commit.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MEQK20SQB548XYP1BY9K4K\nPurlis-Persona: steward\n\n* The stand-in forge's commit has a message of its own, so it is never the tip itself on CI (#8273)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T11:58:10Z",
          "url": "https://github.com/purlis/purlis/commit/3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271"
        },
        "date": 1796046970965,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 40, 40, 40, 40, 45, 39, 41, 46 ms; worst 46 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 44, 43, 43, 45, 41, 41, 42, 43, 45 ms; worst 56 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 47, 50, 50, 51, 51, 51, 51, 51, 53 ms; worst 54 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 56, 51, 49, 47, 51, 47, 52, 47, 49 ms; worst 56 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 58, 41, 44, 43, 42, 40, 38, 39, 39 ms; worst 58 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 40, 40, 39, 39, 39, 40, 39, 39, 40 ms; worst 40 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 40, 42, 43, 43, 42, 44, 41, 43 ms; worst 46 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 37, 40, 42, 42, 40, 38, 42, 43, 41 ms; worst 57 ms; commit 3ed0b0d1caeadb1ccf10ebb454d51f2ef7c3a271, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "64c33f1dd9da25b76e34a8eebb0b15ed6a5ad212",
          "message": "A milestone is carried on the chat's repo; a quoted shell-filled field is no merge (#8360, #8361) (#8419)\n\n#8360: gh sends labelIds/assigneeIds/projectIds as null or [] beside a\nmilestone, and the forge proxy refused any labelIds key as LabelById.\nA null or empty list now names no label. A milestoneId is carried only\nwhen the forge places it in the same repo as the call's other ids;\notherwise it is refused as MilestoneNotCarried, whose advice names the\nREST way. The app's object lookup now places Milestone nodes.\n\n#8361: the unquoted -f milestone=$m stays held (the shell can split it\ninto -X DELETE); its refusal now names the quoted form, which passes on\na fixed non-merge path.\n\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NJ7VK5Z4RVFJ5W16Z1BR95\nPurlis-Persona: steward\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T12:28:43Z",
          "tree_id": "a80547df6475b3b312276e65b245b2899b9f878b",
          "url": "https://github.com/purlis/purlis/commit/64c33f1dd9da25b76e34a8eebb0b15ed6a5ad212"
        },
        "date": 1796047614583,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 41, 41, 42, 41, 45, 43, 41, 42 ms; worst 47 ms; commit 64c33f1dd9da25b76e34a8eebb0b15ed6a5ad212, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 43, 42, 43, 46, 42, 43, 43, 44, 42 ms; worst 53 ms; commit 64c33f1dd9da25b76e34a8eebb0b15ed6a5ad212, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 52,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 46, 48, 65, 52, 68, 57, 47, 52, 66 ms; worst 68 ms; commit 64c33f1dd9da25b76e34a8eebb0b15ed6a5ad212, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 49, 51, 49, 53, 50, 56, 52, 52, 49 ms; worst 56 ms; commit 64c33f1dd9da25b76e34a8eebb0b15ed6a5ad212, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 37, 40, 41, 40, 45, 42, 39, 39 ms; worst 45 ms; commit 64c33f1dd9da25b76e34a8eebb0b15ed6a5ad212, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 40, 35, 40, 37, 39, 38, 38, 41 ms; worst 41 ms; commit 64c33f1dd9da25b76e34a8eebb0b15ed6a5ad212, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 33, 40, 44, 42, 44, 43, 43, 42, 43 ms; worst 44 ms; commit 64c33f1dd9da25b76e34a8eebb0b15ed6a5ad212, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 43, 39, 43, 40, 45, 41, 43, 40, 44 ms; worst 45 ms; commit 64c33f1dd9da25b76e34a8eebb0b15ed6a5ad212, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "ce53db1909d0859f632aa6cc5d8416daede75b0d",
          "message": "Start chat: the step a start is on, in plain words, with the seconds since Start (#7865) (#8354)\n\n* pool status: a kept link says where it stands, and purlis pool status reads it (#7865)\n\nA kept link's Status (attempt, cause, next try, the last dial's step\ntimes, RTT from its pings), held by the window per pool and read by\na new read-only purlis pool status over the hook socket in a chat\nand the window line outside one. Typed words only: no host, user,\npath or key reaches the output.\n\nPart of #7865.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* pool status: a stopped link keeps its word, no path in a chat's refusal, a dropped link stops answering (#7865)\n\nReview fixes: a pool whose link stopped on a refusal, a changed host key or a\ngone runner still says so once the link ends; an unreadable pools file is\nrefused without its path; a link let go of during a pause stops at once; a link\nthat just ended reads as connecting; one OUTCOMES list, in steps.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* pool status: a later link clears a stopped word, a removed pool is forgotten, a chat's ask reads the window's own store (#7865)\n\nReview of #8094: a refusal or a changed host key no longer comes back once a later\nlink comes up or ends without stopping, or once the pool is removed and made again\nunder its name. The window line's answer is one function with a test, the CLI checks\nthe name with usable_pool_name itself, and the not-a-pool refusal is said once.\n\nThe hook socket's PoolStatus answer read machine::config_root(), which a fenced test\nrefuses: it reads the store the window keeps its pools in, as the other asks do.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* report diagnostics: a local file of the last 7 days' step lines, each pool's standing and last check, the link's tries and the versions, with no host or path (#7865)\n\nPart 4 of #7865. The core reads the step lines back from the app's log, keeping\nonly the contract's words, numbers and ids. A pool's standing says what the\nwindow's last doctor check found, as a cause word or 'passed'. A new ask,\nPoolStandings, on the hook socket and the window line answers every pool at once.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* report diagnostics: review fixes: the log's docs name its new reader, counts agree, the file is named as the person finds it (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* report diagnostics: the version test reads the session protocol's version, not a number of its own (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* report diagnostics: owner-only file, says where it lands and that purlis save could commit it, a step line's target only where a target is (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* pool standings: the every-kind-of-ask test counts the new ask (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: a strip under the status bar says where the pool's link stands, its try and the next, its round trip and last check, the last link folded (#7865)\n\nPart 1 of #7865, the prototype's bar C. pool_setup_standing answers the\nStanding purlis pool status prints; every word is the window's own.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: one status bar, its state from the kept link first, the link's numbers folded into it (#8335 review)\n\nThe strip is gone: PoolStatusBar takes the Standing and draws its try, the next,\nthe last try's cause, the round trip, the last check and the folded last link,\nwith one state and one Try now; Pool setup's own state only where the link says\nnothing. A step or cause it has no words for shows as itself. The standing read\nis classed Model and measured; stepWords.test.ts is a Rust reader in CI.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: the step words are held to STEP_NAMES the app exports, so the test reads no Rust and CI's files are as main has them (#8335 review)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: the bar's facts read apart, and the notice ground names the disclosure and the status cells drawn on it (#8335)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: the folded bar's baselines, from #8335's stories run (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: a made pool's refused link is turned away in the link's own cause, never not added; the bar reads the shown pool; the facts' dots sit in the gaps (#8335 re-review)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: prettier on the bar (#8335)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: the facts' gap is wide enough for its dot, and the row clips across only, so no descender is cut (#8335)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Pool setup: the bar's baselines with the facts spaced, from #8335's stories run (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Start chat: the step a start is on, in plain words, with the seconds since Start from the first (#7865)\n\nPart 2 of #7865, the prototype's start A. The steps keep what runs for a\nStart; start_chat_step answers the innermost; the dialog asks each second.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Start chat: the step line reads this press's Start, from the first moment, keeps its last step, and is heard once a step (#8354 review)\n\nThe window mints the Start's id as Start is pressed (Boxes.start) and the start\ngoes on under it; start_chat_step reads that Start's step alone. The dialog\nreads at once and each second, keeps the last step through a read of none,\ncounts from Start, names the place the start was pressed for, and keeps the\nseconds beside its live region.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Start chat: the step line's baselines, from #8354's stories run (#7865)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n* Start chat: each start mints its own Start unless the picker named it; a chat's start goes on under the named one (#8354 re-review)\n\nFR-4's start no longer reuses the picker's last id: startOn mints per call, and\nonly the picker names one, to read its step. chats.rs's choice is\nstart_named_or_minted, on steps::start_id; the duplicate named_start is gone.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8HMD5KHVE02DWA8GE0QF2AX\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T12:49:17Z",
          "tree_id": "6102cb5766422face79cf40cba459950bbdd9f61",
          "url": "https://github.com/purlis/purlis/commit/ce53db1909d0859f632aa6cc5d8416daede75b0d"
        },
        "date": 1796049139118,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 43, 41, 41, 38, 39, 41, 42, 41, 43 ms; worst 45 ms; commit ce53db1909d0859f632aa6cc5d8416daede75b0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 44, 44, 45, 41, 44, 41, 44, 43, 43 ms; worst 55 ms; commit ce53db1909d0859f632aa6cc5d8416daede75b0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 51, 46, 53, 48, 51, 48, 52, 49, 51 ms; worst 53 ms; commit ce53db1909d0859f632aa6cc5d8416daede75b0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 54, 46, 49, 50, 50, 48, 49, 50, 49 ms; worst 54 ms; commit ce53db1909d0859f632aa6cc5d8416daede75b0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 42, 39, 38, 39, 40, 44, 39, 40, 42 ms; worst 44 ms; commit ce53db1909d0859f632aa6cc5d8416daede75b0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 42, 41, 38, 40, 39, 38, 41, 52, 41 ms; worst 52 ms; commit ce53db1909d0859f632aa6cc5d8416daede75b0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 43, 42, 44, 42, 42, 42, 44, 42, 43 ms; worst 44 ms; commit ce53db1909d0859f632aa6cc5d8416daede75b0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 36, 39, 45, 40, 44, 39, 43, 41, 43 ms; worst 45 ms; commit ce53db1909d0859f632aa6cc5d8416daede75b0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "b87b6a079a26376ed00fab24ea7173729ea4cc00",
          "message": "Dispatch under a busy app: a start asked again starts once, idempotent asks retry, a full queue keeps the newest note (#8429)\n\n* Dispatch under a busy app: a start asked again starts once, idempotent asks retry, a full queue keeps the newest note (#8264, #8267, #8260)\n\n#8264, #7593: a dispatch carries a start token derived from what it asks.\nThe command asks again on a fresh ticket until the app answers, within\nits wait plus 40 s. The app keeps what it answered each (chat, token) for\n30 minutes (purlis_core::dispatchstart::Starts): an ask of a token still\nbeing started waits for it, and one answered is answered the same, so the\ntask starts once. A dispatch that never heard back says that dispatching\nit again exactly as before is safe.\n\n#8267: list, read, close and the read-receipt wait 8 s a try and are\nasked again with doubling pauses, 30 s in all. Other asks are unchanged.\n\n#8260: a full message queue folds a chat's older plain notes into the\nnewest note instead of refusing it. Acks and tells are kept. A task's\nwaiting notes are shown on its row in dispatch list as delayed.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MESC8SC60M1CA4FAJAV13Q\nPurlis-Persona: steward\n\n* dispatchstart: the start token and the registry of starts (#8264, #7593)\n\nThe new module the previous commit uses: purlis_core::dispatchstart, with its tests.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MESC8SC60M1CA4FAJAV13Q\nPurlis-Persona: steward\n\n* dispatchstart: keep only a started task for its token, never a hold (#8264)\n\nSelf-review: a hold kept for 30 minutes would tell a dispatch asked again\nafter the person blocked it that it is still held. Only Answer::Dispatched\nis kept now; a hold still makes a concurrent ask of its token wait, and a\nsecond hold of one pair is the hold's own to refuse. The answer asked\nagain says the task may have finished since.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MESC8SC60M1CA4FAJAV13Q\nPurlis-Persona: steward\n\n* Round 2 (#8339): a waiter hears a hold, a later try never says nothing was started, an ack keeps its shape, an unchanged queue is not read again\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8MYZPGB630529XBG9XE500H\nPurlis-Persona: steward\n\n* Round 2 (#8339): a hold or a wait on memory asked again is held once\n\nA start's answer is handed to every ask waiting on it and answered again for a minute where\nit is a hold or a wait on memory; the memory waits and the pool's held dispatches keep one per\n(chat, start token).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8MYZPGB630529XBG9XE500H\nPurlis-Persona: steward\n\n* Round 2 (#8339): the CLI's start-token test keeps its started task for KEPT_FOR\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8MYZPGB630529XBG9XE500H\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T13:26:26Z",
          "tree_id": "cbaa90e47ef1e54b34b2b579df25e7ef34a74117",
          "url": "https://github.com/purlis/purlis/commit/b87b6a079a26376ed00fab24ea7173729ea4cc00"
        },
        "date": 1796050665478,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 42, 41, 40, 41, 39, 38, 41, 41, 40 ms; worst 49 ms; commit b87b6a079a26376ed00fab24ea7173729ea4cc00, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 45, 43, 43, 45, 43, 43, 43, 43, 45 ms; worst 56 ms; commit b87b6a079a26376ed00fab24ea7173729ea4cc00, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 70, 51, 51, 50, 66, 52, 46, 53, 73, 51 ms; worst 73 ms; commit b87b6a079a26376ed00fab24ea7173729ea4cc00, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 54, 50, 50, 50, 57, 46, 51, 49, 54 ms; worst 57 ms; commit b87b6a079a26376ed00fab24ea7173729ea4cc00, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 39, 41, 40, 38, 42, 42, 41, 40 ms; worst 47 ms; commit b87b6a079a26376ed00fab24ea7173729ea4cc00, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 40, 42, 37, 40, 38, 40, 36, 36, 42 ms; worst 42 ms; commit b87b6a079a26376ed00fab24ea7173729ea4cc00, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 40, 41, 42, 41, 44, 42, 43, 41, 43 ms; worst 44 ms; commit b87b6a079a26376ed00fab24ea7173729ea4cc00, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 34, 37, 40, 39, 43, 40, 43, 39, 43 ms; worst 43 ms; commit b87b6a079a26376ed00fab24ea7173729ea4cc00, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "46ec5cbead482793b90136b63b5b86b2b1489aa0",
          "message": "slowlog: record_slow hands a line to the log's own writer thread, which only appends (#8319) (#8425)\n\n* slowlog: a record is only appended, by one writer thread (#8319)\n\nrecord_slow read the whole slow.jsonl and, with any kind at its cap,\nwrote it again whole on every record, under the lock the core's other\nslow-log writers share: in a full log (2.3 MB, 4,200 lines) one record\ntook p50 125 ms, 72.6 ms of it the rewrite. Now slowlog::record hands\nthe line to one writer thread and returns; the writer counts the log\nonce, appends, and cuts it back to the caps only once a kind passes its\ncap by half again. A read takes the newest of each kind up to its cap,\nas before. plane-format.md says so.\n\nPart of #7889.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MDF3ETJK93D0KC6BQYGAGY\nPurlis-Persona: steward\n\n* slowlog tests: cargo fmt (#8319)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8MDF3ETJK93D0KC6BQYGAGY\nPurlis-Persona: steward\n\n* slowlog tests: the evidence line writes to stderr by name, not eprintln (#8319)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8MDF3ETJK93D0KC6BQYGAGY\nPurlis-Persona: steward\n\n* slowlog tests: a busy stall names its terminal_ms, which main added (#8319)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8MDF3ETJK93D0KC6BQYGAGY\nPurlis-Persona: steward\n\n* plane-format: the slow log's queue drops a line when its writer is 1,024 behind (#8319)\n\nFrom review of #8425: the format doc now says what the rustdoc already did. A line asked for\nwhile the writer is 1,024 behind is dropped, lines still queued at exit are lost, and the\nexit summary can add one line past the between-cuts bound.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M6C6C5TP048KRJ0GFF03FF20\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T13:49:12Z",
          "tree_id": "b1eb411e5901d9711072554d1b59f63e2adedf29",
          "url": "https://github.com/purlis/purlis/commit/46ec5cbead482793b90136b63b5b86b2b1489aa0"
        },
        "date": 1796052548485,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 44, 43, 38, 42, 39, 39, 41, 44, 43 ms; worst 46 ms; commit 46ec5cbead482793b90136b63b5b86b2b1489aa0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 42, 41, 45, 43, 42, 44, 43, 42, 43 ms; worst 53 ms; commit 46ec5cbead482793b90136b63b5b86b2b1489aa0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 74, 50, 48, 51, 66, 57, 47, 51, 51, 51 ms; worst 74 ms; commit 46ec5cbead482793b90136b63b5b86b2b1489aa0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 54, 50, 51, 49, 58, 47, 49, 50, 49 ms; worst 58 ms; commit 46ec5cbead482793b90136b63b5b86b2b1489aa0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 39, 39, 38, 41, 45, 40, 41, 41 ms; worst 46 ms; commit 46ec5cbead482793b90136b63b5b86b2b1489aa0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 41, 40, 36, 40, 38, 39, 40, 39, 41 ms; worst 41 ms; commit 46ec5cbead482793b90136b63b5b86b2b1489aa0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 40, 41, 43, 42, 44, 42, 44, 44, 43 ms; worst 44 ms; commit 46ec5cbead482793b90136b63b5b86b2b1489aa0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 39, 39, 44, 40, 42, 41, 44, 40, 43 ms; worst 44 ms; commit 46ec5cbead482793b90136b63b5b86b2b1489aa0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "561f51fe814c782d8b6f0acd8f4d5fd6abd68719",
          "message": "Relay's unanswered start gets its own refusal code, not_answered (protocol 1.101) (#3833) (#8443)\n\n* A relay's unanswered command is refused not_answered, protocol 1.101 (#3833)\n\nThe relay refused a command it sent on and had no answer to (its link to\nthe runner ended first, or what came was no answer) as not_started, the\ncode of a start its host could not begin. It now says not_answered, and\nthe window counts such a start as one that may have run: kept out of the\ncodes that say nothing started, and its start step ends gave_up. A\ncommand on a client link that has already ended is sent nowhere and keeps\nnot_started.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P840A4C0WSDV1SEMD2VVC6\nPurlis-Persona: steward\n\n* A start given up on after it reached the runner is not_answered too (#3833)\n\nThe host's three-minute start limit refused a start the relay had already\nsent on as not_started, though the runner may have begun it (its closer\nexists for that case). It now says not_answered when the start reached a\nlink that was up, and keeps not_started while the relay was still linking,\nwhen nothing was sent. Docs say any relayed command may be refused so, and\nthat a window counts such a start as may-have-run from 1.49 (#3702).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P840A4C0WSDV1SEMD2VVC6\nPurlis-Persona: steward\n\n* The start limit reads whether the start was handed on, not the link's standing (#3833)\n\nReview of #8443: the limit picked its code from how the relay's link\nstood when it fired, so a start sent on a link that then went Down, or\nwhose relay then stood Linking, was refused not_started though it may\nhave run. Routing now scopes a task-local mark around the relay call,\nset as Upstream::call hands the command to the link, and the limit\nreads that. Two routing tests drive the standing by hand\n(Links::told_by) and were seen red first. Docs say the command may\nhave reached the runner, since a closed link may have written none.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P840A4C0WSDV1SEMD2VVC6\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T14:55:46Z",
          "tree_id": "32fb7ec1f15c2c92c13fbbf1841daf8315261cad",
          "url": "https://github.com/purlis/purlis/commit/561f51fe814c782d8b6f0acd8f4d5fd6abd68719"
        },
        "date": 1796055024643,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 43, 41, 39, 54, 41, 37, 38, 41, 39 ms; worst 54 ms; commit 561f51fe814c782d8b6f0acd8f4d5fd6abd68719, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 45,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 44, 46, 45, 45, 41, 45, 44, 44, 46 ms; worst 54 ms; commit 561f51fe814c782d8b6f0acd8f4d5fd6abd68719, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 76, 50, 49, 52, 67, 53, 46, 52, 51, 50 ms; worst 76 ms; commit 561f51fe814c782d8b6f0acd8f4d5fd6abd68719, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 53, 48, 52, 49, 58, 47, 50, 50, 45 ms; worst 58 ms; commit 561f51fe814c782d8b6f0acd8f4d5fd6abd68719, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 43, 43, 42, 44, 41, 39, 43, 43 ms; worst 46 ms; commit 561f51fe814c782d8b6f0acd8f4d5fd6abd68719, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 39, 38, 41, 38, 39, 39, 37, 40 ms; worst 41 ms; commit 561f51fe814c782d8b6f0acd8f4d5fd6abd68719, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 43, 42, 43, 41, 44, 43, 44, 43, 44 ms; worst 45 ms; commit 561f51fe814c782d8b6f0acd8f4d5fd6abd68719, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 37, 39, 43, 39, 44, 40, 43, 40, 44 ms; worst 44 ms; commit 561f51fe814c782d8b6f0acd8f4d5fd6abd68719, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "6d406e962ee32ddc8b5c161011668df8c5dcf71a",
          "message": "Runners: a runner chat's permission ask goes once the link to its runner goes down (#3800) (#8445)\n\n* Runners: a runner chat's permission ask goes once the link to its runner goes down (#3800)\n\nWhen the link to a pool's runner went down, the runner let go of every line it handed on, and\nthe window ended its secret execs (#3408), but kept each permission ask it held for a runner\nchat until its deadline, though nothing waited for its answer. Heeding::lost_its_host now lets\ngo of every permission ask held over that link through the same hand-back a host's word that\nits hook left uses (Heard::Left), as a new Left::Lost. The window withdraws it with its own\nreason, Refused::LinkDown, so an answer afterwards reaches nothing and says the link to the\nchat's runner went down. Held asks are keyed by link and number, since a host numbers its\nlines on each link. ADR 0078 amended; changelog fragment added.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P838SF2SE5M5FNE93R63NA\nPurlis-Persona: steward\n\n* Runners: a permission ask is known from its admission, so a link lost before it is held lets it go (#3800)\n\nA permission line is heard on a thread of its own, and its hold was registered there, so a\nlink_down handled between the line's admission and its hold missed it: the ask lived until its\ndeadline and lapsed, still answerable. Heeding::admit now takes it in line order as Taken, as a\nsecret exec is (#2571); lost_its_host marks a taken ask Lost, and hold() lets it go at once, never\nraised, or withdrawn as Lost if the window raised it meanwhile. One whose thread could not be had\nis let go of through not_begun. Tests: an ask lost before its hold is never held; one taken after\nthe loss is; a hook that left over another link leaves the same number alone; a host lost\nfurther on reaches the window as closed (D-3800-3).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P838SF2SE5M5FNE93R63NA\nPurlis-Persona: steward\n\n* Runners: a hook that left before its ask is held keeps the ask from being raised (#3800)\n\nA Heard::Left heard while its permission ask was only taken removed the mark, so the ask's thread\nraised it anyway and a later link_down could not let it go. The mark now stays as Gone, with how\nit was let go of (Hold::Gone(Left), which a lost host is too), and hold() never raises it, or lets\nit go as it was told if the window raised it meanwhile. Tests: an ask whose host is lost while the\nwindow raises it goes as it is held, refused as LinkDown; not_begun keeps no mark; a hook that left\nbefore its ask is held is never raised. Each seen to fail under its mutation or before the fix.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P838SF2SE5M5FNE93R63NA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T14:56:37Z",
          "tree_id": "be3cb565b36ee01a8bfb24f3ae3024d57f11007a",
          "url": "https://github.com/purlis/purlis/commit/6d406e962ee32ddc8b5c161011668df8c5dcf71a"
        },
        "date": 1796056396404,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 45, 43, 41, 45, 44, 38, 41, 41, 39 ms; worst 48 ms; commit 6d406e962ee32ddc8b5c161011668df8c5dcf71a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 44, 42, 45, 44, 44, 45, 43, 42, 43 ms; worst 58 ms; commit 6d406e962ee32ddc8b5c161011668df8c5dcf71a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 49, 51, 49, 52, 59, 50, 51, 52, 47 ms; worst 59 ms; commit 6d406e962ee32ddc8b5c161011668df8c5dcf71a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 48, 50, 45, 52, 66, 49, 45, 50, 49 ms; worst 66 ms; commit 6d406e962ee32ddc8b5c161011668df8c5dcf71a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 42, 39, 39, 55, 40, 41, 43, 40, 42 ms; worst 55 ms; commit 6d406e962ee32ddc8b5c161011668df8c5dcf71a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 41, 40, 36, 39, 38, 39, 38, 39, 39 ms; worst 41 ms; commit 6d406e962ee32ddc8b5c161011668df8c5dcf71a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 38, 39, 42, 37, 42, 43, 43, 45, 41 ms; worst 45 ms; commit 6d406e962ee32ddc8b5c161011668df8c5dcf71a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 41, 38, 44, 42, 40, 46, 44, 39 ms; worst 46 ms; commit 6d406e962ee32ddc8b5c161011668df8c5dcf71a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "bda88f96995ef75ea880cc59964d6f560ea3187e",
          "message": "R1.1: Removed is monthly append-only files with the newline rule (#8139) (#8413)\n\n* R1.1 (#8139): red tests for Removed, its reader, expiry, small files and the fake Records\n\nEach test is named for its R-ID (R-011, R-153, R-154, R-158, R-159, R-160,\nR-161, R-162, R-053, R-526) and fails against a todo!() skeleton of the API.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n* R1.1 (#8139): the red tests' new files and the API skeleton they compile against\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n* R1.1 (#8139): Removed is monthly append-only files under the newline rule\n\n- sweep::removed: the store at <state>/removed-folders/<ws>/<yyyy-mm>.jsonl,\n  append-only, private (0700/0600 through PrivateDirectory, no link\n  followed). Appends follow the newline rule; the reader joins freed_for,\n  branch_for and restored lines, drops a second line of a mark, shows the\n  last 30 days by the mark, and skips and counts lines it cannot read.\n  expire deletes whole month files, only when the clocks agree.\n- sweep::small: the one reader (unreadable reads empty) and the one\n  writer (temp file and rename) of folders-seen.json, sweep-consent.json\n  and clock.json.\n- sweep::Memory: the fake Records (test-support) that fails step at n\n  and holds a mark's lock.\n- doctor: \"Removed lines purlis could not read: N\", only when N > 0.\n- same-user: PrivateDirectory::append_file, open_file, remove_file.\n- plane-format.md: Removed's reading, newline rule and status; the\n  small files' entry and tier.\n\nNothing in a shipped path writes a Removed line yet (D27.3).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n* R1.1 (#8139): red test from the self-review: reading writes nothing, one bad file hides nothing\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n* R1.1 (#8139): the self-review's fixes\n\n- Reading Removed makes and changes nothing (PrivateDirectory::open_existing),\n  so a chat's read-only sandbox reads it and doctor gives no false warning.\n- One month file that cannot be opened is counted, and the others still read;\n  one expired between listing and reading is passed by.\n- expire passes by a workspace or file it cannot expire, and treats a file\n  already gone as expired, so the rest still go.\n- workspaces() lists only plain names.\n- An append holds an existing month file to this user's and 0600.\n- The v rule: only a v above this version's is another version's line;\n  \"v\":\"1\" and the like are lines that do not parse, and are counted.\n- removed, small and the doctor row are unix-only, as same-user is.\n- same-user: plain_name sits apart from refused_open's comment, and\n  replace_file and create_file use it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n* R1.1 (#8139): the live sandbox test starts sandbox-exec by a string literal, as the support rule asks\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n* R1.1 (#8139): red tests from the review of #8413: an append cut short leaves the file as it was; a whole unreadable file is carried with its error and named by doctor; expire returns what it kept; reads check the folder's mode; the reader and the version check agree\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n* R1.1 (#8139): the review of #8413's fixes\n\n- An append takes the month file's flock, and a write or sync that fails\n  part way is taken back to the length before it, its error returned.\n- A month file that cannot be read is carried whole in Read::files with\n  its error, never counted as a line; doctor names it in a row of its\n  own; expire returns what it kept, with why (D26.11).\n- Reads open <ws> through removed-folders' held descriptor\n  (PrivateDirectory::open_dir), refuse a folder others may reach and a\n  file another user owns, and change nothing; small::read goes through\n  PrivateDirectory too.\n- The reader and newer_version_in agree: any v but the integer 1 is\n  another version's line; a line that is not UTF-8 says nothing of its\n  version to newer_version_in, and is counted by the reader.\n- The store's Windows note (D27.2); plane-format.md: folders-seen.json is\n  not rebuildable, and the newline rule, rollback and unreadable files.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n* R1.1 (#8139): the live sandbox tests run under the floor too, where the app state's own denial is what holds a chat's write, with a control write beside it\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n* MUTATION, reverted by the next commit (R1.1 #8139): the app state is left out of sandbox::Denied, to show R-011/R-153's live tests red on CI\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n* MUTATION, reverted with the one before it (R1.1 #8139): it compiles\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n* R1.1 (#8139): onto main's renames: sweep::Why is RemovedWhy (D28.7), and the reader's entry is sweep::removed::Entry, apart from the model's reposmodel::RemovedEntry; the trigger grep holds both\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n* R1.1 (#8139): revert the mutation of 7c40fb1 and d8f2ee2: the app state is back in sandbox::Denied\n\nCI run 46437829666 on 69671c6 showed the mutation red: both live tests failed under the floor\nprofile (beside, write, make, read = yes x4; read, append, make, remove = yes x4), as did\nfour sandbox unit tests.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NXB3QBEZ1JRDZFJN7D3XD0\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T18:20:31Z",
          "tree_id": "7584cb24a650de82a430951e51f65413e597f514",
          "url": "https://github.com/purlis/purlis/commit/bda88f96995ef75ea880cc59964d6f560ea3187e"
        },
        "date": 1796067360869,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 44, 41, 53, 41, 42, 40, 39, 39 ms; worst 53 ms; commit bda88f96995ef75ea880cc59964d6f560ea3187e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 43, 42, 42, 44, 45, 44, 44, 43, 44 ms; worst 52 ms; commit bda88f96995ef75ea880cc59964d6f560ea3187e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 76, 51, 48, 51, 49, 50, 45, 53, 66, 50 ms; worst 76 ms; commit bda88f96995ef75ea880cc59964d6f560ea3187e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 52, 51, 50, 56, 50, 48, 50, 51, 55 ms; worst 56 ms; commit bda88f96995ef75ea880cc59964d6f560ea3187e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 39, 36, 39, 39, 44, 40, 44, 45 ms; worst 45 ms; commit bda88f96995ef75ea880cc59964d6f560ea3187e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 41, 42, 36, 39, 39, 39, 38, 52, 41 ms; worst 52 ms; commit bda88f96995ef75ea880cc59964d6f560ea3187e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 40, 43, 41, 43, 41, 44, 42, 43 ms; worst 44 ms; commit bda88f96995ef75ea880cc59964d6f560ea3187e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 39, 40, 43, 39, 44, 41, 44, 40, 43 ms; worst 44 ms; commit bda88f96995ef75ea880cc59964d6f560ea3187e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "0e1b6dc4eb4bc66624533fa78ba2aeefe13e7972",
          "message": "A chat finishes, gives up and updates its own branch folder (#8357, #8356, #8369) (#8452)\n\n* A chat finishes, gives up and updates its own branch folder (#8357, #8356, #8369)\n\n#8357: purlis worktree done and abandon are run by the app for a chat\n(GitWork::WorktreeDone/WorktreeAbandon), as commit and push are, held to\nthe folder's claim (piececlaim::declaring): another live chat's folder is\nrefused, naming the holder, and the holder's declaration releases it.\n\n#8356: the forge route asks the app (HeldHeads) before refusing an\nupdate-branch or rebase of a head with no recorded tip of the chat's: yes\nonly where a folder the chat claims has that branch at the forge's exact\ncommit and the app's record names no other owner\n(piececlaim::holds_branch_at). Never a protected, default or forked head.\nAccepted by the operator's ruling of 2026-11-30. The worktree_update tool\ntakes repo and piece, since it runs where the chat started; a refused\nfetch or merge in a branch folder names purlis worktree update --merge.\n\n#8369: the app's plain update for a chat merges the base in rather than\nrebasing a branch whose pushed copy has commits the base lacks, so its\npull request never needs a force-push. The person's terminal still\nrebases and leases (#3895).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NJ8XXE801J61QJREK2ZCRG\nPurlis-Persona: steward\n\n* A held head is one the chat originated, and takes only the merge form (#8356)\n\nThe review of e153ace: holds_branch_at proved a claimed folder at the\nforge's commit, not that the branch was the chat's.\n\n- Every cut the app makes for a chat fetches its remote first, --base HEAD\n  too, so a cut refuses a name the forge has; its claim line carries\n  originated: true (docs/plane-format.md first).\n- holds_branch_at answers yes only for a holder whose claim is such a cut,\n  on a branch purlis cut (its base in the clone's config), at the forge's\n  very commit.\n- The app's held-head answer is no while its branch-owner record cannot be\n  read (createdbranches::owner_read).\n- OwnsHead carries the head write's form: the held arm allows only the merge\n  (REST update-branch, GraphQL with no updateMethod or MERGE); a rebase is\n  refused, and the refusal's advice names the merge form.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NJ8XXE801J61QJREK2ZCRG\nPurlis-Persona: steward\n\n* A cut is originated only after every remote was fetched; a chat's update never takes its branch's own remote copy (#8356)\n\n- Every remote of the clone is fetched before a chat's cut. The claim says the chat originated\n  the name only where every fetch ran and succeeded; a failed fetch still cuts a folder that\n  needed no network (from HEAD, or unsandboxed), unstamped. A sandboxed chat's cut from a remote\n  base still refuses without that base's remote.\n- A chat's worktree update refuses a base that carries commits of its branch's own remote copy\n  the folder does not have, by any base (an intermediate branch cut from origin/<name> too), so\n  a name cut before someone else pushed it never lands on their commits.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P9DB5Y954G6N57RAHJJ18R\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T18:22:17Z",
          "tree_id": "93c89d0ef29c8409df85b6263a706c2a6824f7ef",
          "url": "https://github.com/purlis/purlis/commit/0e1b6dc4eb4bc66624533fa78ba2aeefe13e7972"
        },
        "date": 1796069017024,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 42, 42, 39, 41, 39, 43, 39, 43 ms; worst 47 ms; commit 0e1b6dc4eb4bc66624533fa78ba2aeefe13e7972, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 46, 43, 46, 44, 41, 43, 43, 44, 44 ms; worst 55 ms; commit 0e1b6dc4eb4bc66624533fa78ba2aeefe13e7972, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 51, 51, 49, 52, 60, 51, 51, 52, 48 ms; worst 60 ms; commit 0e1b6dc4eb4bc66624533fa78ba2aeefe13e7972, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 50, 50, 44, 51, 66, 51, 45, 50, 51 ms; worst 66 ms; commit 0e1b6dc4eb4bc66624533fa78ba2aeefe13e7972, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 42, 40, 39, 38, 40, 39, 41, 39, 38 ms; worst 47 ms; commit 0e1b6dc4eb4bc66624533fa78ba2aeefe13e7972, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 42, 42, 40, 40, 39, 40, 39, 37, 39 ms; worst 42 ms; commit 0e1b6dc4eb4bc66624533fa78ba2aeefe13e7972, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 42, 43, 42, 43, 42, 44, 44, 44 ms; worst 47 ms; commit 0e1b6dc4eb4bc66624533fa78ba2aeefe13e7972, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 36, 38, 44, 38, 44, 39, 44, 40, 41 ms; worst 59 ms; commit 0e1b6dc4eb4bc66624533fa78ba2aeefe13e7972, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "7bc34f23b0f708dbe2100c788494b57c766d9b7d",
          "message": "purlis-same-user on Windows: SIDs and DACLs through one audited module (#8278) (#8393)\n\n* purlis-same-user on Windows, red first: the tests, and the Windows half with its guards taken out (#8278)\n\nThe Windows half of purlis-same-user, through the sixth audited unsafe\nmodule the operator allowed (D27.4, 2026-11-30): win_ffi, every Win32\ncall in a small safe function with a SAFETY comment. windows.rs here has\nevery guard switched off (GUARDED = false), so the Windows tests are seen\nto fail for want of each guard; the next commit switches them on.\n\n- the five-block guard becomes six_unsafe_blocks.rs and names the module;\n- ci.yml's same-user-windows job runs the crate's tests and clippy on\n  windows-latest, on a pull request that changes it, and only there;\n- ADR 0031 amended with the ruling and the list of calls.\n\nPart of #7990.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NHG0Z790CFB3F6ET09ZXKJ\nPurlis-Persona: steward\n\n* purlis-same-user on Windows, red first again: the review's tests, guards still off (#8278)\n\nFrom the review of the first step:\n- a named pipe's peer is no longer offered on Windows: its client pid names\n  a process, not the connection, and on the client end it is the caller's\n  own. peer_of and peer_process_of stay unix's until T5.2b's ruling;\n- a directory just made is first opened sharing nothing, so one someone\n  opened in the moment before its DACL was set is refused;\n- the decision to take a just-made directory from the token's default\n  owner is one function, may_take, tested on its own;\n- COM0 and LPT0 are device names too;\n- the SID handed to SetSecurityInfo is 4-aligned;\n- the guard counts blocks, not lines, and refuses win_ffi.rs reached by\n  #[path], include! or a second mod;\n- change_time: G1's NTFS ChangeTime (D27.1, #8346), in the same module;\n- the Windows job also runs for the workspace manifest and its own CI.\n\nwindows.rs still has GUARDED = false, so the new tests are seen red too.\n\nPart of #7990.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NHG0Z790CFB3F6ET09ZXKJ\nPurlis-Persona: steward\n\n* purlis-same-user on Windows: clippy's two lints there, and the tests run even when it fails (#8278)\n\nThe first Windows run compiled, and stopped at clippy before any test:\nresult_large_err, because a Windows Uid holds a whole SID inline so it\nstays Copy (allowed on Windows alone, with that reason), and chunks_exact\nwith a constant size (as_chunks). The test step now runs after a failed\nclippy, so one run says both. windows.rs still has GUARDED = false.\n\nPart of #7990.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NHG0Z790CFB3F6ET09ZXKJ\nPurlis-Persona: steward\n\n* purlis-same-user on Windows: the guards on (#8278)\n\nGUARDED goes. Run 46381460994, with the guards off, failed 22 of the 37\nWindows tests, each for want of its own guard. Two failed for another\nreason, both fixed here:\n- the open that shares nothing asked for no access to the data, and\n  Windows checks sharing only for an open that does, so it was granted\n  beside another handle; it asks for FILE_LIST_DIRECTORY too;\n- denying Everyone denies this user as well, so the deny-rule test denies\n  Guests.\n\nPart of #7990.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NHG0Z790CFB3F6ET09ZXKJ\nPurlis-Persona: steward\n\n* purlis-same-user on Windows: the held directory's handle counts for sharing (#8278)\n\nRun 46385772865, guards on, failed one test for want of its guard: the\nheld directory was renamed while held. Windows records what a handle\nshares only when the handle has some access to the data, and the held one\nasked for security and attributes alone, so its sharing no delete never\ncounted. Both directory opens now ask for FILE_LIST_DIRECTORY too: one\naccess mask, the one the sharing-nothing open already needed.\n\nPart of #7990.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NHG0Z790CFB3F6ET09ZXKJ\nPurlis-Persona: steward\n\n* purlis-same-user on Windows: its job is a workflow of its own, and two guards' rules kept (#8278)\n\nThe Windows job was a pull request's alone inside ci.yml, which ADR 0127's rule refuses (a pull\nrequest's run is a subset of the queue's) and which had no budget. It is now\n`.github/workflows/same-user-windows.yml`, on pull_request paths alone, listed in ci-stages'\nPR_ONLY with why; its gate, change-scope output and ci-scope tests go.\n\nThe guard tests' two new tests open with `unsteered!()`, and windows.rs's paragraph on what it\nleaves out says so without deferral wording and cites #8279 for the pipe peer.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NHG0Z790CFB3F6ET09ZXKJ\nPurlis-Persona: steward\n\n* purlis-same-user on Windows: main's new sweep test reads the guard's files by its new name (#8278)\n\nMain added crates/purlis-core/tests/it/sweep/as_poll_secs_is_the_one_conversion_to_the_poller.rs,\nwhich lists files through five_unsafe_blocks::rust_files; that module is six_unsafe_blocks now,\nso purlis-core's it target did not build on the merge (run 46408882940).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NHG0Z790CFB3F6ET09ZXKJ\nPurlis-Persona: steward\n\n* purlis-same-user on Windows: the review's fixes, and the three guards seen red by mutation (#8278)\n\n- change_time's doc no longer says nothing can set ChangeTime back: SetFileInformationByHandle\n  with FILE_WRITE_ATTRIBUTES can. It finds a change that was not meant, not one made to hide.\n- Three tests passed with every guard off. Each now has a patch in crates/same-user/mutants/\n  that takes its one guard away (the held handle, the length cap, the change time read), and\n  same-user-windows.yml requires the test the patch names to fail.\n- The workflow says why it keeps workflow_dispatch.\n- six_unsafe_blocks.rs's header no longer lists a named pipe's client (D27.6).\n- ADR 0031's amendment: 8.3 short names, and the made directory's WRITE_DAC window.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NHG0Z790CFB3F6ET09ZXKJ\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T18:44:44Z",
          "tree_id": "42c80e622048210c83edab998ede8c44b8047a35",
          "url": "https://github.com/purlis/purlis/commit/7bc34f23b0f708dbe2100c788494b57c766d9b7d"
        },
        "date": 1796071353031,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 40, 40, 58, 38, 42, 42, 40, 37, 44 ms; worst 58 ms; commit 7bc34f23b0f708dbe2100c788494b57c766d9b7d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 45,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 51, 44, 45, 46, 45, 44, 42, 45, 44 ms; worst 56 ms; commit 7bc34f23b0f708dbe2100c788494b57c766d9b7d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 51, 50, 50, 49, 53, 60, 50, 51, 50 ms; worst 60 ms; commit 7bc34f23b0f708dbe2100c788494b57c766d9b7d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 50, 49, 45, 49, 51, 63, 48, 43, 51 ms; worst 63 ms; commit 7bc34f23b0f708dbe2100c788494b57c766d9b7d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 44, 39, 42, 38, 37, 39, 41, 40, 46 ms; worst 46 ms; commit 7bc34f23b0f708dbe2100c788494b57c766d9b7d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 39, 39, 35, 40, 44, 40, 39, 39, 41 ms; worst 44 ms; commit 7bc34f23b0f708dbe2100c788494b57c766d9b7d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 40, 43, 41, 44, 46, 42, 41, 44 ms; worst 46 ms; commit 7bc34f23b0f708dbe2100c788494b57c766d9b7d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 38, 42, 41, 37, 44, 39, 44, 44, 41 ms; worst 57 ms; commit 7bc34f23b0f708dbe2100c788494b57c766d9b7d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "f297e4cf93ecd74df9a86b670554d9c0800f2fd5",
          "message": "Operator image: CI builds take the CA bundle from the pinned runner base, no apt (#8248 for the operator) (#8453)\n\n* Operator image: CI's builds take their CA bundle from the pinned runner base, never the archive\n\nEvery CI build of operator/Dockerfile ran apt-get against Ubuntu's archive for\nca-certificates, so an archive outage failed main's Pool setup run (46421240189)\nand timed out a merge-queue run (#8026), as #8248 had for the runner image.\n\noperator/Dockerfile now takes CERTIFICATES: 'archive' (the default, the published\nimage, D-8248-4) installs the package; 'pinned' copies only\n/etc/ssl/certs/ca-certificates.crt out of RUNNER_BASE, the runner base\nrunner-image/base.json pins by digest. operator.yml's kind run and Pool setup's\nrun build through operator/build-here.sh, which hands in the pin; a pull\nrequest's operator-image.yml run takes it once its provenance verifies. Recorded\nas ADR 0078's amendment of 2026-11-30.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PDZHAC0DS4G2ENTYP4J9B2\nPurlis-Persona: steward\n\n* Operator image: a pinned pull request build is not asked for a ca-certificates package it has no dpkg entry of\n\nThe pinned stage copies only /etc/ssl/certs/ca-certificates.crt out of the\nrunner base, so syft lists no pkg:deb/ubuntu/ca-certificates@ in it, and the\nSBOM step of every pinned pull request run would have failed on both\narchitectures. The certificates step now outputs which stage it chose\n(certificates=pinned|archive), and the SBOM step asks for that package only\nof an archive build. The publish's own sbom job, always on an archive build,\nstill asks for it.\n\nADR 0078's amendment of 2026-11-30, item 3, said no pull request check\ndepended on where the bundle came from; it now says which one does, and how.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PFDGF6C35HZYSE2V7Y94TG\nPurlis-Persona: steward\n\n* Operator image: the review's other findings on #8453\n\n- tools/operator-image-base.test.mjs: a CI build through build-push-action\n  (`file: operator/Dockerfile`) is caught as well, as\n  runner-image-base.test.mjs does. The hand-rolled stage walker is gone: the\n  tests now assert the pinned stage holds only the bundle's COPY on the os stage,\n  which runs nothing, and the last stage is FROM ${CERTIFICATES}, default\n  archive. The stage reader accepts FROM --platform= and a lowercase AS, and\n  build-here.sh and the pull request step are already held to passing\n  CERTIFICATES=pinned.\n- operator/build-here.sh: a run off a runner, with no RUNNER_TEMP, builds;\n  the log goes to RUNNER_TEMP, else TMPDIR, else /tmp.\n- tools/fixture-images.mjs: a stale or missing pin no longer warns that the\n  runner image's base was built here, which was wrong for the operator\n  image, which builds no stage of it. It now says the pin is not used and that\n  the job asks the archive instead.\n- operator-image.yml: the job's token reaches gh's attestation check only,\n  not node's reading of the pin.\n- docs/development.md: how the operator image's certificates come two ways,\n  and that build-here.sh runs on a laptop.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PFDGF6C35HZYSE2V7Y94TG\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T19:18:51Z",
          "tree_id": "916a1f1d587bc95ccfbc8c09b76655b24b90676c",
          "url": "https://github.com/purlis/purlis/commit/f297e4cf93ecd74df9a86b670554d9c0800f2fd5"
        },
        "date": 1796072280366,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 41, 41, 41, 41, 38, 40, 39, 38 ms; worst 46 ms; commit f297e4cf93ecd74df9a86b670554d9c0800f2fd5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 45, 45, 44, 42, 41, 45, 40, 45, 43 ms; worst 52 ms; commit f297e4cf93ecd74df9a86b670554d9c0800f2fd5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 51, 46, 52, 67, 51, 50, 51, 52, 50 ms; worst 67 ms; commit f297e4cf93ecd74df9a86b670554d9c0800f2fd5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48.5,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 48, 50, 48, 49, 55, 47, 53, 50, 46 ms; worst 55 ms; commit f297e4cf93ecd74df9a86b670554d9c0800f2fd5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 39, 40, 40, 37, 38, 40, 41, 40, 40 ms; worst 44 ms; commit f297e4cf93ecd74df9a86b670554d9c0800f2fd5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 42, 40, 39, 39, 38, 38, 38, 39, 38 ms; worst 42 ms; commit f297e4cf93ecd74df9a86b670554d9c0800f2fd5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 64, 42, 41, 43, 38, 42, 41, 43, 40, 43 ms; worst 64 ms; commit f297e4cf93ecd74df9a86b670554d9c0800f2fd5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 34, 43, 40, 43, 45, 41, 42, 43, 40 ms; worst 45 ms; commit f297e4cf93ecd74df9a86b670554d9c0800f2fd5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "d813ec8a4b6c3ea14265dce4a3401ef616c1e63d",
          "message": "A start waited out at the pool's answer wait stays marked asked to run (#8446) (#8466)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PVKVSN1WJ590X909E49P4W\nPurlis-Persona: steward\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T19:47:46Z",
          "tree_id": "46c3f746c6364ef5d5ad8b15f425c8282c95771a",
          "url": "https://github.com/purlis/purlis/commit/d813ec8a4b6c3ea14265dce4a3401ef616c1e63d"
        },
        "date": 1796075537244,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 43, 43, 42, 45, 42, 39, 37, 44 ms; worst 46 ms; commit d813ec8a4b6c3ea14265dce4a3401ef616c1e63d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 46, 43, 43, 43, 44, 44, 42, 43, 43 ms; worst 56 ms; commit d813ec8a4b6c3ea14265dce4a3401ef616c1e63d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 51, 44, 52, 50, 52, 46, 52, 45, 51 ms; worst 52 ms; commit d813ec8a4b6c3ea14265dce4a3401ef616c1e63d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 54, 51, 47, 49, 55, 48, 49, 50, 48 ms; worst 55 ms; commit d813ec8a4b6c3ea14265dce4a3401ef616c1e63d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 42, 40, 39, 42, 40, 43, 39, 43, 39 ms; worst 43 ms; commit d813ec8a4b6c3ea14265dce4a3401ef616c1e63d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 35, 40, 38, 51, 40, 39, 39, 36, 37, 37 ms; worst 51 ms; commit d813ec8a4b6c3ea14265dce4a3401ef616c1e63d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 41, 42, 43, 42, 45, 43, 44, 41, 44 ms; worst 45 ms; commit d813ec8a4b6c3ea14265dce4a3401ef616c1e63d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 32, 37, 43, 38, 43, 40, 43, 39, 43 ms; worst 43 ms; commit d813ec8a4b6c3ea14265dce4a3401ef616c1e63d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "9418f1940b01882ec8fead55c56fc193c1d966fa",
          "message": "Runners: a gone runner nothing was listening for still names it on its tasks (#4528) (#8464)\n\n* Runners: a gone runner nothing was listening for still names it on its tasks\n\nA launch that finds a task's recorded runner (chatsOnPools.runner) no longer kept ends it with\nits runner, in #4420's words, so its asking chat reads why and Reopen is refused. A host a branch\nfetch lets go of as its draining runner leaves the list tells the chats lost on it first, and\nends its link with its runner.\n\nCloses #4528.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PDECVXGXAZ0ZM6MKB5YTX6\nPurlis-Persona: steward\n\n* Runners: a host that stayed on a runner gone from the list ends its live chats with it\n\nA test with a live stays_on link, which fails if runner_is_gone ends that link plainly again, and\nthe let-go host's test now pins that a lost chat is told once while its host is still held.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PDECVXGXAZ0ZM6MKB5YTX6\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T20:03:35Z",
          "tree_id": "423b608edec66cf59fa635c030d8405e864823cb",
          "url": "https://github.com/purlis/purlis/commit/9418f1940b01882ec8fead55c56fc193c1d966fa"
        },
        "date": 1796077373225,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 39, 39, 44, 43, 43, 38, 40, 45 ms; worst 46 ms; commit 9418f1940b01882ec8fead55c56fc193c1d966fa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 46, 44, 44, 42, 42, 41, 41, 43, 43 ms; worst 55 ms; commit 9418f1940b01882ec8fead55c56fc193c1d966fa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 51, 50, 50, 50, 50, 51, 52, 50, 52 ms; worst 52 ms; commit 9418f1940b01882ec8fead55c56fc193c1d966fa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 47.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 55, 48, 47, 45, 51, 45, 51, 46, 51 ms; worst 55 ms; commit 9418f1940b01882ec8fead55c56fc193c1d966fa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 42, 42, 45, 44, 40, 41, 42, 44 ms; worst 47 ms; commit 9418f1940b01882ec8fead55c56fc193c1d966fa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 39, 38, 38, 38, 39, 39, 38, 38, 39 ms; worst 39 ms; commit 9418f1940b01882ec8fead55c56fc193c1d966fa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 42, 42, 42, 39, 42, 43, 43, 42, 43 ms; worst 43 ms; commit 9418f1940b01882ec8fead55c56fc193c1d966fa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 34, 42, 39, 44, 42, 43, 43, 44, 41 ms; worst 44 ms; commit 9418f1940b01882ec8fead55c56fc193c1d966fa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "e113ee3bab341b9994ca56282f00696ec0fd2f21",
          "message": "The sandbox's state builds no ground it does not judge (#8323) (#8474)\n\nsandbox_state built what the sandbox denies a chat up to three times per\nask (Settings' count of folders, and the project's expects list twice),\nonly to judge grants and sockets that were not there. Both now return\nearly when there is nothing to judge, with the same answer; a chat's\nstart skips the same work where it has no folder to judge.\n\nA denial_builds count holds it: 0 per ask on both fixtures (3 on the old\ncode), with a positive control that still counts 1 for a folder you let\nand 3 once a socket is expected.\n\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MHQK4GG3SRA1JQCKB8C03X\nPurlis-Persona: steward\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T20:09:15Z",
          "tree_id": "7355de718521bc809ee9831dd956db3615172c69",
          "url": "https://github.com/purlis/purlis/commit/e113ee3bab341b9994ca56282f00696ec0fd2f21"
        },
        "date": 1796078790995,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 40, 36, 40, 42, 44, 41, 40, 42 ms; worst 46 ms; commit e113ee3bab341b9994ca56282f00696ec0fd2f21, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 44, 44, 44, 46, 42, 45, 43, 44, 45 ms; worst 53 ms; commit e113ee3bab341b9994ca56282f00696ec0fd2f21, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 51, 46, 50, 51, 52, 53, 50, 52, 49 ms; worst 56 ms; commit e113ee3bab341b9994ca56282f00696ec0fd2f21, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 51, 50, 45, 51, 49, 48, 47, 52, 46 ms; worst 52 ms; commit e113ee3bab341b9994ca56282f00696ec0fd2f21, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 44, 39, 40, 39, 38, 40, 40, 41, 45 ms; worst 46 ms; commit e113ee3bab341b9994ca56282f00696ec0fd2f21, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 41, 41, 38, 40, 38, 39, 40, 39, 40 ms; worst 41 ms; commit e113ee3bab341b9994ca56282f00696ec0fd2f21, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 41, 39, 43, 41, 44, 40, 44, 40, 44 ms; worst 44 ms; commit e113ee3bab341b9994ca56282f00696ec0fd2f21, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 36, 42, 41, 42, 42, 40, 43, 44, 40 ms; worst 44 ms; commit e113ee3bab341b9994ca56282f00696ec0fd2f21, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "24b4bfd01ed4780eb53fe9fefeb2cacfe1a31d91",
          "message": "ci-scope: Pool setup's gate covers what its run reads, found from the run (#8457) (#8487)\n\nThe pool-setup gate left out tools/fixture-images.mjs, its manifest and\nthe ssh-runner fixtures prepare-all builds, the plugin copied into the\nrunner image, and the Claude Code version the pool runner installs, so a\npull request changing only one of those skipped Pool setup and a break\nshowed first in the merge queue. A test now walks the pool-only steps of\nthe scenario legs, the scripts, actions, npm script, imports and image\nmanifests they name, and fails on any tracked file the gate misses.\n\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8Q2H1N1G07AV80Z8D25XFSM\nPurlis-Persona: steward\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T21:44:30Z",
          "tree_id": "f1944ba91c84354bf675ba3dc0603ee078c70837",
          "url": "https://github.com/purlis/purlis/commit/24b4bfd01ed4780eb53fe9fefeb2cacfe1a31d91"
        },
        "date": 1796080346165,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 40, 45, 39, 44, 39, 44, 43, 42, 47 ms; worst 59 ms; commit 24b4bfd01ed4780eb53fe9fefeb2cacfe1a31d91, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 46, 42, 43, 44, 45, 43, 41, 42, 44 ms; worst 54 ms; commit 24b4bfd01ed4780eb53fe9fefeb2cacfe1a31d91, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 70, 49, 55, 51, 50, 50, 48, 52, 48, 51 ms; worst 70 ms; commit 24b4bfd01ed4780eb53fe9fefeb2cacfe1a31d91, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 53, 67, 48, 49, 52, 51, 50, 52, 49 ms; worst 67 ms; commit 24b4bfd01ed4780eb53fe9fefeb2cacfe1a31d91, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 42, 39, 41, 37, 38, 41, 42, 40, 43 ms; worst 47 ms; commit 24b4bfd01ed4780eb53fe9fefeb2cacfe1a31d91, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 39, 39, 37, 39, 38, 40, 39, 39, 39 ms; worst 40 ms; commit 24b4bfd01ed4780eb53fe9fefeb2cacfe1a31d91, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 64, 41, 40, 43, 43, 44, 42, 43, 40, 42 ms; worst 64 ms; commit 24b4bfd01ed4780eb53fe9fefeb2cacfe1a31d91, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 37, 43, 43, 42, 47, 44, 44, 43, 41 ms; worst 47 ms; commit 24b4bfd01ed4780eb53fe9fefeb2cacfe1a31d91, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "da2097e2896d5b7831feb92053aee3433c212b39",
          "message": "A runner's browsers come back after the window crashes, and none runs on without a row (protocol 1.102) (#3380) (#8483)\n\n* The desktop's relay keeps the window's notes of the browsers it relays (protocol 1.102, #3380)\n\nA link between hosts keeps no note of a program, so a browser the window\nstarted on a pool's runner had none to be taken back by after a crash.\nThe relay now answers a local-ui client's note_program itself, keeps it\nby the name it gives the window's link, never sends it on, and puts it\ninto what the runner answers that window's next link to programs_of.\nA close lets the note go; at most 1024 are kept, the oldest let go.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYTWE5RFNRM6ST0XQJH31G\nPurlis-Persona: steward\n\n* A restarted window takes back or ends the browsers on a pool's runner (#3380, #4434)\n\nThe window now sends a runner browser's note over the link it was started\non, to a host of 1.102 or later, which keeps it. After a restart, routing\nhands the put back each pool's runner's browsers too, named by their pool:\neach is taken back on that pool by its note, as one on this machine is, and\none nothing takes back is closed on its runner, so no browser there runs\nwith no row or tab. ADR 0068 amended; changelog fragment added.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYTWE5RFNRM6ST0XQJH31G\nPurlis-Persona: steward\n\n* Notes are the desktop host's, shared by every relay it makes (#3380 review)\n\nEach window link that asks relay_to gets a relay of its own, which ends\nwith it, so notes kept in one relay died with the crashed link. They now\nlive on Hosting, handed to every relay through claiming() as the names\nits links hold are, keyed by runner, window and program: a draining\nrunner and the pool's runner share one window name (#4248). Notes come\nonly from the relay the window wrote them to: a runner's answer always\nhas its note replaced by the relay's, none where it keeps none. A note\nalso goes when its program is stopped, or the runner says it ended.\n\nBoth acceptance tests now go through Routed and relay_to, a new relay\nper link as in the app, and were seen red on per-link notes first. The\nADR 0068 amendment and the changelog fragment were left out of the last\ncommit; they are in this one.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYTWE5RFNRM6ST0XQJH31G\nPurlis-Persona: steward\n\n* MOST_NOTES_KEPT is sorted as purlis's own tuning, and its doc says the host keeps the notes (#3380)\n\nThe limits test (#4275) found the new cap with no group. It bounds only\nwhat this machine's own window sends, and no runner or peer reaches it,\nso it guards no boundary: Internal, a backstop. Its doc said one relay\nkeeps the notes; since the review the host keeps them across every relay.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYTWE5RFNRM6ST0XQJH31G\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T22:27:37Z",
          "tree_id": "c0bdc8ee67ca7b1885c66a039f28fd6ebf9efca6",
          "url": "https://github.com/purlis/purlis/commit/da2097e2896d5b7831feb92053aee3433c212b39"
        },
        "date": 1796081745637,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 42, 40, 39, 45, 41, 40, 41, 39, 50 ms; worst 58 ms; commit da2097e2896d5b7831feb92053aee3433c212b39, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 46, 40, 44, 44, 43, 43, 42, 44, 44 ms; worst 55 ms; commit da2097e2896d5b7831feb92053aee3433c212b39, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 56, 48, 51, 49, 51, 47, 52, 49, 52 ms; worst 56 ms; commit da2097e2896d5b7831feb92053aee3433c212b39, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 50, 50, 47, 50, 51, 48, 50, 51, 49 ms; worst 51 ms; commit da2097e2896d5b7831feb92053aee3433c212b39, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 39, 39, 39, 39, 42, 40, 38, 39, 39 ms; worst 47 ms; commit da2097e2896d5b7831feb92053aee3433c212b39, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 40, 41, 37, 40, 40, 39, 40, 39, 38 ms; worst 43 ms; commit da2097e2896d5b7831feb92053aee3433c212b39, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 42, 43, 43, 41, 45, 42, 44, 43, 45 ms; worst 45 ms; commit da2097e2896d5b7831feb92053aee3433c212b39, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 34, 40, 43, 40, 43, 42, 43, 40, 43 ms; worst 57 ms; commit da2097e2896d5b7831feb92053aee3433c212b39, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "889a70dd78cf3b0de9b24b0619f79af2cb08459a",
          "message": "Runners: a live chat on a link a fetch ends with its runner ends as Runner gone (#8472) (#8499)\n\n* Runners: a live chat on a link a fetch ends with its runner ends as Runner gone (#8472)\n\nWhen a branch fetch found a draining runner gone, it let go of that runner's host before the\nlive chats on its link were told their end, so the window read them through the pool's host now\nand saw an ordinary end. The routing now keeps each such chat's host for it until it is closed,\nmoved under the same lock as the prune, so its end reads Runner gone, once.\n\nCloses #8472.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8Q6MTBEX6NB8N2QFWBNRCVJ\nPurlis-Persona: steward\n\n* Runners: a chat a fetch let go of keeps its host through a second drain (#8472)\n\nThe next drain's start put every chat of the pool on the host it never ran on, let-go ones too,\nhiding the host kept for them. It now skips them, and a chat found on a draining runner leaves\nlet_go. A chat lost with its runner leaves its record at once. Tests pin a second drain, the kept\nhost going with the last of its chats, and the record; the draining tests' sleeps are replaced\nby the state that rules out a second tell.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8Q6MTBEX6NB8N2QFWBNRCVJ\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T23:15:55Z",
          "tree_id": "1f4de1ca4396836a2f9d086afdfa6840841f1692",
          "url": "https://github.com/purlis/purlis/commit/889a70dd78cf3b0de9b24b0619f79af2cb08459a"
        },
        "date": 1796085093206,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 61, 40, 41, 40, 41, 38, 44, 39, 41, 44 ms; worst 61 ms; commit 889a70dd78cf3b0de9b24b0619f79af2cb08459a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 63, 48, 45, 43, 43, 42, 44, 45, 42, 41 ms; worst 63 ms; commit 889a70dd78cf3b0de9b24b0619f79af2cb08459a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 50, 48, 49, 51, 59, 52, 51, 50, 48 ms; worst 59 ms; commit 889a70dd78cf3b0de9b24b0619f79af2cb08459a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 47, 50, 46, 51, 65, 49, 44, 50, 51 ms; worst 65 ms; commit 889a70dd78cf3b0de9b24b0619f79af2cb08459a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 44, 41, 41, 39, 38, 39, 41, 41, 43 ms; worst 47 ms; commit 889a70dd78cf3b0de9b24b0619f79af2cb08459a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 40, 39, 37, 40, 39, 40, 40, 39, 38 ms; worst 40 ms; commit 889a70dd78cf3b0de9b24b0619f79af2cb08459a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 42, 40, 42, 44, 42, 43, 44, 41, 43 ms; worst 45 ms; commit 889a70dd78cf3b0de9b24b0619f79af2cb08459a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 34, 41, 42, 44, 40, 39, 43, 42, 41 ms; worst 58 ms; commit 889a70dd78cf3b0de9b24b0619f79af2cb08459a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "ccb0530840f60369ad90054b9d0ebd0a72b636eb",
          "message": "Forge report survives a Protection line; the forge spec resets GitLab per try (#8500) (#8502)\n\n* Opening a repo keeps the forges' line said with the Protection row's (#8500)\n\nWhen open_repo answered both forge_said and protection_said, the window set\nits report twice in one callback, so only the Protection line ever rendered:\nthe forges' line was never drawn, never kept under Results, and gone. The\nProtection line now carries it as Said.after, which the kept results file\nfirst, as a workspace's ready line is filed before its clone's (#3649).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8Q9M38Z8KFG33P67Y9GJS8Z\nPurlis-Persona: steward\n\n* Scenario: opened-repo-forges holds when it is tried again (#8500)\n\nThe local project outlives a try. Try 1 of run 46505120670 wrote the GitLab\nblock (the plane's charter.toml was rewritten at 21:12:28, as the lab repo\nopened), so the in-run retry's GitLab repo found the forge Tracked, nothing was\nsaid, and the retry could only fail. Each try now takes any GitLab block out\nfirst with remove_project_forge, the command Settings > Project > Forges'\nRemove sends, and checks GitHub is still tracked.\n\nThe sentence is also read where it stays. The line said aloud carries only the\nnewest result. Every result is kept on the status bar's card (#6004), so the\nspec reads both, and a failure names what each said.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8Q9M38Z8KFG33P67Y9GJS8Z\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-11-30T23:16:48Z",
          "tree_id": "c58c6d1a026be8ebffb05af358899e2c5e3d2e35",
          "url": "https://github.com/purlis/purlis/commit/ccb0530840f60369ad90054b9d0ebd0a72b636eb"
        },
        "date": 1796086698094,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 43, 41, 39, 42, 38, 44, 43, 38, 44 ms; worst 48 ms; commit ccb0530840f60369ad90054b9d0ebd0a72b636eb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 44, 45, 44, 44, 44, 44, 43, 42, 48 ms; worst 54 ms; commit ccb0530840f60369ad90054b9d0ebd0a72b636eb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 50, 46, 51, 66, 52, 46, 52, 51, 49 ms; worst 66 ms; commit ccb0530840f60369ad90054b9d0ebd0a72b636eb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 48, 47, 48, 52, 57, 47, 51, 49, 44 ms; worst 57 ms; commit ccb0530840f60369ad90054b9d0ebd0a72b636eb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 39, 39, 38, 37, 41, 39, 39, 38 ms; worst 46 ms; commit ccb0530840f60369ad90054b9d0ebd0a72b636eb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 42, 41, 39, 39, 39, 40, 38, 39, 40 ms; worst 42 ms; commit ccb0530840f60369ad90054b9d0ebd0a72b636eb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 39, 40, 43, 42, 44, 42, 43, 41, 42 ms; worst 44 ms; commit ccb0530840f60369ad90054b9d0ebd0a72b636eb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 45, 38, 43, 40, 41, 41, 44, 40, 43 ms; worst 45 ms; commit ccb0530840f60369ad90054b9d0ebd0a72b636eb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "15a9b735e418c7263b028ad27ffe86502ca42ba3",
          "message": "Runners: a plain chat whose runner went while its project was closed comes back ended with it (#8471) (#8493)\n\n* Runners: a plain chat whose runner went while its project was not held comes back ended with it (#8471)\n\nA launch read the runner recorded in chatsOnPools only for tasks (#4528). A plain\nchat on a gone runner was started again on the pool's new runner, resuming nothing.\nNow at_launch_where marks such a chat (AtLaunch::ended_with_its_runner), the launch\nputs it back open with no program, as a hibernated chat is, and notes it lost with\nits runner, so its pane says it ended with its runner with no Resume.\n\nCarries #8464's change until it lands on main.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYVYXC31QRT5CCMY4V8WKV\nPurlis-Persona: steward\n\n* Review: judge a chat's runner by its recorded number, and refuse its restart (#8471)\n\nThe ended list was keyed by chat id while the runner is recorded by number, so a\nchat recorded with no id was still started. It is now judged by number, on the\nchat as recorded, before begin_put_back mints an id or deals a number. A restart\nof a chat put back without its runner is refused: nothing resumes it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYVYXC31QRT5CCMY4V8WKV\nPurlis-Persona: steward\n\n* Test: a plain chat ended with its runner stays ended at the launch after (#8471)\n\nRed first: the next launch's settle takes the record of the chat on its\npool out, so nothing says its runner went, and it is started again.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYVYXC31QRT5CCMY4V8WKV\nPurlis-Persona: steward\n\n* Runners: a chat ended with its runner is marked so on its record, for every launch after (#8471)\n\nThe next launch's settle takes the record of the chat on its pool out, so\nnothing said its runner went and it was started again. The reopen record\nnow holds ended_with_its_runner, set as a launch puts the chat back ended\nand read by at_launch_where at every launch after. The in-memory set is\ngone: the mark on the open chat holds it open and refuses its starts,\nnow a restart without the sandbox and a move's start too.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYVYXC31QRT5CCMY4V8WKV\nPurlis-Persona: steward\n\n* Review: the runner-gone mark is read back from disk, and every start on a conversation refuses it (#8471)\n\nreopen/tests.rs writes the key where it holds, leaves it out where not,\nand reads a record without it as not ended; each From impl broken was\nseen red. The two-launch test's second launch reads the record the quit\nwrote. The guard moves into again_on_its_conversation, so a wake and a\nrestart for the project's settings refuse such a chat too.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYVYXC31QRT5CCMY4V8WKV\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T00:04:37Z",
          "tree_id": "8582f8cb9ba8c8be1dd79a24727445a4cab2cf92",
          "url": "https://github.com/purlis/purlis/commit/15a9b735e418c7263b028ad27ffe86502ca42ba3"
        },
        "date": 1796088026083,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 38, 41, 43, 42, 43, 44, 40, 39, 45 ms; worst 46 ms; commit 15a9b735e418c7263b028ad27ffe86502ca42ba3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 45, 42, 57, 45, 43, 44, 42, 45, 43 ms; worst 57 ms; commit 15a9b735e418c7263b028ad27ffe86502ca42ba3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 50, 46, 51, 67, 52, 45, 51, 51, 51 ms; worst 67 ms; commit 15a9b735e418c7263b028ad27ffe86502ca42ba3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 49, 46, 49, 50, 57, 47, 51, 51, 49 ms; worst 57 ms; commit 15a9b735e418c7263b028ad27ffe86502ca42ba3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 41, 41, 40, 54, 40, 38, 38, 38, 45 ms; worst 54 ms; commit 15a9b735e418c7263b028ad27ffe86502ca42ba3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 39, 39, 39, 39, 40, 39, 40, 38 ms; worst 40 ms; commit 15a9b735e418c7263b028ad27ffe86502ca42ba3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 39, 42, 43, 46, 44, 44, 43, 44 ms; worst 46 ms; commit 15a9b735e418c7263b028ad27ffe86502ca42ba3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 39, 43, 43, 39, 43, 41, 42, 40, 43 ms; worst 56 ms; commit 15a9b735e418c7263b028ad27ffe86502ca42ba3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "d699bc55ec2533577058afcfdd26051f51777863",
          "message": "A large first send to a runner shows its progress and ends only when it stalls (#3070) (#8491)\n\n* A large first send to a runner shows its progress and ends only when it stalls (#3070)\n\nA send that keeps moving runs to the pool's longest code send; one where nothing\nmoves for 30 s (STALLS_AFTER) ends, its step's line naming the cause stalled.\nStart chat says how many MiB have gone (steps::Step::moving, steps::now_for).\nMeasured: 400 MiB first send 40 s, 800 MiB 79 s, in-process debug.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYVDYQQ8YA80D7S1F8ZYM9\nPurlis-Persona: steward\n\n* Review of #8491: a stalled send names its cause mid-send, and a send given up on is never taken short (1.102)\n\n- A start's code_send line ends refused, cause stalled, when the send stalls\n  mid-stream (send_in_its_step; a test holds the stream open and unread).\n- CodeHeld.bytes (session protocol 1.102): the window names its bundle's\n  length, and a host takes nothing from a stream that ends short of it, since\n  Yamux reads a send's reset as its end. A codelink test pins git refusing a\n  bundle cut short with the runner's refs untouched (for hosts before 1.102).\n- The fetch back has no stall bound (the runner bundles before its first\n  byte); the stream-open bound is a start's send's alone; the shutdown is under\n  the stall bound; whether all has gone is said from the bytes, not rounded MiB.\n- STALLS_AFTER's floor (~4.3 KiB/s) written down; ADR 0078 amended.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYVDYQQ8YA80D7S1F8ZYM9\nPurlis-Persona: steward\n\n* CodeHeld.bytes is session protocol 1.103, after #8483's 1.102 (#3070)\n\ncarried here word for word so the versions doc stays whole on this branch;\nthe rebase onto it keeps one copy. Fixture id 226 does not collide (#8483 adds\nno frame).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYVDYQQ8YA80D7S1F8ZYM9\nPurlis-Persona: steward\n\n* Re-review nits of #8491: pin all-sent and the stream-open bound; name a relay dropping the length (#3070)\n\n- startstep: 412 MiB of 412.5 is not all sent; the last half MiB is.\n- held_for_a_start: only a start's send bounds the wait for its stream.\n- codelink's cut-bundle test and ADR 0078: git's check is the guard only\n  where no length reaches the host (an older host, or an older relay that\n  drops the field).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYVDYQQ8YA80D7S1F8ZYM9\nPurlis-Persona: steward\n\n* StartChat's StartingWithALargeSend baselines, from #8491's own stories run (#3070)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYVDYQQ8YA80D7S1F8ZYM9\nPurlis-Persona: steward\n\n* STALLS_AFTER is sorted among the limits on a runner's path (#3070)\n\nInternal: how purlis waits or looks (#7187's 30 s rule). mib_said's local MIB\nconst, a unit and no limit, is inlined so the scan does not read it as one.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PYVDYQQ8YA80D7S1F8ZYM9\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T00:40:23Z",
          "tree_id": "f296b6a2aefa3102236079b41228c278bb5c70c5",
          "url": "https://github.com/purlis/purlis/commit/d699bc55ec2533577058afcfdd26051f51777863"
        },
        "date": 1796089048049,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 39, 42, 39, 41, 44, 44, 41, 39, 45 ms; worst 47 ms; commit d699bc55ec2533577058afcfdd26051f51777863, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 45, 44, 43, 43, 45, 45, 42, 42, 43 ms; worst 54 ms; commit d699bc55ec2533577058afcfdd26051f51777863, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 50, 45, 52, 47, 52, 44, 52, 46, 50 ms; worst 52 ms; commit d699bc55ec2533577058afcfdd26051f51777863, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 34, 54, 49, 49, 50, 49, 47, 48, 51, 48 ms; worst 54 ms; commit d699bc55ec2533577058afcfdd26051f51777863, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 40, 41, 41, 41, 38, 43, 40, 40, 45 ms; worst 45 ms; commit d699bc55ec2533577058afcfdd26051f51777863, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 41, 40, 38, 40, 37, 40, 38, 36, 42 ms; worst 42 ms; commit d699bc55ec2533577058afcfdd26051f51777863, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 43, 40, 43, 42, 36, 42, 43, 41, 44 ms; worst 44 ms; commit d699bc55ec2533577058afcfdd26051f51777863, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 38, 44, 40, 44, 39, 44, 40, 43 ms; worst 44 ms; commit d699bc55ec2533577058afcfdd26051f51777863, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "e5cd90cb43c8b8482f177d830fcf9989be049be3",
          "message": "Runners: a chat lost on a host too old to name its runner is marked when its recorded runner goes (#8470) (#8503)\n\nA lost chat whose host named no runner (LostChat.on is None) is marked Runner gone by its\nchatsOnPools record, through #8464's pools::chat_s_runner_gone, when the window ends links to\ngone runners and when a branch fetch lets go of a host whose draining runner left the list.\n\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QDKWS0FK90QMH2Y49T992R\nPurlis-Persona: steward\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T00:44:39Z",
          "tree_id": "5b4aa90807ba117a421b0924e0c972f71ff3b2aa",
          "url": "https://github.com/purlis/purlis/commit/e5cd90cb43c8b8482f177d830fcf9989be049be3"
        },
        "date": 1796090315620,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 42, 42, 41, 41, 40, 44, 42, 40, 42 ms; worst 58 ms; commit e5cd90cb43c8b8482f177d830fcf9989be049be3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 46, 39, 42, 41, 42, 44, 44, 43, 43 ms; worst 54 ms; commit e5cd90cb43c8b8482f177d830fcf9989be049be3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 51, 48, 52, 66, 51, 45, 52, 51, 50 ms; worst 66 ms; commit e5cd90cb43c8b8482f177d830fcf9989be049be3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 49, 50, 47, 50, 57, 47, 52, 51, 46 ms; worst 57 ms; commit e5cd90cb43c8b8482f177d830fcf9989be049be3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 41, 39, 41, 38, 54, 40, 40, 39 ms; worst 54 ms; commit e5cd90cb43c8b8482f177d830fcf9989be049be3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 41, 40, 38, 40, 39, 38, 39, 38, 36 ms; worst 41 ms; commit e5cd90cb43c8b8482f177d830fcf9989be049be3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 42, 43, 42, 45, 42, 43, 43, 45 ms; worst 46 ms; commit e5cd90cb43c8b8482f177d830fcf9989be049be3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 32, 38, 43, 42, 44, 42, 44, 40, 42 ms; worst 58 ms; commit e5cd90cb43c8b8482f177d830fcf9989be049be3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "8974117d748ffe5fcadb7c65acc8b43c04bad626",
          "message": "Every runner's browsers come back or end after a restart, draining runners and chatless pools included (#8484, #8485) (#8504)\n\n* A restarted window takes back or ends the browsers on a draining runner (#8484)\n\nRouting handed the put back only each pool's current runner's browsers, and\nlet go of the hosts it asked on draining runners before the put back read\ntheirs. Now a host kept with the chats that stayed on a draining runner, or\nasked by the restart, hands its browsers over named by that runner\n(<pool>/<runner>), and an asked host is kept until they are read. The\nwindow's browsers take one back, or close it, over that runner's own link;\nits chip and its pool's trust stay the pool's. ADR 0068 amended (D-8484-1);\nchangelog fragment added.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QC34CMTFH2ZRJB0KHYW25M\nPurlis-Persona: steward\n\n* A restarted window asks every pool for its browsers, even with no chat back there (#8485)\n\nA pool's host was made only as a chat was routed to it, so a browser left on\na runner none of whose chats came back was never asked for, and ran on with\nno row or tab. Before closing what nothing took back, routing now holds the\nproject on every pool the settings run a workspace on and on each of its\ndraining runners, all at once, so what each left is taken back or ended with\nthe rest. ADR 0068 amended (D-8485-1); changelog fragment widened.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QC34CMTFH2ZRJB0KHYW25M\nPurlis-Persona: steward\n\n* ADR 0068 amended and a changelog fragment for #8484 and #8485\n\nThe two commits before this one name these files, but a new file has to be\nnamed to be committed, and they were left out: D-8484-1 and D-8485-1, and the\nfragment saying every runner's browsers come back after a restart.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QC34CMTFH2ZRJB0KHYW25M\nPurlis-Persona: steward\n\n* Review of #8484 and #8485: no browser handed to a runner it is not on, and draining runners asked at once\n\nA host moved off a runner that began to drain during the put back holds that\nrunner's name on its link, so neither name reaches a browser there: its\nbrowsers are no longer handed over under the pool's name, where a close\nwould have reached the pool's new runner and ended nothing; a warning names\nthem. Each pool's draining runners are now asked at once too, as its pools\nare. The take-back and end tests also run where no chat came back on the\ndraining runner, which a review asked for; there the window's connection\nkeeps the runner's link, so the asked hosts are still let go of after the\nput back reads them. A doc line rewrapped.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QC34CMTFH2ZRJB0KHYW25M\nPurlis-Persona: steward\n\n* ADR 0068's #8484 amendment records the case left open\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QC34CMTFH2ZRJB0KHYW25M\nPurlis-Persona: steward\n\n* A restart asks a pool no chat came back on only where its runner runs, never waking it (#8485 review)\n\nHolding the project on every routed pool dialled each one's relay, which\nresumes a suspended Docker runner (#2051) and then keeps it from\nsuspending, and waited on an idle cluster runner on the put back's path.\nRouting now asks such a pool only where runnerlinks::runs_now says its\nrunner runs, read without waking it: a Docker runner's container runs, or\na cluster Claim's Idle condition is not true (Kubectl::is_idle, read only).\nA pool a chat came back on is held already; draining runners were already\nasked only where they run. Tests: no link is made to a runner that does\nnot run, the put back does not wait on one, the idle read writes nothing,\nand a browser on a draining runner whose chat is open again is kept under\nit through take_back_from. Fragment and D-8485-1 say what is covered.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QC34CMTFH2ZRJB0KHYW25M\nPurlis-Persona: steward\n\n* The case left open names its follow-up, #8506\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QC34CMTFH2ZRJB0KHYW25M\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T01:46:02Z",
          "tree_id": "671bb49093cc1e47b29cb5f584d5df30edca4ec1",
          "url": "https://github.com/purlis/purlis/commit/8974117d748ffe5fcadb7c65acc8b43c04bad626"
        },
        "date": 1796092195023,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 40, 42, 41, 38, 39, 43, 42, 38, 40 ms; worst 45 ms; commit 8974117d748ffe5fcadb7c65acc8b43c04bad626, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 44, 43, 42, 44, 42, 43, 44, 42, 48 ms; worst 52 ms; commit 8974117d748ffe5fcadb7c65acc8b43c04bad626, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 61, 51, 50, 50, 52, 51, 51, 50, 52 ms; worst 61 ms; commit 8974117d748ffe5fcadb7c65acc8b43c04bad626, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 61, 48, 53, 49, 45, 49, 45, 51, 45, 51 ms; worst 61 ms; commit 8974117d748ffe5fcadb7c65acc8b43c04bad626, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 37, 41, 38, 40, 41, 40, 38, 41 ms; worst 46 ms; commit 8974117d748ffe5fcadb7c65acc8b43c04bad626, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 40, 40, 38, 40, 39, 38, 39, 38, 42 ms; worst 43 ms; commit 8974117d748ffe5fcadb7c65acc8b43c04bad626, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 41, 43, 43, 41, 43, 41, 43, 42, 43 ms; worst 43 ms; commit 8974117d748ffe5fcadb7c65acc8b43c04bad626, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 34, 42, 40, 45, 43, 39, 42, 44, 40 ms; worst 45 ms; commit 8974117d748ffe5fcadb7c65acc8b43c04bad626, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "c2c42342d4fd8513cd4a14008823cc89471baa17",
          "message": "A code send names a dropped link ended, and a Cancel ends it at once (#8495, #8496) (#8510)\n\n* A link that drops mid-send ends its code_send line with cause ended (#8495)\n\nA send whose link ends under it (the host's answer cut off, the code stream\nbroken, or never opened) ends its start's code_send line refused, cause ended,\nas one that stalls says stalled. NotSent's stalled flag becomes a typed cause.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QKE6SKB2NX2ARYMJVRWP3C\nPurlis-Persona: steward\n\n* Cancel during a start's code send ends the send at once (#8496)\n\nA start's transfer looks for the person's Cancel as it waits, as the start's\nother waits do (LOOKS_FOR_A_CANCEL_EVERY): on it the transfer is stopped and\nits stream let go of, and its code_send line ends cancelled. The host reads the\nstream's end short of the length 1.103's CodeHeld.bytes named, so the runner\ntakes nothing; a test pins all three.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QKE6SKB2NX2ARYMJVRWP3C\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T02:37:12Z",
          "tree_id": "8eb37e3929af3a3b9959650d74e29c5421231acc",
          "url": "https://github.com/purlis/purlis/commit/c2c42342d4fd8513cd4a14008823cc89471baa17"
        },
        "date": 1796095167025,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 44, 37, 42, 41, 41, 42, 42, 39, 42 ms; worst 47 ms; commit c2c42342d4fd8513cd4a14008823cc89471baa17, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 46, 41, 44, 43, 42, 45, 43, 42, 44 ms; worst 55 ms; commit c2c42342d4fd8513cd4a14008823cc89471baa17, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 51, 47, 49, 51, 58, 50, 51, 51, 49 ms; worst 58 ms; commit c2c42342d4fd8513cd4a14008823cc89471baa17, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 52, 50, 46, 51, 63, 49, 45, 51, 50 ms; worst 63 ms; commit c2c42342d4fd8513cd4a14008823cc89471baa17, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 44, 44, 41, 39, 44, 41, 41, 38 ms; worst 46 ms; commit c2c42342d4fd8513cd4a14008823cc89471baa17, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 40, 39, 38, 38, 38, 38, 39, 38, 44 ms; worst 44 ms; commit c2c42342d4fd8513cd4a14008823cc89471baa17, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 40, 42, 42, 44, 42, 44, 43, 43 ms; worst 46 ms; commit c2c42342d4fd8513cd4a14008823cc89471baa17, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 34, 42, 42, 40, 41, 40, 45, 40, 42 ms; worst 58 ms; commit c2c42342d4fd8513cd4a14008823cc89471baa17, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "054200cdd2c2b662a9139b8b9967910ea83a8582",
          "message": "Runners: a link that runs out of its pool's answer wait offers to raise it, as a start does (#8494) (#8505)\n\n* Runners: a link that runs out of its pool's answer wait offers to raise it, as a start does (#8494)\n\nA link to a runner held to the pool's \"Longest wait for a runner's answer\"\n(#4470) still said only LATE when that wait ran out. It now says what a\nstart says (ANSWER_LATE and the limit's sentence, with what to raise it\nto) and keeps the hit for the attempt, through one function, answer_late,\nwhich the profile keep's late_said now uses too. Waits of purlis's own\n(the first link, a look's, all of a profile's keeps, a carried redirect)\nstill say LATE and offer nothing. A sign-in's start, heard on a thread of\nits own, says it on the asking thread, and pool_sign_in_start now answers\na LimitRefused, so the sign-in strip draws the raise.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QDKB7NR6GZNYGYMQNVWXWA\nPurlis-Persona: steward\n\n* Runners: a link swallowed on a start's way offers nothing beside its refusal (#8494)\n\nFrom the review: the tidy before a start and a runner's version asked for the\nSign-ins step run their link in an attempt of their own, so a wait they ran\nout of, logged and passed over, is not offered beside an unrelated refusal.\nA link reads its pool's limits once, for its wait and its offer alike, and\nthe asking thread waits a moment past a sign-in's own deadlines, so the\npool's wait is what it hears.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QDKB7NR6GZNYGYMQNVWXWA\nPurlis-Persona: steward\n\n* Runners: the sign-in's start and a passed-over link are tested end to end (#8494)\n\nFrom the review of #8505:\n- HEARD_AFTER is sorted as purlis's own tuning in every_named_limit.\n- copy.rust.test.ts names LimitRefused::from as carrying the words it is handed.\n- passed_over runs a link whose failure is logged in an attempt of its own (the\n  tidy before a start, pool profiles' tidy, the runner's version); a test shows\n  its hit no longer rides beside an unrelated refusal, red without it.\n- sign_in_on's link is a seam (sign_in_over, signing_in_on): a test drives it\n  against a stand-in runner that never answers start_sign_in, with a first link\n  that takes its whole wait; it fails with HEARD_AFTER at zero or the start's\n  wait said as LATE.\n- The wait comes from core's runners::answer_wait_in, which longest_answer_of\n  uses too.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QDKB7NR6GZNYGYMQNVWXWA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T02:46:16Z",
          "tree_id": "f938f909c58b205d0ace251bd9f5b95781f40e9c",
          "url": "https://github.com/purlis/purlis/commit/054200cdd2c2b662a9139b8b9967910ea83a8582"
        },
        "date": 1796096367495,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 42, 39, 40, 40, 44, 40, 39, 45 ms; worst 46 ms; commit 054200cdd2c2b662a9139b8b9967910ea83a8582, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 44, 43, 45, 44, 42, 44, 43, 44, 42 ms; worst 55 ms; commit 054200cdd2c2b662a9139b8b9967910ea83a8582, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 49, 50, 49, 51, 52, 52, 56, 52, 55 ms; worst 56 ms; commit 054200cdd2c2b662a9139b8b9967910ea83a8582, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 49, 50, 46, 51, 47, 48, 65, 50, 66 ms; worst 66 ms; commit 054200cdd2c2b662a9139b8b9967910ea83a8582, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 40, 44, 41, 40, 43, 40, 37, 37 ms; worst 47 ms; commit 054200cdd2c2b662a9139b8b9967910ea83a8582, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 40, 38, 38, 39, 39, 38, 38, 40, 38 ms; worst 40 ms; commit 054200cdd2c2b662a9139b8b9967910ea83a8582, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 43, 44, 42, 41, 45, 42, 43, 42, 43 ms; worst 45 ms; commit 054200cdd2c2b662a9139b8b9967910ea83a8582, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 41, 39, 42, 37, 43, 39, 44, 39, 42 ms; worst 59 ms; commit 054200cdd2c2b662a9139b8b9967910ea83a8582, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "8688bebab468dfa6c42b815fcfc249eb88041ed9",
          "message": "Runners: a restart's check of whether a cluster runner runs is held to its time (#8508) (#8514)\n\n* A restart's check of whether a cluster runner runs is held to its time (#8508)\n\nrunnerlinks::runs_now read a cluster runner's Idle condition through a\nkubectl with no time set, inside the scope the put back joins, so a\ncluster API that did not answer held every pool's take_back as long as\nkubectl waited. The read now goes through a_cluster_runner_runs, held to\npools::VOUCHED_NOW_WITHIN (10 s), the limit every other kubectl read on\nthe link path has; one that does not answer in it counts as a runner that\ndoes not run, so it is neither asked nor woken. A Docker runner's inspect\nwas already held to READS_WITHIN.\n\nTest: a kubectl stand-in that never answers; the put back ends within the\nbound, the check answers false, and the runner is not asked. Seen red\nfirst, waiting the stand-in's full 120 s.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QPVVQ8FEJ9XH7TT2W9THWG\nPurlis-Persona: steward\n\n* Review of #8508: the changelog line claims nothing of Docker's forward, and the helper's doc reads plainly\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QPVVQ8FEJ9XH7TT2W9THWG\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T03:38:16Z",
          "tree_id": "48efb3a676ddf3e50c61ba83d006d6af381f767c",
          "url": "https://github.com/purlis/purlis/commit/8688bebab468dfa6c42b815fcfc249eb88041ed9"
        },
        "date": 1796100144081,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 41, 39, 37, 41, 43, 45, 40, 39, 42 ms; worst 49 ms; commit 8688bebab468dfa6c42b815fcfc249eb88041ed9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 43, 43, 44, 44, 43, 44, 44, 41, 44 ms; worst 55 ms; commit 8688bebab468dfa6c42b815fcfc249eb88041ed9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 50, 49, 49, 51, 60, 51, 50, 51, 49 ms; worst 60 ms; commit 8688bebab468dfa6c42b815fcfc249eb88041ed9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 51, 49, 46, 51, 65, 49, 44, 51, 50 ms; worst 65 ms; commit 8688bebab468dfa6c42b815fcfc249eb88041ed9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 40, 40, 40, 37, 37, 38, 42, 40, 41 ms; worst 43 ms; commit 8688bebab468dfa6c42b815fcfc249eb88041ed9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 41, 38, 38, 39, 39, 40, 39, 37, 39 ms; worst 41 ms; commit 8688bebab468dfa6c42b815fcfc249eb88041ed9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 39, 40, 43, 42, 45, 40, 44, 41, 43 ms; worst 45 ms; commit 8688bebab468dfa6c42b815fcfc249eb88041ed9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 41, 38, 43, 38, 44, 39, 44, 40, 43 ms; worst 44 ms; commit 8688bebab468dfa6c42b815fcfc249eb88041ed9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "41acfb17d65d396a7c8114d042c7f62a257b392b",
          "message": "Draining tests ask only a runner that drains, so the put back names a pool's browser one way (#8513) (#8518)\n\nrestarted() told routing that builds/builds drains even before the pool\nfollowed, when that is the pool's own runner and nothing drains. The\nrestart then asked the one runner on two links at once (#8504 asks the\npool's runner and its draining runners together), and whichever held the\nproject first named the browser. It now reads what drains from the pool's\nrunners.json, as draining_to_ask does.\n\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QTC12C0NM2YVWYKZ302W8S\nPurlis-Persona: steward\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T04:26:07Z",
          "tree_id": "02fc9d772483717e63f08f8daa3d28025578c6da",
          "url": "https://github.com/purlis/purlis/commit/41acfb17d65d396a7c8114d042c7f62a257b392b"
        },
        "date": 1796101872323,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 41, 45, 40, 40, 46, 41, 38, 39 ms; worst 47 ms; commit 41acfb17d65d396a7c8114d042c7f62a257b392b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 44, 42, 44, 44, 42, 45, 44, 44, 44 ms; worst 54 ms; commit 41acfb17d65d396a7c8114d042c7f62a257b392b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 52,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 51, 52, 51, 52, 52, 53, 51, 54, 50 ms; worst 58 ms; commit 41acfb17d65d396a7c8114d042c7f62a257b392b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 54, 50, 47, 57, 53, 51, 46, 51, 45 ms; worst 57 ms; commit 41acfb17d65d396a7c8114d042c7f62a257b392b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 41, 40, 38, 35, 39, 41, 40, 38 ms; worst 47 ms; commit 41acfb17d65d396a7c8114d042c7f62a257b392b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 41, 40, 40, 39, 40, 41, 42, 38, 39 ms; worst 42 ms; commit 41acfb17d65d396a7c8114d042c7f62a257b392b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 47, 43, 43, 42, 43, 42, 45, 43, 45 ms; worst 47 ms; commit 41acfb17d65d396a7c8114d042c7f62a257b392b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 42, 40, 43, 41, 43, 41, 44, 40, 42 ms; worst 58 ms; commit 41acfb17d65d396a7c8114d042c7f62a257b392b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "5b96d0feb3d10d56bcc454248d5160571df27903",
          "message": "A chat ended with its runner offers no Resume or Restart, and a put-back one says so in its pane (#8486) (#8515)\n\n* A chat ended with its runner offers no Resume or Restart, and a put-back one says so in its pane (#8486)\n\nThe ended band, the pane's menu and the palette read the catalogue's Restart chat row, which\nwas offered for every chat but a shell. The core now tells the window, on the chat's row, why\na chat may never be started on its conversation again (Unresumable: its runner went while it\nwas open, its pool was forgotten, or a launch put it back ended with its runner), and the row\nis not offered. The core refuses a restart for all three, at runtime as at a launch.\n\nA chat put back ended with its runner has no program, so its pane draws how it ended in\nHostLostNotice's words in place of a terminal that said 'session N is not running'.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QPWHY3S5JJQZSK3MTTW1EY\nPurlis-Persona: steward\n\n* Start fresh stays offered for a chat ended with its runner; a narrow-pane story; a put-back band test (#8486)\n\nStart fresh starts a new conversation, which the core allows, so its row reads whether the chat\nhas a conversation at all (conversational), not whether it can be restarted on it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QPWHY3S5JJQZSK3MTTW1EY\nPurlis-Persona: steward\n\n* Baselines for the chat ended with its runner stories, drawn by #8515's stories run (#8486)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QPWHY3S5JJQZSK3MTTW1EY\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T04:47:12Z",
          "tree_id": "42fc700bcee89a7f51538d8056fa458b6d29a5c5",
          "url": "https://github.com/purlis/purlis/commit/5b96d0feb3d10d56bcc454248d5160571df27903"
        },
        "date": 1796103732385,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 41, 44, 40, 42, 43, 42, 41, 41 ms; worst 46 ms; commit 5b96d0feb3d10d56bcc454248d5160571df27903, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 45, 42, 42, 45, 47, 42, 45, 44, 44 ms; worst 55 ms; commit 5b96d0feb3d10d56bcc454248d5160571df27903, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 49, 52, 49, 57, 51, 51, 50, 53, 49 ms; worst 57 ms; commit 5b96d0feb3d10d56bcc454248d5160571df27903, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 49, 50, 44, 52, 50, 48, 48, 52, 45 ms; worst 52 ms; commit 5b96d0feb3d10d56bcc454248d5160571df27903, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 41, 39, 40, 38, 37, 40, 40, 38, 37 ms; worst 44 ms; commit 5b96d0feb3d10d56bcc454248d5160571df27903, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 39, 40, 37, 41, 39, 39, 38, 38, 38 ms; worst 41 ms; commit 5b96d0feb3d10d56bcc454248d5160571df27903, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 35, 47, 44, 42, 45, 41, 45, 41, 43 ms; worst 47 ms; commit 5b96d0feb3d10d56bcc454248d5160571df27903, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 43, 57, 43, 44, 41, 40, 43, 44, 41 ms; worst 57 ms; commit 5b96d0feb3d10d56bcc454248d5160571df27903, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "72810201f44e6f50cce615ff60001eac31b9cda9",
          "message": "K0's composed story fits WebKit's budget: rows read their inset once per list (#8468) (#8478)\n\n* Temporary: time K0's play step by step and repeat it in WebKit (#8468)\n\nA diagnostic commit, taken out before merge: each step of the composed\nplay logs how long it took, and webkit shard 1 runs the story five times\nover in every WebKit cell, so the run that is red says where the time\ngoes.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PZQ22R3VSD7EZ1AR3N9PMT\nPurlis-Persona: steward\n\n* Take back the CI step: a chat may not push CI files (#8468)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PZQ22R3VSD7EZ1AR3N9PMT\nPurlis-Persona: steward\n\n* Temporary: K0's play three more times in every cell (#8468)\n\nTaken out before merge. One run of the stories then shows whether the\nplay passes every time in WebKit.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PZQ22R3VSD7EZ1AR3N9PMT\nPurlis-Persona: steward\n\n* Temporary: time the gaps between K0's plays, one repeat without axe (#8468)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PZQ22R3VSD7EZ1AR3N9PMT\nPurlis-Persona: steward\n\n* K0's rows read their inset once per list, not each (#8468)\n\nEach of the 168 rows called denseRowInset() on every render, and each\ncall adds a probe to the page and reads its computed style: about 340\nforced style recalculations of a large page per draw. In WebKit that\ncost ~6.5 s before the play started and 300-400 ms on every click, Enter\nand Esc, which with axe put the story past its 15 s budget. The list now\nreads it once per draw and hands it to its rows. No assertion changes.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PZQ22R3VSD7EZ1AR3N9PMT\nPurlis-Persona: steward\n\n* Take out the diagnostics: K0's step timings and its repeat copies (#8468)\n\nThey showed where WebKit's time went and that the fix holds: on the\nfixed commit, 64 runs of the play in shard 9 (16 cells x 4) all passed,\nthe slowest in 3.9 s, against 10-12 s per run before it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PZQ22R3VSD7EZ1AR3N9PMT\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T04:48:15Z",
          "tree_id": "ac622a5cbeff1632aebf85b0a5ab0dce50f22524",
          "url": "https://github.com/purlis/purlis/commit/72810201f44e6f50cce615ff60001eac31b9cda9"
        },
        "date": 1796104782453,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 40, 42, 44, 42, 40, 44, 40, 41, 42 ms; worst 44 ms; commit 72810201f44e6f50cce615ff60001eac31b9cda9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 44, 43, 43, 42, 43, 44, 44, 41, 44 ms; worst 53 ms; commit 72810201f44e6f50cce615ff60001eac31b9cda9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 50, 51, 50, 51, 59, 51, 50, 53, 44 ms; worst 59 ms; commit 72810201f44e6f50cce615ff60001eac31b9cda9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 50, 49, 45, 52, 64, 48, 44, 50, 50 ms; worst 64 ms; commit 72810201f44e6f50cce615ff60001eac31b9cda9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 38, 39, 40, 40, 40, 39, 39, 39 ms; worst 46 ms; commit 72810201f44e6f50cce615ff60001eac31b9cda9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 41, 40, 40, 40, 38, 39, 39, 41, 42 ms; worst 42 ms; commit 72810201f44e6f50cce615ff60001eac31b9cda9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 41, 41, 42, 40, 42, 42, 44, 41, 43 ms; worst 44 ms; commit 72810201f44e6f50cce615ff60001eac31b9cda9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 32, 42, 39, 43, 42, 43, 43, 44, 41 ms; worst 44 ms; commit 72810201f44e6f50cce615ff60001eac31b9cda9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "d02254b131189491f948aa09b81f5120bb82dcf5",
          "message": "The rail's Retry joins a restore still going and says how far it has got (#8409) (#8463)\n\n* Rail Retry joins a restore still going and says how far it has got; a Retry after a short restore starts through the gate (#8409)\n\nDuring a restore, a project's Retry was a silent no-op and reset the row's\n15 s still-loading time, so the row went back to plain Loading. Now the press\njoins the restore, keeps that time, and the row says \"Still restoring: N of M\nchats back\". A Retry after a partial restore starts the missing chats through\nthe restore gate, a few at a time, not one after another outside it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NZY6YYNETFHZP5D35F9DWF\nPurlis-Persona: steward\n\n* Retry at the restore gate starts nothing once quit begins; never says 0 of 0 (#8409 review)\n\n- through_the_gate re-reads ending after gate.enter, as the launch's hand does, and returns Err(LETTING_GO).\n- still_restoring answers None while it knows of no chat to put back.\n- Tests: quit while a retry waits at the gate; a join with no chat known yet; the gate test with two missing chats (scoped hands); a press on a failed or N-of-M row loads afresh.\n- Says why a Retry ranks heavy and hidden; wraps a long doc line.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P8YSAFAP2DBR7S0ND3F2JG\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T08:25:10Z",
          "tree_id": "e1485c2eb4c043aa61dcedee293792ad0adc2f91",
          "url": "https://github.com/purlis/purlis/commit/d02254b131189491f948aa09b81f5120bb82dcf5"
        },
        "date": 1796117023372,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 61, 41, 44, 43, 41, 43, 42, 40, 40, 49 ms; worst 61 ms; commit d02254b131189491f948aa09b81f5120bb82dcf5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 48, 44, 43, 42, 44, 43, 44, 41, 44 ms; worst 56 ms; commit d02254b131189491f948aa09b81f5120bb82dcf5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 50, 50, 51, 51, 51, 52, 50, 52, 50 ms; worst 53 ms; commit d02254b131189491f948aa09b81f5120bb82dcf5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48,
            "unit": "ms",
            "extra": "median of 10 switches: 34, 50, 51, 46, 50, 46, 48, 45, 51, 48 ms; worst 51 ms; commit d02254b131189491f948aa09b81f5120bb82dcf5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 37, 37, 38, 40, 40, 41, 43, 37 ms; worst 46 ms; commit d02254b131189491f948aa09b81f5120bb82dcf5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 42, 37, 40, 39, 40, 39, 40, 40 ms; worst 42 ms; commit d02254b131189491f948aa09b81f5120bb82dcf5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 41, 42, 42, 44, 45, 42, 41, 44 ms; worst 45 ms; commit d02254b131189491f948aa09b81f5120bb82dcf5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 35, 41, 43, 37, 43, 39, 42, 44, 42 ms; worst 57 ms; commit d02254b131189491f948aa09b81f5120bb82dcf5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "06a38340c2f3af0e889e567368776ebb556feef5",
          "message": "Runners: a runner left behind on another engine is not Runner gone, and a chat started elsewhere is lost there no more (#8473) (#8511)\n\n* Runners: a runner left behind on another engine is not said gone, and a chat started elsewhere is lost there no more (#8473)\n\nA pool made again on another engine (#6270) keeps its old runner in runners-left.json. The\ngone-runner rules read runners.json alone, so its chats and tasks were told Runner gone. The\ncore's runners::Roster now says kept, left behind or gone, and every rule reads it: their chats\nend as Runner left behind, tasks report in their own words, and Reopen says where the home is.\n\nA chat lost on a draining runner's host and started again on another host kept its lost entry\nthere, and was told RunnerGone as that runner went. RoutedSessions::started_on clears it on\nevery other host when a chat starts.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QGKX4ZJ9EPW1PC48KFDE37\nPurlis-Persona: steward\n\n* Changelog fragment for #8473\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QGKX4ZJ9EPW1PC48KFDE37\nPurlis-Persona: steward\n\n* Runners: settle #8473 onto #8470 and #8471\n\nA plain chat whose runner was left behind is put back unstarted, as #8471 puts one whose runner\nwent; its own words at a launch are #8509. #8471's launch tests take where a runner is.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QGKX4ZJ9EPW1PC48KFDE37\nPurlis-Persona: steward\n\n* Runners: review of #8511: one name is one runner, a removal on another engine leaves behind, and the home is named (#8473)\n\nA. A new runner never takes the name of one left behind (runners::name_for_a_new_runner, used\n   by add and follow), so Roster::of never reads one runner for another; add's runner is then\n   kept of its pool.\nB. Connection::pool_removed judges each link and lost chat by Roster::after_a_removal, so a\n   pool removed while Docker answered as another engine ends its chats as left behind.\nC. Whereabouts::LeftBehind carries the home volume: the Notice names it and says removing it\n   deletes the conversation; the task report and Reopen say purlis pool left-behind names it;\n   the CLI listing names each home and warns that --remove and its rm delete the conversations.\nNit: on_a_pool tells the host a fetch let go of under the number, once the start is made.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QGKX4ZJ9EPW1PC48KFDE37\nPurlis-Persona: steward\n\n* Runners: a runner left behind keeps its tag and home volume, and new names are chosen under the lock (#8473)\n\nrunners-left.json rows now keep desktop and home_volume as runners.json does (#7192), read by\none rule (runners::names_as_kept); rows written before still read. A tagged runner left behind\nnamed, and --remove acted on, an untagged volume that does not exist.\n\nadd and follow take the drawer of a taken name (add_with, follow_with), so the tests go through\nthem; add chooses its runner's name under the runners lock.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QGKX4ZJ9EPW1PC48KFDE37\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T08:32:27Z",
          "tree_id": "795c68ae98b7e988417fc2b13ff621871c9eab0a",
          "url": "https://github.com/purlis/purlis/commit/06a38340c2f3af0e889e567368776ebb556feef5"
        },
        "date": 1796118408374,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 42, 41, 35, 39, 37, 41, 39, 42, 40 ms; worst 48 ms; commit 06a38340c2f3af0e889e567368776ebb556feef5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 44, 44, 43, 44, 44, 44, 44, 41, 49 ms; worst 53 ms; commit 06a38340c2f3af0e889e567368776ebb556feef5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 50, 45, 51, 67, 53, 45, 52, 51, 50 ms; worst 67 ms; commit 06a38340c2f3af0e889e567368776ebb556feef5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 49, 50, 49, 51, 57, 47, 51, 50, 46 ms; worst 57 ms; commit 06a38340c2f3af0e889e567368776ebb556feef5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 43, 40, 40, 38, 37, 39, 40, 41, 41 ms; worst 48 ms; commit 06a38340c2f3af0e889e567368776ebb556feef5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 41, 41, 38, 40, 39, 40, 37, 38, 39 ms; worst 41 ms; commit 06a38340c2f3af0e889e567368776ebb556feef5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 41, 44, 41, 44, 45, 43, 40, 45 ms; worst 46 ms; commit 06a38340c2f3af0e889e567368776ebb556feef5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 36, 40, 43, 37, 44, 39, 43, 44, 41 ms; worst 59 ms; commit 06a38340c2f3af0e889e567368776ebb556feef5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "25418d8afda7ec256019acbaa2c6cd0889fbd42a",
          "message": "Runner image base: pin it by digest (#8458)\n\nThe runner image's base of 46ec5cbead482793b90136b63b5b86b2b1489aa0, built, pushed and attested by https://github.com/purlis/purlis/actions/runs/46452424995, checked to\npull by digest without signing in. Merging this makes every build of the runner image\nstart from it instead of asking Ubuntu's archive (#8248).\n\nCo-authored-by: github-actions[bot] <41898282+github-actions[bot]@users.noreply.github.com>",
          "timestamp": "2026-12-01T08:34:06Z",
          "tree_id": "1a87d28254336953fd4d7035a04a70c5e2854847",
          "url": "https://github.com/purlis/purlis/commit/25418d8afda7ec256019acbaa2c6cd0889fbd42a"
        },
        "date": 1796119864011,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 38, 40, 40, 39, 41, 42, 40, 46 ms; worst 46 ms; commit 25418d8afda7ec256019acbaa2c6cd0889fbd42a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 45, 42, 44, 44, 43, 45, 42, 44, 41 ms; worst 56 ms; commit 25418d8afda7ec256019acbaa2c6cd0889fbd42a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 50, 48, 49, 52, 51, 52, 50, 53, 50 ms; worst 53 ms; commit 25418d8afda7ec256019acbaa2c6cd0889fbd42a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 47,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 48, 51, 46, 51, 46, 48, 45, 51, 46 ms; worst 51 ms; commit 25418d8afda7ec256019acbaa2c6cd0889fbd42a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 40, 39, 39, 41, 40, 42, 42, 38, 41 ms; worst 44 ms; commit 25418d8afda7ec256019acbaa2c6cd0889fbd42a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 39, 41, 38, 40, 38, 41, 40, 38, 40 ms; worst 41 ms; commit 25418d8afda7ec256019acbaa2c6cd0889fbd42a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 37, 38, 43, 38, 43, 43, 43, 42, 41 ms; worst 43 ms; commit 25418d8afda7ec256019acbaa2c6cd0889fbd42a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 43, 42, 41, 42, 41, 40, 42, 44, 39 ms; worst 44 ms; commit 25418d8afda7ec256019acbaa2c6cd0889fbd42a, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "a45ee4cb10911613100bc3295086c9456da2b7fb",
          "message": "CI-file push across a restart (#8265), replacing #8302 (#8477)\n\n* A CI-file push across a restart: asked, its sign-in read right, its reason whole, and a lost ask told (#8265)\n\n- A keychain read that fails is Availability::Unreadable, never NeedsPress.\n- A CI-file push without its second sign-in is asked; the press pushes nothing\n  without it. Only a push no sign-in could make (folded scope) is refused.\n- The window offers Allow CI files on such an ask (HeldActShown::ci_sign_in).\n- A reason git's ng line cuts is also sent whole on side-band channel 2.\n- .charter/held-acts-waiting.json records waiting asks; the next launch tells\n  each chat its ask was lost and to push again.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8KK64P74DDFBS46F87NKG1A\nPurlis-Persona: steward\n\n* The held-acts record, its tests, the fragment and the ADR 0128 amendment (#8265)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8KK64P74DDFBS46F87NKG1A\nPurlis-Persona: steward\n\n* Self-review: a retried put back tells no waiting ask it was lost; box the shown ask (#8265)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8KK64P74DDFBS46F87NKG1A\nPurlis-Persona: steward\n\n* Stories: CiFilePushWaitsOnTheSignIn walks the changed lines' Copy and body before Allow CI files (#8265)\n\nThe row's CodeBlock puts two tab stops (its Copy button and its scrollable\npre) ahead of the row's buttons, so the first Tab never reached Allow CI\nfiles. The component's order is right; the story now walks it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8MBAG4ECR1H0QXDTQFNZDWE\nPurlis-Persona: steward\n\n* Story baselines: CiFilePushWaitsOnTheSignIn in Chromium and WebKit, drawn by #8302's stories run\n\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n* Notice guard: count the CI-file push's sign-in line among HeldActAsks' status lines (#8265)\n\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n* Reconcile #8328 with #8254: a NotOffered press withdraws, one HeldAct, the record after expiry, capped (#8265)\n\n- Refused::NoWorkflowCredential now means only NotOffered (no sign-in can\n  help): at press the ask is withdrawn with that reason and the chat told why.\n  A second sign-in not made yet waits at the push (NotDone::WorkflowCredential),\n  whose reasons name their own remedy.\n- About::LostHeldAct is folded into About::HeldAct + Answer::LostInRestart; the\n  record's named comes from said::named.\n- The held-acts record is kept after expire(), at listing and at press, so an\n  expired ask is never told lost by a restart as well.\n- said.rs: the NotOffered sentence no longer offers a sign-in in the window.\n- askoutcome: a held act's word other than the four is said only in a code span.\n- heldlost::take reads at most 1 MiB and 200 entries; keep writes no more.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8MNK9ANSY2P606PW8CGGHRH\nPurlis-Persona: steward\n\n* A not-offered CI-file push keeps its press; withdrawn reasons reach the chat whole; a lost ask and a new one of its number are both told (#8265)\n\n- forgewiring: ci_sign_in waits on no sign-in for an account whose everyday sign-in already\n  holds the workflow permission, so its row's Push stays enabled and the press withdraws it\n  with the reason. WorkflowOver reads the keychain once per check (waits_on).\n- askoutcome: a withdrawn reason is purlis's own sentence and is cut at MOST_WITHDRAWN (600),\n  not at the 200 a typed reason gets; every said::refused reason is tested to fit whole.\n- dispatchtalk: an undelivered LostInRestart word and a live ask's word of the same About no\n  longer replace each other (ask numbers restart at 1 each run).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NMW4P2FNTTD5CN92VJ9CJE\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T08:36:21Z",
          "tree_id": "c4b54297c55e9452d01fe5a482317a712603bc3a",
          "url": "https://github.com/purlis/purlis/commit/a45ee4cb10911613100bc3295086c9456da2b7fb"
        },
        "date": 1796121450286,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 43, 39, 40, 42, 41, 42, 43, 40 ms; worst 47 ms; commit a45ee4cb10911613100bc3295086c9456da2b7fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 45, 44, 45, 44, 43, 43, 44, 44, 43 ms; worst 52 ms; commit a45ee4cb10911613100bc3295086c9456da2b7fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 50, 48, 50, 53, 52, 52, 50, 51, 50 ms; worst 53 ms; commit a45ee4cb10911613100bc3295086c9456da2b7fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 49, 51, 46, 57, 49, 49, 46, 52, 47 ms; worst 57 ms; commit a45ee4cb10911613100bc3295086c9456da2b7fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 40, 42, 40, 39, 39, 41, 40, 41, 42 ms; worst 42 ms; commit a45ee4cb10911613100bc3295086c9456da2b7fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 40, 39, 37, 40, 38, 39, 40, 40, 40 ms; worst 40 ms; commit a45ee4cb10911613100bc3295086c9456da2b7fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 38, 44, 43, 41, 44, 42, 44, 43, 44 ms; worst 46 ms; commit a45ee4cb10911613100bc3295086c9456da2b7fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 36, 41, 43, 40, 43, 42, 44, 42, 43 ms; worst 57 ms; commit a45ee4cb10911613100bc3295086c9456da2b7fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "db9d9765118a1a5406077c4dca93db23e08584a6",
          "message": "worktree push says why the remote named no default, and names trust for an untrusted clone (#8461) (#8479)\n\n* worktree push says why the remote named no default, and names trust for an untrusted clone (#8461)\n\npushed() called remote_default, which drops asked_default's reason, so a\npush from a GitLab subgroup clone said only that origin did not say which\nbranch is its default. It now gives the reason, passed through plain() and\ncut to MAX_GIT_LINE. For a chat's push from a clone the person has not\ntrusted (vouch::trusted), whose git reaches the forge with no sign-in, it\nsays so and names Trust these clones in the window's Asks.\n\nRefs #8461\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PY48GS804T9MCZ181EM47B\nPurlis-Persona: steward\n\n* List the push refusal's Trust these clones among the controls that link nowhere yet (#8461)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T09:45:18Z",
          "tree_id": "215e775982e7056e6aaa65dec2b5a44c16179526",
          "url": "https://github.com/purlis/purlis/commit/db9d9765118a1a5406077c4dca93db23e08584a6"
        },
        "date": 1796122465814,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 39, 42, 40, 41, 43, 41, 40, 40, 45 ms; worst 46 ms; commit db9d9765118a1a5406077c4dca93db23e08584a6, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 45, 44, 57, 43, 46, 45, 43, 43, 43 ms; worst 57 ms; commit db9d9765118a1a5406077c4dca93db23e08584a6, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 50, 45, 53, 49, 51, 45, 51, 47, 51 ms; worst 53 ms; commit db9d9765118a1a5406077c4dca93db23e08584a6, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 49, 50, 49, 51, 48, 49, 49, 50, 49 ms; worst 51 ms; commit db9d9765118a1a5406077c4dca93db23e08584a6, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 38, 43, 41, 42, 42, 40, 40, 43, 40 ms; worst 48 ms; commit db9d9765118a1a5406077c4dca93db23e08584a6, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 38, 42, 39, 40, 52, 37, 37, 39, 40 ms; worst 52 ms; commit db9d9765118a1a5406077c4dca93db23e08584a6, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 41, 41, 41, 40, 44, 43, 43, 41, 43 ms; worst 44 ms; commit db9d9765118a1a5406077c4dca93db23e08584a6, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 35, 42, 40, 44, 42, 49, 43, 44, 41 ms; worst 49 ms; commit db9d9765118a1a5406077c4dca93db23e08584a6, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "18809740f60d6c3bf78eaa3393c9958b008a5ea3",
          "message": "Runners: a restart takes back or ends the browsers on a runner that began to drain during the put back, and on a pool no workspace runs on (#8506, #8507) (#8524)\n\n* A browser on a runner that began to drain during the put back is taken back or ended there (#8506)\n\nA host routing moved off a runner that began to drain as a chat started\nduring the put back holds its link under the pool's name, so its browsers\nwere reached by neither name and only warned about. Its browsers are now\nnamed by the runner that link reached (<pool>/<runner>), and the window's\nbrowsers take one back, or end it, over a link already open to that runner\nunder either name before dialling one the relay would refuse (#4271).\nTests drive the drain through runners.json, with #8518's restarted() helper.\nADR 0068 amended (D-8506-1); changelog fragment added.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QX4XX28PM20ANSY6R98E3Y\nPurlis-Persona: steward\n\n* A restart asks a pool no workspace runs on any more for the browsers it left (#8507)\n\nA pool none of the project's workspaces runs on now is named by no setting,\nso a restart never asked it, and a browser the window left there ran on with\nno row or tab. Which pools to ask is read from the names the window keeps for\nthe project's links (window-names.json, windownames::kept): only a link under\nthat name takes back what was started there, so no new record is kept. Each\nis asked only where its runner runs now, read without waking it, its\ndraining runners too, through a host of its own: no chat starts there and\nnone is closed. One that left nothing is let go of, so its runner may\nsuspend. ADR 0068 amended (D-8507-1); plane-format names the new reader;\nchangelog fragment added.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QX4XX28PM20ANSY6R98E3Y\nPurlis-Persona: steward\n\n* Review of #8506: no browser driven over a link opened before the host started again\n\nThe window's browsers took the first link open to a draining runner before\ndialling, and a pool connection forgets links opened over an earlier window\nlink only as it dials, so after the window's host started again a browser\nthere was driven or ended over a link that led nowhere. Links are now read\nthrough links_open, which forgets those first. A chat's fresh runner, which\nnever drains, is no longer looked for among the pool's links.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8QX4XX28PM20ANSY6R98E3Y\nPurlis-Persona: steward\n\n* Review of #8507: a moved-off pool's runners are read as asked, and each that left nothing let go of\n\nThe draining runners of a pool no workspace runs on were asked and their\nlinks kept for the window's life though they left nothing, and a moved-off\npool's browsers were read again after the ask, one pool after another, a\nsecond wait for a runner not reached. Each such runner, the pool's or a\ndraining one, now has what it left read as it is asked, in parallel, and is\nlet go of then where it left nothing. ADR 0068's D-8507-1 records that one\nthat left a browser keeps its link while the window runs, even where the\nput back ends it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8QX4XX28PM20ANSY6R98E3Y\nPurlis-Persona: steward\n\n* Review of #8506: the routing's own-method list names stayed_on\n\nstayed_on is asked by the routing of each host it left on a draining runner,\nnever of the routing itself, so the guard that every SessionHost method is\nsaid by the routing or named as a host's own names it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8QX4XX28PM20ANSY6R98E3Y\nPurlis-Persona: steward\n\n* Review of #8507: the routing's own-method list names let_go_of_its_link\n\nlet_go_of_its_link is asked by the routing of a host it made to ask a pool\nno workspace runs on now, never of the routing itself.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8QX4XX28PM20ANSY6R98E3Y\nPurlis-Persona: steward\n\n* Review of #8507: a moved-off pool's draining runner a chat came back on keeps its link\n\nA kept chat whose record names a pool no workspace runs on now, found on its\ndraining runner, is held on the host routing asks that runner through. The\nrestart's ask then read that host's browsers and, finding none, let go of\nits link, the one the chat runs over: it was ended and dialled again. A host\na chat came back on is now only held there, its link kept, and its browsers\nread with the rest of the hosts left on a draining runner.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8QX4XX28PM20ANSY6R98E3Y\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T09:58:38Z",
          "tree_id": "3b9c1b73c2f4833432997632d4fcc44d43816e36",
          "url": "https://github.com/purlis/purlis/commit/18809740f60d6c3bf78eaa3393c9958b008a5ea3"
        },
        "date": 1796124053150,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 42, 41, 41, 43, 39, 39, 39, 41 ms; worst 46 ms; commit 18809740f60d6c3bf78eaa3393c9958b008a5ea3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 48, 55, 46, 45, 37, 43, 44, 44, 43 ms; worst 55 ms; commit 18809740f60d6c3bf78eaa3393c9958b008a5ea3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 51, 48, 53, 68, 51, 67, 50, 52, 50 ms; worst 68 ms; commit 18809740f60d6c3bf78eaa3393c9958b008a5ea3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 48, 47, 48, 50, 57, 50, 54, 52, 46 ms; worst 57 ms; commit 18809740f60d6c3bf78eaa3393c9958b008a5ea3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 42, 41, 42, 38, 37, 41, 42, 40, 43 ms; worst 48 ms; commit 18809740f60d6c3bf78eaa3393c9958b008a5ea3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 41, 41, 39, 36, 38, 41, 40, 38, 38 ms; worst 41 ms; commit 18809740f60d6c3bf78eaa3393c9958b008a5ea3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 38, 40, 44, 41, 44, 45, 43, 40, 45 ms; worst 45 ms; commit 18809740f60d6c3bf78eaa3393c9958b008a5ea3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 45, 43, 41, 43, 41, 45, 42, 45, 42 ms; worst 45 ms; commit 18809740f60d6c3bf78eaa3393c9958b008a5ea3, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "d473c2c4e2978cd676959a4763be4c3aab319662",
          "message": "Runners: one window's notes never push out another's in the desktop host's cap (#8492) (#8528)\n\n* Runners: one window's notes never push out another's in the desktop host's cap (#8492)\n\nPast MOST_NOTES_KEPT the host lets go of the oldest note of the window\nholding the most, the noting window's own when it holds as many as any,\nso a window past its share takes room only from itself. ADR 0068\namended (D-8492-1, D-8492-2).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8REQB9ZZB1X6CMXCEGMTB9V\nPurlis-Persona: steward\n\n* Runners: ADR 0068 amendment and changelog fragment for #8492\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8REQB9ZZB1X6CMXCEGMTB9V\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T10:25:27Z",
          "tree_id": "bfbbcb6ec2fd216b44a37f790e8d6f0eb0474c7b",
          "url": "https://github.com/purlis/purlis/commit/d473c2c4e2978cd676959a4763be4c3aab319662"
        },
        "date": 1796125796442,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 42, 39, 41, 40, 41, 43, 39, 46 ms; worst 46 ms; commit d473c2c4e2978cd676959a4763be4c3aab319662, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 45, 45, 42, 44, 43, 43, 44, 44, 44 ms; worst 55 ms; commit d473c2c4e2978cd676959a4763be4c3aab319662, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 50, 46, 52, 65, 53, 45, 50, 51, 51 ms; worst 65 ms; commit d473c2c4e2978cd676959a4763be4c3aab319662, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 48, 49, 48, 51, 58, 48, 51, 50, 48 ms; worst 58 ms; commit d473c2c4e2978cd676959a4763be4c3aab319662, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 39, 38, 42, 41, 43, 39, 39, 41, 41 ms; worst 47 ms; commit d473c2c4e2978cd676959a4763be4c3aab319662, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 38, 39, 36, 39, 37, 40, 39, 35, 52 ms; worst 52 ms; commit d473c2c4e2978cd676959a4763be4c3aab319662, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 38, 40, 43, 42, 44, 46, 44, 42, 44 ms; worst 46 ms; commit d473c2c4e2978cd676959a4763be4c3aab319662, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 41, 38, 43, 40, 42, 40, 44, 40, 43 ms; worst 44 ms; commit d473c2c4e2978cd676959a4763be4c3aab319662, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "dbc432d93c169ba1108270f059d59fe6ab3ffa50",
          "message": "Story flake: ArtifactRegenerate's Asks Again pictured at rest on WebKit (#7923) (#8530)\n\n* DEBUG #7923: count how often AsksAgain ends with Regenerate hovered (measurement only)\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8H642MGQK4RYMFGCXFXDP4N\nPurlis-Persona: steward\n\n* Story AsksAgain: Regenerate's picture is taken at rest, its hover ended (#7923)\n\nDEBUG loop kept for one measurement run.\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8H642MGQK4RYMFGCXFXDP4N\nPurlis-Persona: steward\n\n* Story AsksAgain: wait for the focus with untilFocused (#7923)\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8H642MGQK4RYMFGCXFXDP4N\nPurlis-Persona: steward\n\n* Story AsksAgain: drop the [DEBUG-7923] measurement loop\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8H642MGQK4RYMFGCXFXDP4N\nPurlis-Persona: steward",
          "timestamp": "2026-12-01T12:26:55Z",
          "tree_id": "0ec5cf6bb79d5e8cad9618e928670c10c4c2d4a3",
          "url": "https://github.com/purlis/purlis/commit/dbc432d93c169ba1108270f059d59fe6ab3ffa50"
        },
        "date": 1796131183465,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 39, 43, 43, 38, 41, 42, 41, 39, 42 ms; worst 45 ms; commit dbc432d93c169ba1108270f059d59fe6ab3ffa50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 45, 42, 42, 44, 42, 44, 43, 42, 43 ms; worst 54 ms; commit dbc432d93c169ba1108270f059d59fe6ab3ffa50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 49, 49, 51, 50, 51, 46, 52, 46, 52 ms; worst 52 ms; commit dbc432d93c169ba1108270f059d59fe6ab3ffa50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 48, 50, 49, 49, 50, 48, 48, 50, 49 ms; worst 50 ms; commit dbc432d93c169ba1108270f059d59fe6ab3ffa50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 40, 40, 40, 41, 43, 41, 43, 49 ms; worst 49 ms; commit dbc432d93c169ba1108270f059d59fe6ab3ffa50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 40, 38, 40, 39, 38, 35, 38, 39 ms; worst 40 ms; commit dbc432d93c169ba1108270f059d59fe6ab3ffa50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 40, 39, 43, 40, 44, 48, 43, 40, 43 ms; worst 48 ms; commit dbc432d93c169ba1108270f059d59fe6ab3ffa50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 33, 43, 41, 44, 40, 43, 44, 45, 41 ms; worst 45 ms; commit dbc432d93c169ba1108270f059d59fe6ab3ffa50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "a7973c075f5a0dacd357f162069b69c1fdc21e5b",
          "message": "Repos view V2.4: repos_model answers at once from kept readings, starting no process (#8133) (#8540)\n\n* repos_model: V2.4's tests, red against a stub (#8133)\n\nThe tests of R-625, R-308, R-291, R-556 and R-539, and D28.11's NotYet,\nover an app module whose repos_model answers an empty model. Each is red\nfor its own reason: no workspace heard, the head not carrying the view's\nmount, the epoch for a merge watch that never ran. R-307 was seen red by\nleaving repos_model's class out of the table.\n\nSo the tests compile, the core gains what they speak: the sweep tells what\nit hears (Heard::Listed after git's listing, Heard::Read with each\nworkspace's answers) through run_heard, the sweeper keeps it in Seen,\nsweep::view_is_mounted and ReposModel.view_is_mounted (the model snapshot\nmoves by that field only), and MergeWatchState::NotYet (D28.11). A test\ncan hold a run after its listing, as a git that never answers would.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P7SGMMR0EQH95MZWD301TJ\nPurlis-Persona: steward\n\n* repos_model: the stub module and its tests (#8133)\n\nThe two new files of the commit before: app/src-tauri/src/reposmodel.rs,\nwhose repos_model answers an empty model, and its tests.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P7SGMMR0EQH95MZWD301TJ\nPurlis-Persona: steward\n\n* repos_model answers at once from what the sweeper heard (#8133)\n\nThe app assembles the model from the sweeper's Seen alone: each workspace\nit reads, each repo its listing names, a row per listed folder keyed by\nrow_id and put in its state by state(). A folder whose first reading has\nnot ended is NotRead and counts nowhere; a workspace not listed yet reads\nReading { done: 0, of: 0 } with no rows. Nothing asks git or reads a file,\nso a run git holds up does not hold the answer, and repos_model starts no\nprocess, cold or warm (R-539, R-480's phase-1 row). The head carries\nsweep::view_is_mounted() (R-625); merge_watch is NotYet (D28.11);\ngeneration stays 0 until V2.5 steps it.\n\nrepos_model_answers_within_l17_on_the_168_folder_fixture, ignored and run\nby hand, records R-279's evidence: p50 0.44 ms, p99 0.51 ms over 1,000\nasks through the door.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P7SGMMR0EQH95MZWD301TJ\nPurlis-Persona: steward\n\n* repos_model: in the release build, bindings, and R-556 as design 3.2 bounds it (#8133)\n\n- planes::Held::sweeper_seen is no longer test-only: repos_model reads it.\n- The app's test wrapping of the sweeper's steps is one Option<Wraps>, None\n  outside tests.\n- bindings.ts and uiRpc.ts regenerated: reposModel, view_is_mounted and\n  MergeWatchState's not_yet.\n- a_project_open_starts_no_process_on_the_opening_thread counts the\n  processes the Repos view's modules start on the opening thread, every one\n  of them a git run in the project's folders, as design 3.2 says ('from these\n  modules'). Its control: the same reading sees the sweeper's processes in\n  its own scope. Seen red by a mutation that lists worktrees in repos_model.\n  Auto-save's HEAD read on the opening thread, which the first red run found,\n  is #8444, against ADR 0086's row A1, and is not changed here.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P7SGMMR0EQH95MZWD301TJ\nPurlis-Persona: steward\n\n* sweeper: an answer stays only while the listing says the same of its folder (#8133)\n\nReview fix. A folder cut again under the same name on another branch, or\ngone since, kept the answer read of the folder before it, so repos_model\ncould show a new branch with unpushed work as Finished and its workspace as\nRead until the next reading. Now a listing keeps an answer only where it\nsays the same of the folder (branch, path, gone) as the listing it was read\nunder. a_folder_listed_again_unlike_before_is_not_read_until_it_is_read_again,\nseen red first.\n\nR-625's test holds the guard while it reads the unset value, so another\ntest's setting cannot be read there.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P7SGMMR0EQH95MZWD301TJ\nPurlis-Persona: steward\n\n* sweeper: read the clock before taking Seen's lock; say how a test reads view_is_mounted (#8433 review)\n\nReview nits on #8451: the wall time a heard line is stamped with is read\nbefore the lock, not under it; view_mounted_for_a_test says a reading test\nholds a guard too, and why the read takes no lock (its holder reads it, on\nits thread or the door's, and would wait for itself).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P7SGMMR0EQH95MZWD301TJ\nPurlis-Persona: steward\n\n* repos_model is served on a link (#8133)\n\nCI's every_command_is_served_on_a_link_by_name_or_is_the_windows_alone\nnamed repos_model on neither list. It reads, and the linked window draws\nthe Repos view as the window does, so it goes on SERVED_ON_A_LINK (the\nrepos chat's ruling on #8451).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P7SGMMR0EQH95MZWD301TJ\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T12:38:25Z",
          "tree_id": "2b8676b0f028aede64fc119c0d1f16ed0f011c76",
          "url": "https://github.com/purlis/purlis/commit/a7973c075f5a0dacd357f162069b69c1fdc21e5b"
        },
        "date": 1796132627596,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 41, 41, 42, 40, 42, 36, 42, 40 ms; worst 47 ms; commit a7973c075f5a0dacd357f162069b69c1fdc21e5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 46, 43, 46, 44, 45, 43, 44, 43, 43 ms; worst 58 ms; commit a7973c075f5a0dacd357f162069b69c1fdc21e5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 52,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 50, 52, 50, 52, 59, 52, 54, 52, 51 ms; worst 59 ms; commit a7973c075f5a0dacd357f162069b69c1fdc21e5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 51, 49, 45, 50, 62, 49, 44, 51, 52 ms; worst 62 ms; commit a7973c075f5a0dacd357f162069b69c1fdc21e5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 40, 39, 40, 39, 40, 41, 44, 40 ms; worst 46 ms; commit a7973c075f5a0dacd357f162069b69c1fdc21e5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 40, 42, 38, 41, 40, 39, 39, 38, 40 ms; worst 42 ms; commit a7973c075f5a0dacd357f162069b69c1fdc21e5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 40, 43, 44, 41, 44, 43, 43, 41, 44 ms; worst 45 ms; commit a7973c075f5a0dacd357f162069b69c1fdc21e5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 60, 33, 40, 43, 40, 43, 41, 43, 43, 44 ms; worst 60 ms; commit a7973c075f5a0dacd357f162069b69c1fdc21e5b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "e48c23058e633bd20f209ec0fd6c733a46fdc883",
          "message": "A branch folder's .git is held from the Edit tool by one glob, so chats stay under auto mode's limit (#8541)\n\n* A branch folder's .git is held from the Edit tool by one glob per .worktrees folder (#8532)\n\nEach branch folder's .git had a pair of Edit deny rules per spelling. A plane with 339 folders\nwrote 1,356 of them (206 KB), which took a chat's settings past the size Claude Code's auto mode\ncan send to its safety check, so every command asked the person. The sandbox still pins each\nfolder's .git by its own plain path; only the Edit tool's rules are folded into\n<…>/.worktrees/*/*/.git, a superset. A clone's own .git keeps its exact rules.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n* Review follow-ups for #8532: names_for keeps its doc comment, and the clone test checks the pin that is no branch folder's\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n* The git-folder pin test reads a branch folder's .git as held by its .worktrees glob (#8532)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T13:36:32Z",
          "tree_id": "7426aed378389f3774b33cf665d55d6b2589702a",
          "url": "https://github.com/purlis/purlis/commit/e48c23058e633bd20f209ec0fd6c733a46fdc883"
        },
        "date": 1796135832531,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 42, 42, 41, 40, 38, 41, 42, 45 ms; worst 46 ms; commit e48c23058e633bd20f209ec0fd6c733a46fdc883, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 46, 43, 46, 45, 42, 44, 43, 42, 46 ms; worst 54 ms; commit e48c23058e633bd20f209ec0fd6c733a46fdc883, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 45, 51, 50, 51, 48, 47, 52, 48, 51 ms; worst 52 ms; commit e48c23058e633bd20f209ec0fd6c733a46fdc883, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 48, 47, 49, 49, 50, 52, 49, 50, 49 ms; worst 52 ms; commit e48c23058e633bd20f209ec0fd6c733a46fdc883, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 39, 40, 40, 43, 44, 38, 44, 37 ms; worst 46 ms; commit e48c23058e633bd20f209ec0fd6c733a46fdc883, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 41, 41, 39, 40, 39, 38, 40, 40, 38 ms; worst 41 ms; commit e48c23058e633bd20f209ec0fd6c733a46fdc883, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 44, 43, 43, 42, 42, 42, 45, 42, 44 ms; worst 46 ms; commit e48c23058e633bd20f209ec0fd6c733a46fdc883, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 38, 40, 43, 39, 43, 40, 44, 39, 42 ms; worst 59 ms; commit e48c23058e633bd20f209ec0fd6c733a46fdc883, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "54d0fe1ef1e5922023c66046cb4313b60c43d4f4",
          "message": "A runner image's download is held to its time, and Pool setup says while it runs (#8489) (#8534)\n\n* A runner image's download is held to its time, and Pool setup says while it runs (#8489)\n\nDocker::declared pulled a runner image with no time bound, so a registry\nthat stalled held Add pool, Make it again, a follow and applied changes\nfor ever. It and doctor's pull are now one pull, held to PULL_WITHIN\n(15 min) and timed as the contract step image_pull. Pool setup's Create\nnames a Start, reads that step and says \"Downloading the runner image…\"\nwith the seconds since Create. No bytes: docker pull gives none off a\nTTY, and the engine API is the operator's call (#8489).\n\nPart of #8489.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8REQQH18DM0CPAPSQKN94VS\nPurlis-Persona: steward\n\n* dockerpool: say plainly that a pull is held to its own time\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8REQQH18DM0CPAPSQKN94VS\nPurlis-Persona: steward\n\n* Review of #8534: an hour for the download, words that carry on, a story, a shared step read\n\n- PULL_WITHIN is 60 minutes and a candidate limit: purlis's own image is\n  about 530 MB, past 15 minutes at 0.5 MiB/s. It is there to end a hang.\n- The download's words say it may be slow or stuck, and that Create again\n  carries on from the parts already downloaded.\n- Doctor's download that runs out of time is Finding::ImageLate, said in\n  its own words, not as a registry out of reach.\n- useStepUnderWay holds Start chat's step read, and Pool setup's line\n  uses it, naming the pool.\n- PoolSetupTab › DownloadingTheRunnerImage, on a pinned clock.\n- A test no longer resolves a make after its mocks are gone.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8REQQH18DM0CPAPSQKN94VS\nPurlis-Persona: steward\n\n* PoolSetupTab › DownloadingTheRunnerImage: baselines from #8534's stories run\n\nDrawn by run 46646413538 and reviewed by eye: the busy line names the\ndownload and the pool, 0 s on the pinned clock, Create disabled.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8REQQH18DM0CPAPSQKN94VS\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T14:27:42Z",
          "tree_id": "a8b7ce49df070bd56aece7ed87793fbb2d427745",
          "url": "https://github.com/purlis/purlis/commit/54d0fe1ef1e5922023c66046cb4313b60c43d4f4"
        },
        "date": 1796138571014,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 40, 38, 41, 43, 42, 42, 44, 44 ms; worst 46 ms; commit 54d0fe1ef1e5922023c66046cb4313b60c43d4f4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 45, 44, 45, 43, 43, 42, 41, 43, 45 ms; worst 54 ms; commit 54d0fe1ef1e5922023c66046cb4313b60c43d4f4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 47, 50, 51, 50, 51, 51, 51, 51, 52 ms; worst 54 ms; commit 54d0fe1ef1e5922023c66046cb4313b60c43d4f4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 49, 50, 48, 45, 50, 48, 52, 48, 50 ms; worst 52 ms; commit 54d0fe1ef1e5922023c66046cb4313b60c43d4f4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 41, 38, 40, 40, 42, 40, 38, 41, 39 ms; worst 44 ms; commit 54d0fe1ef1e5922023c66046cb4313b60c43d4f4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 40, 39, 40, 39, 39, 40, 39, 39 ms; worst 40 ms; commit 54d0fe1ef1e5922023c66046cb4313b60c43d4f4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 41, 42, 41, 45, 42, 44, 42, 45 ms; worst 46 ms; commit 54d0fe1ef1e5922023c66046cb4313b60c43d4f4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 35, 39, 43, 37, 43, 39, 43, 40, 42 ms; worst 58 ms; commit 54d0fe1ef1e5922023c66046cb4313b60c43d4f4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "a072a67fa151ff3dd78b11a73f1f35efb445137f",
          "message": "Repos view F1.1: finished::read reads a folder's own state, holder and lock once; a held finished folder is Finished(Held) (#8143) (#8544)\n\n* F1.1 red: one reading of a folder, own state, held, locked and rule 2's sub-statuses (#8143)\n\nTests named by the ticket, red against compile-only stubs: finished::read/Ask/Read\n(read still = own), NotFinished::OwnState, Piece.locked, Live.title, finished::held\n(answers None), reposmodel Facts' young/other_disk/failures, Removal::goes_now (true).\n\nMoves phase 1's held contract on purpose (D28.6, D28.14): a finished folder an open chat\nholds is the sweep's Removal::Held { by: <chat title> }; Kept::Held now keeps a folder.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYE5EWVJY43EQEFJ7VGWV\nPurlis-Persona: steward\n\n* F1.1 red: the new test files and the held stub (#8143)\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYE5EWVJY43EQEFJ7VGWV\nPurlis-Persona: steward\n\n* F1.1: finished::read reads a folder's own state, holder and lock once (#8143)\n\n- finished::read(.., Ask) -> Read { commits, others }; own is read(.., WhenNothingElseKeeps)\n  folded, its order of reasons unchanged. Under Ask::Always a dirty folder whose request\n  merged reads InMergedRequest with Uncommitted beside it (R-024).\n- read keeps a folder for git state of its own, NotFinished::OwnState, from the own_state\n  at_risk already reads (no new git process); tidy, Remove and prune all keep it (R-025).\n- finished::held: the one reading over OpenChats (unknown, unnamed, a stand, a live claim);\n  tidy's OpenChats::holds and the sweep both read it. piececlaim::claim_hold names the holding\n  chat; Live gains title, filled by the app, said cleaned and cut at 80 characters (D28.14) (R-026).\n- worktree::Piece.locked from the porcelain listing; the sweep keeps a locked folder with\n  Kept::Locked (R-028).\n- The sweep (not prune) lists a finished folder an open chat holds as Removal::Held { by: its\n  title }, never a candidate; a hold no chat is named for stays Kept::Held (D28.6, D28.14).\n- reposmodel::state: rule 1a, and rule 2's sub-status from its facts (young, other_disk,\n  failures, the sweep's Held); Removal::goes_now() is false for Held, restored\n  NotWorkedIn/Young and SetAside (R-035, R-036).\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYE5EWVJY43EQEFJ7VGWV\nPurlis-Persona: steward\n\n* F1.1: changelog fragment (#8143)\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYE5EWVJY43EQEFJ7VGWV\nPurlis-Persona: steward\n\n* F1.1 review fixes: a stand names no chat, the title cut keeps to 80, goes_now's doc (#8143)\n\n- held: a chat holding by its claim is named by its own title; a chat that only stands in the\n  folder is \"a chat\", since a stand carries no identity.\n- The cut title keeps one of its 80 characters for the ellipsis.\n- goes_now's doc says what it answers (restored Young too, set-aside), and the fragment names\n  only the own state purlis reads.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYE5EWVJY43EQEFJ7VGWV\nPurlis-Persona: steward\n\n* F1.1: the CLI's test Live names no title (#8143)\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYE5EWVJY43EQEFJ7VGWV\nPurlis-Persona: steward\n\n* F1.1: a chat standing in the folder it claims is still said to stand in it (#8143)\n\nprune keeps its words for the usual case, a stand together with a live claim (\"an open chat\nstands in it\"); the listing names the chat by its claim's title. A stand alone is \"a chat\".\nrun_through's prune branch for held folders was dead (judge keeps them under prune) and goes.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYE5EWVJY43EQEFJ7VGWV\nPurlis-Persona: steward\n\n* F1.1: the app's Facts take phase 3's facts as their defaults (#8143)\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYE5EWVJY43EQEFJ7VGWV\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T14:46:06Z",
          "tree_id": "0ac90bc96e18f9a08cf5feec61e4541c6fec3769",
          "url": "https://github.com/purlis/purlis/commit/a072a67fa151ff3dd78b11a73f1f35efb445137f"
        },
        "date": 1796140991187,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 44, 44, 42, 54, 39, 40, 43, 36, 43 ms; worst 54 ms; commit a072a67fa151ff3dd78b11a73f1f35efb445137f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 46, 43, 44, 44, 44, 43, 43, 41, 48 ms; worst 54 ms; commit a072a67fa151ff3dd78b11a73f1f35efb445137f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 51, 51, 47, 52, 66, 51, 46, 52, 50 ms; worst 66 ms; commit a072a67fa151ff3dd78b11a73f1f35efb445137f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 45, 50, 46, 48, 52, 56, 51, 51, 49 ms; worst 56 ms; commit a072a67fa151ff3dd78b11a73f1f35efb445137f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 41, 42, 39, 41, 44, 42, 44, 43 ms; worst 47 ms; commit a072a67fa151ff3dd78b11a73f1f35efb445137f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 41, 41, 38, 41, 40, 37, 37, 37, 43 ms; worst 43 ms; commit a072a67fa151ff3dd78b11a73f1f35efb445137f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 39, 43, 41, 43, 42, 43, 42, 41 ms; worst 43 ms; commit a072a67fa151ff3dd78b11a73f1f35efb445137f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 32, 37, 43, 40, 41, 39, 44, 40, 43 ms; worst 44 ms; commit a072a67fa151ff3dd78b11a73f1f35efb445137f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "ae1b42e468ff8a6341d1057ceee2ecdf6dd886aa",
          "message": "Main fix: snow 0.10.3 for RUSTSEC-2026-0626 (#8563)\n\nsnow 0.10.0's HandshakeState rollback after an error did not restore the\nCipherState (RUSTSEC-2026-0626, GHSA-hxgq-9wwm-g797); patched in >= 0.10.2.\npurlis-session-protocol's host-link handshake is the only user. cargo deny\ncheck advisories bans licenses sources is clean with the new lock.\n\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S9T5X8ZBQXRT6F6JMWV9GF\nPurlis-Persona: steward\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T18:18:57Z",
          "tree_id": "c588ec19ebe1db5613c32fc5e8680b8cdb99fc7f",
          "url": "https://github.com/purlis/purlis/commit/ae1b42e468ff8a6341d1057ceee2ecdf6dd886aa"
        },
        "date": 1796153123847,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 39, 43, 39, 40, 42, 41, 41, 38, 42 ms; worst 47 ms; commit ae1b42e468ff8a6341d1057ceee2ecdf6dd886aa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 45, 43, 43, 43, 44, 45, 43, 44, 41 ms; worst 54 ms; commit ae1b42e468ff8a6341d1057ceee2ecdf6dd886aa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 49, 48, 52, 51, 52, 47, 52, 47, 51 ms; worst 52 ms; commit ae1b42e468ff8a6341d1057ceee2ecdf6dd886aa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 50, 51, 49, 50, 51, 51, 49, 51, 49 ms; worst 51 ms; commit ae1b42e468ff8a6341d1057ceee2ecdf6dd886aa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 42, 40, 41, 39, 45, 44, 41, 39, 38 ms; worst 45 ms; commit ae1b42e468ff8a6341d1057ceee2ecdf6dd886aa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 42, 40, 38, 39, 39, 39, 39, 39, 41 ms; worst 42 ms; commit ae1b42e468ff8a6341d1057ceee2ecdf6dd886aa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 42, 42, 43, 42, 45, 43, 44, 42, 43 ms; worst 45 ms; commit ae1b42e468ff8a6341d1057ceee2ecdf6dd886aa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 60, 35, 41, 41, 40, 43, 40, 44, 40, 43 ms; worst 60 ms; commit ae1b42e468ff8a6341d1057ceee2ecdf6dd886aa, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "016b6e0883540ea75833aefc11d1992ed3130773",
          "message": "Prose fed to purlis report or dispatch is not read as commands by the vault guard (#8560)\n\n* Prose to purlis report/dispatch is data to the vault guard; xcrun's cache in a Claude Code chat's own temp (#8382, #8383)\n\n#8382: a quoted heredoc body fed to purlis report or dispatch is stdin prose\npurlis keeps or sends and never runs, so heredoc_strip_plan now drops it the way\nit drops a reader's, commit message or gh body: quoted, no executor in its\npipeline. Generated oracle rows 627, 1382 and 2093 move in hl and srh only\n(fixtures/corpora/README.md says why); no verdict moved.\n\n#8383: xcrun reads no TMPDIR and caches in the per-user /var/folders/../T, which\nno chat may write. A Claude Code chat under Claude Code's own sandbox now gets\nxcrun_db in the TMPDIR that sandbox lets it write (claude_wrap::temp_env), as a\nwrapped chat already did through seatbelt::TEMP_ENV.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P66FNJBMTYJYAPBHW4AEMS\nPurlis-Persona: steward\n\n* Changelog fragment for #8382 and #8383\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8P66FNJBMTYJYAPBHW4AEMS\nPurlis-Persona: steward\n\n* Drop #8383's xcrun_db on the claude process: a sandbox escape (security review of #8454)\n\nclaude_wrap::temp_env put xcrun_db in a folder the chat may write, on the claude\nprocess itself. xcrun trusts that cache as a name to path table, and every\nunsandboxed child of claude (hooks, MCP servers, plugin scripts, Claude Code's own\ngit calls) inherits the variable, so a chat could choose which binary /usr/bin/git\nruns outside its sandbox. The /tmp/claude-<uid> fallback was shared across chats too.\n\nThis removes temp_env, sandbox_tmp, harness/claude.rs's use of them, their tests and\nthe #8383 changelog entry. #8382 stays as reviewed. A new test holds that the claude\nprocess is started with no xcrun_db.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PVMXY879SSDFTDKYEPPCG1\nPurlis-Persona: steward\n\n* Re-record gseg for generated rows 627, 1382 and 2093 (#8382, PR #8476 round 2)\n\nThe leak guard's replay failed on three rows whose quoted heredoc body is now\npurlis's prose and dropped: gseg, the segments of the stripped text, moved with\nhl and srh. Row 2093 (<<'A' <<B) drops only the quoted body A; the unquoted\nbody B still expands and stays segments. A test pins that per-heredoc reading\nin either order.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8Q0NEHN2Q321E8D8XKW4E8D\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T18:42:30Z",
          "tree_id": "f2c5ad554174263d856b004cca2c20ff37fb915a",
          "url": "https://github.com/purlis/purlis/commit/016b6e0883540ea75833aefc11d1992ed3130773"
        },
        "date": 1796154908640,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 43, 55, 40, 40, 42, 40, 41, 40, 43 ms; worst 55 ms; commit 016b6e0883540ea75833aefc11d1992ed3130773, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 44, 42, 43, 44, 43, 45, 44, 43, 44 ms; worst 54 ms; commit 016b6e0883540ea75833aefc11d1992ed3130773, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 51, 52, 49, 50, 52, 52, 49, 52, 50 ms; worst 52 ms; commit 016b6e0883540ea75833aefc11d1992ed3130773, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 55, 50, 46, 50, 50, 47, 48, 50, 44 ms; worst 55 ms; commit 016b6e0883540ea75833aefc11d1992ed3130773, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 43, 38, 39, 39, 43, 43, 40, 40, 46 ms; worst 46 ms; commit 016b6e0883540ea75833aefc11d1992ed3130773, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 41, 39, 38, 39, 39, 38, 39, 38 ms; worst 41 ms; commit 016b6e0883540ea75833aefc11d1992ed3130773, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 40, 40, 43, 42, 44, 42, 44, 43, 43 ms; worst 44 ms; commit 016b6e0883540ea75833aefc11d1992ed3130773, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 35, 33, 37, 44, 43, 44, 40, 43, 40, 43 ms; worst 44 ms; commit 016b6e0883540ea75833aefc11d1992ed3130773, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "d66e3e43fdc50d219b9a8c1e66a80ecc39c664dd",
          "message": "Runners: a moved-off pool whose browsers the put back ended is let go of (#8533) (#8546)\n\n* Runners: a moved-off pool whose browsers the put back ended is let go of (#8533)\n\nThe put back now answers which left browsers it took back (SessionHost::browsers_put_back).\nThe routing holds each host it asked a pool no workspace runs on now that left a browser, and\nlets go of its link once none was taken back, unless the routing holds a host of that pool by\nthen, which a live chat may run over (#8524's review). ADR 0068 amended (D-8533-1, D-8533-2).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RS63K71SMBXCAGTNSYGJEM\nPurlis-Persona: steward\n\n* Changelog fragment and ADR 0068 amendment for #8533\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RS63K71SMBXCAGTNSYGJEM\nPurlis-Persona: steward\n\n* Review of #8533: no start slips between the check and the let-go, nothing let go of without a driver\n\nbrowsers_put_back reads whether the routing holds a host of the pool, and lets go, under the\npool's replacing lock a start holds while it makes that host. A put back with no browser driver\nends nothing, so its browsers count as kept. An empty put back is told too. The asked clause of\nholds_a_host_of, always empty by then, is gone, and ADR 0068's amendment says so.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RS63K71SMBXCAGTNSYGJEM\nPurlis-Persona: steward\n\n* Review of #8533: the pool's own host the put back made is let go of too; the guard is per link\n\nThe put back makes a moved-off pool's own host to settle a chat kept there or take one back, and\nthat host held its link until the window quit. browsers_put_back now lets it go, and forgets it,\nonce no chat runs over it. The guard asks whether a chat is held on a host reaching that runner\nunder that name, so a chat on a draining runner keeps its link and the pool's runner now goes.\nA start records its chat as the pool's under the pool's lock, and the let-go waits on a fetch.\nADR 0068's amendment and the changes fragment say only what is true; a fetch's own pin is #8549.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RS63K71SMBXCAGTNSYGJEM\nPurlis-Persona: steward\n\n* Review of #8533: only what the put back made is let go of, on a thread of its own\n\nThe pass let go of every pools host of a moved-off pool, a chat's fresh runner and a move's host\namong them. Now only a host made to look for or settle a kept chat (found_on, left_on) is. The\npass ran on finish_reopen's thread and could wait there on a fetch: it runs on a thread of its\nown. A move counts itself under the pool's lock, and no link a move calls over is let go of.\nADR 0068's amendment says which locks hold for what.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RS63K71SMBXCAGTNSYGJEM\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T18:57:28Z",
          "tree_id": "b6b8eb78e954100fa7db7cfb542d15ac499cc7ec",
          "url": "https://github.com/purlis/purlis/commit/d66e3e43fdc50d219b9a8c1e66a80ecc39c664dd"
        },
        "date": 1796156466316,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 44, 43, 40, 43, 39, 44, 39, 42, 41 ms; worst 47 ms; commit d66e3e43fdc50d219b9a8c1e66a80ecc39c664dd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 46, 45, 45, 44, 42, 43, 43, 43, 41 ms; worst 53 ms; commit d66e3e43fdc50d219b9a8c1e66a80ecc39c664dd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 49, 51, 46, 50, 50, 51, 47, 52, 48 ms; worst 52 ms; commit d66e3e43fdc50d219b9a8c1e66a80ecc39c664dd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 50, 52, 49, 49, 51, 50, 51, 49, 52 ms; worst 52 ms; commit d66e3e43fdc50d219b9a8c1e66a80ecc39c664dd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 42, 42, 39, 54, 43, 39, 40, 43, 40 ms; worst 54 ms; commit d66e3e43fdc50d219b9a8c1e66a80ecc39c664dd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 41, 39, 38, 39, 39, 39, 39, 37, 43 ms; worst 43 ms; commit d66e3e43fdc50d219b9a8c1e66a80ecc39c664dd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 41, 43, 42, 43, 43, 44, 43, 45 ms; worst 46 ms; commit d66e3e43fdc50d219b9a8c1e66a80ecc39c664dd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 33, 39, 42, 40, 43, 41, 44, 40, 43 ms; worst 57 ms; commit d66e3e43fdc50d219b9a8c1e66a80ecc39c664dd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "e1df900ee526ac5eb3562fa7357bfbfeceafdc72",
          "message": "Cost tests: the 20- and 40-pane shapes come from a stored layout (#8403) (#8572)\n\nThe project-switch cost test built its panes by about sixty Start chat\npicker splits, and under ten parallel copies that setup alone ran past\nthe 600 s timeout. The testkit's core now opens each split chat and puts\nit in the first chat's tab of the stored layout (reopened_layout), split\nright of the first pane as the presses left it, so the setup costs the\nsame at any load. Nothing measured moved.\n\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8PZKFX2PAMX8Y7BP5NF2P01\nPurlis-Persona: steward\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T19:35:06Z",
          "tree_id": "864f28e0364027f34eb8f5a61b93d37f8554393a",
          "url": "https://github.com/purlis/purlis/commit/e1df900ee526ac5eb3562fa7357bfbfeceafdc72"
        },
        "date": 1796160360304,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 39, 42, 39, 43, 44, 39, 40, 42, 43 ms; worst 46 ms; commit e1df900ee526ac5eb3562fa7357bfbfeceafdc72, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 46, 43, 43, 43, 44, 43, 43, 42, 44 ms; worst 54 ms; commit e1df900ee526ac5eb3562fa7357bfbfeceafdc72, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 50, 45, 52, 48, 51, 45, 52, 67, 51 ms; worst 67 ms; commit e1df900ee526ac5eb3562fa7357bfbfeceafdc72, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 50, 51, 48, 50, 49, 48, 50, 49, 54 ms; worst 54 ms; commit e1df900ee526ac5eb3562fa7357bfbfeceafdc72, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 39, 39, 40, 40, 42, 38, 39, 40, 45 ms; worst 45 ms; commit e1df900ee526ac5eb3562fa7357bfbfeceafdc72, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 39, 41, 36, 39, 37, 39, 40, 39, 39 ms; worst 41 ms; commit e1df900ee526ac5eb3562fa7357bfbfeceafdc72, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 39, 43, 42, 42, 44, 42, 45, 43, 43 ms; worst 46 ms; commit e1df900ee526ac5eb3562fa7357bfbfeceafdc72, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 48, 41, 40, 40, 43, 40, 43, 40, 42 ms; worst 57 ms; commit e1df900ee526ac5eb3562fa7357bfbfeceafdc72, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aaron Yordanyan",
            "username": "diazoxide",
            "email": "aaron.yor@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "c80b0716cc0a77bb502892bbff788cab44fd1502",
          "message": "Two dockerpool tests no longer race a real clock against a stand-in's start (#8553) (#8565)\n\n* Two dockerpool tests no longer race a real clock against a stand-in's start (#8553)\n\nA run's time can be told by a test (boundedrun::Within::When): a stand-in's\nread is up only once it says it is waiting, so a loaded machine that starts\nits shell slowly no longer ends it first.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S7KC9CTNKPYDB0ZN0PKADN\nPurlis-Persona: steward\n\n* A wedged docker stand-in never answers at all, and the pull stand-in clears its signal (#8553)\n\nReview follow-ups: a_wedged_docker's pull and inspect arms had no user left;\nthe pull stand-in removes waiting.$$ before it ends so a later run with its\npid cannot read a stale signal.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S7KC9CTNKPYDB0ZN0PKADN\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T19:58:41Z",
          "url": "https://github.com/purlis/purlis/commit/c80b0716cc0a77bb502892bbff788cab44fd1502"
        },
        "date": 1796162009796,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 62, 41, 44, 41, 41, 44, 40, 40, 40, 44 ms; worst 62 ms; commit c80b0716cc0a77bb502892bbff788cab44fd1502, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 48, 45, 58, 46, 44, 43, 44, 41, 43 ms; worst 59 ms; commit c80b0716cc0a77bb502892bbff788cab44fd1502, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 50, 49, 50, 51, 56, 51, 49, 53, 47 ms; worst 56 ms; commit c80b0716cc0a77bb502892bbff788cab44fd1502, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 51, 51, 47, 51, 48, 49, 51, 49, 50 ms; worst 51 ms; commit c80b0716cc0a77bb502892bbff788cab44fd1502, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 42, 44, 39, 54, 37, 38, 40, 41, 43 ms; worst 54 ms; commit c80b0716cc0a77bb502892bbff788cab44fd1502, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 41, 39, 39, 38, 39, 39, 40, 38, 38 ms; worst 41 ms; commit c80b0716cc0a77bb502892bbff788cab44fd1502, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 43, 42, 41, 44, 43, 43, 39, 43 ms; worst 46 ms; commit c80b0716cc0a77bb502892bbff788cab44fd1502, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 35, 39, 40, 40, 43, 40, 43, 39, 40 ms; worst 59 ms; commit c80b0716cc0a77bb502892bbff788cab44fd1502, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "a93d1280764c3527ff4e970f46dd155ef85604bb",
          "message": "Trusted clones survive a reboot, and a chat with no forge access says why (#8359) (#8526)\n\n* A chat with no forge route is told why and the fix, never to log in (#8359)\n\nA chat started with no forge route has the lock's empty gh config, so the\nreal gh told it to run 'gh auth login', which a chat can never do. Under\none login every chat now gets a gh guard shim that names the cause read\nat its start (not signed in, clones not trusted, clones not confirmed)\nand the person's fix, then says to start the chat again. The guard comes\noff where the route is composed, as glab's does. The same sentence rides\non the chat's line (PURLIS_FORGE_NONE) for purlis change push's refusal,\nand the app's own push and update refusal reads the cause directly.\n\nA running chat's route and environment are fixed at its start, so it\ncannot pick up restored access: Trust these clones now says that chats\nalready running get GitHub access only once they start again, ahead of\nthe clone list, which the summary's width cuts.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8NH54QW7YFKWGHE2GKB9MTZ\nPurlis-Persona: steward\n\n* A clone's key names its volume by UUID, so a reboot keeps its trust (#8359)\n\nThe key hashed st_dev, which macOS deals out again at each mount, so after a\nreboot every record kept for a clone (its trust, confirmed repos and own file)\nwas under a key nothing read. The volume is now named by its UUID\n(getattrlist ATTR_VOL_UUID on macOS, the sixth audited unsafe block, ruling of\n2026-11-30; /dev/disk/by-uuid on Linux; no volume part where none can be read).\nA record under an older key moves once, only where its path and both inodes\nare the clone's now.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NH54QW7YFKWGHE2GKB9MTZ\nPurlis-Persona: steward\n\n* The sweep test reads Rust files through six_unsafe_blocks (#8359)\n\nMain's #8395 named five_unsafe_blocks, which this branch renamed.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8NH54QW7YFKWGHE2GKB9MTZ\nPurlis-Persona: steward\n\n* Clone key round 2 (#8359): no UUID cache by st_dev, a no-UUID volume keeps its old key, one look for both keys, older grants files tidied\n\n- volume::uuid_of asks afresh each call: / and /Users share one st_dev with different UUIDs,\n  so a cache by st_dev named the wrong volume (test red against the cache).\n- A volume with no readable UUID keeps the pre-#8359 key (st_dev beside each inode).\n- clone_keys reads the folder and .git once for the key now and the older keys.\n- Once the key now has the clone's grants file, the files under its older keys go.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PV273PE79J5B8TCPW6Q5XN\nPurlis-Persona: steward\n\n* Round 3 of #8442: a no-UUID clone takes no record from another device number\n\nclone_keys answers None where the folder's volume UUID cannot be read: its\nkey holds st_dev as before #8359, so a record under another device number\nwith the same path and inodes is another volume's, and stays where it is\n(macOS tried 512 guessed device numbers before). rekey::project no longer\nmarks such a clone done for the run, so a later look, once the UUID reads,\nmoves its records.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8PY5ZEQRJGNRRYEG4P1H5R4\nPurlis-Persona: steward\n\n* Seven audited unsafe places: win_ffi is the sixth, volume::apple::call the seventh (rulings 2026-11-30, 2026-12-01, #8359)\n\nThe guard test is seven_unsafe_blocks.rs, and every reference names it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n* Build hyphenated only where it is read (macOS and tests), so Linux's clippy has no dead code (#8359)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n* Build volume's Linux reader and its tests only on Unix, so same-user builds on Windows (#8359)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n* Build plain_name only on Unix, where PrivateDirectory calls it, so same-user builds on Windows\n\nmain's Windows job runs only when this crate changes, so the dead function on Windows went unseen there.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n* List the no-route refusal's Trust these clones among the controls that link nowhere yet (#8359)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n* A chat's line carries why it has no forge route as a short code, not the sentence (#8359)\n\nThe sentence, with its spaces and ›, on a chat's line changed how a pool runner's chat ended\nwhen its pool was forgotten (hostedsessions draining test). The line now carries NoRoute::code\n(untrusted-4, not-signed-in, …) and purlis's own refusal reads it back with NoRoute::from_code;\nanything else in the variable is not shown, so a chat cannot put words in purlis's refusal.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n* A chat's line carries no forge-route reason; its gh stand-in says why (#8359)\n\nEven as a short code, the variable changed how a remote Docker pool's chat ended when its pool\nwas forgotten (the parity suite). The code and its reader stay for the refusal's own use; the\nline no longer sets it, so purlis worktree push in such a chat gives the general no-route sentence.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n* The Finder PATH scenario skips a chat's tool shims, now that a chat with no route has a gh stand-in (#8359)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T20:20:17Z",
          "tree_id": "4813730b3d019738237df7cd3838f738a5fff10e",
          "url": "https://github.com/purlis/purlis/commit/a93d1280764c3527ff4e970f46dd155ef85604bb"
        },
        "date": 1796162501147,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 42, 44, 39, 38, 44, 42, 39, 45 ms; worst 47 ms; commit a93d1280764c3527ff4e970f46dd155ef85604bb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 69, 44, 43, 46, 43, 44, 45, 43, 42, 50 ms; worst 69 ms; commit a93d1280764c3527ff4e970f46dd155ef85604bb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 47, 51, 50, 52, 52, 50, 51, 47, 52 ms; worst 55 ms; commit a93d1280764c3527ff4e970f46dd155ef85604bb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 56, 48, 48, 49, 49, 47, 50, 51, 49 ms; worst 56 ms; commit a93d1280764c3527ff4e970f46dd155ef85604bb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 40, 40, 58, 39, 38, 41, 39, 42 ms; worst 58 ms; commit a93d1280764c3527ff4e970f46dd155ef85604bb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 39, 37, 39, 39, 40, 39, 38, 40 ms; worst 40 ms; commit a93d1280764c3527ff4e970f46dd155ef85604bb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 42, 41, 42, 41, 45, 41, 43, 41, 44 ms; worst 45 ms; commit a93d1280764c3527ff4e970f46dd155ef85604bb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 38, 41, 42, 36, 43, 39, 43, 39, 43 ms; worst 57 ms; commit a93d1280764c3527ff4e970f46dd155ef85604bb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "d53c997e7353ccd40ac35e40096deab105995707",
          "message": "Runners: a chat's left-behind mark ends when its runner's home is removed (#8531) (#8561)\n\n* Runners: a launch judges a chat's left-behind mark against the runners left behind (#8531)\n\nRed step: the core drops a mark whose home runners-left.json no longer\nholds; the app still says every home is held, so the two-launch test\nfails in CI before the wiring.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S7HZZ96Z62APD7H0SPFHNN\nPurlis-Persona: steward\n\n* Runners: a launch drops the home of a left-behind mark that runners-left.json no longer holds (#8531)\n\nGreen step: restored::begin asks runners::left::holds_home of each\nmarked chat's home, so a chat whose runner's home was removed comes\nback ended with its runner.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S7HZZ96Z62APD7H0SPFHNN\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T20:51:57Z",
          "tree_id": "5e5e6c52b3d1d7f68e43e5829f3e4bd2bd008766",
          "url": "https://github.com/purlis/purlis/commit/d53c997e7353ccd40ac35e40096deab105995707"
        },
        "date": 1796163725795,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 42, 40, 39, 39, 44, 41, 43, 38 ms; worst 46 ms; commit d53c997e7353ccd40ac35e40096deab105995707, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 45, 43, 43, 44, 44, 42, 44, 43, 42 ms; worst 54 ms; commit d53c997e7353ccd40ac35e40096deab105995707, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 67, 50, 51, 49, 51, 53, 51, 51, 52 ms; worst 67 ms; commit d53c997e7353ccd40ac35e40096deab105995707, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 50, 55, 49, 47, 51, 48, 50, 47, 50 ms; worst 59 ms; commit d53c997e7353ccd40ac35e40096deab105995707, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 39, 40, 44, 41, 38, 42, 39, 39, 37 ms; worst 48 ms; commit d53c997e7353ccd40ac35e40096deab105995707, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 39, 40, 38, 38, 39, 41, 39, 40, 55 ms; worst 55 ms; commit d53c997e7353ccd40ac35e40096deab105995707, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 38, 41, 43, 40, 45, 41, 43, 40, 44 ms; worst 45 ms; commit d53c997e7353ccd40ac35e40096deab105995707, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 45, 43, 41, 44, 42, 40, 44, 44, 41 ms; worst 45 ms; commit d53c997e7353ccd40ac35e40096deab105995707, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "8eb20d429a276c6fd4fe6936b32cd99eb262c2fb",
          "message": "A2.1: each removal has its own append-only record, open marker and lock; a full disk stops it where recovery finds it (#8140) (#8552)\n\n* A2.1 tests: the intent record, its lock and marker, a full disk, no data home and an unwritable state (#8140)\n\nOne test per R-ID of A2.1 (R-101, R-102, R-103, R-106, R-107, R-108, R-515, R-134/R-550,\nR-135, R-061/R-156, B-11, B-3) and R-526's intent-record cases. A1's prune and sweep tests move\nonto the Memory fake, whose mark locks are real, and onto the typed Step.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RFHMVR3MPFZ825E4974D3C\nPurlis-Persona: steward\n\n* A2.1: each removal has its own append-only record, open marker and lock; a full disk stops it where recovery finds it (#8140)\n\n- sweep::intent::StateRecords, the real Records: <state>/removing/<mark>.jsonl under the\n  newline rule (sync_data per append, the folder synced after the first line, a write cut short\n  taken back); a whole line that does not parse makes the mark unreadable and sets its folder\n  aside; open/<ws>/<repo>/<piece> markers by R-106's rule; <mark>.lock flocks; one 1 MB reserve\n  spent on ENOSPC, and no new mark until it is back. Private, and no link followed.\n- sweep::intent::recover: rebuilds open/ and settles a mark left at marked, only under its lock.\n- Step carries what each line holds (IntentLine on disk); StepKind names a step; Marked builds the\n  Removed line alone.\n- Records gains unreadable_marks and unrecorded; NotRecorded (no app, no data home) takes\n  today's path with every branch kept and says it cannot be restored.\n- prune::records_for: the terminal's and the brokered prune record their removals; a state that\n  cannot be written refuses the prune and worktree remove with StateUnwritable (B-11).\n- Limits.reserve; PrivateDirectory::sync; plane-format tier lines for removing/ and reserve.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RFHMVR3MPFZ825E4974D3C\nPurlis-Persona: steward\n\n* A2.1: the intent record's store and the Volume fake, and the changelog fragment (#8140)\n\nThe new files the previous commit named but did not carry: sweep::intent (StateRecords,\nrecover, being_removed) and sweep::volume (FullVolume, test-support only).\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RFHMVR3MPFZ825E4974D3C\nPurlis-Persona: steward\n\n* A2.1 tests: each fail-closed case reaches its own path\n\nThe unreadable-record case reads a mark file this user may not read, and the unwritable-state\ncase takes the reserve's place with a folder in a private <state>, so neither is refused\nearlier for another reason; both were seen to survive a mutation before this.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RFHMVR3MPFZ825E4974D3C\nPurlis-Persona: steward\n\n* A2.1 tests: the CLI's binary is fenced to its test's own folder\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RFHMVR3MPFZ825E4974D3C\nPurlis-Persona: steward\n\n* A2.1: review fixes: prune recovers first, a full disk is DiskFull, every unreadable case holds\n\nFrom the spec and standards reviews of the branch:\n- records_for runs recover before a prune removes (R-107), so a crash's mark is released and its\n  marker goes; a full disk at the reserve fails each mark as DiskFull instead of refusing the\n  prune as StateUnwritable (R-134); no data home is checked before a chat, so a chat with none\n  says so (R-061), and a dry run proposes with that reason (R-135).\n- A mark that becomes unreadable at an append, and one that names no folder, hold (D26.11).\n- The mark files and the open markers are listed through their held folders, never through a\n  link (PrivateDirectory::names); a set-aside place that climbs out of its root is never read;\n  a marker's id is read without its trailing newline.\n- NoApp proposes as NotChosenYet, not as no data home; the Windows test build keeps the unix-only\n  intent tests out; one helper says a refusal for records; the writers named in plane-format.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RFHMVR3MPFZ825E4974D3C\nPurlis-Persona: steward\n\n* A2.1 tests, from the review of #8552: recovery reads a mark again under its lock, the terminal's Remove marks before it acts, an unrecorded prune keeps every branch\n\nEach seen red: recovery released a mark that had ended with removed between its listing and\nits lock; a Remove's marking wrote no marked; a prune over records that record nothing deleted\nthe branches of the folders it had just removed in its gone-folder pass.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RFHMVR3MPFZ825E4974D3C\nPurlis-Persona: steward\n\n* A2.1: recovery reads a mark again under its lock; the terminal's Remove marks before it acts; review and CI fixes\n\nFrom the review of #8552:\n- recover re-reads each mark once it holds its lock and decides from that, so a removal that\n  ended between the listing and the lock gets no released after its removed, and no marker.\n- prune::mark_removal: the terminal's purlis worktree remove takes the mark's lock and writes\n  marked before git runs, and records removed or released after; a state that will not take\n  the mark refuses it (B-11), where the old check wrote nothing once the state was made.\n- A second open mark never takes over the first's marker; a mark that does not begin with\n  marked or clearing reads as unreadable; removing/ just made is synced in its parent.\nFrom CI:\n- An unrecorded prune's gone-folder pass deleted the branches it had just kept: skipped there.\n- The Volume on the disk is RealDisk: Disk is the read model's (R-280).\n- The hidden-identity test sets its environment inside the sandbox with env -i, as the Linux\n  wrap starts only with the environment it builds.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RFHMVR3MPFZ825E4974D3C\nPurlis-Persona: steward\n\n* A2.1: main's one_reading_of_a_folder prunes over the Memory fake\n\nprune::Asked names its records since A2.1; F1.1's test, new on main, gains them.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RFHMVR3MPFZ825E4974D3C\nPurlis-Persona: steward\n\n* A2.1: the intent record is read as Removed is; a hidden identity is refused either way\n\n- The read path opens <state>/removing itself as this user's alone, as Removed's reader opens\n  its folder, so a <state> others may reach (the app's sweeper test makes one) is not read as\n  an intent record that cannot be read; the write path still makes <state> private.\n- Under Linux's wrap purlis sees the sandbox hold a process with no chat identity and refuses it\n  as a chat with no app before its record is tried: the hidden-identity test takes that\n  refusal as well as StateUnwritable, and still asserts nothing moved.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RFHMVR3MPFZ825E4974D3C\nPurlis-Persona: steward\n\n* A2.1 tests: a hidden identity's Remove may be refused as a sandboxed chat's, too\n\nLinux's wrap is seen holding the process, so worktree remove refuses it with the sandbox's own\nsentence before its record is tried; nothing moves, which is what the test holds.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RFHMVR3MPFZ825E4974D3C\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T21:18:54Z",
          "tree_id": "33b3badbf23cafece1e69ad7904b030c72f8de48",
          "url": "https://github.com/purlis/purlis/commit/8eb20d429a276c6fd4fe6936b32cd99eb262c2fb"
        },
        "date": 1796165490328,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 43, 45, 40, 40, 41, 43, 42, 42, 43 ms; worst 49 ms; commit 8eb20d429a276c6fd4fe6936b32cd99eb262c2fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 45, 43, 45, 43, 43, 43, 41, 47, 43 ms; worst 55 ms; commit 8eb20d429a276c6fd4fe6936b32cd99eb262c2fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 51, 50, 50, 55, 50, 57, 52, 52, 50 ms; worst 57 ms; commit 8eb20d429a276c6fd4fe6936b32cd99eb262c2fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 50, 47, 48, 65, 51, 63, 52, 45, 51 ms; worst 65 ms; commit 8eb20d429a276c6fd4fe6936b32cd99eb262c2fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 43, 43, 42, 41, 40, 42, 41, 42, 47 ms; worst 59 ms; commit 8eb20d429a276c6fd4fe6936b32cd99eb262c2fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 39, 38, 35, 38, 37, 39, 39, 38, 39 ms; worst 39 ms; commit 8eb20d429a276c6fd4fe6936b32cd99eb262c2fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 43, 43, 40, 44, 43, 43, 41, 43 ms; worst 44 ms; commit 8eb20d429a276c6fd4fe6936b32cd99eb262c2fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 40, 43, 41, 44, 41, 40, 42, 44, 42 ms; worst 44 ms; commit 8eb20d429a276c6fd4fe6936b32cd99eb262c2fb, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "0dc0ed1e533cf18b4d1f147f09fdd9f2e16faa8e",
          "message": "C1: recently_closed lists a repo's closed requests on GitHub and GitLab (#8154) (#8556)\n\n* C1: record purlis/purlis's closed-list page and a 304 beside it (R-601)\n\nThe first page of GitHub's closed pull requests, newest update first, as the merge watch\nreads it, trimmed to the fields it reads, with its ETag, and a conditional re-read GitHub answered 304, with a\nspot of the 304 rate beside it (R-231's day stays C2.2's).\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* C1: record gitlab-org/cli's closed-list page and a 304 beside it (R-601)\n\nThe page of every state the merge watch asks (R-212), recorded by the\nperson on 2026-12-01: 28 merged, 4 closed and 68 open of 100, with its\nETag, trimmed to the fields it reads; and GitLab's 304 to a conditional re-read, with R-231's measurement.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* C1: tests for recently_closed on each backend (R-211, R-212, R-535, R-601)\n\nA 304 reads Unchanged and a fork's or deleted fork's request is not own;\na failed or unreadable page is an error, never nothing closed; each\nbackend lists a merged request of its recorded page over the native\ntransport and reads the 304 after it; GitLab asks updated_after only\nwhen given a time; the contract case on both forges; the fixtures are\nrecorded pages with an ETag, a merged and a closed-unmerged entry and no\ncredential.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* C1: recently_closed lists a repo's closed requests on GitHub and GitLab (#8154)\n\nOne page of the requests that closed lately, newest update first, over\neach forge's REST route: GitHub's state=closed pulls, GitLab's every\nstate kept to merged and closed, with updated_after when given a time.\nA 304 is Polled::Unchanged; own is a request from the repo itself. A\nfailed or unreadable page fails closed. No default body on the trait\n(C-17).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* C1: test that a malformed closed list is said as every read says it (#6960)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* C1: the closed list's malformed JSON names the CLI and its first line, as ask does\n\nask's error moves to backend::malformed, which both now call (#6960).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* C1: test that a fork inside the repo's own organisation is not own\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* C1: a GitHub request is own only when its head repository is the base\n\nComparing owners counted a fork inside the same organisation as the\nrepo's own, though its branch is not in the repo.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* C1: rename contributors' handles in the GitLab fixture's branch names\n\nEach leading handle or set of initials becomes user-a to user-f, the same\nfor the same person, and the source line says so. No other field of the\ntrimmed page names a person.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* C1: the GitLab expectation follows the fixture's renamed branches\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* C1: test that a GitHub repo named without its owner is an error and asks nothing\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* C1: closed::call refuses a GitHub path that is not owner/name\n\nIt asked repos/x//pulls before. The request builder now answers a\nResult, and both backends pass its error on.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* MUTATION (to be reverted): GitLab's closed list keeps open requests\n\nA deliberate break, so CI shows each_backend_lists_a_merged_request red\nfor it. The next commit reverts it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n* Revert the mutation: GitLab's closed list leaves open requests out again\n\nCI ran each_backend_lists_a_merged_request red on 7939100 (100 entries\nwhere 32 are expected): https://github.com/purlis/purlis/actions/runs/46699796665/job/142840106053\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYHJHG580Z4KN4KGG5AY1K\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T21:21:49Z",
          "tree_id": "d15b276b7081ea50d2a7403d0590b3dc51560fe2",
          "url": "https://github.com/purlis/purlis/commit/0dc0ed1e533cf18b4d1f147f09fdd9f2e16faa8e"
        },
        "date": 1796166836958,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 40, 42, 42, 46, 45, 38, 39, 41, 40 ms; worst 46 ms; commit 0dc0ed1e533cf18b4d1f147f09fdd9f2e16faa8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 46, 42, 42, 40, 41, 41, 41, 43, 42 ms; worst 53 ms; commit 0dc0ed1e533cf18b4d1f147f09fdd9f2e16faa8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 48, 49, 50, 51, 58, 51, 50, 50, 47 ms; worst 58 ms; commit 0dc0ed1e533cf18b4d1f147f09fdd9f2e16faa8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 47, 49, 47, 50, 65, 48, 45, 50, 49 ms; worst 65 ms; commit 0dc0ed1e533cf18b4d1f147f09fdd9f2e16faa8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 43, 38, 38, 39, 40, 42, 41, 39, 38 ms; worst 44 ms; commit 0dc0ed1e533cf18b4d1f147f09fdd9f2e16faa8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 41, 42, 37, 41, 38, 40, 39, 38, 40 ms; worst 42 ms; commit 0dc0ed1e533cf18b4d1f147f09fdd9f2e16faa8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 64, 41, 38, 44, 38, 44, 41, 43, 41, 43 ms; worst 64 ms; commit 0dc0ed1e533cf18b4d1f147f09fdd9f2e16faa8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 36, 44, 43, 43, 42, 40, 43, 43, 42 ms; worst 44 ms; commit 0dc0ed1e533cf18b4d1f147f09fdd9f2e16faa8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "e17a13342a00ca8244d965778b4f12b51d63084b",
          "message": "Dispatch: a held start's token follows the hold, a start not yet begun is listed and cancelled, a late wait says still running (#8412, #8371, #8370) (#8587)\n\n* Red tests (#8412): a held or memory-waiting dispatch's start token follows what became of it\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYTW0N9S2DM505P0H2NMMJ\nPurlis-Persona: steward\n\n* Dispatch start token follows a hold (#8412): a held or memory-waiting start that starts is kept as a start, one decided without starting is forgotten\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYTW0N9S2DM505P0H2NMMJ\nPurlis-Persona: steward\n\n* dispatch wait that runs out unanswered says still running (#8370)\n\nA wait the app does not answer in time is asked again as a wait of no time, on a new\nconnection, with the retry policy of list, read and close.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYTW0N9S2DM505P0H2NMMJ\nPurlis-Persona: steward\n\n* WIP #8371: a task whose chat never started is listed under its number and not called a restart's orphan\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYTW0N9S2DM505P0H2NMMJ\nPurlis-Persona: steward\n\n* Dispatch list, cancel and the name check agree on a task that has not started (#8371)\n\nA task whose start is under way is listed under its number as being started, and a cancel\nof it is carried out once its chat has started. A task whose chat never started (its record\nwritten before its worktree was cut) is listed under the number its start was dealt, said to\nhave never started rather than orphaned by restart, and a cancel ends its dispatch as one\nthat did not start, which frees its folder for removal.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYTW0N9S2DM505P0H2NMMJ\nPurlis-Persona: steward\n\n* Changelog fragment for #8412, #8371, #8370\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYTW0N9S2DM505P0H2NMMJ\nPurlis-Persona: steward\n\n* Self-review (#8371): a cancel kept as a start ended is carried out at once, a starting row names its persona, reserve keeps its doc\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYTW0N9S2DM505P0H2NMMJ\nPurlis-Persona: steward\n\n* #8371: the CLI says a cancelled task whose chat never started ended its dispatch; #8370 test runs on an empty project\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYTW0N9S2DM505P0H2NMMJ\nPurlis-Persona: steward\n\n* cargo fmt\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYTW0N9S2DM505P0H2NMMJ\nPurlis-Persona: steward\n\n* Round 2 of #8564: person-owned never-started tasks, roster liveness, kept cancels across a restart, kept starts\n\n- A chat can no longer cancel a never-started or still-starting task the person asked for from its tab; its row says by_person.\n- A turn's roster says a never-started task never started, not that a restart orphaned it.\n- A cancel kept while a task starts is keyed by task number and carried out for the asker its record names at start, so a restart of the asking chat no longer loses it.\n- Forgetting a held start's token never drops a Dispatched answer, so a queued dispatch refused after a fresh run started the task cannot open the way to a second start.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB9WXTQZB2EXCXEJM7KMAX\nPurlis-Persona: steward\n\n* Log a cancel kept while starting whose task has no record of its asker (#8564 round 2 self-review)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB9WXTQZB2EXCXEJM7KMAX\nPurlis-Persona: steward\n\n* A never-started task's restart test starts its chat as a window-made one where Claude is wrapped (Linux CI)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T21:50:37Z",
          "tree_id": "53f9a358b274fbbd4761415cc8c226a26df4cdc6",
          "url": "https://github.com/purlis/purlis/commit/e17a13342a00ca8244d965778b4f12b51d63084b"
        },
        "date": 1796168136432,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 41, 40, 54, 42, 42, 38, 42, 42, 36 ms; worst 54 ms; commit e17a13342a00ca8244d965778b4f12b51d63084b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 46, 42, 45, 43, 42, 41, 41, 47, 45 ms; worst 56 ms; commit e17a13342a00ca8244d965778b4f12b51d63084b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 50, 51, 50, 51, 51, 48, 51, 45, 51 ms; worst 57 ms; commit e17a13342a00ca8244d965778b4f12b51d63084b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 61, 50, 47, 50, 50, 52, 47, 49, 51, 49 ms; worst 61 ms; commit e17a13342a00ca8244d965778b4f12b51d63084b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 44, 38, 39, 37, 40, 44, 42, 40, 40 ms; worst 45 ms; commit e17a13342a00ca8244d965778b4f12b51d63084b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 41, 37, 40, 39, 40, 38, 38, 39 ms; worst 41 ms; commit e17a13342a00ca8244d965778b4f12b51d63084b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 40, 43, 42, 45, 46, 43, 40, 44 ms; worst 46 ms; commit e17a13342a00ca8244d965778b4f12b51d63084b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 35, 41, 42, 37, 42, 39, 42, 44, 41 ms; worst 59 ms; commit e17a13342a00ca8244d965778b4f12b51d63084b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "d072493ab64da3bfdc9fe71ffccb8253fb0f1e1d",
          "message": "Replaces #8576. Closes #8543 (#8590)\n\n* Renew the second (CI files) token instead of losing it after eight hours (#8543)\n\nGitHub's tokens on purlis's registration expire after 8 h with a refresh\ntoken. The everyday sign-in kept the pair and renewed it; the second,\nworkflow-scoped sign-in kept the access token alone, so it died eight\nhours after Allow CI files and the next held CI push was refused and\nasked again.\n\nKeep the second sign-in as a pair (legacy bare items still read), renew\nit in for_ci_push five minutes ahead under the refresh locks, end it\nwith a worded reason (CiPushCredential::Ended) when GitHub refuses, and\nend nothing when the forge cannot be reached.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SA91E9BXJYGG7T3G6QFV2E\nPurlis-Persona: steward\n\n* Second token: fail closed on a damaged item, read afresh under the locks, renew on a 401 before deleting (#8543)\n\nRound 2 of #8576's Fable security review:\n- an item starting with { that is not the pair, or has an empty access token, is an error and never sent as a token\n- a renewal forgets this process's memory and reads the pair afresh under the locks\n- a 401 deletes only a token the item still holds; a pair with a refresh token is renewed once and the held push sent once more; only a refused renewal or a second 401 deletes it\n- an expired token with nothing to renew it says it expired\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SGN5FSMGMG13HC9RRPVDW2\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-01T22:15:55Z",
          "tree_id": "2332f374cf9dfc1cde81f269a908769ce135d171",
          "url": "https://github.com/purlis/purlis/commit/d072493ab64da3bfdc9fe71ffccb8253fb0f1e1d"
        },
        "date": 1796169534531,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 40, 42, 42, 40, 41, 40, 43, 41 ms; worst 46 ms; commit d072493ab64da3bfdc9fe71ffccb8253fb0f1e1d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 45, 43, 43, 44, 43, 42, 45, 43, 45 ms; worst 53 ms; commit d072493ab64da3bfdc9fe71ffccb8253fb0f1e1d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 52, 50, 65, 51, 68, 52, 44, 51, 50 ms; worst 68 ms; commit d072493ab64da3bfdc9fe71ffccb8253fb0f1e1d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 53, 50, 47, 53, 50, 55, 52, 50, 50 ms; worst 55 ms; commit d072493ab64da3bfdc9fe71ffccb8253fb0f1e1d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 41, 39, 55, 39, 38, 39, 38, 42, 41 ms; worst 55 ms; commit d072493ab64da3bfdc9fe71ffccb8253fb0f1e1d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 40, 41, 38, 38, 38, 40, 40, 40, 38 ms; worst 41 ms; commit d072493ab64da3bfdc9fe71ffccb8253fb0f1e1d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 42, 41, 43, 41, 45, 42, 43, 41, 45 ms; worst 48 ms; commit d072493ab64da3bfdc9fe71ffccb8253fb0f1e1d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 38, 40, 43, 36, 42, 39, 43, 39, 44 ms; worst 58 ms; commit d072493ab64da3bfdc9fe71ffccb8253fb0f1e1d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "2d72fa0bae97c766b7c38fcb2e87c584f9c2047b",
          "message": "Repos view F1.2: the full state table, each state moved only by its mover (#8148) (#8604)\n\n* F1.2: the full state table's tests, red (R-030, R-032..R-034, R-037..R-039, R-042, R-045, R-541)\n\nEach rule of design §2.2 and each built row of §2.3 has its test, seen red against\nmain's three-state state(). Facts gains open_request and Marked gains path_gone, and\nreasons() is a stub, so the tests compile and fail on what they assert.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SQMTAYHC8R1JHWS83JKXCY\nPurlis-Persona: steward\n\n* F1.2: state() follows the full table; reasons() keeps each cause (#8148)\n\nRules 0, 1a, 1, 1b, 2, 3, 4 and 6 of design §2.2, in that order, each moved only by\nits mover (§2.3): a marked folder is Removing { by_you }, a gone registration is Gone\nbefore any finished reading, Finished sits above Needs you and Needs you above Working,\nand a running task or a hold that is not finished is Working. Rule 5's slot waits for E1.\n\nreasons() gives the kinds of what keeps a Working, Needs-you or Unfinished folder\n(an open request over commits ahead), Gone, and SetAside with Gone where the entry's\npath is gone: it reads and writes nothing, and recovery settles it (R-629).\n\ntally keeps a removing row's bytes out of Totals.bytes, so the fixture model's\nsubtotals now carry their measured bytes (snapshot re-blessed, diff read).\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SQMTAYHC8R1JHWS83JKXCY\nPurlis-Persona: steward\n\n* F1.2: R-032's Records-level test, red: a gone set-aside path is reported and nothing is written\n\nThe Repos view's read of a workspace's open removal marks (StateRecords::view_marks, a\nstub here) answers a mark set aside before removed with its note, and the path as gone\nonce it is removed by hand; the mark file and the volume's syncs are unchanged.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SQMTAYHC8R1JHWS83JKXCY\nPurlis-Persona: steward\n\n* F1.2: StateRecords::view_marks reads a workspace's open removal marks for the view (R-032, R-033)\n\nEach removal mark with no removed, not released or deleted, by its folder: whether it is\nthe person's own act (trigger you), and where purlis set it aside, its note and whether\nits path is gone. It only reads; recovery settles a gone set-aside path (R-629).\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SQMTAYHC8R1JHWS83JKXCY\nPurlis-Persona: steward\n\n* F1.2: a hold on a kept finished folder is its reason; a removing row leaves unmeasured, a set-aside row's bytes are its own\n\nFrom the self-review: reasons() names the hold that makes a finished-but-kept folder\nWorking; tally neither waits on a removing row's size nor counts a set-aside entry's bytes\nas a folder's (they are set_aside_bytes). Snapshot re-blessed, diff read: the set-aside\nrows' bytes move from bytes to set_aside_bytes.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SQMTAYHC8R1JHWS83JKXCY\nPurlis-Persona: steward\n\n* F1.2 review: tests, red: an unmeasured folder leaves bytes unknown; an unreadable mark reads Removing; a chat's cut reads Finished(Held)\n\nFrom the review of #8604. tally's bytes is never a partial figure (D28.20); view_marks\nanswers an unreadable mark that names its folder as an open removal; R-045 gains a chat's\ncut row, pinning section 2.3's amendment. The fixture model no longer sets bytes by hand.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SQMTAYHC8R1JHWS83JKXCY\nPurlis-Persona: steward\n\n* F1.2 review: bytes is never partial; an unreadable mark reads Removing\n\ntally starts bytes at Some(0.0) and makes it None once a counted folder (not removing,\nnot set aside) is not measured or failed to be (D28.20); a gone row adds nothing and is\nnot unmeasured. view_marks answers a mark that cannot be read, but names its folder, as\nthat folder's open removal (not the person's), so it reads Removing and is never Due.\nSnapshot re-blessed, diff read: the workspace's bytes are now computed from its rows\n(207.8 GB, the two subtotals) instead of set by hand.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SQMTAYHC8R1JHWS83JKXCY\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T00:08:35Z",
          "tree_id": "9a9a629716941dee4d52ee070771a060cbe13dd3",
          "url": "https://github.com/purlis/purlis/commit/2d72fa0bae97c766b7c38fcb2e87c584f9c2047b"
        },
        "date": 1796173672379,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 42, 41, 41, 40, 42, 40, 42, 47 ms; worst 47 ms; commit 2d72fa0bae97c766b7c38fcb2e87c584f9c2047b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 44, 41, 41, 44, 43, 42, 44, 43, 44 ms; worst 52 ms; commit 2d72fa0bae97c766b7c38fcb2e87c584f9c2047b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 47, 50, 49, 50, 51, 51, 50, 52, 50 ms; worst 52 ms; commit 2d72fa0bae97c766b7c38fcb2e87c584f9c2047b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 47.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 49, 49, 46, 50, 48, 47, 47, 51, 46 ms; worst 51 ms; commit 2d72fa0bae97c766b7c38fcb2e87c584f9c2047b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 39, 39, 42, 40, 43, 38, 39, 38 ms; worst 46 ms; commit 2d72fa0bae97c766b7c38fcb2e87c584f9c2047b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 41, 40, 37, 41, 39, 40, 40, 38, 55 ms; worst 55 ms; commit 2d72fa0bae97c766b7c38fcb2e87c584f9c2047b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 41, 38, 43, 40, 44, 42, 43, 41, 44 ms; worst 44 ms; commit 2d72fa0bae97c766b7c38fcb2e87c584f9c2047b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 35, 42, 42, 44, 42, 40, 42, 44, 40 ms; worst 44 ms; commit 2d72fa0bae97c766b7c38fcb2e87c584f9c2047b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "738cc869b9250b775634e9faa366db067839e995",
          "message": "V2.5: repos-model-changed follows as one coalesced, ordered event (#8134) (#8597)\n\n* repos-model-changed: the payload's tests, red against a stub (#8134)\n\nR-302's unit over changes(): a row changed then gone inside one window is\nonly in rows_gone, as { id, removed: null }; gone then back is only in\nrows_upserted; the head arrives whole with no row; no private key. With\nno event for nothing, the head alone moving, and a repo's row in two\nworkspaces as two keys. Red: changes() answers None.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* repos-model-changed: changes() keys rows by workspace and id, and the head goes whole (#8134)\n\nThe emitter's diff: rows new or changed since the model last sent, in the\nmodel's order; rows gone since, as { workspace, id, removed: None }; and\nthe head, the model with each repo's rows taken out, sent whole. Nothing\nmoved, not even the head, is no event.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* repos-model-changed: V2.5's tests, red against an emitter that sends nothing (#8134)\n\nThe app's emitter (one per held project, started with its sweeper, told by\na wrapper of its steps of each thing they hear), the Viewers that record\nwhich windows asked repos_model, the one emit site beside emit_for_plane,\nand core's foldermoved registry that a cut and a claim tell (D28.15), each\na stub: the emitter coalesces but never sends, the emit site sends\nnowhere, and a moved folder tells no one.\n\nRed for its own reason each: R-306's 50 changes in 250 ms (0 events,\n1 wanted) and 3 over 3 s while measuring; R-304's generations 1 to 5 per\nplane; R-305's sends only to the window holding the view at 10 and 168\nfolders; R-282's grep (the emit site sends to no window by label) and the\nplane no window holds; R-301's sweep run, claim, cut and stand-in measure\nbatch; R-046's two cuts; the section 13 seam; T6's no process per event;\nand D28.15's guard that a cut- or claim-scoped run proposes nothing\nremovable and writes no Removed line.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* repos-model-changed follows: one coalesced, numbered event to the windows holding the view (#8134)\n\nThe emitter sends what changes() found, numbered one more than its last\n(R-304), an event a window after the first change since the last one,\nLimits::coalesce or coalesce_measuring (R-306), and nothing for nothing.\nThe one emit site, beside emit_for_plane in windows.rs, sends with\nemit_to to the plane's window set less any window that has not asked\nrepos_model, and to none when no window holds the plane: never app.emit,\nnever the fallback (R-282, R-305). A cut (chatpiece's, under\ndispatchplace::cut's too) and a claim taken tell foldermoved, and the\nheld project's sweeper reads that one folder again at once (D28.15);\nits listing carries the new row (R-046, R-301).\n\nThe tests' changes are each unlike the one before, so a window never\nends on the model last sent: the measuring case waited on a model that\nrepeated every ten changes.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* bindings: what repos-model-changed carries, and its name (#8134)\n\nRegenerated: ReposModelChanged, RowUpserted, RowGone, ActResult (never\nuntil F2) and REPOS_MODEL_CHANGED, for V3's window side.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* T2's lint reads the emitter too (#8134)\n\nreposevents waits on the shared clock to coalesce; it joins the app\nmodules no effort file may sleep in or read the real clock from.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* repos-model-changed: clippy's findings (#8134)\n\nThe measure-pass flag is phase 2's D2's to set; until then only its tests\ncall it, said where it is.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* A held finished folder is heard as held, so the Repos view's row moves with it (#8134)\n\nSince F1.1 (#8544) a finished folder an open chat holds is listed as\nRemoval::Held in swept.proposed, but run_heard's Heard::Read left it out\nof the answers it tells. The sweeper's Seen kept the folder's earlier\nanswer, so the model, and repos-model-changed, went on saying\nFinished(Proposed) for a folder a chat had since claimed. Both the\npropose and the remove path now tell held answers with the rest.\n\nSeen red after main was merged in: the claim's event upserted no row,\nand the claimed folder read Finished(Proposed). The guard of D28.15 now\nasserts exactly Finished(Held), F1.1's reading of a held finished folder:\nfinished, and never removable (D28.6). The tests' Live gains F1.1's\ntitle.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* repos-model-changed review: a held folder is heard as held, a new-and-gone row is in neither list, each project's answer carries its own count (#8134)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* repos-model-changed review: the folder-moved registry lets go only of its own entry, an answer and an event read under one lock, docs say what holds (#8134)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* repos-model-changed review 2: a cut is read only once its chat has claimed it, and a project held again carries its count on (#8134)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* repos-model-changed review 2: a change told while an event is read waits a whole window after it went (#8134)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* repos-model-changed review 2: a cut is read once its chat has claimed it, the count is the registry's per project, a window opens no earlier than the last event (#8134)\n\nThe refresh moves from the cut (chatpiece's taken_back_unless_recorded) to the end of\nchatpiece::claim, which handoff calls once the task's chat has started and its record is\nwritten, and worktrees once the window's chat has: a read before that proposes the folder.\nEach project's generation is kept by Planes across holds, so a window still holding the view\nis never numbered back to 1 (R-304).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* repos-model-changed CI: the grep test reads files in path order, and tests pass repos_model's door from their own helper (#8134)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n* repos-model-changed CI: repos_model calls the door from its own body, as the costs guards read it (#8134)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RW6X45VE3KWKZHNP9EKC1Q\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T00:27:30Z",
          "tree_id": "f36fc3c79f0414b6d5a637639fc22468a5aed171",
          "url": "https://github.com/purlis/purlis/commit/738cc869b9250b775634e9faa366db067839e995"
        },
        "date": 1796174956111,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 42, 39, 41, 41, 39, 43, 41, 42 ms; worst 46 ms; commit 738cc869b9250b775634e9faa366db067839e995, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 45, 44, 57, 45, 43, 42, 42, 42, 44 ms; worst 57 ms; commit 738cc869b9250b775634e9faa366db067839e995, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 51, 46, 52, 48, 52, 44, 52, 66, 50 ms; worst 66 ms; commit 738cc869b9250b775634e9faa366db067839e995, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 50, 51, 49, 51, 50, 48, 49, 52, 51 ms; worst 52 ms; commit 738cc869b9250b775634e9faa366db067839e995, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 38, 41, 43, 41, 42, 43, 41, 39, 40 ms; worst 48 ms; commit 738cc869b9250b775634e9faa366db067839e995, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 37.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 40, 40, 37, 40, 36, 37, 36, 36, 43 ms; worst 43 ms; commit 738cc869b9250b775634e9faa366db067839e995, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 42, 41, 42, 41, 44, 42, 44, 42, 43 ms; worst 44 ms; commit 738cc869b9250b775634e9faa366db067839e995, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 37, 40, 41, 39, 43, 39, 43, 40, 43 ms; worst 43 ms; commit 738cc869b9250b775634e9faa366db067839e995, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "982a7bc873dd1254fe74e00335f1345668089fdd",
          "message": "A3a: each removal has a trash place on its folder's own disk that chats can neither read nor write; a folder holding a mount point is kept (#8146) (#8606)\n\n* A3a tests: trash places by EXDEV, none under .worktrees, plain trash folders, mounts kept, both trash denials (#8146)\n\nOne test per R-ID of A3a: R-136 (each_exdev_moves_the_entry_to_the_next_trash_place,\nno_trash_entry_is_made_under_worktrees), R-139 (a_trash_folder_is_used_only_when_it_is_plain_and_purlis_s),\nR-140 (a_folder_holding_a_mount_point_is_kept_with_its_reason), R-137\n(both_trash_denials_hold_on_every_backend) and R-517 (a_chat_can_neither_read_nor_write_the_trash,\nand tried for real under Seatbelt and the Linux wrap).\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SVP2F56E5VHVDDQX0W5TEV\nPurlis-Persona: steward\n\n* A3a: each removal has a trash place on its folder's own disk that no chat reads or writes; a folder holding a mount point is kept (#8146)\n\n- sweep::trash: the places, <state>/trash then <project>/<state folder>/trash, tried in order by\n  the rename's own EXDEV, a third EXDEV reporting another disk; an entry is <trash>/<mark>/<piece>\n  and a place left behind keeps no mark folder. The folder is checked with within_workspace, opened\n  O_NOFOLLOW, and moved by one renameat between held descriptors (the Rename seam). purlis makes\n  each trash folder 0700, checks it with no_link_on_the_way and O_NOFOLLOW opens before each use,\n  and writes .metadata_never_index on macOS.\n- sweep::mounts: the Mounts seam, Linux's /proc/self/mountinfo and a held-descriptor device walk\n  elsewhere; kept() answers the mount reason in the window's words, and fails closed.\n- purlis-same-user: HeldDirectory (a folder reached a part at a time, O_NOFOLLOW),\n  PrivateDirectory::rename_from and remove_dir. No unsafe.\n- sandbox: app_state_trash_held denies reading <data>/app-state/<key>/trash in every data home;\n  the project's trash is denied to reads and writes under every spelling of the state folder and\n  at $PURLIS_HOME. Both are fixed paths. The app-state read pin now leaves out the trash.\n- ADR 0067 amendment 2026-11-29 (design §8.4), plane-format's trash entry with its tier and the\n  two denials, and a changelog fragment.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SVP2F56E5VHVDDQX0W5TEV\nPurlis-Persona: steward\n\n* A3a: the new files of the trash places, the mounts check, HeldDirectory, the ADR 0067 amendment and the changelog fragment (#8146)\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SVP2F56E5VHVDDQX0W5TEV\nPurlis-Persona: steward\n\n* A3a review: fail closed on a name that is not UTF-8, an empty mark folder counted whole, one fixed path for the app state's trash, $PURLIS_HOME's trash tested (#8146)\n\n- HeldDirectory::names errors on a name that is not UTF-8, so the mount walk never skips a folder;\n  PrivateDirectory::is_empty counts every entry for the mark folder's check.\n- A rename that fails for another reason than EXDEV takes its empty mark folder away too.\n- app_state_trash_held denies this project's trash alone, by its fixed path, as the ticket says.\n- both_trash_denials_hold_on_every_backend covers the trash where $PURLIS_HOME puts the state\n  (seen red with its denial taken out); the app-state read pin leaves out this key's trash only.\n- Kept::Unknown says the design's Unread words without a doubled stop; mounts' OnDisk is DiskDevices.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SVP2F56E5VHVDDQX0W5TEV\nPurlis-Persona: steward\n\n* A3a review tests: a swapped folder is put back, a mount at the folder itself keeps it, a loose trash folder or a never-index mark that is no file is refused, mount paths are the kernel's bytes (#8146)\n\nRed against the code as it stands (the move lands the impostor; fix-c's own mount answers None;\na 0755 trash folder is made 0700 and used). The two compile stubs (Refused::Swapped, parse over\nbytes) change no answer.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SVP2F56E5VHVDDQX0W5TEV\nPurlis-Persona: steward\n\n* A3a security review: a swapped folder is put back, a mount at the folder itself keeps it, a trash folder already there is judged as it is, a never-index mark must be a file, mount paths are the kernel's bytes (#8146)\n\n- move_in reads what landed again after the rename (fstatat, AT_SYMLINK_NOFOLLOW) and, for\n  anything but the same directory, renames it back, takes its mark folder away and answers\n  Refused::Swapped naming the mismatch.\n- Mounts counts a mount at the folder itself: MountInfo matches the folder too, and DeviceWalk\n  compares the folder's device with its parent's held descriptor first.\n- private_at sets 0700 only on a folder its own call made; one already there that others may\n  reach is refused, never tightened (removing/ and removed-folders/ included).\n- .metadata_never_index already there must be a regular file, read without following a link.\n- MountInfo parses /proc/self/mountinfo as bytes, a name that is not UTF-8 kept as it is.\n- purlis-same-user: PrivateDirectory::entry and rename_back, Entry and EntryKind. No unsafe.\n- Fake homes in the mount fixture under /nonexistent-home, as the spin-loop lint asks.\n- CI: the Seatbelt trash test runs in studio-confinement-macos (its file in the confinement\n  scope), and the Linux-wrap one in rust part 1 with the probe named.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SVP2F56E5VHVDDQX0W5TEV\nPurlis-Persona: steward\n\n* MUTATION, to be reverted: loosen both trash denials, to see the live Seatbelt and Linux-wrap trash tests red on CI (#8146)\n\nReads of <project>/<state folder>/trash are let through, and the app state's trash is not denied.\nThe next commit reverts this.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SVP2F56E5VHVDDQX0W5TEV\nPurlis-Persona: steward\n\n* A3a: leave the CI wiring of the live trash tests out, for the person to push (#8146)\n\nA push that changes CI files needs the person's second sign-in. The Linux-wrap test already runs\nin rust's general step, where it finds sandbox-probe beside the build; the Seatbelt one waits for\nthe studio-confinement-macos step the person can push.\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SVP2F56E5VHVDDQX0W5TEV\nPurlis-Persona: steward\n\n* Revert the MUTATION: both trash denials back as they were (#8146)\n\nThe mutation's run, 46777731543, recorded red where it should be: the Linux-wrap trash test\nunder the real wrap (rust part 3, job 143113679377: list and read of each trash place ok), and the\ncompiled-profile tests R-137 (part 2, job 143113679323), R-517 (part 4, job 143113679329) and the\nintegrity-state pin (part 1, job 143113679463).\n\nPart of #7990\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SVP2F56E5VHVDDQX0W5TEV\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T01:41:02Z",
          "tree_id": "7c7b1c75ac525834d8f9976379324b22f62b0f3d",
          "url": "https://github.com/purlis/purlis/commit/982a7bc873dd1254fe74e00335f1345668089fdd"
        },
        "date": 1796179610803,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 41, 40, 40, 44, 41, 41, 43, 43 ms; worst 47 ms; commit 982a7bc873dd1254fe74e00335f1345668089fdd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 44, 44, 56, 44, 43, 42, 43, 42, 43 ms; worst 56 ms; commit 982a7bc873dd1254fe74e00335f1345668089fdd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 50, 46, 52, 51, 51, 50, 51, 52, 50 ms; worst 52 ms; commit 982a7bc873dd1254fe74e00335f1345668089fdd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 50, 50, 50, 50, 50, 49, 52, 49, 47 ms; worst 52 ms; commit 982a7bc873dd1254fe74e00335f1345668089fdd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 38, 57, 39, 37, 42, 41, 40, 42 ms; worst 57 ms; commit 982a7bc873dd1254fe74e00335f1345668089fdd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 42, 39, 36, 41, 38, 40, 39, 38, 37 ms; worst 42 ms; commit 982a7bc873dd1254fe74e00335f1345668089fdd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 43, 44, 44, 44, 43, 44, 42, 45 ms; worst 46 ms; commit 982a7bc873dd1254fe74e00335f1345668089fdd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 43, 40, 42, 42, 41, 39, 42, 44, 47 ms; worst 58 ms; commit 982a7bc873dd1254fe74e00335f1345668089fdd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "6fae8fab53659da4310a808b3fe926b9e98cc9a4",
          "message": "Repos view H1.1: the session host answers who is open, so the sweeper knows without the window (#8141) (#8555)\n\n* H1.1 tests: the session host is waited for at most Limits.host_answer_within (R-630)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYX1ANV65S8TGDJ3Q9SH9\nPurlis-Persona: steward\n\n* H1.1: OpenChats.unknown_why, HostUnknown, Limits.host_answer_within (2 s) and AskTheHost, the session host's answer bounded on the shared clock (R-630)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYX1ANV65S8TGDJ3Q9SH9\nPurlis-Persona: steward\n\n* H1.1 tests: a held project's open chats are answered by the host (1.104)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYX1ANV65S8TGDJ3Q9SH9\nPurlis-Persona: steward\n\n* H1.1: protocol 1.104's open_chats_of, answered by the host with each chat's own id where its start named it, its number and folder\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYX1ANV65S8TGDJ3Q9SH9\nPurlis-Persona: steward\n\n* H1.1: the session host answers the open-chat trait, so who is open is known without the window (#8141)\n\nThe sweeper reads who is open from the session host where the project's chats run in one,\nover the link the project is held on, within Limits.host_answer_within on the shared clock.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYX1ANV65S8TGDJ3Q9SH9\nPurlis-Persona: steward\n\n* H1.1: ADR 0068 amended for #8141, the session host says who is open (1.104); rustfmt\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYX1ANV65S8TGDJ3Q9SH9\nPurlis-Persona: steward\n\n* H1.1 review fixes: commit the app tests and ADR amendment; a stuck call is given up after a further bound; a cold open reads NotAnswered; a runner keeping its own checkout answers no chat; an unnamed relayed link is refused; programs_of keeps its doc\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RMYX1ANV65S8TGDJ3Q9SH9\nPurlis-Persona: steward\n\n* H1.1 test: a hold the host never answers keeps no read of who is open waiting (review of #8545)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S06R1ZZ8CYYM7QED3NWZQ7\nPurlis-Persona: steward\n\n* H1.1: who is open never waits on a hold under way; a hung host's hold reads NotAnswered (review of #8545)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S06R1ZZ8CYYM7QED3NWZQ7\nPurlis-Persona: steward\n\n* H1.1 test: a host that cannot say who is open is told at once with its cause, not held for a hung pool (review of #8545)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S06R1ZZ8CYYM7QED3NWZQ7\nPurlis-Persona: steward\n\n* H1.1: who is open across hosts is told at once, with its cause, when one cannot say (review of #8545)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S06R1ZZ8CYYM7QED3NWZQ7\nPurlis-Persona: steward\n\n* H1.1 test: a chat standing in a folder whose path is not UTF-8 refuses who is open (review of #8545)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S06R1ZZ8CYYM7QED3NWZQ7\nPurlis-Persona: steward\n\n* H1.1: a refused who-is-open is sent as it is or not at all; a shared answer is documented against R-070 (review of #8545)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S06R1ZZ8CYYM7QED3NWZQ7\nPurlis-Persona: steward\n\n* H1.1: rustfmt\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S06R1ZZ8CYYM7QED3NWZQ7\nPurlis-Persona: steward\n\n* H1.1: after F1.1 (#8544), the host's Live names no title, and a folder a chat stands in is listed Held\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S06R1ZZ8CYYM7QED3NWZQ7\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T02:51:01Z",
          "tree_id": "8511f11d8c6a1821b544766b5377aef5724f48bc",
          "url": "https://github.com/purlis/purlis/commit/6fae8fab53659da4310a808b3fe926b9e98cc9a4"
        },
        "date": 1796183081479,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 40, 41, 38, 41, 40, 44, 40, 39, 45 ms; worst 48 ms; commit 6fae8fab53659da4310a808b3fe926b9e98cc9a4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 48, 42, 45, 44, 42, 45, 41, 42, 43 ms; worst 58 ms; commit 6fae8fab53659da4310a808b3fe926b9e98cc9a4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 51, 54, 51, 52, 51, 45, 51, 45, 51 ms; worst 54 ms; commit 6fae8fab53659da4310a808b3fe926b9e98cc9a4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 48, 65, 48, 51, 52, 47, 49, 51, 49 ms; worst 65 ms; commit 6fae8fab53659da4310a808b3fe926b9e98cc9a4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 38, 41, 42, 41, 41, 40, 40, 42, 38 ms; worst 45 ms; commit 6fae8fab53659da4310a808b3fe926b9e98cc9a4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 41, 36, 41, 40, 40, 39, 36, 53 ms; worst 53 ms; commit 6fae8fab53659da4310a808b3fe926b9e98cc9a4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 41, 39, 44, 42, 43, 43, 43, 41, 45 ms; worst 45 ms; commit 6fae8fab53659da4310a808b3fe926b9e98cc9a4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 39, 38, 43, 39, 44, 39, 38, 39, 44 ms; worst 44 ms; commit 6fae8fab53659da4310a808b3fe926b9e98cc9a4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "36f59507ae64f10f7eb8071a1bdbc4efd7ded799",
          "message": "Start-time guard reads hosted macOS runners against an in-job reference (#8516) (#8613)\n\n* The fifty opens' guard is read against the machine's own reference (#8516)\n\nA GitHub-hosted macOS runner that is slower at everything failed the\nmedian and p90 limits twice on 2026-12-02 (runs 46553493467 and\n46782893409: every open slower, swap flat), and the next commit passed.\nBefore the first open the job now times a fixed Node workload on the\nsame machine; on a hosted runner the median and p90 limits stretch by\nthat reference over its basis, never tightening. A machine over twice\nits basis is inconclusive, a hang still fails, and self-hosted runners\nand Linux keep absolute limits. Every verdict names the runner, image\nand reference. ADR 0086 amended.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8T7TXNYQNKMKDFCEKSW6J0T\nPurlis-Persona: steward\n\n* Hosted macOS reads the fifty opens as evidence only until its basis is calibrated (#8615)\n\nReview of #8613:\n- B1: on GitHub-hosted macOS, whose 100 ms basis is provisional, the verdict against the scaled\n  limits is printed as the would-be verdict beside the absolute one, in a ::warning:: when\n  either would not have held, and never fails the job. A hang still fails. Linux and\n  self-hosted runners keep absolute limits and go red.\n- B2: only RUNNER_ENVIRONMENT=github-hosted is scaled; a local Mac (unset) is absolute. The\n  image label names RUNNER_ENVIRONMENT instead of guessing \"not a hosted runner's\".\n- S1: the reference is timed before the first open and after the last; the quicker is used,\n  both printed.\n- S2: the 2x cut-off stays a printed flag (tooSlowToJudge); machineScale is always a number.\n- Nits: machineReferenceMs takes its median by rank(); the machine-naming test checks a\n  failure, an inconclusive run and evidence; panes.e2e.ts's broken comment rewrapped.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8T9D4S4J59ARK6GNG7C4HBN\nPurlis-Persona: steward\n\n* ADR 0086 amendment: the fifty opens on hosted macOS are evidence only until #8615\n\nThe first runs measure the noise before the row gates (ADR 0086 §1). The reference is read by the\nquicker of before and after. Only github-hosted runners are scaled. The 2x cut-off is moot while\nevidence only. §1's absolute-timing exception lists this guard. The Max is the benchmark Mac.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8T9D4S4J59ARK6GNG7C4HBN\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T03:26:11Z",
          "tree_id": "374a922e308aee8362d34f047dd4170c3b2e084e",
          "url": "https://github.com/purlis/purlis/commit/36f59507ae64f10f7eb8071a1bdbc4efd7ded799"
        },
        "date": 1796185290196,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 45, 44, 41, 38, 40, 43, 41, 42, 45 ms; worst 48 ms; commit 36f59507ae64f10f7eb8071a1bdbc4efd7ded799, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 46, 42, 44, 49, 44, 42, 41, 44, 45 ms; worst 55 ms; commit 36f59507ae64f10f7eb8071a1bdbc4efd7ded799, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 50, 51, 49, 51, 58, 51, 51, 52, 50 ms; worst 58 ms; commit 36f59507ae64f10f7eb8071a1bdbc4efd7ded799, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 49, 50, 44, 51, 65, 53, 47, 50, 50 ms; worst 65 ms; commit 36f59507ae64f10f7eb8071a1bdbc4efd7ded799, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 41, 42, 38, 39, 41, 42, 38, 45 ms; worst 47 ms; commit 36f59507ae64f10f7eb8071a1bdbc4efd7ded799, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 41, 39, 38, 40, 37, 39, 40, 40 ms; worst 41 ms; commit 36f59507ae64f10f7eb8071a1bdbc4efd7ded799, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 44, 41, 42, 44, 48, 43, 40, 45 ms; worst 48 ms; commit 36f59507ae64f10f7eb8071a1bdbc4efd7ded799, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 33, 40, 41, 38, 44, 39, 43, 44, 41 ms; worst 58 ms; commit 36f59507ae64f10f7eb8071a1bdbc4efd7ded799, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "23fd4db20e3a410cb25eb0901d979abd6db95ec2",
          "message": "Repos view D2: a measure queue and worker keep sizes in the model, paused while every window is hidden (#8162) (#8602)\n\n* D2: red tests for the measure queue's pace and purity (R-245, R-251), over a stub Queue\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: red test, the measure takes the sweep's ignored reading and starts no git (carried from D1)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: the measure queue's pace (R-245, R-251); the sweep carries each folder's ignored reading in Swept, read once per folder, so the measure starts no git; K 34 -> 23\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: red tests for sizes in the model (R-579, R-292, R-296), over a stub Size::of and tally\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: Size::of reads a folder's kept figures; tally sums bytes and the can_go figures, None while a row they need is unmeasured (R-579, R-292, R-296)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: red, the kept build outputs are those that can go\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: the sizes file and the model keep the build outputs that can go, never .claude/.cc-writes\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: tests for the measure worker (R-252, R-254, R-544's 20-chat event script, R-579 stale), seen red over a stub thread\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: the measure worker: launch pass after the open sweep, re-measure after 30 s of quiet at the queue's pace, du through the sweeper's limiter, paused while every window is hidden, sizes kept in the sizes file\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: the measure pass runs after recover and the sweep under one limiter (R-072's later part)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: the measure worker's module and the R-072 limiter test (files the earlier commits missed)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: the open read's budget counts folders kept early (git's lock, a running task, a holder not known): 11 per folder, the reading's 3 among them (instruction 151)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: red test, a measure pass says its sizes moved at most once a second (R-540's later part); the worker's changed hook, not yet called\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: the worker tells its owner sizes moved at most once a second, and keeps the sizes file at each tell (R-540's later part)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: the app starts a measure worker beside each held project's sweeper; du through the background seam; one every-window-hidden signal set where windows are shown and hidden; a turn's end, a chat's end and the state cache's watch dirty their folder; the model reads the worker's sizes and leaves mid-turn folders out of can_go\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: prune --dry-run says each folder's kept size from the cache (R-157's later part); one measure worker per held project (R-243's later part)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: the sweep's Asked carries the size cache a dry run reads\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: the full measure pass over 168 folders, timed for the gate (R-253; ignored, timed from outside)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: changelog fragment; cargo fmt\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: cargo fmt\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: clippy\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: review fixes — mid-turn read as mid_turn_in reads it (a chat in no branch folder may write in any); the hidden signal follows windows made and destroyed; a folder gone is forgotten and one cut again measured anew; the reading kept on finished::read's early return; the limit-literal check holds Limits::default to sweep.rs\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: review fixes (code)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2 review: red, a row not read yet leaves what can go unknown, never 0 B\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2 review: while any row is not read yet, no can_go figure is said; bytes only where every size is known\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2 review: red, a removing row's bytes leave the totals and a set-aside row's stand apart (R-033)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2 review: tally keeps R-033's rules, a removing row out of every total and a set-aside row's bytes in set_aside_bytes\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2 review: red, a move the branch watch hears marks its folder in its project's worker; the Linux timer fallback's red test\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2 review: the branch watch marks moved folders in their project's worker; on Linux the timer marks every folder once per period (R-252, D28.20)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2 review: no made-up time for a kept size (D28.11); never write a sizes file past what a start reads; save outside the lock; Shown keeps its clocks weakly; spin waits replaced by the clock's waits\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2 review: the no-git measure is shown through the worker with the real du (one per folder, no git, shown red by a worker that runs git); a stand-held case in the kept-early budget\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2 review: the Linux timer fallback's test (missed by the earlier commit)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2 review: clippy\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: cargo fmt after main\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: red, a row not read yet with a kept size makes the bytes unknown (D28.20, instruction 176)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: a row not read yet leaves bytes unknown, as can_go (D28.20, instruction 176): it may turn out to be removing or set aside; C94's expectation updated to None\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: the measure worker's tick wired to V2.5's emitter; each event and repos_model carry the worker's sizes (of_held); a measure batch emits one event, shown red with the tick unwired\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward\n\n* D2: the R-253 test's header gives the PR's method, the pass alone, and links #8611 for the real-tree and cold figures\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SB5MBFW5MTF6M5DVSKN5FC\nPurlis-Persona: steward",
          "timestamp": "2026-12-02T06:04:54Z",
          "tree_id": "311bc116fcb149a44d3bfbd98999c8f9be02ea94",
          "url": "https://github.com/purlis/purlis/commit/23fd4db20e3a410cb25eb0901d979abd6db95ec2"
        },
        "date": 1796195730225,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 41, 43, 38, 38, 38, 43, 42, 40, 46 ms; worst 49 ms; commit 23fd4db20e3a410cb25eb0901d979abd6db95ec2, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 68, 46, 44, 43, 43, 44, 42, 43, 46, 45 ms; worst 68 ms; commit 23fd4db20e3a410cb25eb0901d979abd6db95ec2, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 67, 52, 50, 50, 52, 51, 51, 50, 52 ms; worst 67 ms; commit 23fd4db20e3a410cb25eb0901d979abd6db95ec2, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 61, 49, 54, 47, 47, 51, 47, 51, 47, 51 ms; worst 61 ms; commit 23fd4db20e3a410cb25eb0901d979abd6db95ec2, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 41, 39, 54, 41, 38, 40, 38, 37 ms; worst 54 ms; commit 23fd4db20e3a410cb25eb0901d979abd6db95ec2, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 39, 39, 34, 39, 40, 39, 39, 38, 40 ms; worst 41 ms; commit 23fd4db20e3a410cb25eb0901d979abd6db95ec2, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 41, 43, 41, 44, 44, 44, 42, 45 ms; worst 47 ms; commit 23fd4db20e3a410cb25eb0901d979abd6db95ec2, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 44, 42, 43, 40, 42, 44, 44, 40, 42 ms; worst 57 ms; commit 23fd4db20e3a410cb25eb0901d979abd6db95ec2, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "9720d85e5212c293024f59e42014a88f875543c1",
          "message": "Story flake: ChatsSection's Held Across The Gap To The Card settles on WebKit (#8557) (#8584)\n\n* DEBUG #8557: count how often HeldAcrossTheGapToTheCard leaves no wait in the gap (measurement only)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHZ3RHVR046E21TYP29J78\nPurlis-Persona: steward\n\n* DEBUG #8557: 8 runs a play in five copies, inside the test's timeout (measurement only)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHZ3RHVR046E21TYP29J78\nPurlis-Persona: steward\n\n* DEBUG #8557: measure with the card settled before the gap is read (measurement only)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHZ3RHVR046E21TYP29J78\nPurlis-Persona: steward\n\n* Story HeldAcrossTheGapToTheCard: read the gap once the card is in its place (#8557)\n\nThe card arrives from a quarter of a rem nearer its row, so the gap read while it moved\nput its middle anywhere within two pixels, on the list or off it from run to run. Drops\nthe [DEBUG-8557] measurement loop.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHZ3RHVR046E21TYP29J78\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T06:27:41Z",
          "tree_id": "920f6a66b6a37b3b2ffb05cc5de5c08393261e41",
          "url": "https://github.com/purlis/purlis/commit/9720d85e5212c293024f59e42014a88f875543c1"
        },
        "date": 1796197126781,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 49, 45, 42, 55, 41, 44, 39, 43, 39 ms; worst 55 ms; commit 9720d85e5212c293024f59e42014a88f875543c1, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 43, 42, 46, 44, 43, 44, 41, 43, 44 ms; worst 53 ms; commit 9720d85e5212c293024f59e42014a88f875543c1, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 50, 48, 50, 50, 53, 59, 51, 52, 50 ms; worst 59 ms; commit 9720d85e5212c293024f59e42014a88f875543c1, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 49, 48, 50, 44, 50, 61, 52, 47, 50 ms; worst 61 ms; commit 9720d85e5212c293024f59e42014a88f875543c1, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 43, 39, 40, 58, 40, 37, 38, 41 ms; worst 58 ms; commit 9720d85e5212c293024f59e42014a88f875543c1, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 40, 43, 37, 39, 39, 40, 39, 39, 37 ms; worst 43 ms; commit 9720d85e5212c293024f59e42014a88f875543c1, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 43, 42, 42, 45, 43, 44, 43, 44 ms; worst 46 ms; commit 9720d85e5212c293024f59e42014a88f875543c1, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 36, 40, 43, 36, 43, 40, 43, 40, 42 ms; worst 57 ms; commit 9720d85e5212c293024f59e42014a88f875543c1, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "9e6f39979312dfba473dfa0a43a2b7e0749c71f8",
          "message": "A view's early end is kept until it is drawn (#8535); a dropped link is dated before kill (#8537) (#8589)\n\n* The window keeps a view's end heard before its attach's answer (#8535)\n\nA host may say a view ended before it answers attach_view: at once for\na program that already ended, locally and over a relay. hear() found no\npane for the view and dropped the end, so the pane waited for an end\nthat had come. The end is now kept by view number (MOST_EARLY_VIEW_ENDS\nat most, sorted Internal) and applied as the view is drawn: its pane is\ntold once its stream has drained, so an end heard before the last byte\nnever cuts off what the stream carries. Closing the view or the link\nlets it go.\n\nTwo deterministic tests: a host that answers the attach only after the\nwindow has heard the view's end (a sentinel program end pushed behind\nit, handled in order), with the stream closed first, and with it still\ncarrying bytes. The first was red before the fix; both go red if a\ndrawn view finishes on its early end alone. ADR 0068 amended.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SJBK2SEQ79FHMWW35SZ7Z5\nPurlis-Persona: steward\n\n* [DEBUG-8537] trace how a dropped runner link reaches a browser view, and loop B1's drop\n\nTemporary: removed before review.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SJBK2SEQ79FHMWW35SZ7Z5\nPurlis-Persona: steward\n\n* [DEBUG-8537] 25 drops with varied gaps; trace every dim, the relay's link words and the view's history\n\nTemporary: removed before review.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SJBK2SEQ79FHMWW35SZ7Z5\nPurlis-Persona: steward\n\n* Take out #8537's trace of a dropped link: two drop runs on the parity job did not reproduce the flake\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SJBK2SEQ79FHMWW35SZ7Z5\nPurlis-Persona: steward\n\n* RED (#8537): a dropped link is dated after kill is reaped, later than what the window is told of it\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SJBK2SEQ79FHMWW35SZ7Z5\nPurlis-Persona: steward\n\n* A dropped link is dated before kill ends it, so the view's Reconnecting is never read as before the drop (#8537)\n\nB1 failed at exactly its quiet limit, twice, while the link-down path itself\ntold the view about 11 ms after the kill was sent (31 of 31 traced drops on the\nparity job). the_link_drops dated the drop only once kill was reaped. On a\nloaded runner the Reconnecting came before that date, told_since(dropped) left\nit out, and a dimmed view is never told again. The drop is now dated before\nkill runs. No wait is changed.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SJBK2SEQ79FHMWW35SZ7Z5\nPurlis-Persona: steward\n\n* Say what MOST_EARLY_VIEW_ENDS holds and why a drop is dated before kill without a measured figure (review of #8535, #8537)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SJBK2SEQ79FHMWW35SZ7Z5\nPurlis-Persona: steward\n\n* Past the most early view ends the oldest goes, and a drop's whole dating path is pinned (review of #8535, #8537)\n\n- At MOST_EARLY_VIEW_ENDS the window lets the oldest early end go\n  (BTreeSet::pop_first), not all of them, so an end whose attach's answer is still on\n  its way is kept. A view's number on a link only grows. A test covers it.\n- the_link_drops dates through its_ssh_dies(ssh, kill), and the test drives that same\n  function, so dating after the kill fails it.\n- ADR 0068's 2026-12-02 amendment: D-8535-1 says when a kept end is let go, so it agrees\n  with D-8535-3, which now names the failed-watch case. D-8535-2 cites #8594's D-8488-5.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SJBK2SEQ79FHMWW35SZ7Z5\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T08:01:19Z",
          "tree_id": "8ac151fe7fd7d32ca8a8830ff02fb626671a8e00",
          "url": "https://github.com/purlis/purlis/commit/9e6f39979312dfba473dfa0a43a2b7e0749c71f8"
        },
        "date": 1796203388057,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 42, 41, 40, 43, 41, 42, 42, 40, 43 ms; worst 45 ms; commit 9e6f39979312dfba473dfa0a43a2b7e0749c71f8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 44, 43, 44, 44, 43, 44, 46, 42, 43 ms; worst 55 ms; commit 9e6f39979312dfba473dfa0a43a2b7e0749c71f8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 51, 50, 50, 51, 59, 50, 54, 54, 48 ms; worst 59 ms; commit 9e6f39979312dfba473dfa0a43a2b7e0749c71f8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 51, 49, 46, 51, 66, 48, 67, 49, 51 ms; worst 67 ms; commit 9e6f39979312dfba473dfa0a43a2b7e0749c71f8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 46, 39, 40, 39, 39, 41, 40, 42, 42 ms; worst 46 ms; commit 9e6f39979312dfba473dfa0a43a2b7e0749c71f8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 42, 43, 39, 40, 37, 40, 39, 38, 41 ms; worst 43 ms; commit 9e6f39979312dfba473dfa0a43a2b7e0749c71f8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 41, 41, 44, 43, 43, 42, 44, 43, 45 ms; worst 45 ms; commit 9e6f39979312dfba473dfa0a43a2b7e0749c71f8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 32, 38, 43, 42, 44, 40, 43, 39, 43 ms; worst 44 ms; commit 9e6f39979312dfba473dfa0a43a2b7e0749c71f8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "0f6aff8df32529fdaffd048152ce9548ce90dcc9",
          "message": "Main fix: a relayed view's end before its last byte (#8594)\n\n* Main fix: a relayed view's end before its last byte (#8488)\n\n#8523's race test asserted the window reads a view's last byte before its\nend, and failed in #8547's merge group. The link keeps no order across its\nstreams: yamux 0.14 gives each stream a queue of its own, drained through a\nSelectAll, and a stream's shutdown returns once its close is queued. A probe\n(a pause after the relay's shutdown) took the red rate under load from 7/24\nto 0/24: the relay hands the end on in order, and the link reorders it.\n\nLooping also found a real loss, about one attach in ten thousand: the relay\nread the attach's answer and the view's end before the view's stream, told\nthe end, and the stream that came after it parked for a view nobody would\nanswer, so the window never got it. An answered view's end now also waits\nfor its stream to come (a host opens it before it answers), for PARKED_FOR\nat most, and for none once the link accepts no more streams.\n\nThe test now asserts what holds: each attach gets the whole last screen and\nits end, in either order. relay::tests pins the new wait. D-8488-5 records\nboth.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SK626DADF08NX82XKEZ60H\nPurlis-Persona: steward\n\n* A link that ended holds no view's end for a stream that never comes (#8488)\n\nFrom the review of #8594: join_views returned when the link's ends closed\nwithout saying no more streams come, so an answered view whose stream\nnever came held its end for PARKED_FOR while its acceptor had not yet\nfailed, and a carry-over meanwhile told it Closed instead of how it ended.\nIt now calls streams_ended() first; a join_views test with the acceptor\nstill open was seen red without it.\n\nAlso: is_of wakes the waiting ends when it lowers the unread count, as\nSettling's drop does, since an end of another view may wait on that alone.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SK626DADF08NX82XKEZ60H\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T08:18:59Z",
          "tree_id": "2e5bac9e385a21101f98580ff43ea2f2a3f13209",
          "url": "https://github.com/purlis/purlis/commit/0f6aff8df32529fdaffd048152ce9548ce90dcc9"
        },
        "date": 1796204072603,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 39, 42, 37, 38, 44, 41, 40, 39, 45 ms; worst 45 ms; commit 0f6aff8df32529fdaffd048152ce9548ce90dcc9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 46, 41, 44, 41, 43, 45, 43, 43, 42 ms; worst 55 ms; commit 0f6aff8df32529fdaffd048152ce9548ce90dcc9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 51, 47, 51, 66, 52, 46, 50, 51, 50 ms; worst 66 ms; commit 0f6aff8df32529fdaffd048152ce9548ce90dcc9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 49, 51, 47, 50, 59, 47, 51, 50, 49 ms; worst 59 ms; commit 0f6aff8df32529fdaffd048152ce9548ce90dcc9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 39, 42, 40, 37, 37, 45, 41, 39, 43 ms; worst 48 ms; commit 0f6aff8df32529fdaffd048152ce9548ce90dcc9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 40, 39, 38, 39, 39, 39, 39, 38, 39 ms; worst 40 ms; commit 0f6aff8df32529fdaffd048152ce9548ce90dcc9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 41, 42, 44, 43, 42, 45, 41, 43 ms; worst 46 ms; commit 0f6aff8df32529fdaffd048152ce9548ce90dcc9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 34, 40, 42, 42, 42, 38, 47, 43, 41 ms; worst 58 ms; commit 0f6aff8df32529fdaffd048152ce9548ce90dcc9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "d29c2e4d85f52a1f6b3c032e02e37739af47d762",
          "message": "A Cancel after a start's send has all gone waits for the runner's answer (#8527) (#8547)\n\n* A Cancel after a start's send has all gone waits for the runner's answer (#8527)\n\nOnce every byte of a send has gone, the runner has the whole of it and takes it whatever the\nwindow does, so a Cancel no longer aborts the transfer: it waits for the runner's answer, at most\nthe wait for any answer (ANSWER_WITHIN), and keeps it, its code_send line done. With no answer by\nthen it is said as a Cancel after the code had all gone, which the runner may have taken\n(Cancelled::AfterItAllWent), its line gave_up, never cancelled. A Cancel before the last byte still\nends the send at once (#8496). Recorded in ADR 0078's amendment of 2026-12-01.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RS7ZS1PGXVNDTQNAQMAGCD\nPurlis-Persona: steward\n\n* Review of #8547: a last byte that goes as Cancel is seen counts as gone, and the pool's answer wait bounds the wait (#8527)\n\nA Cancel that stops a transfer mid-way through its last byte re-reads whether every byte went once\nit has stopped, and says so: the runner may take that send. The wait after the last byte is the\npool's answer wait (answer_within), and running out of it is said in that limit's words, kept for\nthe attempt. The send's outer bound grows by that wait. The test runner that never answers is let\ngo of as the test ends, not after 10 seconds.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8RS7ZS1PGXVNDTQNAQMAGCD\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T09:00:56Z",
          "tree_id": "194da753963e546e57c17d04b1c6d29bb19aec26",
          "url": "https://github.com/purlis/purlis/commit/d29c2e4d85f52a1f6b3c032e02e37739af47d762"
        },
        "date": 1796207202276,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 40, 40, 43, 39, 41, 41, 40, 41, 42 ms; worst 50 ms; commit d29c2e4d85f52a1f6b3c032e02e37739af47d762, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 45, 43, 42, 45, 45, 43, 42, 45, 44 ms; worst 53 ms; commit d29c2e4d85f52a1f6b3c032e02e37739af47d762, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 47, 50, 64, 50, 68, 51, 66, 51, 52 ms; worst 68 ms; commit d29c2e4d85f52a1f6b3c032e02e37739af47d762, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 53, 50, 47, 54, 50, 55, 52, 54, 50 ms; worst 55 ms; commit d29c2e4d85f52a1f6b3c032e02e37739af47d762, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 43, 40, 41, 39, 38, 38, 38, 38, 41 ms; worst 44 ms; commit d29c2e4d85f52a1f6b3c032e02e37739af47d762, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 42, 43, 38, 39, 39, 40, 38, 39, 38 ms; worst 43 ms; commit d29c2e4d85f52a1f6b3c032e02e37739af47d762, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 36, 43, 39, 43, 43, 43, 45, 42, 42 ms; worst 45 ms; commit d29c2e4d85f52a1f6b3c032e02e37739af47d762, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 35, 42, 42, 42, 44, 41, 47, 39, 43 ms; worst 47 ms; commit d29c2e4d85f52a1f6b3c032e02e37739af47d762, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "23a02fe63788b081b53b886c2f3d66c9d0a0466b",
          "message": "A clone's extra credential helper no longer stops a chat's commit (#8538) (#8628)\n\n* A clone's extra credential helper no longer stops a chat's commit (#8538)\n\nA commit, and a branch folder's rebase or merge gone on or put back,\nreach no network: they are now checked with Reaches::Local, which\nrefuses no credential helper, and run with credential.helper= reset on\nthe command line, so no helper a clone names ever runs for a chat.\n\nA network operation still refuses a helper that is not the policy's,\nand now names the exact line and its file, and says to remove only that\nline. The real gh or glab by its absolute path (as glab auth setup-git\nwrites it) counts as the policy's helper, only where it is the binary\nfind_cli answers, owned as a program, and outside every folder a chat\ncan write.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S9YVTGGCWMQXP594V96R0W\nPurlis-Persona: steward\n\n* No test runs a real forge CLI as a credential helper (#8575 round 2)\n\nThe local-operation test proved its helper runs with an unreset\n`git credential fill` against a clone that also named\n`!gh auth git-credential`. On a Linux runner that ran the real\n/usr/bin/gh, whose keyring lookup reached the user bus and left a\nsocket-activated session dbus-daemon running past the tests.\n\nThe control step now sees the test's own helper alone, checked by a\nguard that isolated git reads no system or global config and that\nevery helper is the test's own; the forge lines are added only for the\nreset step.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8TPBPBVHTSJPEX5PXQXMM5H\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T09:43:56Z",
          "tree_id": "47e6e4375bc73d94e3fd2a47b9c8a8edfba2078b",
          "url": "https://github.com/purlis/purlis/commit/23a02fe63788b081b53b886c2f3d66c9d0a0466b"
        },
        "date": 1796209302278,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 43, 41, 41, 42, 38, 41, 43, 42 ms; worst 46 ms; commit 23a02fe63788b081b53b886c2f3d66c9d0a0466b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 45, 42, 45, 43, 43, 44, 43, 43, 43 ms; worst 57 ms; commit 23a02fe63788b081b53b886c2f3d66c9d0a0466b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 50, 48, 49, 51, 58, 51, 50, 52, 47 ms; worst 58 ms; commit 23a02fe63788b081b53b886c2f3d66c9d0a0466b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 46, 51, 46, 51, 66, 49, 51, 49, 50 ms; worst 66 ms; commit 23a02fe63788b081b53b886c2f3d66c9d0a0466b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 43, 42, 39, 37, 38, 39, 38, 37, 43 ms; worst 45 ms; commit 23a02fe63788b081b53b886c2f3d66c9d0a0466b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 42, 40, 37, 39, 39, 42, 40, 41, 40 ms; worst 42 ms; commit 23a02fe63788b081b53b886c2f3d66c9d0a0466b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 44, 41, 41, 43, 43, 42, 42, 49 ms; worst 49 ms; commit 23a02fe63788b081b53b886c2f3d66c9d0a0466b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 36, 39, 44, 39, 43, 41, 38, 40, 44 ms; worst 57 ms; commit 23a02fe63788b081b53b886c2f3d66c9d0a0466b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "88a74a4dda1415383b71abba6381fdc6e5d9141d",
          "message": "Repos view A2.2: steps 1-6 and 12-15 remove a finished folder under the claims lock (#8142) (#8633)\n\n* A2.2 (#8142): the tests of removal under the claims lock, against stubbed steps\n\nRed first: every R-ID test below, with the behaviour it tests stubbed out in\nthe code (each stub is marked STUB(R-...)), so each fails here for its own\nreason; the next commit restores the steps.\n\n- R-113: steps 2-5 start no process and ask no host (spy over the claims\n  lock); a foreign lock kept with its reason; an open marker refuses.\n- R-114 step 6: a holder, task, link, unreadable task record, or unknown\n  who-is-open found after the mark releases it.\n- R-582: step 12 clears its own registration alone.\n- R-583: each branch outcome recorded; a Restore ends a pending delete.\n- R-117: a crash in steps 14 and 15 rolls forward once.\n- R-132: ten concurrent removals all finish.\n- R-532/R-480: the claims lock is held over no process.\n- R-070: a chat opening after the first read keeps the folder.\n- R-060: every removal path takes the mark, the line and the hidden ref.\n- R-526: torn and foreign lines in the records step 12-15 read.\n- Fail closed: unknown holder, NotAnswered, unreadable record, mark lock\n  held by another.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TD2D87V1AYDFWXGBP2E039\nPurlis-Persona: steward\n\n* A2.2 (#8142): steps 1-6 and 12-15 remove a finished folder under the claims lock\n\nRestores every step the previous commit stubbed, so its tests go green:\n\n- Steps 2-5 hold the workspace's claims lock (piececlaim::locked_for)\n  over one small read and one append: the claim holder read against who was\n  open before the lock, the open marker looked for, the mark's lock and\n  marked. No process and no host call inside it (counted by a window\n  at the lock's take and release, and a host-call counter on the open-chat\n  seam). A registration git locked for another reason is kept with it.\n- Step 6 reads who is open, the claim, the task record and the links again\n  in place; any hit ends the mark released.\n- Steps 7-11 are A3b's: today's guarded removal stands in, in its checked\n  folder.\n- Steps 12-15 read before they write: its own registration unlocked and\n  cleared alone, the branch by the one delete function with its outcome\n  (now with pending), the Removed line, then removed in the piece log\n  (reason: the mark id), the intent record and the marker. The next run of\n  this process rolls forward a mark it owns and retries a pending delete\n  unless a Restore began, until the mark expires.\n- The terminal's remove and a chat's brokered remove write the branch\n  outcome and the Removed line, and keep a deleted branch under the\n  mark's hidden ref.\n- R-132's gate is relative: no run waits half as long as the quickest\n  whole run (red at 4.9 s against 2.0 s with the lock held over the\n  delete). Its runs are timed through forge::budget's clock.\n- plane-format.md: pending, the restore record A2.2 reads, the piece log\n  reason, the claims lock's span. A changelog fragment.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TD2D87V1AYDFWXGBP2E039\nPurlis-Persona: steward\n\n* A2.2 (#8142): what the review of the removal found\n\n- A brokered run's steps 12-15 run inside the checked clone with the run's\n  isolation, and a chat's brokered Remove marks, removes and ends inside\n  its checked folder: no git of a chat's ask runs unpinned.\n- The roll-forward is decided by the mark's lock alone, never its writer's\n  pid (plane-format's liveness rule), so a mark a prune or an app left\n  after its branch line is finished by the next run.\n- A registration step 12 cannot clear keeps the branch, saying why, and the\n  removal is still recorded, never lost.\n- The terminal's and the broker's mark are taken under the claims lock and\n  refuse a folder whose open marker stands.\n- A chat's removal claims its folder after step 6, its holder judged and\n  its claim appended in one window of the claims lock (piececlaim's\n  take_for_removal and let_go, shared with piececlaim::removing), and lets\n  it go when the removal ends.\n- A mark whose removed is written only lets go of its own marker; it is\n  never finished again.\n\nEach new test was seen red against its fix taken out.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TD2D87V1AYDFWXGBP2E039\nPurlis-Persona: steward\n\n* A2.2 (#8142): the tests of a line before git acts, against stubs\n\n- a_crash_or_a_full_disk_after_git_removes_the_folder_is_rolled_forward:\n  the sweep's removal with its branch line failing (a crash, a full\n  disk), its git_removing line refused, and the terminal's stopped\n  after git removed the folder or refused its line.\n- a_mark_that_stopped_at_git_removing_is_finished_or_released_by_where_its_folder_is.\n- the_pending_delete_retry_runs_in_the_checked_clone_as_the_other_brokered_steps_do.\n- every_removal_path_takes_the_mark_the_line_and_the_hidden_ref now\n  wants git_removing on all five paths.\n\nThe git_removing step kind, Memory::full_disk_at, and Marking::removing\ntaking now and answering a Result are here, the line itself STUB'd (not\nwritten), so each test is red for its own reason. The next commit writes\nit.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TD2D87V1AYDFWXGBP2E039\nPurlis-Persona: steward\n\n* A2.2 (#8142): a git_removing line before git acts; the pending-delete retry in the checked clone\n\n- Every removal path writes git_removing before today's guarded removal\n  runs git: the sweep's, the terminal's and a chat's brokered one\n  (Marking::removing). Where it cannot be written, git is not run. A mark\n  past it is never released by recovery: the next run that can take its\n  lock finishes it from step 12 where its folder is gone, releases it\n  where the folder stands, and leaves it where that cannot be told. A\n  failed git removal is decided the same way, as is Marking::ended.\n- The pending-delete retry runs in the checked clone, as the other\n  brokered steps do.\n- Step 6 reads the task record and the links first, the holder last.\n- A full disk in steps 12 to 15 fails the removal as DiskFull, not Git.\n- piececlaim's let_go writes released only under the claims lock.\n- ten_concurrent_removals_all_finish asserts counts (git started, none\n  under the claims lock), not a wall-clock bound.\n- The step-6 arrival tests bring a task or a link as marked is written,\n  now that who is open is read last.\n- plane-format.md names git_removing and what reads it.\n\nRed first: fa7b179 (and each nit's test, seen red before its fix).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TD2D87V1AYDFWXGBP2E039\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T10:02:44Z",
          "tree_id": "7b48727e6dc50ad7c6dcd67c6e468f2ca2d1aa6b",
          "url": "https://github.com/purlis/purlis/commit/88a74a4dda1415383b71abba6381fdc6e5d9141d"
        },
        "date": 1796210967136,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 43, 42, 36, 39, 38, 41, 43, 43, 44 ms; worst 59 ms; commit 88a74a4dda1415383b71abba6381fdc6e5d9141d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 45, 45, 43, 43, 41, 44, 45, 42, 43 ms; worst 55 ms; commit 88a74a4dda1415383b71abba6381fdc6e5d9141d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 50, 51, 57, 52, 51, 52, 50, 52, 50 ms; worst 57 ms; commit 88a74a4dda1415383b71abba6381fdc6e5d9141d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 52, 48, 48, 52, 51, 51, 48, 53, 47 ms; worst 53 ms; commit 88a74a4dda1415383b71abba6381fdc6e5d9141d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 39, 40, 39, 39, 40, 39, 38, 39, 44 ms; worst 44 ms; commit 88a74a4dda1415383b71abba6381fdc6e5d9141d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 40, 34, 39, 38, 39, 38, 39, 38 ms; worst 40 ms; commit 88a74a4dda1415383b71abba6381fdc6e5d9141d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 41, 43, 42, 44, 42, 48, 43, 46 ms; worst 48 ms; commit 88a74a4dda1415383b71abba6381fdc6e5d9141d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 43, 41, 42, 40, 42, 41, 43, 42, 42 ms; worst 57 ms; commit 88a74a4dda1415383b71abba6381fdc6e5d9141d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "47a3f2b57ee30f2264a312010dd608ab2dc96544",
          "message": "Forge route: carry read-only requests scoped to a chat's own repo, and say why a GraphQL read is refused (#8642)\n\n* Forge route: carry read-only requests scoped to a chat's own repo, and say why a GraphQL read is refused (#8569, #8618, #8619, #8621, #8622, #8624)\n\n- A compare whose branch holds a slash is read (sides are everything after compare/).\n- GET /search/commits is read as /search/issues is: only q scoped by one repo: to the chat's repo.\n- PullRequest.timelineItems is on the GraphQL tables with only the merge-queue events;\n  REST issues/{n}/timeline and /events stay off (cross-references carry other repos' issues).\n- A field not on the tables is GraphqlFieldNotCarried, with advice; GraphqlOtherRepo only where\n  another repo is involved (REACHES_OUT, or under a name-only reference type).\n- An argument or input key given twice is refused as GraphqlParse (#8418).\n- ADR 0128 amendment of 2026-12-02 and a changelog fragment.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TQ6C4GC600C3EBZTT88531\nPurlis-Persona: steward\n\n* A byte-order mark between a key and its colon no longer hides a duplicate GraphQL key (#8418, review of #8636)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T10:52:32Z",
          "tree_id": "02ece9ff34737b08f0315310d71cd3f3cbbe63e6",
          "url": "https://github.com/purlis/purlis/commit/47a3f2b57ee30f2264a312010dd608ab2dc96544"
        },
        "date": 1796212301510,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 42, 43, 43, 40, 42, 39, 44, 39, 45 ms; worst 59 ms; commit 47a3f2b57ee30f2264a312010dd608ab2dc96544, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 46, 42, 43, 45, 43, 43, 44, 44, 44 ms; worst 55 ms; commit 47a3f2b57ee30f2264a312010dd608ab2dc96544, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 51, 47, 52, 65, 52, 46, 51, 67, 51 ms; worst 67 ms; commit 47a3f2b57ee30f2264a312010dd608ab2dc96544, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 48, 50, 49, 50, 58, 47, 50, 50, 54 ms; worst 58 ms; commit 47a3f2b57ee30f2264a312010dd608ab2dc96544, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 42, 38, 39, 38, 39, 43, 41, 41, 38 ms; worst 47 ms; commit 47a3f2b57ee30f2264a312010dd608ab2dc96544, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 40, 40, 37, 41, 39, 39, 40, 39, 39 ms; worst 42 ms; commit 47a3f2b57ee30f2264a312010dd608ab2dc96544, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 41, 42, 43, 41, 45, 40, 43, 40, 45 ms; worst 45 ms; commit 47a3f2b57ee30f2264a312010dd608ab2dc96544, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 36, 43, 41, 44, 43, 39, 42, 44, 41 ms; worst 44 ms; commit 47a3f2b57ee30f2264a312010dd608ab2dc96544, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "2eb82beccb1c57feceb71bcb9dc600b15bf11d19",
          "message": "Runners: a left-behind mark after its home is removed: the open window, a missing file, a reused home name (#8581) (#8599)\n\n* Runners: a launch judges a chat's left-behind mark against the runners left behind (#8531)\n\nRed step: the core drops a mark whose home runners-left.json no longer\nholds; the app still says every home is held, so the two-launch test\nfails in CI before the wiring.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S7HZZ96Z62APD7H0SPFHNN\nPurlis-Persona: steward\n\n* Runners: a launch drops the home of a left-behind mark that runners-left.json no longer holds (#8531)\n\nGreen step: restored::begin asks runners::left::holds_home of each\nmarked chat's home, so a chat whose runner's home was removed comes\nback ended with its runner.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8S7HZZ96Z62APD7H0SPFHNN\nPurlis-Persona: steward\n\n* A missing runners-left.json never drops a chat's left-behind mark (#8581)\n\nholds_home read a missing file as an empty list, so a launch found\nSome(false) and dropped the home for good. --remove writes an empty\nlist and never deletes the file, so no file means a config folder\nwiped or swapped: now unknown (None), and the mark stands.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHY4CWC9C1630EZP66RKNR\nPurlis-Persona: steward\n\n* A left-behind mark names its container, so a reused home name never holds it (#8581)\n\n--remove forgets a runner, so its pool's own name is free again, and a\nnew runner of that pool left behind in turn has a home volume of the\nsame name holding another conversation. The mark now records the id of\nthe container the runner was left behind in (chats[].left_behind_container),\nand a launch reads it as still left behind only where a runner left\nbehind has both that home and that container. A mark written before\nthe field is judged by its home alone, as before.\n\nChosen over avoiding the name at naming: what a chat's mark names lives\nin every project's reopen.json, which the core cannot all reach when it\nnames a runner; a container id is unique whatever the name.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHY4CWC9C1630EZP66RKNR\nPurlis-Persona: steward\n\n* An open window stops naming a left-behind home once --remove removed it (#8581)\n\npurlis pool left-behind --remove is a CLI command and tells the app\nnothing. Chosen way: the app judges a chat's left-behind mark against\nrunners-left.json each time the window reads it (chat_lost_with_the_host,\nand unresumable for a restart's refusal), and the window asks that read\nagain as it comes back into focus, besides as the pane is shown. A\nremoved home then reads as ended with its runner, with no home named.\n\nNot a watcher on the machine store: none exists, and one for a rare CLI\nact is more machinery than a read of one small file when the person is\nback. The record keeps its mark until the next launch drops it, as\n#8531 does. windowAsks' baseline: a focus asks the shown pane's read once.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHY4CWC9C1630EZP66RKNR\nPurlis-Persona: steward\n\n* Changelog fragment for #8581\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHY4CWC9C1630EZP66RKNR\nPurlis-Persona: steward\n\n* Rewrap holds_home's doc comment to the line limit (#8581)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHY4CWC9C1630EZP66RKNR\nPurlis-Persona: steward\n\n* A runner left behind while the window is open is judged by its container too (#8581)\n\nReview of the branch: the window's own left-behind path (a link ended\noff its runner, a lost chat told its runner was left behind) kept only\nthe home, so in-window judging fell back to the home name. Its host now\nkeeps the container beside the home (lost_left_behind_container), and\nChats::left_behind_container prefers it to the record's. Also: Left::container,\na plainer name for the pane's read, and runners-left.json's row says it\nis never deleted, which holds_home relies on.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHY4CWC9C1630EZP66RKNR\nPurlis-Persona: steward\n\n* Drop the copy of holds_home the merge of main kept beside this branch's (#8581)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHY4CWC9C1630EZP66RKNR\nPurlis-Persona: steward\n\n* Red on purpose: pin the in-window left-behind decision with a test, decision reverted (#8581)\n\nInstruction 398: nothing pinned b6749ee6's in-window judgement. This commit adds\nthe test and reverts the decision, to see it fail in CI; the next restores it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHY4CWC9C1630EZP66RKNR\nPurlis-Persona: steward\n\n* Restore the in-window left-behind decision, and judge a mark's home only where it is asked (#8581)\n\nThe test a4f0dd4d added failed in CI with the decision reverted\n(restoring.rs:842: left Some(RunnerLeftBehind), right Some(RunnerGone)); this\nputs it back. Review nit (instruction 398): unresumable reads runners-left.json\nfor a launch's mark only in the arm that needs it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SHY4CWC9C1630EZP66RKNR\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T11:49:17Z",
          "tree_id": "599191872b350635132de68464d187d35398303f",
          "url": "https://github.com/purlis/purlis/commit/2eb82beccb1c57feceb71bcb9dc600b15bf11d19"
        },
        "date": 1796216367111,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 43, 38, 40, 40, 41, 43, 55, 50 ms; worst 55 ms; commit 2eb82beccb1c57feceb71bcb9dc600b15bf11d19, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 45, 43, 57, 44, 43, 42, 44, 42, 44 ms; worst 57 ms; commit 2eb82beccb1c57feceb71bcb9dc600b15bf11d19, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 50, 50, 48, 50, 59, 51, 52, 50, 50 ms; worst 59 ms; commit 2eb82beccb1c57feceb71bcb9dc600b15bf11d19, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 51, 47, 46, 51, 65, 50, 45, 50, 50 ms; worst 65 ms; commit 2eb82beccb1c57feceb71bcb9dc600b15bf11d19, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 42, 42, 43, 42, 43, 37, 55, 40, 44 ms; worst 55 ms; commit 2eb82beccb1c57feceb71bcb9dc600b15bf11d19, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 38, 40, 39, 40, 39, 41, 38, 38, 37 ms; worst 41 ms; commit 2eb82beccb1c57feceb71bcb9dc600b15bf11d19, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 44, 42, 44, 42, 45, 43, 44, 41, 43 ms; worst 47 ms; commit 2eb82beccb1c57feceb71bcb9dc600b15bf11d19, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 34, 41, 48, 40, 43, 41, 44, 41, 43 ms; worst 58 ms; commit 2eb82beccb1c57feceb71bcb9dc600b15bf11d19, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "7a7b4c40106293a7ef2f09a63080db352ede4686",
          "message": "Relay: a stream that never says its header is let go of after PARKED_FOR (#8539) (#8646)\n\njoin_one read a view stream's kind byte and header with no deadline, so a\nstream that stalled before identifying itself stayed unread (Joins::unread)\nfor as long as it was open, holding every view's end on its link for\nPARKED_FOR each. The kind and header (view or code) are now read under one\ndeadline, PARKED_FOR from acceptance; past it the stream and its Settling\ndrop and waiting ends are woken. PARKED_FOR is reused, not a new limit:\nit is the link's deadline for hearing nothing and already bounds every\nother wait of a view's stream. D-8539-1 records the choice.\n\nrelay::tests: a stream that stalls after one byte is let go of at\nPARKED_FOR and an end said halfway is told then (seen red: told 15 s late\nbefore); a header finished 1 ms inside the bound still joins.\n\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8V137YHAYDWAM4NWDNAG6VW\nPurlis-Persona: steward\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T11:49:20Z",
          "tree_id": "27d0d866307870e6cee1913e094d933d4215df55",
          "url": "https://github.com/purlis/purlis/commit/7a7b4c40106293a7ef2f09a63080db352ede4686"
        },
        "date": 1796217840728,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 45, 42, 39, 39, 39, 39, 41, 39, 38 ms; worst 46 ms; commit 7a7b4c40106293a7ef2f09a63080db352ede4686, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 45, 44, 44, 43, 42, 45, 43, 42, 46 ms; worst 54 ms; commit 7a7b4c40106293a7ef2f09a63080db352ede4686, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 51, 47, 50, 65, 52, 48, 50, 52, 51 ms; worst 65 ms; commit 7a7b4c40106293a7ef2f09a63080db352ede4686, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 49, 51, 46, 50, 58, 47, 51, 49, 49 ms; worst 58 ms; commit 7a7b4c40106293a7ef2f09a63080db352ede4686, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 42, 41, 38, 54, 41, 40, 42, 41, 40 ms; worst 54 ms; commit 7a7b4c40106293a7ef2f09a63080db352ede4686, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 41, 40, 38, 40, 39, 40, 37, 38, 39 ms; worst 41 ms; commit 7a7b4c40106293a7ef2f09a63080db352ede4686, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 39, 42, 41, 44, 42, 43, 42, 44, 42 ms; worst 45 ms; commit 7a7b4c40106293a7ef2f09a63080db352ede4686, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 47, 39, 39, 44, 42, 40, 40, 44, 40 ms; worst 47 ms; commit 7a7b4c40106293a7ef2f09a63080db352ede4686, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "b1335f827d6c3c7f4895f7da7ea027df1657a926",
          "message": "A chat runs a listed workflow on its own branch; a dropped one is refused at once (#8381) (#8641)\n\n* A chat runs an existing workflow on a branch it owns (#8381)\n\nGitHub's workflow_dispatch (POST actions/workflows/{id|file}/dispatches)\nwas refused as administration. By the person's ruling of 2026-12-01 it is\ncarried only when the body's ref is a branch the chat owns, decided as\nupdate-branch decides a head: the forge's tip now equals the chat's\nowned-tip record, or the chat holds the branch in a folder of its own\n(held-head rule). The default branch, a protected branch, a fork, a tag,\na SHA and a missing ref are each refused, and Refusal::WorkflowDispatch\nnames which. Inputs pass through unchanged. repository_dispatch stays\nadministration; GitLab's pipeline trigger is refused as a separate\nquestion and still counted as a request purlis doesn't carry.\n\nObjectRepo gains branch_tip, answered in the app by GraphQL ref lookup,\nfail closed. Class::WorkflowDispatch is the M81 ci.dispatch operation.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8RJR22YCM2GSVDAGG6496ZJ\nPurlis-Persona: steward\n\n* Only workflows the project lists may be dispatched; send the ref as refs/heads/<branch> (#8381)\n\nA chat's workflow_dispatch is carried only for a workflow named by file in the\nproject's committed [workflow_dispatch] list for that repo, read as [policy] is:\nfrom HEAD, and never more than the person accepted (an addition waits for the\npress). A numeric workflow id, and a name with a slash, an encoded slash or ..,\nare refused. The ref is forwarded as refs/heads/<branch> (review notes N1, N2).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SED2W13PC3QGQPD69FTZ2D\nPurlis-Persona: steward\n\n* fmt, and a test that puts policy = 3 at the top level (#8381)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SED2W13PC3QGQPD69FTZ2D\nPurlis-Persona: steward\n\n* A workflow dropped from the list is refused at the next dispatch, in a running chat too (#8381)\n\nThe route read [workflow_dispatch] once when a chat started and froze it in\nAllowedRepo, so a chat already running could still dispatch a workflow the\nperson had dropped. The proxy now asks a DispatchableWorkflows source at\nevery dispatch, as it asks tips, the pin and the merge stance; the app backs\nit with enforcement::dispatchable_workflows_in_force, which fails closed.\n\nAlso: the table is [workflow_dispatch] in the docs comments; examples use\nstories.yml (ci.yml has no workflow_dispatch trigger); plane-format and the\nADR say inputs pass through and dispatch-only jobs need reading too; Missing\nand GitLab get refusal words of their own.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TWWFD9XRD3R7XP6KF6S8QB\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T12:29:41Z",
          "tree_id": "0791a36fc67a5f7c1ef9a031cf71a64ac81cd47d",
          "url": "https://github.com/purlis/purlis/commit/b1335f827d6c3c7f4895f7da7ea027df1657a926"
        },
        "date": 1796220425164,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 43, 41, 37, 39, 42, 41, 39, 38, 44 ms; worst 59 ms; commit b1335f827d6c3c7f4895f7da7ea027df1657a926, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 46, 43, 44, 43, 45, 43, 43, 44, 44 ms; worst 54 ms; commit b1335f827d6c3c7f4895f7da7ea027df1657a926, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 51, 47, 51, 48, 52, 45, 52, 67, 51 ms; worst 67 ms; commit b1335f827d6c3c7f4895f7da7ea027df1657a926, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 54, 51, 48, 49, 51, 49, 49, 52, 54 ms; worst 54 ms; commit b1335f827d6c3c7f4895f7da7ea027df1657a926, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 42, 44, 40, 43, 41, 43, 41, 41 ms; worst 46 ms; commit b1335f827d6c3c7f4895f7da7ea027df1657a926, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 39, 38, 37, 39, 38, 38, 38, 37 ms; worst 40 ms; commit b1335f827d6c3c7f4895f7da7ea027df1657a926, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 42, 39, 45, 39, 44, 42, 44, 39, 44 ms; worst 45 ms; commit b1335f827d6c3c7f4895f7da7ea027df1657a926, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 38, 43, 42, 43, 42, 40, 42, 46, 41 ms; worst 46 ms; commit b1335f827d6c3c7f4895f7da7ea027df1657a926, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "952fa4d417b8e72f83e3c5b0f80c3d75c742da7c",
          "message": "worktree update round 4: base_ref reads refs in-process and exactly (closes #8632) (#8648)\n\n* worktree update: red tests for --continue taking the whole resolution (#8364) and a remote-only base (#8365)\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYXDQ5ZD7QG654JYK79F6N\nPurlis-Persona: steward\n\n* worktree update: --continue commits the whole resolution and takes -m/-F (#8364); a remote-only base is accepted (#8365)\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYXDQ5ZD7QG654JYK79F6N\nPurlis-Persona: steward\n\n* worktree update: the tool takes a merge message, untracked files named are capped, changelog fragment\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYXDQ5ZD7QG654JYK79F6N\nPurlis-Persona: steward\n\n* worktree update: stage_the_resolution stays private, comment says where a refusal puts files back\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8PYXDQ5ZD7QG654JYK79F6N\nPurlis-Persona: steward\n\n* worktree update: round 2 of #8364/#8365 review fixes\n\n- A --continue merge message is checked as a brokered commit's (message_ok, trailers_ok) before anything is staged.\n- A refused non-conflicted file is put back as the index had it (PutBack::AsBefore), so a file the base added stays tracked; also on the error arms.\n- A clone the chat resumes refuses a --continue message instead of dropping it.\n- One helper (worktree::base_ref / base_branch) resolves a recorded base to refs/heads or refs/remotes; used by status, standing (reached, landed, carried), dispatchplace left_in and merged (remote prefix stripped).\n- fresh::named refuses a base check-ref-format rejects (origin/main~3).\n- tracked_changes refreshes the index first; refusals in resolved() word both rebase and merge.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SBVV046YCPK0CBCE7C29GA\nPurlis-Persona: steward\n\n* worktree update round 3 (WIP): a cut refuses a name that reads as a remote's branch; restore_rows clears every stage first; unmerged read fails closed\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SGX4FYS07J7SGPF1DBJM8Q\nPurlis-Persona: steward\n\n* worktree update round 3: --continue -m takes a message starting with '-'; the rebase path drops its unused binding; changelog names the refused branch names\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8SGX4FYS07J7SGPF1DBJM8Q\nPurlis-Persona: steward\n\n* worktree #8631 round 4: base_ref reads refs in-process and exactly, cuts refuse refs/ and case-folded remote names, the first merge fails closed (#8632)\n\nbase_ref ran a git rev-parse per folder, raising the sweep's open read to 24 processes per folder.\nIt now reads the clone's refs with gitoxide from the git directory git itself would use, pinned\nunder an isolation, and looks each ref up by its whole name, returning None where the clone has\nneither. add_vetted refuses a branch starting with refs/ and folds case against the remotes, and\npieceupdate's merge reads its conflicted files with unmerged_read.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TX02QDCG80N7EPRV88643F\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T13:07:10Z",
          "tree_id": "501d4d442a5c6a417538b3982429460379813058",
          "url": "https://github.com/purlis/purlis/commit/952fa4d417b8e72f83e3c5b0f80c3d75c742da7c"
        },
        "date": 1796221823308,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 42, 39, 39, 42, 40, 46, 41, 42, 38 ms; worst 47 ms; commit 952fa4d417b8e72f83e3c5b0f80c3d75c742da7c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 42, 45, 43, 44, 41, 41, 44, 43, 43 ms; worst 55 ms; commit 952fa4d417b8e72f83e3c5b0f80c3d75c742da7c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 65, 50, 51, 51, 53, 50, 52, 49, 52 ms; worst 65 ms; commit 952fa4d417b8e72f83e3c5b0f80c3d75c742da7c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 50, 55, 50, 47, 50, 47, 51, 47, 50 ms; worst 55 ms; commit 952fa4d417b8e72f83e3c5b0f80c3d75c742da7c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 40, 40, 37, 38, 40, 41, 39, 42 ms; worst 46 ms; commit 952fa4d417b8e72f83e3c5b0f80c3d75c742da7c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 41, 38, 40, 41, 41, 40, 38, 38, 41 ms; worst 41 ms; commit 952fa4d417b8e72f83e3c5b0f80c3d75c742da7c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 42, 44, 42, 43, 46, 50, 43, 43, 44 ms; worst 50 ms; commit 952fa4d417b8e72f83e3c5b0f80c3d75c742da7c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 35, 40, 41, 38, 45, 41, 45, 45, 43 ms; worst 58 ms; commit 952fa4d417b8e72f83e3c5b0f80c3d75c742da7c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "891274ff80853c77b05a60e262fb846ccc45ec47",
          "message": "Operator: a Pool's status is written only over the Pool as it was read (#8640) (#8656)\n\n* Operator: a Pool's status is written only over the Pool as it was read (#8640)\n\nThe pool status loop wrote a Pool's status as a merge patch worked out\nfrom the Pool as it last read it, with no precondition, so a write from an\nolder read replaced whatever was written in between: the twin of #8554.\npool_status_patch now takes the read Pool and names its resourceVersion,\nso the cluster refuses a stale write with a conflict; the watch then\nbrings the Pool as it is, and the status is worked out again from that.\nA conflict is logged at debug, since it is now expected.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V5ZVS8K088KHZ3JB4Q90RZ\nPurlis-Persona: steward\n\n* Operator: one helper names the read version on a Claim's and a Pool's status patch\n\nFrom the review of #8640: the stamping of resourceVersion was spelled two\nways, and the pool loop's conflict used a literal where CONFLICT exists. A\nPool read with no version is shown to name none.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V5ZVS8K088KHZ3JB4Q90RZ\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T14:00:04Z",
          "tree_id": "0a004d9bed80eac4b2d6bac8515756ffe5442d54",
          "url": "https://github.com/purlis/purlis/commit/891274ff80853c77b05a60e262fb846ccc45ec47"
        },
        "date": 1796222890435,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 41, 41, 42, 43, 39, 42, 43, 40 ms; worst 46 ms; commit 891274ff80853c77b05a60e262fb846ccc45ec47, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 68, 44, 46, 45, 44, 43, 42, 42, 43, 45 ms; worst 68 ms; commit 891274ff80853c77b05a60e262fb846ccc45ec47, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 51, 51, 50, 51, 50, 51, 49, 53, 54 ms; worst 54 ms; commit 891274ff80853c77b05a60e262fb846ccc45ec47, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 51, 50, 45, 52, 48, 49, 46, 52, 66 ms; worst 66 ms; commit 891274ff80853c77b05a60e262fb846ccc45ec47, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 40, 41, 37, 39, 38, 39, 39, 41 ms; worst 46 ms; commit 891274ff80853c77b05a60e262fb846ccc45ec47, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 41, 40, 39, 41, 38, 40, 40, 38, 38 ms; worst 41 ms; commit 891274ff80853c77b05a60e262fb846ccc45ec47, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 46, 41, 43, 42, 45, 41, 43, 42, 43 ms; worst 46 ms; commit 891274ff80853c77b05a60e262fb846ccc45ec47, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 35, 42, 42, 40, 42, 39, 43, 40, 43 ms; worst 58 ms; commit 891274ff80853c77b05a60e262fb846ccc45ec47, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "821ce1a5eb198fb6bef6a629505708edd31a3a69",
          "message": "A link that ends after a send's last byte says the runner may have taken it (#8550) (#8652)\n\n* A link that ends after a send's last byte says the runner may have taken it (#8550)\n\nOnce every byte of a start's code send has gone, the runner has the whole send\nand its end, so a link that ends then is said as a send the runner may have\ntaken, never \"did not reach the runner\": its code_send line reads gave_up with\nthe cause ended. This holds with or without a Cancel. A link that ends mid-send\nstill says it did not reach the runner, refused with the cause ended.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8S7JJCPFRF2N8EARNK1FHN7\nPurlis-Persona: steward\n\n* Review of #8652: a move or a send ahead the runner may have taken says so, and the answer arm is read too (#8550)\n\n- whole_if_refused hands back the NotSent, so a send ahead, a move's work\n  tree and a moving chat's conversation read 'reached' and say they went to\n  the runner whole, never that they did not reach it or did not move.\n- The send's race is a_send_ends, its select in a block of its own, so a\n  link that ends as the runner's answer after the last byte is read too.\n- A send out of its time is left out on purpose, said in the ADR amendment,\n  now dated 2026-12-02.\n- Tests: the answer arm (with a guard), a move's work, the wording of each\n  caller; test 2 orders its cut without a sleep; the cuttable link is a\n  parameter of a_link_moving_code_with.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8S7JJCPFRF2N8EARNK1FHN7\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T15:15:17Z",
          "tree_id": "fa1f4917ff104e598b7aacc948b1d7c93511220a",
          "url": "https://github.com/purlis/purlis/commit/821ce1a5eb198fb6bef6a629505708edd31a3a69"
        },
        "date": 1796227705198,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 39, 42, 40, 39, 40, 40, 41, 38, 52 ms; worst 52 ms; commit 821ce1a5eb198fb6bef6a629505708edd31a3a69, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 45, 43, 44, 41, 45, 44, 43, 43, 43 ms; worst 55 ms; commit 821ce1a5eb198fb6bef6a629505708edd31a3a69, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 51, 46, 52, 66, 51, 46, 51, 52, 49 ms; worst 66 ms; commit 821ce1a5eb198fb6bef6a629505708edd31a3a69, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 47, 50, 48, 49, 58, 46, 51, 49, 48 ms; worst 58 ms; commit 821ce1a5eb198fb6bef6a629505708edd31a3a69, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 41, 40, 40, 37, 38, 38, 38, 48 ms; worst 48 ms; commit 821ce1a5eb198fb6bef6a629505708edd31a3a69, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 39, 40, 38, 39, 39, 40, 39, 38, 38 ms; worst 40 ms; commit 821ce1a5eb198fb6bef6a629505708edd31a3a69, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 63, 41, 39, 43, 44, 44, 40, 44, 40, 43 ms; worst 63 ms; commit 821ce1a5eb198fb6bef6a629505708edd31a3a69, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 41, 44, 47, 43, 41, 40, 42, 44, 41 ms; worst 47 ms; commit 821ce1a5eb198fb6bef6a629505708edd31a3a69, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "bf87514631406e5f484ed04cdf14fc08976f8815",
          "message": "Operator: a suspended kept runner's pod template is written only over the Sandbox as it was read (#8666) (#8681)\n\n* Operator: renew_image's patch worked out by a pure renew_image_patch, and a test that it names the read resourceVersion (red, #8666)\n\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VGNZH0P954EEKC6KEAP1EQ\nPurlis-Persona: steward\n\n* Operator: a suspended kept runner's pod template is written only over the Sandbox as it was read (#8666)\n\nrenew_image_patch names the read resourceVersion through over_the_object_as_read and keeps\nthe Sandbox's uid; a conflict is a debug line and the next pass reads the Sandbox as it is.\nThe Pool status write matches a conflict with is_conflict, not inline.\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8VGNZH0P954EEKC6KEAP1EQ\nPurlis-Persona: steward\n\n* Operator: over_the_object_as_read sets the read version without replacing the patch's metadata (#8666)\n\nThe Sandbox's uid is part of the patch from the start rather than written after the version,\nso no order of the two can drop it; the test also says a Sandbox read with no version names\nnone and an unchanged one is not written, as the Pool's does.\n\nAssisted-by: claude-code\nPurlis-Chat: 01M8VGNZH0P954EEKC6KEAP1EQ\nPurlis-Persona: steward",
          "timestamp": "2026-12-02T16:20:46Z",
          "tree_id": "474f7d896edaecc86f0352b29c7fe76238335f26",
          "url": "https://github.com/purlis/purlis/commit/bf87514631406e5f484ed04cdf14fc08976f8815"
        },
        "date": 1796233654328,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 39, 41, 43, 41, 42, 41, 38, 41, 42 ms; worst 45 ms; commit bf87514631406e5f484ed04cdf14fc08976f8815, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 46, 43, 59, 44, 44, 42, 43, 43, 43 ms; worst 59 ms; commit bf87514631406e5f484ed04cdf14fc08976f8815, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 56, 46, 52, 49, 52, 50, 50, 51, 54 ms; worst 56 ms; commit bf87514631406e5f484ed04cdf14fc08976f8815, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 54, 55, 50, 49, 49, 47, 47, 51, 44 ms; worst 55 ms; commit bf87514631406e5f484ed04cdf14fc08976f8815, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 38, 54, 41, 40, 43, 40, 41, 38 ms; worst 54 ms; commit bf87514631406e5f484ed04cdf14fc08976f8815, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 39, 41, 36, 40, 38, 38, 41, 39, 41 ms; worst 41 ms; commit bf87514631406e5f484ed04cdf14fc08976f8815, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 40, 43, 44, 43, 43, 43, 39, 44 ms; worst 46 ms; commit bf87514631406e5f484ed04cdf14fc08976f8815, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 38, 40, 43, 43, 42, 40, 42, 43, 41 ms; worst 57 ms; commit bf87514631406e5f484ed04cdf14fc08976f8815, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "d2e18587719ae8831d3c46c02790db1f201e1596",
          "message": "Main fix: bump yanked pin-project-lite 0.2.17 to 0.2.19 (#8698)\n\npin-project-lite 0.2.17 was yanked upstream, so cargo deny fails every\nmerge-group run. Updated with cargo update -p pin-project-lite in both\nCargo.lock and operator/Cargo.lock.\n\n\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VY42YPHRZJC8PQ1GQC9359\nPurlis-Persona: steward\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T19:34:07Z",
          "tree_id": "2d41a262b0172e9daecd3b858e8123a95198578a",
          "url": "https://github.com/purlis/purlis/commit/d2e18587719ae8831d3c46c02790db1f201e1596"
        },
        "date": 1796244703156,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 40, 39, 43, 40, 42, 43, 39, 44 ms; worst 46 ms; commit d2e18587719ae8831d3c46c02790db1f201e1596, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 45, 42, 45, 43, 42, 45, 43, 44, 44 ms; worst 53 ms; commit d2e18587719ae8831d3c46c02790db1f201e1596, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 49, 50, 50, 51, 51, 51, 50, 52, 55 ms; worst 56 ms; commit d2e18587719ae8831d3c46c02790db1f201e1596, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 49, 51, 46, 51, 47, 49, 44, 51, 66 ms; worst 66 ms; commit d2e18587719ae8831d3c46c02790db1f201e1596, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 39, 40, 42, 44, 42, 42, 42, 39, 44 ms; worst 47 ms; commit d2e18587719ae8831d3c46c02790db1f201e1596, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 41, 41, 40, 40, 38, 36, 36, 36, 41 ms; worst 41 ms; commit d2e18587719ae8831d3c46c02790db1f201e1596, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 42, 43, 42, 44, 41, 43, 49, 42, 44 ms; worst 49 ms; commit d2e18587719ae8831d3c46c02790db1f201e1596, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 37, 38, 41, 43, 42, 39, 44, 42, 42 ms; worst 58 ms; commit d2e18587719ae8831d3c46c02790db1f201e1596, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "01bcc2c74079dbb2ec0a9e7af91931f244fddd20",
          "message": "Runners: a moved-off pool's links held for a browser or a draining runner are let go of (#8630) (#8655)\n\n* Tests for #8630: a moved-off pool's links held for a browser or a draining runner\n\nEach fails on main: the link a browser was taken back over is kept after\nit ends, a moved-off pool's browser is listed twice beside a fetch's host,\nand a draining runner's host a fetch asked during the put back keeps its\nlink. SessionHost::a_browser_ended is a no-op so far.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V61D9J91TWFA983YK8TWSQ\nPurlis-Persona: steward\n\n* Runners: a moved-off pool's links held for a browser or a draining runner are let go of (#8630)\n\n(a) The routing keeps each browser the put back took back by its program,\nand the host of the link it goes on over. The window's word of a\nbrowser's end (chatbrowsers::engine_ended) tells it too\n(SessionHost::a_browser_ended): once no browser goes on over a link, its\nhost is let go of under D-8533-2's guard. A browser heard to end during\nthe put back holds no link.\n(b) The restart notes each moved-off pool's runners it read as it asked;\nbrowsers_left reads none of them again through a fetch's host.\n(c) A fetch hands every host it made to the put back under way, one asked\nof a draining runner too, and browsers_left leaves such a host to it.\n\nADR 0068 amended (D-8630-1/2/3), changelog fragment.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V61D9J91TWFA983YK8TWSQ\nPurlis-Persona: steward\n\n* Review of #8630: a fetch's host over a browser's link, reads marked only when they found browsers\n\n- A host a fetch made after the put back, over a link a browser goes on\n  over, is kept with that browser's hosts and let go of as it ends (test:\n  a_fetchs_host_over_a_link_a_browser_was_taken_back_over_goes_as_that_browser_ends).\n- A runner the restart asked is marked read only where its read found\n  browsers, so a failed read hides none.\n- browsers_left leaves every draining host of a pool no workspace runs on\n  to the routing, whether the restart asked that pool or not.\n- BrowserOver::goes_over, clearer names, the full lock order in the doc\n  and the ADR amendment.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V61D9J91TWFA983YK8TWSQ\nPurlis-Persona: steward\n\n* Review of #8655: a browser's end reaches the routing as the window hears it, one dedupe key\n\nA test ends a taken-back browser through chatbrowsers::engine_ended on a\nheld project's chats; it fails with that call taken out. The tests mark the\ncheck that fails without the fix. Held hosts are kept without doubles by\none key. D-8630-1 names #8680 for a browser left running for want of a driver.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V61D9J91TWFA983YK8TWSQ\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T20:11:58Z",
          "tree_id": "bcde359a57acd268298ba829450b89f9ebea3b96",
          "url": "https://github.com/purlis/purlis/commit/01bcc2c74079dbb2ec0a9e7af91931f244fddd20"
        },
        "date": 1796248610969,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 43, 43, 39, 43, 41, 41, 39, 39 ms; worst 47 ms; commit 01bcc2c74079dbb2ec0a9e7af91931f244fddd20, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 46, 44, 58, 42, 43, 45, 42, 42, 44 ms; worst 58 ms; commit 01bcc2c74079dbb2ec0a9e7af91931f244fddd20, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 51, 46, 51, 51, 52, 51, 51, 51, 52 ms; worst 55 ms; commit 01bcc2c74079dbb2ec0a9e7af91931f244fddd20, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 46, 49, 50, 46, 49, 51, 51, 46, 51 ms; worst 51 ms; commit 01bcc2c74079dbb2ec0a9e7af91931f244fddd20, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 39, 40, 42, 39, 40, 40, 41, 36 ms; worst 46 ms; commit 01bcc2c74079dbb2ec0a9e7af91931f244fddd20, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 41, 41, 39, 38, 38, 39, 38, 40, 39 ms; worst 41 ms; commit 01bcc2c74079dbb2ec0a9e7af91931f244fddd20, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 42, 44, 40, 44, 42, 44, 42, 44 ms; worst 46 ms; commit 01bcc2c74079dbb2ec0a9e7af91931f244fddd20, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 33, 37, 43, 38, 43, 39, 44, 40, 43 ms; worst 57 ms; commit 01bcc2c74079dbb2ec0a9e7af91931f244fddd20, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "185501722d3fe7316297ca860cbefba95263be8e",
          "message": "Merge guard round 4: no over-refusals, linear cost, read/mapfile options by their own tables (#8643) (#8686)\n\n* Merge guard: hold a merge whose words the shell joins or splits (#7750, #7751)\n\nAn expansion of IFS splits the word it stands in, so gh${IFS}pr${IFS}merge\nran a merge the floor read as one program word. A program filled in from a\nvalue the same line sets (x=\"$(echo gh pr merge 5)\"; $x) was read as each\nCLI with no words after it, so the words the shell split off were never seen.\n\nThe floor now also reads a line with each IFS expansion spelled as a blank,\nand treats as unreadable (a merge) a program word, a find -exec program or a\ngit push word that the shell splits from a value the line may set: a name the\nline spells outside an expansion, one the shell sets itself (REPLY, _, ...),\na positional parameter, an indirect or flagged expansion, or any line that\nnames IFS or may plant a program. A value from the environment the command\nstarted with ($EDITOR notes.md, cargo test $ARGS) is read as before.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SEY7V8K3ZHM5WBCR41VHEZ\nPurlis-Persona: steward\n\n* Read what a line sets before reading its split words (#8592 round 2)\n\nThe merge guard floor now reads each name a line sets (a literal, a ref,\nor unreadable), chained through every inner line it reads, and reads a\nsegment again with those values filled in. It holds a split value it\ncannot read as a program or a wrapper word, a redirection or empty\nexpansion before the program, nested and zsh splitting forms, names in\ndecoded text, names the shell sets from the line, unquoted heredocs into\na shell, operator-carved blanks, and push options the line sets.\n\nPer the ruling on #8595, a shell whose script comes from stdin, a process\nsubstitution or a file the line writes is held unless the guard reads\nthat script (a literal echo, a printf of only %s and newlines rendered\nexactly, a quoted heredoc, a literal here-string).\n\nRemoves round 1 over-refusals: a value set to a literal is read as its\nwords, a branch or ref in a push passes, and IFS is matched as a name.\n\nCloses #7750, closes #7751, closes #8595.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TPBHWG41SXFM551NRYDS48\nPurlis-Persona: steward\n\n* Merge guard round 3: no over-refusals, linear cost, the remaining bypasses held (#8643)\n\nMust-pass: a NAME= word a program takes (make CC=$CC, docker -e T=$T, env PATH=$PATH:/x)\nsets nothing on the line; a literal value with a blank is filled in and read exactly\n(FLAGS=\"-D warnings\"; cargo clippy -- $FLAGS); a script written from a quoted heredoc and\nrun is read; xargs sh -c with a literal script is read.\n\nLinear: expansion offsets are bytes (no char_offset per expansion), literal values are\nshared (Rc) not cloned per use, readings are built left to right under a byte budget, nested\n${x${x… is read in place, names inside expansions are found in one pass.\n\nHeld: a name split across $'…'/$\"…\" or taken from a value; the #8595 shell behind\nenv/command/exec/nice/time/timeout/nohup/xargs/$SHELL/$0, subshells, compounds, >(bash),\nexec 3< <(…) and /dev/fd, BASH_ENV/ENV/ZDOTDIR and --rcfile; a file the line may write by\nany path, glob, cd or chmod; xcrun/npx before git push with an option; an unread value\nanywhere in a push word that may be an option; prompts (PS0-4, PROMPT_COMMAND, zsh's)\nset any unreadable way or as an array.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V4B90WXXFTSJPGT3YHSZBP\nPurlis-Persona: steward\n\n* Merge guard: read read/mapfile options by each builtin's own table (#8668)\n\nThe option scan took every option ending in t or s as taking a value, so\nthe name after mapfile -t or read -s was skipped and a name spelled across\na quoting boundary (a$'b') passed. Each builtin's options are now read by\nits own table, bundles such as -rs and -t5 included, and an option the\ntable doesn't name leaves the line unreadable.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VG6BGNVNWCJ7NX4JEGXDBS\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T20:30:10Z",
          "tree_id": "9fcdb51109e3949d990c8a0d4ce9ec764dd2a9d5",
          "url": "https://github.com/purlis/purlis/commit/185501722d3fe7316297ca860cbefba95263be8e"
        },
        "date": 1796250195411,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 47, 42, 40, 41, 40, 42, 40, 37, 45 ms; worst 47 ms; commit 185501722d3fe7316297ca860cbefba95263be8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 66, 45, 44, 44, 45, 42, 45, 44, 44, 43 ms; worst 66 ms; commit 185501722d3fe7316297ca860cbefba95263be8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 50, 47, 50, 51, 51, 52, 50, 52, 50 ms; worst 56 ms; commit 185501722d3fe7316297ca860cbefba95263be8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 54, 51, 48, 52, 48, 47, 46, 52, 45 ms; worst 54 ms; commit 185501722d3fe7316297ca860cbefba95263be8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 40, 41, 43, 39, 42, 39, 41, 38, 41 ms; worst 48 ms; commit 185501722d3fe7316297ca860cbefba95263be8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 39, 39, 37, 40, 39, 37, 36, 37, 44 ms; worst 44 ms; commit 185501722d3fe7316297ca860cbefba95263be8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 45, 48, 48, 43, 44, 42, 44, 42, 44 ms; worst 48 ms; commit 185501722d3fe7316297ca860cbefba95263be8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 36, 44, 42, 41, 43, 41, 44, 40, 43 ms; worst 44 ms; commit 185501722d3fe7316297ca860cbefba95263be8e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "57d107d8ea33309a72f364ae89aa62d1f2e8ec18",
          "message": "A tool that isn't armed names the condition that fails, and a vault's Allow no longer says its tools run (#8669) (#8707)\n\n* A persona's tool not armed names the condition that fails, and its fix (#8669)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VGHA34FJ2W6EX03M7AN4SH\nPurlis-Persona: steward\n\n* A vault's Allow says which of its persona's tools still wait on their own Allow (#8669)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VGHA34FJ2W6EX03M7AN4SH\nPurlis-Persona: steward\n\n* A tool not armed names the folders searched without a command-like phrase; its Allow is held as read by a chat; pin-project-lite 0.2.19\n\n- persona.rs: \"purlis searched\" read as a purlis command by the CLI's command-name check; now \"the folders searched were …\", test updated.\n- windowControls.test.ts: the new not-armed refusal names Allow, read by a chat's secret exec (CHAT), as brokered.rs's Allow.\n- Cargo.lock, operator/Cargo.lock: pin-project-lite 0.2.17 -> 0.2.19 (advisories, as #8698).\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8W4K99D2CKWREJ6HGJJJSHQ\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T21:00:51Z",
          "tree_id": "596e7e4210976134d1c4228da6d4639c6ce97031",
          "url": "https://github.com/purlis/purlis/commit/57d107d8ea33309a72f364ae89aa62d1f2e8ec18"
        },
        "date": 1796251890916,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 39, 38, 40, 37, 40, 41, 41, 40 ms; worst 46 ms; commit 57d107d8ea33309a72f364ae89aa62d1f2e8ec18, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 45, 40, 45, 44, 44, 43, 42, 45, 46 ms; worst 52 ms; commit 57d107d8ea33309a72f364ae89aa62d1f2e8ec18, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 46, 47, 50, 50, 50, 47, 52, 47, 52 ms; worst 56 ms; commit 57d107d8ea33309a72f364ae89aa62d1f2e8ec18, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 61, 54, 50, 48, 49, 51, 48, 49, 51, 49 ms; worst 61 ms; commit 57d107d8ea33309a72f364ae89aa62d1f2e8ec18, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 43, 39, 40, 39, 41, 39, 39, 40, 38 ms; worst 45 ms; commit 57d107d8ea33309a72f364ae89aa62d1f2e8ec18, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 39, 41, 36, 40, 41, 40, 38, 38, 39 ms; worst 41 ms; commit 57d107d8ea33309a72f364ae89aa62d1f2e8ec18, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 38, 38, 43, 41, 44, 43, 45, 41, 44 ms; worst 45 ms; commit 57d107d8ea33309a72f364ae89aa62d1f2e8ec18, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 44, 38, 43, 38, 43, 41, 42, 39, 43 ms; worst 44 ms; commit 57d107d8ea33309a72f364ae89aa62d1f2e8ec18, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "c81d0fd9b5e81440e205f2d3c71efe8a9268e5ab",
          "message": "Relay header bound follow-ups: the code stream's deadline is tested and runs from accept (#8654) (#8691)\n\n* Relay header bound follow-ups: the code stream's deadline is tested, and runs from accept (#8654)\n\nA code stream that never says its transfer is let go of at PARKED_FOR,\npinned by a paused-time test. join_one now takes the deadline computed\nin join_views at accept, so a join first polled late does not keep a\nsilent stream longer. The three deadline reads share read_by, and the\ntwo #8539 tests share their setup. The ADR 0068 amendment for D-8539-1\nnumbers its item 1, and the changelog fragment speaks of panes.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8VGQBHV2PCZA73W8M4547Y7\nPurlis-Persona: steward\n\n* Relay tests: a stalled stream's setup is a named struct; the changelog says what the runner stops (#8654)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8VGQBHV2PCZA73W8M4547Y7\nPurlis-Persona: steward\n\n* Relay tests: the deadline from accept is pinned through join_views; Stalled carries its deadline (#8654)\n\nThe test now runs join_views in its own task until it has accepted a\nsilent stream, then moves the paused clock on before the join first\nruns: with by taken at the join's start it fails (seen red). The spawn\nline in join_views is wrapped by hand, since rustfmt does not reach\ninside select!.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8VGQBHV2PCZA73W8M4547Y7\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T21:58:17Z",
          "tree_id": "a496b89e6286e27496863ac7d9afbe638e03b057",
          "url": "https://github.com/purlis/purlis/commit/c81d0fd9b5e81440e205f2d3c71efe8a9268e5ab"
        },
        "date": 1796255057149,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 40, 42, 42, 41, 43, 41, 41, 37, 42 ms; worst 45 ms; commit c81d0fd9b5e81440e205f2d3c71efe8a9268e5ab, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 45, 43, 44, 43, 44, 46, 43, 46, 42 ms; worst 56 ms; commit c81d0fd9b5e81440e205f2d3c71efe8a9268e5ab, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 51, 47, 51, 65, 51, 44, 50, 50, 49 ms; worst 65 ms; commit c81d0fd9b5e81440e205f2d3c71efe8a9268e5ab, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 48, 50, 48, 49, 58, 47, 47, 49, 46 ms; worst 58 ms; commit c81d0fd9b5e81440e205f2d3c71efe8a9268e5ab, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 40, 39, 40, 41, 40, 43, 38, 43, 45 ms; worst 45 ms; commit c81d0fd9b5e81440e205f2d3c71efe8a9268e5ab, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 41, 39, 40, 38, 40, 36, 37, 43 ms; worst 43 ms; commit c81d0fd9b5e81440e205f2d3c71efe8a9268e5ab, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 37, 41, 40, 41, 42, 42, 43, 42, 43 ms; worst 43 ms; commit c81d0fd9b5e81440e205f2d3c71efe8a9268e5ab, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 33, 37, 45, 38, 44, 41, 44, 39, 43 ms; worst 45 ms; commit c81d0fd9b5e81440e205f2d3c71efe8a9268e5ab, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "2fca233c60036416625cc2e3f6273c688171969f",
          "message": "A send the runner may have taken says so once; reached tested on send and retry (#8679) (#8690)\n\n* A send the runner may have taken says so once, and its reached is tested on send and retry (#8679)\n\n- runnercode::send keeping the host's reached, and whole_if_refused keeping it\n  on a retry, are tested; each test was seen red with its line broken.\n- What a send, a move or a conversation the runner may have taken says is\n  worded once, by NotSent::said_of: the end of the send no longer says again\n  that all of it had gone and may have been taken, nor does the Cancel's.\n- not_sent_ahead is not_sent, for a start's send and a send ahead alike.\n- The send's all-gone mark is one Arc, borrowed by the write and the race.\n- A move made again after the runner took the first lands onto what it took,\n  fresh or taken over: tested in the core, and said in an ADR 0078 amendment.\n- The changelog fragment names all four sends.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VR4BM12E7AJCGQ6PMA0WT7\nPurlis-Persona: steward\n\n* Review of #8679: the changelog says a move or a conversation no longer says it did not move\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VR4BM12E7AJCGQ6PMA0WT7\nPurlis-Persona: steward\n\n* Review of #8690: a pool's wait is told as why the runner did not answer, once, and says_it_once counts only purlis's words (#8679)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VR4BM12E7AJCGQ6PMA0WT7\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T22:10:59Z",
          "tree_id": "7412d6141fe21d6f45a5f375e665eba3d5ba7b03",
          "url": "https://github.com/purlis/purlis/commit/2fca233c60036416625cc2e3f6273c688171969f"
        },
        "date": 1796255539428,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 39, 40, 40, 41, 40, 43, 43, 40 ms; worst 46 ms; commit 2fca233c60036416625cc2e3f6273c688171969f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 44, 45, 45, 44, 43, 41, 42, 49, 42 ms; worst 53 ms; commit 2fca233c60036416625cc2e3f6273c688171969f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 50, 47, 52, 66, 52, 45, 51, 52, 50 ms; worst 66 ms; commit 2fca233c60036416625cc2e3f6273c688171969f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 48, 49, 49, 51, 58, 47, 50, 50, 46 ms; worst 58 ms; commit 2fca233c60036416625cc2e3f6273c688171969f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 41, 41, 56, 38, 36, 37, 38, 37, 41 ms; worst 56 ms; commit 2fca233c60036416625cc2e3f6273c688171969f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 41, 39, 37, 38, 38, 39, 37, 39, 39 ms; worst 41 ms; commit 2fca233c60036416625cc2e3f6273c688171969f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 41, 42, 42, 42, 45, 41, 44, 41, 44 ms; worst 48 ms; commit 2fca233c60036416625cc2e3f6273c688171969f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 43, 41, 43, 40, 44, 41, 43, 38, 44 ms; worst 58 ms; commit 2fca233c60036416625cc2e3f6273c688171969f, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "d7fc089829bde44de4defb7d02b499b53b81904e",
          "message": "Forge route: gh pr edit's updatePullRequest carries what the REST edit takes (#8677) (#8717)\n\nupdatePullRequest on the chat's own repo is held to what PATCH pulls/N\ntakes: title, body, baseRefName, state OPEN or CLOSED,\nmaintainerCanModify, plus the same-repo milestone #8360 carries and one\npullRequestId tied to an allowed repo. assigneeIds and projectIds pass\nonly empty; any other key (merge or auto-merge ones included) is\nrefused as the new GraphqlEditNotCarried, whose advice names the REST\nway. gh pr edit --add-label's label mutations are refused as LabelById\nand its assignee mutations as GraphqlEditNotCarried, not as an unknown\nmutation.\n\n\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VRSN7PR9MW7X263KA8D1XC\nPurlis-Persona: steward\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T22:28:19Z",
          "tree_id": "7ff485fe7b9e3fe6696e41889d40c02c1dcb8ec8",
          "url": "https://github.com/purlis/purlis/commit/d7fc089829bde44de4defb7d02b499b53b81904e"
        },
        "date": 1796257576293,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 43, 39, 41, 41, 41, 40, 40, 47 ms; worst 47 ms; commit d7fc089829bde44de4defb7d02b499b53b81904e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 45, 43, 44, 44, 42, 43, 44, 43, 44 ms; worst 53 ms; commit d7fc089829bde44de4defb7d02b499b53b81904e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 51, 48, 50, 51, 52, 52, 50, 52, 49 ms; worst 52 ms; commit d7fc089829bde44de4defb7d02b499b53b81904e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 50, 50, 46, 50, 48, 48, 47, 50, 47 ms; worst 50 ms; commit d7fc089829bde44de4defb7d02b499b53b81904e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 40, 40, 41, 38, 40, 40, 40, 38 ms; worst 47 ms; commit d7fc089829bde44de4defb7d02b499b53b81904e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 40, 41, 39, 38, 39, 39, 54, 35, 41 ms; worst 54 ms; commit d7fc089829bde44de4defb7d02b499b53b81904e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 39, 41, 43, 41, 44, 42, 44, 43, 43 ms; worst 44 ms; commit d7fc089829bde44de4defb7d02b499b53b81904e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 44, 38, 40, 38, 43, 40, 44, 40, 43 ms; worst 44 ms; commit d7fc089829bde44de4defb7d02b499b53b81904e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "b746a32c1b371346b07ae203b44414f7b47e9f0d",
          "message": "A run's uv finds its cache marker laid by purlis, and can neither remove nor replace it (#8670) (#8718)\n\n* A run's uv writes its cache's .git marker in its own temp folder (#8670)\n\nA persona's MCP server runs brokered, with its home in its own temp\nfolder, so uv caches in <tmp>/.cache/uv and writes an empty .git file at\nthe top of each bucket. The PLANTED rule denying a .git at any depth\nunder the temp folder refused it, so the server never started.\n\nGive back exactly <tmp>/.cache/uv/<bucket>/.git, a regular file only,\nafter that rule, in the full profile and at the floor, and pin the\nbucket, uv and .cache against removal or a move, so a .git made there\nis never carried with its folder into one where purlis runs git. Every\nother .git, a clone's .git/config among them, stays denied.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VGDXFS6RYVAWAKJFFFNANK\nPurlis-Persona: steward\n\n* uv's cache marker is laid by purlis as a link to /dev/null; the run writes no .git (#8670)\n\nRound 2 of #8689. The allow for <tmp>/.cache/uv/<bucket>/.git is reverted: a .git\nfile is a gitfile pointer that sends git to a repository anywhere, its config with\nit, and at the floor the temp folder itself was not pinned. uv 0.7.12 opens\nsdists-v9/.git for writing at every start (no O_EXCL), so a read-only marker is\nfatal; purlis now lays it before the run, outside the sandbox, as a symlink to\n/dev/null. uv's write lands in /dev/null, the link cannot be changed or replaced\nby the run, and git reads no pointer in it. No allow under the temp folder remains.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VSVDZH5K1JZ16YEHEMGRKW\nPurlis-Persona: steward\n\n* Pin that a brokered run can neither remove nor replace uv's cache marker (#8670, round 2 of #8689)\n\nThe .git deny under the run's temp folder is now checked for unlink and\nmode as well as create and write, for the link purlis lays as well as a\nfile. A Seatbelt run at both levels writes through the marker and finds\nrm, mv and ln leave it pointing at /dev/null. lay_uv_cache_marker is\npub(crate) and says its tmp must be a folder purlis just made.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VZ8JY6YV062AKM1D9VSBET\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T22:58:34Z",
          "tree_id": "1386d7fffebc9d54f614b23cdb0ca7e234e8dd6b",
          "url": "https://github.com/purlis/purlis/commit/b746a32c1b371346b07ae203b44414f7b47e9f0d"
        },
        "date": 1796259180966,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 42, 41, 39, 45, 40, 41, 41, 38, 44 ms; worst 58 ms; commit b746a32c1b371346b07ae203b44414f7b47e9f0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 46, 42, 44, 43, 44, 44, 42, 44, 43 ms; worst 56 ms; commit b746a32c1b371346b07ae203b44414f7b47e9f0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 50, 47, 51, 49, 52, 48, 52, 47, 51 ms; worst 52 ms; commit b746a32c1b371346b07ae203b44414f7b47e9f0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 49, 51, 47, 50, 51, 49, 46, 51, 48 ms; worst 51 ms; commit b746a32c1b371346b07ae203b44414f7b47e9f0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 40, 42, 55, 40, 41, 43, 40, 39 ms; worst 55 ms; commit b746a32c1b371346b07ae203b44414f7b47e9f0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 41, 37, 40, 39, 37, 38, 38, 39, 41 ms; worst 41 ms; commit b746a32c1b371346b07ae203b44414f7b47e9f0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 40, 38, 43, 43, 42, 43, 43, 43, 43 ms; worst 43 ms; commit b746a32c1b371346b07ae203b44414f7b47e9f0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 45, 43, 42, 44, 43, 40, 43, 39, 42 ms; worst 45 ms; commit b746a32c1b371346b07ae203b44414f7b47e9f0d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "858d5085026761c814e6e147bfec93a27b0c3853",
          "message": "Main fix: Dependabot alerts (cross-spawn, minimatch, glob) (#8725)\n\n* Main fix: Dependabot alerts 43, 44, 45, 47, 49 (cross-spawn 7.1.2, minimatch 11.0.10, glob 14.0.7, cookie 0.18.3)\n\ncross-spawn moves within its parents' ranges; the minimatch and glob\noverrides from #5757 have their floors raised to the fixed versions,\nsame major. cookie is updated in the CI-only artifact-isolation probe.\nAll of it is dev, build or CI tooling: nothing ships, so no changelog\nfragment.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8W6CB212RJJ13SNM13WSH5Y\nPurlis-Persona: steward\n\n* Leave the isolation probe's cookie as main has it: its Windows run is investigated apart\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T23:27:39Z",
          "tree_id": "c77f68466935d70d95d4f2016ae3ea3a5ef9fcdd",
          "url": "https://github.com/purlis/purlis/commit/858d5085026761c814e6e147bfec93a27b0c3853"
        },
        "date": 1796260181279,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 39, 44, 39, 39, 40, 44, 41, 39, 43 ms; worst 46 ms; commit 858d5085026761c814e6e147bfec93a27b0c3853, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 44, 43, 42, 45, 42, 43, 43, 43, 45 ms; worst 55 ms; commit 858d5085026761c814e6e147bfec93a27b0c3853, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 50, 52, 50, 51, 51, 47, 53, 47, 52 ms; worst 57 ms; commit 858d5085026761c814e6e147bfec93a27b0c3853, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 49, 46, 48, 50, 49, 47, 50, 49, 50 ms; worst 58 ms; commit 858d5085026761c814e6e147bfec93a27b0c3853, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 41, 43, 43, 40, 41, 43, 40, 41 ms; worst 46 ms; commit 858d5085026761c814e6e147bfec93a27b0c3853, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 44, 42, 41, 39, 38, 39, 40, 38, 40 ms; worst 44 ms; commit 858d5085026761c814e6e147bfec93a27b0c3853, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 39, 42, 42, 43, 42, 42, 42, 43 ms; worst 46 ms; commit 858d5085026761c814e6e147bfec93a27b0c3853, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 36, 43, 42, 43, 42, 41, 44, 39, 44 ms; worst 44 ms; commit 858d5085026761c814e6e147bfec93a27b0c3853, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "1ee749b3b2418ace3d76f6a13a4113049c65daa9",
          "message": "A pinned merge follows guards.merge by REST and GraphQL alike (#8730)\n\n* A pinned merge follows guards.merge by REST and GraphQL alike (#8712)\n\nThe merge method's enum value (merge_method=merge, mergeMethod: MERGE) was\nscanned as text and read as the merge label 'merge', so the merge routes that\nguards.merge = log opens refused it as a merge command: the REST merge fell back\nto the hold and raised an Ask, and the GraphQL mergePullRequest was refused with\nnobody asked, under every mode. The stance read log correctly (an enqueue, which\nhas no merge method, went through).\n\nOne copy of the method's exact enum value is now set aside on a merge route, and\na carried merge must pin its head (sha / expectedHeadOid, a commit id); an\nunpinned one is held in every mode.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8W6VDMEQH1K571PTPKQ093E\nPurlis-Persona: steward\n\n* The app's node-id merge test pins its head, and an unpinned one is never forwarded (#8712)\n\nThe forge-route test sent mergePullRequest with no expectedHeadOid and expected it\nforwarded under log and off. #8712 carries a merge only pinned to its head, so that\nmerge is Refused(Merge) by design. The test now pins it as gh pr merge does, and a\nnew test holds that the unpinned one is forwarded in no mode.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WBWQ9BG4ZTFE08QAHT6GW4\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-02T23:53:54Z",
          "tree_id": "591c017ad3282f3a231b9195beba4cb97652dc53",
          "url": "https://github.com/purlis/purlis/commit/1ee749b3b2418ace3d76f6a13a4113049c65daa9"
        },
        "date": 1796261840367,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 44, 41, 41, 42, 41, 44, 41, 36, 45 ms; worst 47 ms; commit 1ee749b3b2418ace3d76f6a13a4113049c65daa9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 45, 41, 42, 44, 42, 44, 43, 41, 45 ms; worst 57 ms; commit 1ee749b3b2418ace3d76f6a13a4113049c65daa9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 54, 48, 50, 50, 52, 51, 50, 51, 56 ms; worst 56 ms; commit 1ee749b3b2418ace3d76f6a13a4113049c65daa9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 47.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 47, 51, 45, 51, 47, 48, 44, 52, 70 ms; worst 70 ms; commit 1ee749b3b2418ace3d76f6a13a4113049c65daa9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 37, 38, 37, 42, 41, 39, 43, 39 ms; worst 46 ms; commit 1ee749b3b2418ace3d76f6a13a4113049c65daa9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 40, 41, 37, 39, 40, 39, 39, 38, 39 ms; worst 41 ms; commit 1ee749b3b2418ace3d76f6a13a4113049c65daa9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 42, 42, 41, 44, 40, 43, 42, 50 ms; worst 50 ms; commit 1ee749b3b2418ace3d76f6a13a4113049c65daa9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 37, 41, 42, 39, 42, 40, 42, 39, 43 ms; worst 57 ms; commit 1ee749b3b2418ace3d76f6a13a4113049c65daa9, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "e4bfee95e9b99820ce929c558d38bf9185c73812",
          "message": "A vouching branch's rules must also restrict its creation; GitLab vouches for nothing on a full page of rules (#8588) (#8736)\n\n* A merge of main into an integration branch is held only for its own CI changes (#8588)\n\nA CI file the tip holds byte for byte as a forge branch it merged has it now\n(an integration branch a main merge was made into) is no change of the push's\nown, as one the branch's old tip had is not. The forge's own advertised tips\ncount, only those in the tip's history and not in the default branch, listed\nonly for a push that would otherwise be held. A workflow resolved by hand, a\nbranch the forge does not have, and an integration branch that has moved on\nare still held.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8W6S4F1RR2CM73BAGH6JCWS\nPurlis-Persona: steward\n\n* Only a protected branch the push merged vouches for its CI files, one for all of them (#8715)\n\nA stale branch the forge still has, never merged, could vouch for an older\nworkflow (or for deleting one main added) once a chat merged it with -s ours,\nand two branches could vouch for one file each. Only the tips of branches the\nforge protects count now (GitHub branches?protected=true, which covers\nrulesets; GitLab branches whose protected is true), one of them must account\nfor every held CI file, and a forge that does not say vouches for nothing.\nThe gate also looks again at a push refused for MOST_ROW, so a merge with many\nCI files all of one protected branch goes on.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WAM8YDPJ65TQVFE75G3D4Y\nPurlis-Persona: steward\n\n* fmt the #8715 tests\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WAM8YDPJ65TQVFE75G3D4Y\nPurlis-Persona: steward\n\n* Only a branch whose rules stop a direct push vouches for its CI files (#8728)\n\nGitHub counts a branch matched by any ruleset as protected, a ~ALL or\nrelease/* pattern included, and GitLab wildcards do the same, so a chat\ncould push release/x, let main's workflows change, and merge it back with\nthe old workflows vouched for. A branch now vouches only where its rules\nstop a direct push: on GitHub a pull_request or update ruleset rule, or\nclassic protection requiring reviews or restricting pushes; on GitLab a\nrule of its own exact name keeping pushes to maintainers or no one, with\nno wildcard matching it. Any error reading the rules vouches for nothing.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WE4TY9G5SGA06VJ35N4491\nPurlis-Persona: steward\n\n* A vouching branch also needs a creation rule; GitLab vouches for nothing on a full page of rules (#8728 round 4)\n\nGitHub's rules/branches/<b> returns every matching ruleset's rules and purlis\nnever reads their conditions, so a release/* or ~ALL ruleset requiring pull\nrequests vouched for a branch a chat made itself. Now pull_request or update\nmust come with a creation rule (classic: restrictions plus block_creations).\nGitLab's protected_branches is read one page of 100; a full page may hide a\nwildcard rule past it, so it now fails closed. The changelog fragment and the\nADR 0128 amendment say exactly what vouches and what to set.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WG3RYWVXSN6DY70WN8P70Y\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T00:43:20Z",
          "tree_id": "5b030448535824ae79c0624bfd2678b849ace9db",
          "url": "https://github.com/purlis/purlis/commit/e4bfee95e9b99820ce929c558d38bf9185c73812"
        },
        "date": 1796263215568,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 42, 40, 40, 42, 43, 42, 37, 46 ms; worst 47 ms; commit e4bfee95e9b99820ce929c558d38bf9185c73812, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 45, 43, 41, 44, 44, 45, 43, 43, 44 ms; worst 54 ms; commit e4bfee95e9b99820ce929c558d38bf9185c73812, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 51, 45, 52, 48, 52, 45, 52, 46, 51 ms; worst 52 ms; commit e4bfee95e9b99820ce929c558d38bf9185c73812, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 55, 50, 48, 50, 51, 48, 49, 52, 48 ms; worst 55 ms; commit e4bfee95e9b99820ce929c558d38bf9185c73812, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 39, 42, 43, 39, 42, 40, 41, 40, 39 ms; worst 43 ms; commit e4bfee95e9b99820ce929c558d38bf9185c73812, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 39, 41, 38, 40, 38, 41, 40, 39, 38 ms; worst 41 ms; commit e4bfee95e9b99820ce929c558d38bf9185c73812, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 40, 43, 43, 42, 45, 42, 44, 42, 44 ms; worst 45 ms; commit e4bfee95e9b99820ce929c558d38bf9185c73812, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 35, 41, 43, 38, 42, 39, 43, 40, 43 ms; worst 57 ms; commit e4bfee95e9b99820ce929c558d38bf9185c73812, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "5d5709316b840deb26a71427f4681d4ed967da82",
          "message": "The guards refuse a line whose defaults they cannot read, and see a read behind a word cut at a substitution (#7752, #7849) (#8739)\n\n* The guards read a parameter expansion's default as bash expands it (#7752, #7849)\n\nA file the default, assignment or alternate word of a ${…} names is opened as far as the leak guard is concerned, in every spelling the line can give it: cat ${x:-.charter}/vaults/f.json reads the vault while its text names none. A word that holds a default and has too many spellings to read is refused as too big to check; one with no default is read as written, as before.\n\nThe lexer reads a ${…} across lines, as bash, dash and zsh do, so a # line in it no longer hides a quote, and with it the commands after it, from every guard. The newline makes the line read the old way too, so a ${ a heredoc body leaves open still hides nothing after its delimiter.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SEYF41XA9M0A3S9Z0TZ8ZZ\nPurlis-Persona: steward\n\n* The guards read every form of a ${…}, its source and its default (#8598 round 2, #7752, #7849)\n\nA ${…} that holds a substitution and spans lines is no longer read line by line where a\ncomment would hide what the shell runs: the call is refused as unreadable. The leak guard\nreads a path's expansions from its source (a quoted brace is no brace), reads array,\nreplacement and substring forms, refuses zsh's forms, reads $name, $@ and $(…) as empty,\nand spells the cd and env -C directory too. Every arm and the merge hold also read the line\nwith each default taken, so a program, verb or flag a default writes is seen.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TWSDW9WS05GK683XSHC27Z\nPurlis-Persona: steward\n\n* A word the lexer cuts at a substitution is read whole, and a case subject keeps its default (#8598 round 2)\n\nThe leak guard reads a ${…} that holds a substitution as the whole shell word it begins\n(paramword::word_end), so ${x:-.charter$(true)}/vaults/f.json is one path, and a ${\nwith no } after it is a bad substitution read as written, as before (no recorded row\nmoves). The line with each default taken leaves a case's subject as written, so\ncase ${1:-a b} in … is no unreadable header.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TWSDW9WS05GK683XSHC27Z\nPurlis-Persona: steward\n\n* A line the defaults-taken rewrite cannot read is refused, and paths are read in linear time (#8657 round 3)\n\nFIX A: with_defaults_taken returns LineUnread where it cannot find a\n${…} or $(…)'s end for certain; the gate refuses with a sentence of its\nown and the merge hold holds the line on its own. FIX F: the leak guard\nindexes word sources once per line, caches spellings and spells cd moves\nlazily. FIX B-E: only a real case header keeps its subject's default,\nalternates are taken on a line of their own, a ' in a double-quoted\n${…} is a character, and cd/pushd/env -C directories, function bodies\nand part-word operands are read from their quotes.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VB5CG1HDG1CS8ZMZ5MB2PK\nPurlis-Persona: steward\n\n* A word cut at a substitution in front of the program places no program (#8693 round 4)\n\nThe lexer cuts env -C .charter$(true), --chdir=…$(true) and\nx=$(case …) at the $, and the substitution's words follow in the\nsegment, so the leak guard named true as the program and never saw the\ncat. Where an assignment or a wrapper's value ends at such a cut, every\nword after it is now read as a file the command may open, from the\ndirectory -C names. A backtick-only line's words are read from their\nsources, and a path opened through zsh's $name:h modifier is refused\nas unreadable. Generated corpus rows 1112, 1550 and 2216 move lr from\nnull to the read refusal: each is a line no shell runs.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VZRCN0WK1384NXGBK0XJSA\nPurlis-Persona: steward\n\n* An ordinary default's row quotes its split word; the split hold is #8686's (#8720 round 2)\n\nAfter main brought in merge guard round 4 (#8686), the row\nVERSION=${VERSION:-$(git describe --tags)} ... make VERSION=$VERSION was held.\nThe default reader plays no part: the same line with no ${...} is held too,\nbecause #8686's floor holds an unquoted word split from a value the line sets\nfrom a substitution, for any program that may run its words (make may).\n\nThe row now quotes the word, as the ordinary use does, and keeps the default\nitself in the line. A new test pins the unquoted form as held with and\nwithout its default, so the hold is seen to be #8686's.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WK4DBA01FBNFJ93VXB78KX\nPurlis-Persona: steward\n\n* The split-hold test opens unsteered (#8720 round 2)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WK4DBA01FBNFJ93VXB78KX\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T01:18:56Z",
          "tree_id": "41c1533fcaba449ecac292dd9183670492d6f95b",
          "url": "https://github.com/purlis/purlis/commit/5d5709316b840deb26a71427f4681d4ed967da82"
        },
        "date": 1796264687507,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 39, 41, 46, 39, 39, 42, 42, 37, 46 ms; worst 49 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 44, 43, 44, 44, 43, 43, 44, 41, 49 ms; worst 54 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 69, 50, 51, 52, 67, 52, 45, 50, 51, 50 ms; worst 69 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 56, 50, 51, 50, 57, 47, 52, 50, 45 ms; worst 57 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 41, 39, 39, 40, 41, 43, 41, 39, 45 ms; worst 45 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 42, 41, 37, 40, 39, 41, 39, 35, 39 ms; worst 42 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 41, 42, 43, 42, 45, 43, 44, 42, 43 ms; worst 45 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 34, 39, 44, 40, 48, 42, 44, 41, 43 ms; worst 48 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aaron Yordanyan",
            "username": "diazoxide",
            "email": "aaron.yor@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "5d5709316b840deb26a71427f4681d4ed967da82",
          "message": "The guards refuse a line whose defaults they cannot read, and see a read behind a word cut at a substitution (#7752, #7849) (#8739)\n\n* The guards read a parameter expansion's default as bash expands it (#7752, #7849)\n\nA file the default, assignment or alternate word of a ${…} names is opened as far as the leak guard is concerned, in every spelling the line can give it: cat ${x:-.charter}/vaults/f.json reads the vault while its text names none. A word that holds a default and has too many spellings to read is refused as too big to check; one with no default is read as written, as before.\n\nThe lexer reads a ${…} across lines, as bash, dash and zsh do, so a # line in it no longer hides a quote, and with it the commands after it, from every guard. The newline makes the line read the old way too, so a ${ a heredoc body leaves open still hides nothing after its delimiter.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SEYF41XA9M0A3S9Z0TZ8ZZ\nPurlis-Persona: steward\n\n* The guards read every form of a ${…}, its source and its default (#8598 round 2, #7752, #7849)\n\nA ${…} that holds a substitution and spans lines is no longer read line by line where a\ncomment would hide what the shell runs: the call is refused as unreadable. The leak guard\nreads a path's expansions from its source (a quoted brace is no brace), reads array,\nreplacement and substring forms, refuses zsh's forms, reads $name, $@ and $(…) as empty,\nand spells the cd and env -C directory too. Every arm and the merge hold also read the line\nwith each default taken, so a program, verb or flag a default writes is seen.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TWSDW9WS05GK683XSHC27Z\nPurlis-Persona: steward\n\n* A word the lexer cuts at a substitution is read whole, and a case subject keeps its default (#8598 round 2)\n\nThe leak guard reads a ${…} that holds a substitution as the whole shell word it begins\n(paramword::word_end), so ${x:-.charter$(true)}/vaults/f.json is one path, and a ${\nwith no } after it is a bad substitution read as written, as before (no recorded row\nmoves). The line with each default taken leaves a case's subject as written, so\ncase ${1:-a b} in … is no unreadable header.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TWSDW9WS05GK683XSHC27Z\nPurlis-Persona: steward\n\n* A line the defaults-taken rewrite cannot read is refused, and paths are read in linear time (#8657 round 3)\n\nFIX A: with_defaults_taken returns LineUnread where it cannot find a\n${…} or $(…)'s end for certain; the gate refuses with a sentence of its\nown and the merge hold holds the line on its own. FIX F: the leak guard\nindexes word sources once per line, caches spellings and spells cd moves\nlazily. FIX B-E: only a real case header keeps its subject's default,\nalternates are taken on a line of their own, a ' in a double-quoted\n${…} is a character, and cd/pushd/env -C directories, function bodies\nand part-word operands are read from their quotes.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VB5CG1HDG1CS8ZMZ5MB2PK\nPurlis-Persona: steward\n\n* A word cut at a substitution in front of the program places no program (#8693 round 4)\n\nThe lexer cuts env -C .charter$(true), --chdir=…$(true) and\nx=$(case …) at the $, and the substitution's words follow in the\nsegment, so the leak guard named true as the program and never saw the\ncat. Where an assignment or a wrapper's value ends at such a cut, every\nword after it is now read as a file the command may open, from the\ndirectory -C names. A backtick-only line's words are read from their\nsources, and a path opened through zsh's $name:h modifier is refused\nas unreadable. Generated corpus rows 1112, 1550 and 2216 move lr from\nnull to the read refusal: each is a line no shell runs.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VZRCN0WK1384NXGBK0XJSA\nPurlis-Persona: steward\n\n* An ordinary default's row quotes its split word; the split hold is #8686's (#8720 round 2)\n\nAfter main brought in merge guard round 4 (#8686), the row\nVERSION=${VERSION:-$(git describe --tags)} ... make VERSION=$VERSION was held.\nThe default reader plays no part: the same line with no ${...} is held too,\nbecause #8686's floor holds an unquoted word split from a value the line sets\nfrom a substitution, for any program that may run its words (make may).\n\nThe row now quotes the word, as the ordinary use does, and keeps the default\nitself in the line. A new test pins the unquoted form as held with and\nwithout its default, so the hold is seen to be #8686's.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WK4DBA01FBNFJ93VXB78KX\nPurlis-Persona: steward\n\n* The split-hold test opens unsteered (#8720 round 2)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WK4DBA01FBNFJ93VXB78KX\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T01:18:56Z",
          "url": "https://github.com/purlis/purlis/commit/5d5709316b840deb26a71427f4681d4ed967da82"
        },
        "date": 1796265170857,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 42, 43, 41, 41, 39, 38, 42, 41, 39 ms; worst 49 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 45, 43, 46, 44, 43, 44, 43, 43, 45 ms; worst 58 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 51, 52, 50, 51, 59, 49, 51, 51, 47 ms; worst 59 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 53, 55, 44, 51, 65, 49, 44, 50, 50 ms; worst 65 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 43, 42, 39, 41, 41, 39, 43, 43, 41 ms; worst 45 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 39, 39, 39, 39, 39, 38, 38, 38, 38 ms; worst 39 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 65, 43, 40, 42, 38, 43, 44, 44, 45, 42 ms; worst 65 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 43, 41, 43, 43, 40, 43, 45, 41 ms; worst 45 ms; commit 5d5709316b840deb26a71427f4681d4ed967da82, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "beb08c1b5b2d24a32dcb3889e4bf8cb020991514",
          "message": "Repos view A2.3: a folder being removed is held (#8145) (#8674)\n\n* A2.3 tests: a folder being removed is held (red)\n\nRed tests, before the code, for #8145: R-126 every claim act on a marked\nfolder is refused, and a chat claiming after step 6; R-127 and R-512 every\norder of a start and a mark; R-128/R-523 the guard's ask answered\nBEING_REMOVED over every spelling of the path, a silent app lets it through,\nand an unseen write before the judge releases the mark; R-129 the person's\nremove exits 0; R-130 each reader's sentence; R-131/R-519 gone paths skip a\nmarked folder and recovery unlocks an ended mark's lock; and A2.2's review\ncases (a re-cut's claim survives a roll-forward, a roll-forward records the\nmark's own actor, a re-cut at a git_removing mark is refused).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V7C320CE902FFG90TCX51T\nPurlis-Persona: steward\n\n* A2.3 tests: the new test files (red)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V7C320CE902FFG90TCX51T\nPurlis-Persona: steward\n\n* A2.3: a folder being removed is held (#8145)\n\nThe open marker holds a folder from its mark until its removal ends:\n\n- piececlaim: every claim act (take, take_telling, a chat's removing) reads\n  the marker under the claims lock and is refused with Refusal::BeingRemoved\n  in the chat's sentence; an unreadable marker is held (fail closed).\n  starting() orders a chat's start against a mark (R-127).\n- gitbroker answers a WorktreeClaim on a marked folder with BEING_REMOVED (4),\n  and the plain-git guard and gitask refuse on it as on CLAIM_HELD; an app that\n  does not answer still lets the git run (ADR 0027 amendment).\n- worktree: a re-cut at a marked place, and the gone-folder paths (remove,\n  clear_gone), are refused unless the mark is this thread's own removal's.\n- sweep: a gone folder another removal holds is kept, its branch left to its\n  mark; recovery unlocks a registration whose lock names an ended mark; a\n  roll-forward's piece-log line is purlis's own, not the settling chat's.\n- The person's own remove of a marked folder says \"purlis is already removing\n  this folder.\" and exits 0.\n- The app refuses a start in a marked folder, before opening and again once\n  registered, closing the session, with the window's sentence.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V7C320CE902FFG90TCX51T\nPurlis-Persona: steward\n\n* A2.3 review: every chat start is checked, and plainer refusals\n\n- The start check moves into open_it, so a chat on no profile is refused in a\n  marked folder as one on a profile is; the person's own shell is not held.\n- R-523's test carries its ticket name.\n- A start that cannot read the marker, or hold the claims lock, says which;\n  a prune's kept line says apart a folder being removed and one it could not\n  read; the window's sentence is one constant.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V7C320CE902FFG90TCX51T\nPurlis-Persona: steward\n\n* A2.3: tests for checking the mark for every caller (red)\n\nRed against the current behaviour:\n- a removal judged as the terminal's that names no mark of its own, and\n  worktree::remove of a present folder, each meet another mark's folder;\n- the CLI's remove with a chat id and no session, and no app;\n- an app start whose session opens while a mark is written, and a start in a\n  path that names a branch folder but cannot be read.\nThreads the caller's own mark id through piececlaim::removing (unused yet),\nand gives the test host a hook that runs while a session opens.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V7C320CE902FFG90TCX51T\nPurlis-Persona: steward\n\n* A2.3: check the mark for every caller\n\n- piececlaim::removing reads the folder's open marker under the claims lock\n  for every caller; only the caller's own mark id passes. The terminal passes\n  its marking's id, the broker and an unrecorded sweep none.\n- worktree::remove and remove_keeping_branch check the marker for a present\n  folder too, so a dispatch's tidying and discard meet another mark's folder;\n  the removal's own work runs under its mark and passes.\n- The app reads the marker again once a session is registered, and closes it\n  where a mark appeared; a path that names a branch folder but cannot be read\n  is held.\n- An open mark whose record does not begin with its mark holds every branch\n  from a prune's gone-folder pass. git's registration unlock uses a write\n  limit. not_marked says why it is safe outside the claims lock.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V7C320CE902FFG90TCX51T\nPurlis-Persona: steward\n\n* A2.3: tests for the follow-ups to checking the mark (red)\n\nRed against the current behaviour:\n- an open mark listed with no steps to read is skipped by prune's pass over\n  branches whose folder is gone, rather than keeping every branch;\n- an app start in a gone branch folder is said to be unreadable rather than\n  gone, and one spelled through a link to the project starts;\n- a dispatch's tidy keeps a folder another removal holds as unread.\nAdds the being_removed kept reason (record, window, plane format, bindings)\nand branch_a_mark_holds with the current behaviour.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V7C320CE902FFG90TCX51T\nPurlis-Persona: steward\n\n* A2.3: follow-ups to checking the mark\n\n- An open mark whose steps cannot be found keeps every branch from prune's\n  pass over branches whose folder is gone, as one that does not begin with\n  its mark does.\n- The app reads a chat's path, and the project's, with their links resolved\n  as far as they are there, so a branch folder named through a link is held.\n  A gone one is said to be gone.\n- A dispatch's tidy keeps a folder another removal holds as being_removed,\n  not unread.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V7C320CE902FFG90TCX51T\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T02:36:22Z",
          "tree_id": "b964e318907869dcd822290b0dd56c7ba96d62f1",
          "url": "https://github.com/purlis/purlis/commit/beb08c1b5b2d24a32dcb3889e4bf8cb020991514"
        },
        "date": 1796268526481,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 42, 38, 38, 41, 41, 39, 41, 43, 41 ms; worst 45 ms; commit beb08c1b5b2d24a32dcb3889e4bf8cb020991514, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 44, 44, 46, 45, 43, 43, 44, 42, 42 ms; worst 55 ms; commit beb08c1b5b2d24a32dcb3889e4bf8cb020991514, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 68, 51, 51, 51, 52, 51, 51, 50, 52 ms; worst 68 ms; commit beb08c1b5b2d24a32dcb3889e4bf8cb020991514, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 61, 50, 55, 50, 46, 50, 48, 50, 46, 51 ms; worst 61 ms; commit beb08c1b5b2d24a32dcb3889e4bf8cb020991514, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 40, 40, 40, 43, 40, 39, 41, 43 ms; worst 46 ms; commit beb08c1b5b2d24a32dcb3889e4bf8cb020991514, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 40, 41, 38, 39, 39, 39, 40, 36, 54 ms; worst 54 ms; commit beb08c1b5b2d24a32dcb3889e4bf8cb020991514, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 40, 42, 43, 42, 43, 41, 45, 42, 44 ms; worst 45 ms; commit beb08c1b5b2d24a32dcb3889e4bf8cb020991514, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 34, 38, 40, 40, 45, 39, 44, 38, 43 ms; worst 45 ms; commit beb08c1b5b2d24a32dcb3889e4bf8cb020991514, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "9339b294412e7e523312eb2506bea12216a5322e",
          "message": "D3: each disk's free space and pressure in the repos model (#8163) (#8645)\n\n* D3 (#8163): red tests for per-disk pressure, its reads, the floor and the two-disk snapshot\n\nTests first (R-255, R-256, R-257, R-542, R-283's later part), with the seams they name\nstubbed: Pressure::next and threshold answer nothing yet, Worker::disks knows no disk.\nThe Volume seam gains mount(), and the Volumes fake puts folders on several disks.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TR8TPWSG5JH41XW78F8Y90\nPurlis-Persona: steward\n\n* D3 (#8163): the measure worker reads each disk's free space and keeps its pressure\n\nFree space is read per filesystem, never per folder (R-255): each folder the sweep names is\nplaced on its mount once, and each mount's statfs is read after each sweep, each trash\ndeletion and each measure pass, and every 60 s while a window is shown, paused while every\nwindow is hidden (R-257). Pressure::next (R-256) turns each reading into Off, On or Floor; a\ndisk under pressure sets the measure queue's 2 min pace (design §5.2), replacing D2's unused\nset_pressure. An unreadable disk keeps its last reading (fails closed). Disk gains\nhysteresis (R-283, H-12), and the threshold's percent moves to Limits so reposmodel holds\nno literal. A reading that moves only its time tells no one.\n\nD2's measure tests take a Volumes fake with no disk: their clock scripts are the measure's,\nand a 60 s free-space wake would race their then_idle. The app's red tests for R-255's model\nhalf and R-258 are in, on stubs; ReposGlance is defined in core for the next commit.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TR8TPWSG5JH41XW78F8Y90\nPurlis-Persona: steward\n\n* D3 (#8163): the model shows each disk, and windows without the view get its pressure\n\nrepos_model's disks are the measure worker's, one per filesystem, and each workspace carries\nthe DiskNotice of each disk under pressure that holds its folders (R-255's model half). The\nplane's windows that do not hold the view get repos-glance (R-258, R-305): the disks under\npressure and the notices, only when they change, so the Repos icon's dot and the workspace\nchip can be drawn (U9). Pressure off sends an empty glance, which withdraws both.\n\nThe bindings are regenerated. Two app measure tests take the no-disk Volumes fake: one byte\nfree of two now reads as the floor.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TR8TPWSG5JH41XW78F8Y90\nPurlis-Persona: steward\n\n* D3 (#8163): the pressure share is a divisor, a tenth, so no percent unit is a literal\n\nThe limit-literal check reads every number outside Limits::default, and a percent's 100 is\none. Limits.pressure_part = 10 is the design's 10% as a tenth; its default is unchanged.\nmeasure/disks.rs joins the files the check reads.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TR8TPWSG5JH41XW78F8Y90\nPurlis-Persona: steward\n\n* D3 (#8163): disk names are read outside the lock, and a pass that ends hidden is read at once\n\nFrom review: naming a folder's filesystem walks the disk, so the sweep's new folders are\nplaced outside the sizes lock. A trash deletion's reading is kept only for a disk that holds\nfolders, and no longer moves the 60 s read. The read after a measure pass is an event's: one\nthat ends as every window hides is read then, not when one is shown (R-257, red 1 vs 2 before).\nThe tests that used FixedVolume's one byte of two, which now reads as the floor and sets the\npace, take the no-disk fake, and reposmodel.rs joins the limit-literal check.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TR8TPWSG5JH41XW78F8Y90\nPurlis-Persona: steward\n\n* D3 (#8163): a disk is its device, T6 counts naming it, and R-282 holds for repos-glance\n\nFrom review (instruction 212):\n- A filesystem is keyed by st_dev, never by the folder a walk up stops at, and shown by one\n  name: statfs's f_mntonname on macOS (/System/Volumes/Data), else the topmost folder on the\n  device. Two folders reached through a firmlink or a bind mount are one Disk, read once.\n  Red before: two Disks for one device (fake), and \"/\" for the Data volume (real, macOS).\n- The T6 test counts Volume::mount with Volume::free, beside a control that starts one counted\n  program. Red before: mount starting df counted 1.\n- R-282's guard covers REPOS_GLANCE: written once, sent only from the one emit site with\n  emit_to, named nowhere in the host. Red before: a doc line named it; a broadcast mutation.\n- A statfs of size 0 is no reading, not the floor. Red before: Floor.\n- The read_at-only comment says a window's \"read 1m ago\" can lag.\n- The limiter test reads a disk with room again.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8TR8TPWSG5JH41XW78F8Y90\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T02:37:29Z",
          "tree_id": "dfbb008fc4fe6d719d535418ce4544aeed566687",
          "url": "https://github.com/purlis/purlis/commit/9339b294412e7e523312eb2506bea12216a5322e"
        },
        "date": 1796269760093,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 40, 40, 39, 40, 42, 42, 39, 38 ms; worst 46 ms; commit 9339b294412e7e523312eb2506bea12216a5322e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 44, 43, 44, 44, 44, 42, 42, 43, 43 ms; worst 54 ms; commit 9339b294412e7e523312eb2506bea12216a5322e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 74, 49, 52, 52, 51, 50, 47, 52, 47, 51 ms; worst 74 ms; commit 9339b294412e7e523312eb2506bea12216a5322e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 54, 69, 51, 49, 50, 49, 50, 51, 48 ms; worst 69 ms; commit 9339b294412e7e523312eb2506bea12216a5322e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 40, 40, 39, 40, 39, 41, 40, 41 ms; worst 46 ms; commit 9339b294412e7e523312eb2506bea12216a5322e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 40, 41, 39, 41, 38, 40, 37, 37, 39 ms; worst 41 ms; commit 9339b294412e7e523312eb2506bea12216a5322e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 42, 39, 43, 40, 44, 40, 43, 40, 45 ms; worst 45 ms; commit 9339b294412e7e523312eb2506bea12216a5322e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 35, 43, 41, 44, 41, 40, 42, 45, 42 ms; worst 45 ms; commit 9339b294412e7e523312eb2506bea12216a5322e, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "2a22516f2a2a6b57c4be9a8632f610cb04d92b66",
          "message": "N1: one narrowing value per workspace on the cockpit focus, kept across a relaunch (#8178) (#8701)\n\n* N1: red tests for reopen.json's per-workspace focuses (R-377)\n\nThe field alone, so they compile; each fails on behaviour.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: reopen.json keeps each workspace's narrowing in focuses (R-377)\n\nfocuses: { \"<ws>\": Focus } beside focus, with no version bump. A record\nwith only focus reads as that workspace's entry, and focuses wins where\nboth name it. A gone workspace's key is pruned as the record is written,\na rename re-keys it, and a copy or backup restore drops it. window_focus\ntakes every workspace's value and still feeds the watch only the front\none; reopened_focuses hands them back at a launch.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: red tests for one narrowing value per workspace (R-376)\n\nnarrowing.test.ts pins narrow, widen with no stack, the rename re-key\nand the said/kept round-trip; the guard pins that no window code names\npickedSpot.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: one narrowing value per workspace, through narrow and widen (R-376)\n\npickedSpot retires into the cockpit focus, made per workspace. narrow\n(ws, place) replaces the workspace's value with no stack and opens the\nsidebar on Files; widen(ws) is the only way out. The Explorer's own pick,\na new branch's answer and the cockpit's acts go through them, a rename\nre-keys the value, and the window tells the core every workspace's value\nwhile only the front one feeds the watch. The narrowed row is said as\naria-current=\"location\".\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: the narrowing's lifecycle lives in narrowing.ts's hooks\n\nuseNarrowings (narrow, widen, a new branch's answer), useNarrowed (the\nplace as drawn, the just-cut hold, a gone folder forgotten) and\nuseNarrowingsSaid (window_focus), so PlaneView and the stories run one\ncopy of each rule.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: red stories and count for one narrowing per workspace (R-376, R-377, R-378, R-458, R-559)\n\nThe narrowed stories written again on the real Explorer over a typed\nReposModel fixture (ExplorerNarrowing.stories.tsx, through a stage in\nnarrowing.testkit.tsx), and narrowing_asks_a_fixed_number_of_times,\nwhich is red here: a widen reads the workspace's own folder again.\nThe Explorer's read tests name the clone's own folder that a narrowed\nwindow will hold.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: a narrowed Explorer holds the whole workspace's first level (R-559)\n\nWhile Files lists a branch or a repo's own folder, the folders its\nwide view reads (the workspace's own folder, and its one clone's own\nfolder) stay read and watched, and its closed repos' counts too. A\nwiden asks for no tree again: a fixed set that does not grow with the\nworkspace's branch folders. Counted on 2 and on 168 folders.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: a changelog fragment for each workspace's narrowing\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: format\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: a picked branch's head, and the tests that read it\n\nA pick is the cockpit's narrowing now, so its head is drawn and asks\nhow far the branch is from its base: a mocked core that answers null\nto that reads \"No base recorded\" instead of throwing. The file-row\ntests find the narrowed tree by the cockpit's name. The stage draws\nits two regions as plain landmarks on the window's ground, and its\nbutton follows the copy guide.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: revert the wide hold; a widen reads the workspace's first level once (R-559, D28)\n\nReverts dba3a7a0 by the ruling on R-559 (repos, instruction 228): held\nis what is still held at the widen, and a narrowed Explorer reads and\nwatches nothing of the workspace in the background. A widen is pinned\nat workspace_tree 1 and repos_changed 1, the same on 2 and 168\nfolders, and reads no branch tree again.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: the stories drive the window's own ways, by keys; a rename window test\n\nFrom the review of the branch:\n- useExplorerWays (narrowing.ts) holds the Explorer's pick, the\n  cockpit's focus and a clone's Focus, each through narrow or widen;\n  PlaneView and the stories' stage both use it, so the plays run the\n  window's wiring, not a copy of it.\n- ANewBranch reads what the window told the record, not a spy the\n  stage fed itself; shown red by a newBranch that does not narrow.\n- The plays Tab into Repos, choose a clone's Focus with Shift+F10 and\n  keys, press the stage's buttons with Enter, and Tab out again.\n- A window test: after a rename's answer, the record is told gamma's\n  narrowing is what alpha's was (red with a renamedIn that keeps the\n  old key).\n- apartSaid is as it was; the two tests whose mocked core answered\n  null to branch_ahead_behind answer it instead.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: the keyboard window test's core answers how far a picked branch is\n\nA pick is the cockpit's narrowing, so its head asks branch_ahead_behind;\nthe mocked core answered null, which CI's web part 3 raised as an\nunhandled error.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: NarrowedAtTwiceTheText checks what N1 owns (D28.26)\n\nAt twice the text the page does not scroll sideways, the Files rows lie\napart, and the narrowed row is drawn and marked. The Explorer's own\nsideways scroll stays by design (#1796, fit=\"content\"), so its views\nare not held to T3's nothing-scrolls-sideways here.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: ExplorerNarrowing's story baselines, drawn by PR #8701's stories run\n\nPulled with node tools/story-baselines-pull.mjs 8701 from run\n46950819885: 8 stories, 12 cells, both browsers. Reviewed: the narrowed\nrow marked in each, the mark kept on Search, each workspace's place\nafter a relaunch, and at twice the text the Explorer's own sideways\nscroll (#1796, D28.26).\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: session-protocol lists reopened_focuses as the window's alone\n\nThe command was renamed from reopened_focus (R-377); the list of what\nis served on a link or is the window's alone named the old one, which\nipc::tests::every_command_is_served_on_a_link_by_name_or_is_the_windows_alone\ncaught on CI.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n* N1: review fixes: a copy keeps the front's narrowing; tighter plays\n\nFrom the review of #8701 (repos, instruction 236):\n- reopen::arrival: a copy or backup restore keeps focuses as\n  {front: focus}, so reopened_focuses brings the front back narrowed\n  (it answered [] and the first window_focus widened it, a regression\n  from main). New test a_copys_arrival_keeps_the_front_workspaces_\n  narrowing_in_focuses, over arrive's in-memory record: red before,\n  green after. plane-format.md and the changelog fragment say so.\n- window_focus feeds the front's branch watch before it reads\n  focuses, and an entry purlis would not mint is dropped as the record\n  drops one, never costing the others (red then green in views.rs).\n- TwoWorkspaces asserts focus is null while docs is on its whole, and\n  X first after the relaunch. ANewBranch starts on Search and asserts\n  one narrow to the cut, by the record and by Files opening (red with\n  a newBranch that skips narrow).\n- A rename of a narrowed workspace not in front (red with renamedIn\n  keeping the old key). The loosened tests pin \"Files of one\".\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VPSHTJM270KHFWYHJ3RRCH\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T02:50:42Z",
          "tree_id": "8c6d7070e2819363afc76064d96d212fab9aaf2e",
          "url": "https://github.com/purlis/purlis/commit/2a22516f2a2a6b57c4be9a8632f610cb04d92b66"
        },
        "date": 1796271227021,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 42, 44, 38, 39, 41, 42, 41, 39, 45 ms; worst 45 ms; commit 2a22516f2a2a6b57c4be9a8632f610cb04d92b66, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 45, 43, 44, 44, 43, 43, 42, 48, 44 ms; worst 54 ms; commit 2a22516f2a2a6b57c4be9a8632f610cb04d92b66, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 50, 50, 49, 50, 50, 50, 49, 52, 56 ms; worst 56 ms; commit 2a22516f2a2a6b57c4be9a8632f610cb04d92b66, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 51, 50, 46, 50, 50, 48, 46, 51, 64 ms; worst 64 ms; commit 2a22516f2a2a6b57c4be9a8632f610cb04d92b66, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 42, 56, 37, 38, 39, 40, 41, 43 ms; worst 56 ms; commit 2a22516f2a2a6b57c4be9a8632f610cb04d92b66, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 42, 40, 37, 40, 38, 40, 39, 37, 39 ms; worst 42 ms; commit 2a22516f2a2a6b57c4be9a8632f610cb04d92b66, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 44, 41, 42, 43, 42, 45, 43, 44 ms; worst 46 ms; commit 2a22516f2a2a6b57c4be9a8632f610cb04d92b66, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 44, 41, 39, 39, 44, 42, 43, 40, 43 ms; worst 59 ms; commit 2a22516f2a2a6b57c4be9a8632f610cb04d92b66, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "88ec0ef288dde05e2a6508d39327a8e9fdbe6b79",
          "message": "The window always shows when the project's policy isn't accepted on this machine (#7720) (#8756)\n\n* The window always shows when the project's policy isn't accepted on this machine (#7720)\n\nThe policy prerequisite's Notice replaces ProjectPolicyNotice's for Broken and\nWaiting: it stands with no Dismiss while the entry is in the core's list, and\nReview policy… raises the alert again. The answer that grants nothing is told\nto the core (defer_project_prerequisite). A project behind shows a dot on its\nrail tab named by the core's words. The pane mark is held from the event, and\nthe window no longer reads project_policy_state on focus.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VRHEK8JQY10NSZ49QGAF7D\nPurlis-Persona: steward\n\n* stories: baselines drawn in the pinned image\n\nBy the update-baselines label (.github/workflows/stories-baselines.yml).\n\n* stories: put the PrerequisiteDialog and Rail pictures back to 918fafd4's, to draw them again in a person's commit\n\nThe bot's baselines commit (7c6b0cc) leaves CI at action_required; the next commit pulls the same pictures with blpull.mjs.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WX4N295YR7MQ30JMYX5760\nPurlis-Persona: steward\n\n* stories: baselines drawn in the pinned image (#7720)\n\nPulled with blpull from stories run 46961012381 of 918fafd4, the same pictures as github-actions[bot]'s 7c6b0cc.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WX4N295YR7MQ30JMYX5760\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>\nCo-authored-by: github-actions[bot] <41898282+github-actions[bot]@users.noreply.github.com>",
          "timestamp": "2026-12-03T04:40:49Z",
          "tree_id": "e56807206b22317b132dab1a88d95fe952eab47e",
          "url": "https://github.com/purlis/purlis/commit/88ec0ef288dde05e2a6508d39327a8e9fdbe6b79"
        },
        "date": 1796276931657,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 43, 41, 38, 39, 41, 44, 42, 41, 45 ms; worst 50 ms; commit 88ec0ef288dde05e2a6508d39327a8e9fdbe6b79, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 45, 44, 46, 45, 44, 43, 42, 44, 45 ms; worst 55 ms; commit 88ec0ef288dde05e2a6508d39327a8e9fdbe6b79, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 51, 51, 50, 51, 50, 50, 51, 54, 51 ms; worst 54 ms; commit 88ec0ef288dde05e2a6508d39327a8e9fdbe6b79, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 46, 49, 45, 50, 51, 44, 53, 65, 50 ms; worst 65 ms; commit 88ec0ef288dde05e2a6508d39327a8e9fdbe6b79, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 43, 43, 41, 35, 37, 42, 39, 40, 42 ms; worst 44 ms; commit 88ec0ef288dde05e2a6508d39327a8e9fdbe6b79, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 39, 39, 38, 39, 38, 39, 38, 39, 39 ms; worst 39 ms; commit 88ec0ef288dde05e2a6508d39327a8e9fdbe6b79, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 41, 43, 44, 43, 44, 44, 40, 44 ms; worst 46 ms; commit 88ec0ef288dde05e2a6508d39327a8e9fdbe6b79, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 38, 40, 43, 43, 42, 39, 42, 45, 42 ms; worst 57 ms; commit 88ec0ef288dde05e2a6508d39327a8e9fdbe6b79, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "90f99dc01f155a8059fe7392f8d269bae8d71709",
          "message": "Tests: the padded-line timing test's debug bound is 8 s (#8774) (#8776)\n\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XA9MK8DYVF2S8RGP6G787D\nPurlis-Persona: steward\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T08:15:32Z",
          "tree_id": "3ca1874c11462f8fe90cb0a7a2709a48bf30b96c",
          "url": "https://github.com/purlis/purlis/commit/90f99dc01f155a8059fe7392f8d269bae8d71709"
        },
        "date": 1796289281385,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 40, 42, 39, 39, 37, 42, 41, 40, 42 ms; worst 48 ms; commit 90f99dc01f155a8059fe7392f8d269bae8d71709, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 46, 45, 43, 45, 41, 43, 43, 42, 44 ms; worst 54 ms; commit 90f99dc01f155a8059fe7392f8d269bae8d71709, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 74, 50, 48, 51, 65, 52, 43, 49, 52, 49 ms; worst 74 ms; commit 90f99dc01f155a8059fe7392f8d269bae8d71709, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 54, 48, 51, 49, 57, 47, 50, 49, 44 ms; worst 57 ms; commit 90f99dc01f155a8059fe7392f8d269bae8d71709, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 39, 38, 38, 38, 40, 39, 37, 42 ms; worst 47 ms; commit 90f99dc01f155a8059fe7392f8d269bae8d71709, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 40, 41, 38, 40, 37, 39, 39, 38, 40 ms; worst 43 ms; commit 90f99dc01f155a8059fe7392f8d269bae8d71709, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 34, 42, 40, 42, 42, 42, 43, 44, 41 ms; worst 44 ms; commit 90f99dc01f155a8059fe7392f8d269bae8d71709, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 42, 40, 38, 43, 39, 40, 44, 44, 40 ms; worst 44 ms; commit 90f99dc01f155a8059fe7392f8d269bae8d71709, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "e19990c7b5ce9f97a550f2b832ca8bdbdeb9c41c",
          "message": "The leak guard cuts a one-letter flag's value after the whole letter, never inside it (#8771) (#8773)\n\nSources::add_tails indexed a short flag's value from byte 2, which panics\nwhen the flag letter is wider than a byte (-¡$x, \"A¡``-¡`# \"). A panic\nis an allow. The cut is now after the letter's width, and flag_values'\ncluster tail likewise. The proptest's two seeds are recorded, with a unit\ntest for each width of letter.\n\nCloses #8771.\n\n\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8X3BJGFX7J7W9PPBCWHY7J0\nPurlis-Persona: steward\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T08:19:29Z",
          "tree_id": "a180e41fe1b10998176236dadeee384a7977cf13",
          "url": "https://github.com/purlis/purlis/commit/e19990c7b5ce9f97a550f2b832ca8bdbdeb9c41c"
        },
        "date": 1796290678849,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 43, 41, 42, 43, 38, 41, 40, 40, 40 ms; worst 47 ms; commit e19990c7b5ce9f97a550f2b832ca8bdbdeb9c41c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 44, 41, 45, 43, 43, 44, 43, 42, 48 ms; worst 54 ms; commit e19990c7b5ce9f97a550f2b832ca8bdbdeb9c41c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 47, 51, 50, 49, 50, 45, 51, 49, 50 ms; worst 55 ms; commit e19990c7b5ce9f97a550f2b832ca8bdbdeb9c41c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 55, 50, 46, 48, 51, 48, 50, 51, 49 ms; worst 57 ms; commit e19990c7b5ce9f97a550f2b832ca8bdbdeb9c41c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 42, 40, 39, 56, 41, 40, 41, 41, 45 ms; worst 56 ms; commit e19990c7b5ce9f97a550f2b832ca8bdbdeb9c41c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 39, 37, 39, 38, 37, 39, 39, 38 ms; worst 40 ms; commit e19990c7b5ce9f97a550f2b832ca8bdbdeb9c41c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 38, 42, 42, 39, 41, 41, 43, 40, 43 ms; worst 46 ms; commit e19990c7b5ce9f97a550f2b832ca8bdbdeb9c41c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 41, 37, 40, 41, 41, 39, 42, 42, 41 ms; worst 58 ms; commit e19990c7b5ce9f97a550f2b832ca8bdbdeb9c41c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "54b072c80925056b8b3d969e37c4746e3deac2d0",
          "message": "Repos view A2.4: the explorer's Remove and a chat's brokered prune take the removal's steps (#8144) (#8675)\n\n* A2.4 (#8144): the tests of the explorer's Remove and a brokered prune, against stubs\n\nRed first: each R-ID test below, its behaviour stubbed (STUB(R-...)) where it is new, so each\nfails here for its own reason; the next commit restores the code.\n\n- R-133 (#8005): the_explorer_s_remove_takes_the_protocol_and_keeps_the_branch (one mark,\n  marked to removed, one Removed line, branch kept) and\n  the_explorer_s_remove_checks_who_holds_the_folder_under_the_claims_lock (a stander or a\n  claim arriving after the first read keeps the folder). Red: today's Remove writes no mark\n  and removes a folder a chat stands in.\n- R-133, C-08 (#8020): the_explorer_s_remove_refuses_an_unfinished_folder_and_keeps_its_ignored_files.\n  Red: today's Remove deletes the person's ignored .secret with the folder.\n- Step 9: a_folder_that_changed_after_its_mark_is_released_at_step_nine. Red: an ignored\n  file, a change, a commit or a branch switch after the mark is removed with the folder.\n- R-155, R-521's brokered half, B-4: a_brokered_prune_writes_only_what_the_app_read and\n  a_brokered_prune_s_line_holds_nothing_the_chat_sent (pinned: shown red by mutation).\n- R-076: an_older_purlis_tidies_beside_the_new_records (pinned: shown red by mutation).\n- R-059's later part: brokered_git::a_chat_s_prune_goes_through_the_app_s_broker (CLI).\n\nremove_from_the_explorer takes ExplorerRemove (who is open, isolation, time); the app hands\nit who is open as the project's sweeper reads it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a brokered prune's test for a chat standing in a folder, against a stub\n\nRed first (follow-up 219): a chat's prune the app runs read who is open from the live chats'\nclaims alone, so a chat standing in a finished folder with no claim on it was not seen and the\nfolder went. a_brokered_prune_keeps_a_folder_a_chat_stands_in is red here for that reason.\n\nThe app now hands the broker where each open chat stands (gitbroker::Asker::stand_at, read as\nthe sweep's who is open reads it), and prune::Asked carries it; the prune's reading of it is\nstubbed (STUB(R-133, follow-up 219)) until the next commit.\n\nthe_explorer_s_remove_leaves_a_carried_folder_a_chat_holds_or_another_links_into_to_git now says\nchat 9 is open: the explorer's Remove asks the app who is, as the sweep does.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): the explorer's Remove and a brokered prune take the removal's steps\n\n- The explorer's Remove of a folder that is there, never forced, runs sweep::run as the\n  person's Remove of that one folder (Mode::You, Judge::Finished, BranchPolicy::KeepAll), with\n  who is open as the app's sweeper reads it and the project's real records. Its claim and\n  stands are checked and its mark taken under the claims lock, it is judged again in place, it\n  ends removed with one Removed line, and its branch stays (R-133, #8005). A folder that is not\n  finished, an ignored file that is not a build's included, is refused naming what kept it,\n  and every file in it stays (#8020). A forced Remove (the person's Discard) and a folder\n  already gone are as before.\n- Step 9: each removal judges its folder again in place before git acts: the branch it was\n  marked on, the tip it was judged at, and the whole finished judge. A change since the mark\n  ends it released, and nothing of the folder is removed.\n- A chat's prune the app runs reads where open chats stand as well as their claims\n  (follow-up 219).\n- The app's refusal test reads the steps' sentence.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a brokered prune's test for not knowing where chats stand, against a stub\n\nRed first (review): the broker read where chats stand from the window's list alone, and a\nprune read nothing as nobody, so where chats run in a session host the window had not caught\nup with, a folder a chat stands in could go. a_brokered_prune_keeps_every_folder_where_who_stands_where_is_not_known\nis red here for that reason; the prune's reading of it is stubbed (STUB(R-133, review)).\n\ngitbroker::Asker::stand_at and prune::Asked::stand_at are now Option: None where who stands\nwhere is not known. The app reads it as its sweeper reads who is open, from the session host\nwhere the chats run in one (sweeper::open_chats_now), and an unknown or unnamed answer is None.\nsweeper::reading_who_is_open, which only called who_is_open, is gone.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a brokered prune keeps every folder where who stands where is not known; review fixes\n\n- A chat's prune the app runs keeps every folder where the app cannot say where its chats\n  stand (prune::Asked::stand_at None): fail closed.\n- The explorer's refusals no longer say the same thing twice, and a folder an open chat\n  holds says what to do.\n- Step 9's kept reasons share one helper (sweep::removing::unread).\n- The changelog fragment names the brokered prune's fix.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): an ended task's folder in a repo whose git settings name a program is kept, naming the way out\n\nThe explorer's Remove takes the removal's steps, whose git runs only in a checked clone: where\nthe repo's own config names a program (filter.lfs.clean here), the Remove is refused, the\nfolder stays, and the refusal names the key and says to run it in your own terminal or remove\nthe key. Before, the explorer removed it with the app's own git. The contract moved on purpose\n(fail closed); the requester has the question of the task's Discard sentence, which still\npoints at this row.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): the explorer's Remove tests read no real clock\n\nno_effort_test_sleeps_or_reads_the_real_clock counted two new jiff::Timestamp::now calls in\na_workspace_s_finished_folders_are_pruned.rs: both take a fixed time now.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a brokered prune's test for a claim taken while it runs, against a stub\n\nRed first (review item 2): a_chat_that_claims_a_folder_while_a_brokered_prune_takes_another_keeps_it.\nWho is open was read once for the whole prune, so a chat that claims a later folder while\nearlier ones go was not seen at the checks before that folder's mark; the stub here\n(STUB(review 2)) keeps that one reading.\n\nWho is open is now passed as a reading the prune asks again (review items 1 and 2):\ngitbroker::Asker::open is gitbroker::Open, the app's Reading being the project's own sweeper's\nWhoIsOpen, kept on Held when the sweeper starts and on the app's clock. It is read only when a\nprune asks, so no other brokered ask waits on it. prune::Asked::open is a re-reading\nFn() -> OpenChats; prune::by_a_terminal is what a terminal reads with no app.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): tests of what the explorer says where a removal stopped part way, against a stub\n\nRed first (review item 3): the explorer's sentence said a folder was kept for any failure,\nincluding where git had taken the folder and steps 12 to 15 failed, and where whether the\nfolder is there could not be told. The sentence is now the_window_says, of the run's outcome;\nits reading of a failure is stubbed (STUB(review 3)).\n\n- the_explorer_says_a_folder_that_went_before_its_record_was_finished_was_removed\n- the_explorer_says_it_cannot_tell_where_git_may_have_removed_the_folder\n- the_explorer_says_a_folder_git_did_not_remove_was_kept\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a brokered prune reads who is open at each check; the explorer says where a removal stopped\n\n- Review item 2: a chat's prune the app runs reads who is open again before each folder's\n  mark and at each check after it, through gitbroker::Open.\n- Review item 3: the explorer's sentence reads the run's failure by its step: before git, the\n  folder was kept; at git's step, by whether the folder is there (cannot tell, where that cannot\n  be read); past it, removed but its record not finished. The run's own words are kept.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): worktrees' tests move to worktrees/tests.rs\n\nA move alone (CONTRIBUTING.md, Where tests live; review item 5): the tests block of\napp/src-tauri/src/worktrees.rs is now worktrees/tests.rs, one indent level out, as rustfmt has\nit. No test's name or body changed.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): the three edited prune tests read no real clock; their debts are paid\n\nReview item 6: a_chat_s_finished_branch_folder_is_removed_by_the_app.rs (5),\na_finished_task_folder_is_removed_without_force.rs (1) and\na_workspace_s_finished_folders_are_pruned.rs (7) stamp their records at a fixed time, and\nno_effort_test_sleeps_or_reads_the_real_clock's DEBTS, which held only these three, is empty.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): the task's Discard refusal in a repo the app runs no git in names the person's terminal, test first\n\nRed first (review item 8): the explorer's Remove now refuses such a repo too, so the Discard\nsentence's way out is the person's own terminal, not the explorer's row.\na_discard_the_broker_will_not_run_is_said_in_the_window_s_own_words_with_a_way_out expects it,\nand no longer forbids the word terminal; it forbids explorer.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): the task's Discard refusal in a repo the app runs no git in names the person's terminal\n\nReview item 8: NotDone::Repo's window sentence sends the person to their own terminal, or to\ntake the setting out of the repo, since the explorer's Remove refuses such a repo too. The\nhandoff doc says the same.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): the explorer's claims-lock test races a claim; the changelog says what the change does\n\nReview item 9:\n- the_explorer_s_remove_checks_who_holds_the_folder_under_the_claims_lock is now\n  the_explorer_s_remove_sees_a_chat_that_comes_to_hold_the_folder_before_it_takes_the_claims_lock,\n  with a third case: chat 7 claims the folder while the Remove makes its first read, before it\n  takes the claims lock. Shown red by a mutation, not committed: sweep::who_is_open answering\n  OpenChats::nobody() for every read after the first.\n- The changelog fragment no longer says a change made while a folder is being removed keeps\n  it (a write between step 9 and git's remove is not covered until A3b), and names the no-git\n  keep and the prune's re-read.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* THROWAWAY (review item 7, to be reverted): mutate R-059 to show its CLI test red on CI\n\ngitbroker's WorktreePrune takes its records as a chat's prune that no app brokered\n(records_for a_chat = true), so it writes no mark and no Removed line.\nbrokered_git::a_chat_s_prune_goes_through_the_app_s_broker should fail on its Removed line.\nThe next commit reverts this.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): prune::by_a_terminal says why a prune with no app reads who is open so\n\nReview item 4, as the requester settled it: R-061 and R-156 stand, so a chat's prune with no app\nkeeps today's path. The doc says why (D28.25): with no app no purlis chat stands in a folder\nthrough the app, and live None keeps every claimed folder.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* Revert the throwaway R-059 mutation (review item 7)\n\nCI showed it red, run 46937083287: brokered_git::a_chat_s_prune_goes_through_the_app_s_broker\nfailed at brokered_git.rs:1217 (no app state: the chat's command wrote the records, not the\napp), and so did the core broker tests (a_brokered_prune_writes_only_what_the_app_read,\na_chat_that_claims_a_folder_while_a_brokered_prune_takes_another_keeps_it,\nthe_app_prunes_for_a_chat_and_keeps_the_folder_the_chat_stands_in). This restores\nrecords_for(root, false, ...).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): worktrees/tests.rs carries its licence header\n\nThe move-only commit (review item 5) made a new file without the Copyright and SPDX lines;\nevery_first_party_source_file_starts_with_its_copyright_and_spdx_lines named it on CI.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a brokered prune reads who is open through a reader of its own, test first\n\nRed first (delta review item 1): a_brokered_prune_reads_who_is_open_through_a_reader_of_its_own\nfails, since a_prune_s_reader hands the prune the sweeper's own reader, whose AskTheHost shares\na call in flight with the sweeper's reads.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a brokered prune reads who is open through a reader of its own\n\nDelta review item 1: Held keeps the app's clock, not the sweeper's reading of who is open, and\neach brokered prune builds sweeper::who_is_open on that clock, as the explorer's Remove does.\nSo the prune never takes the answer to a host call the sweeper sent, and the sweeper never\ntakes the prune's (sweep/sweeper.rs's AskTheHost: a second reader asks through its own).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a chat that opens and claims a folder after a brokered prune marked it keeps it, test first\n\nRed first (delta review item 2): the prune's own claim on the folder is judged by Asker.live,\nread once when the chat asked, so a chat that opens and claims it after its mark, or claims it\nwhile a lagging read is made, loses it. Both cases are removed today.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): the brokered prune's mid-prune test keeps the case its review asked for\n\nDelta review item 2: a_chat_that_opens_and_claims_a_folder_after_a_brokered_prune_marked_it_keeps_it\nnow holds the case asked for, a chat that opens and claims the folder after the check in place,\nred against the code before this branch's next commit. The second case is dropped: the chat\nalready held the folder from its first claim, so a later claim of its own logs nothing, and the\nread before the lock rightly says it is not open. The claims-since-the-read rule is tested\nalone in piececlaim, next commit.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a removal's claim is judged by who is open read just before the claims lock\n\nDelta review item 2: claim_for_a_chat reads who is open again with no lock held, then, under\nthe claims lock, judges the folder's holder and where chats stand by that read, and takes the\nclaim against it, in place of Asker.live read once when the chat asked. A claim logged after the\nread began counts live (piececlaim::live_with_claims_since); a log shorter than it was, or no\napp's word, keeps every claimed folder. A chat with no id is judged the same and takes no claim.\n\na_chat_that_claimed_after_who_is_open_was_read_counts_as_live was shown red by a mutation, not\ncommitted: live_with_claims_since counting no line after the read.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): the explorer judges a removal that stopped short of the branch line by whether its folder stands, test first\n\nRed first (delta review item 3): the_window_says takes a failure at the mark as kept and at any\nstep past git's but the branch and removed lines, Moved and a step it does not know included, as\nremoved, whatever stands where the folder was.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): the explorer judges a removal that stopped short of the branch line by whether its folder stands\n\nDelta review item 3: the_window_says counts only a stop at the branch or removed line as gone.\nAt any other step, the mark, git's step and Moved included, and at a step it does not know, it\nreads where the folder stands, and says it cannot tell where that cannot be read. The wording at\ngit's step is as before (item 4).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a claim taken since who is open was read counts as live wherever the piece logs' merge puts it, test first\n\nThe snapshot is stubbed as the old position. The two unit tests fail red with it: another\ndevice's later-stamped line shifts the window (the wrong chat counted, the new claim missed),\nand a log that cannot be read is ignored. The integration test where the claim lands inside\nclaim_for_a_chat's own read passes, and goes red where the live_with_claims_since call is\ndeleted (kept_whole, line 264).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a claim taken since who is open was read counts as live wherever the piece logs' merge puts it\n\nclaims_logged snapshots the claimed lines themselves, each counted by its text, not a position\nin the merged log. The logs of every device are sorted by a time to the second, so a line another\ndevice logged earlier can sort after a claim taken since. Any claimed line not in the snapshot\ncounts as live. Fail closed: a log that cannot be read, when the snapshot is taken or later,\nor one that lost a claimed line it held, keeps every claimed folder. The unread-log test moved\nto a mode-000 file (a folder is not listed as a log), and goes red where the unread check is\nremoved.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a chat that claims a folder while a brokered prune reads who is open before its mark keeps it, test first\n\nSince A2.3 (#8674), a chat cannot claim a marked folder. So the two tests of a chat that\nclaims after the mark (the check in place's read, and the prune's own claim's read) describe\nwhat cannot happen; their chat's claim is refused. They become one test over the two reads\nbefore the mark, the judge's and the one before the claims lock, every read answering nobody.\nRed at read 0: the folder is removed.\n\nAn older purlis's tidy: this build's tidy stands in for it, and since A2.3 keeps a folder\nanother removal's open marker holds (R-131). Beside the new records it keeps 'marked'; the\nplane without them still shows the tidy removing it.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a claim before a brokered prune's mark keeps the folder at step 2, test first\n\nThe test also asserts no mark was taken. A later check alone keeping the folder is not enough:\nthe claim is to be seen under the claims lock at step 2.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n* A2.4 (#8144): a claim logged since a brokered prune first read who is open counts as live at step 2\n\nEach workspace read snapshots its claims (claims_logged) before its first who-is-open read,\nand each candidate carries it. Step 2 judges, under the claims lock, by who is open with every\nchat counted live whose claimed line was logged since. The prune's own claim uses the same\nsnapshot, in place of one taken after the mark. Since A2.3 no chat claims a marked folder, so\nstep 2 is where a chat opening during the prune's reads is seen. The step 6 read needs no\nsnapshot, and takes none.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V89RJXQ0DAA08WST69THN5\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T08:33:12Z",
          "tree_id": "ffbb086305f9797e7a84a70991e18e6c64a03b91",
          "url": "https://github.com/purlis/purlis/commit/54b072c80925056b8b3d969e37c4746e3deac2d0"
        },
        "date": 1796292246108,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 43, 42, 42, 41, 39, 40, 38, 45 ms; worst 45 ms; commit 54b072c80925056b8b3d969e37c4746e3deac2d0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 45, 43, 45, 44, 41, 42, 41, 41, 50 ms; worst 53 ms; commit 54b072c80925056b8b3d969e37c4746e3deac2d0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 51, 50, 50, 50, 52, 56, 51, 48, 51 ms; worst 56 ms; commit 54b072c80925056b8b3d969e37c4746e3deac2d0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 49, 48, 52, 46, 50, 47, 52, 51, 49 ms; worst 52 ms; commit 54b072c80925056b8b3d969e37c4746e3deac2d0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 42, 38, 42, 36, 39, 39, 38, 37, 39 ms; worst 47 ms; commit 54b072c80925056b8b3d969e37c4746e3deac2d0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 41, 39, 35, 40, 38, 38, 40, 38, 40 ms; worst 41 ms; commit 54b072c80925056b8b3d969e37c4746e3deac2d0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 35, 39, 43, 44, 42, 43, 44, 41, 43 ms; worst 47 ms; commit 54b072c80925056b8b3d969e37c4746e3deac2d0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 42, 38, 42, 43, 43, 39, 44, 44, 41 ms; worst 59 ms; commit 54b072c80925056b8b3d969e37c4746e3deac2d0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "e45d7285e99fda6598487ad2eca888be540fffaf",
          "message": "CI: the app's e2e-feature tests get sixty minutes, not forty-five (#8786)\n\nThe job builds the app twice before a test runs and runs the whole suite in\none part, and on main it now takes 32 to 43 minutes. A five-minute stall in\nthe fetch (job 144068643261) and a slow runner (job 144071203763) cut it at\nits limit near the end of the suite. No test hung: the browser take-over\ntest passed in 65 s in both, as it has taken about 60 s on main since at\nleast 2026-11-30, and nextest's ci profile ends any test at five minutes.\n\n\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XE3K53RCBFHKW3WG97JFY0\nPurlis-Persona: steward\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T09:34:34Z",
          "tree_id": "ee7761aced67f6be6743322918cf73a991442175",
          "url": "https://github.com/purlis/purlis/commit/e45d7285e99fda6598487ad2eca888be540fffaf"
        },
        "date": 1796294330641,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 41, 45, 39, 39, 41, 45, 39, 39, 46 ms; worst 49 ms; commit e45d7285e99fda6598487ad2eca888be540fffaf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 71, 44, 43, 42, 45, 44, 43, 41, 44, 45 ms; worst 71 ms; commit e45d7285e99fda6598487ad2eca888be540fffaf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 48, 51, 51, 50, 51, 51, 53, 50, 52 ms; worst 53 ms; commit e45d7285e99fda6598487ad2eca888be540fffaf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 47.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 48, 47, 47, 48, 52, 45, 53, 47, 51 ms; worst 53 ms; commit e45d7285e99fda6598487ad2eca888be540fffaf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 40, 38, 56, 41, 42, 39, 40, 38 ms; worst 56 ms; commit e45d7285e99fda6598487ad2eca888be540fffaf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 39, 39, 37, 39, 39, 41, 39, 39, 39 ms; worst 41 ms; commit e45d7285e99fda6598487ad2eca888be540fffaf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 44, 43, 41, 45, 46, 42, 43, 44 ms; worst 47 ms; commit e45d7285e99fda6598487ad2eca888be540fffaf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 35, 40, 43, 37, 44, 39, 43, 50, 41 ms; worst 55 ms; commit e45d7285e99fda6598487ad2eca888be540fffaf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "687b925c085a38ea30ec6536730decb1ab50d07d",
          "message": "The substitution guards read a line of many heredocs in linear time (#8758) (#8793)\n\nlivesub::heredoc_bodies copied the whole rest of the command into a String\nand split every line of it for each heredoc, so a line of n heredocs cost\nO(n * length). heredoc::body_extent now takes any iterator of lines (same\nlogic, byte for byte), and heredoc_bodies hands it the rest lazily, reading\nonly up to the terminator.\n\nAdds the #8758 shape to the linear-time test; it failed on main (substitution\nguards: 16 KB 240 ms, 64 KB 3.19 s) and passes now.\n\n\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8X2C872F322Y7NGWJP3EFQ1\nPurlis-Persona: steward\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T10:44:30Z",
          "tree_id": "e20b14453fd4f6a991985ecaaf23c8a94f78a26f",
          "url": "https://github.com/purlis/purlis/commit/687b925c085a38ea30ec6536730decb1ab50d07d"
        },
        "date": 1796298218911,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 42, 41, 38, 46, 39, 39, 42, 42, 40 ms; worst 48 ms; commit 687b925c085a38ea30ec6536730decb1ab50d07d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 44, 43, 45, 43, 44, 44, 44, 40, 45 ms; worst 57 ms; commit 687b925c085a38ea30ec6536730decb1ab50d07d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 69, 52, 45, 50, 50, 52, 50, 49, 51, 49 ms; worst 69 ms; commit 687b925c085a38ea30ec6536730decb1ab50d07d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 54, 50, 52, 49, 49, 47, 47, 51, 43 ms; worst 54 ms; commit 687b925c085a38ea30ec6536730decb1ab50d07d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 39, 41, 41, 39, 36, 40, 40, 41, 39 ms; worst 46 ms; commit 687b925c085a38ea30ec6536730decb1ab50d07d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 39, 39, 35, 41, 39, 37, 36, 35, 41 ms; worst 41 ms; commit 687b925c085a38ea30ec6536730decb1ab50d07d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 35, 40, 43, 42, 45, 43, 45, 42, 44 ms; worst 45 ms; commit 687b925c085a38ea30ec6536730decb1ab50d07d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 43, 37, 43, 40, 43, 40, 43, 40, 43 ms; worst 43 ms; commit 687b925c085a38ea30ec6536730decb1ab50d07d, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "3f3fa376b7b4c1851f0d8b5301736b2c685e7111",
          "message": "Main fix: the merge guard reads a padded line once, leaving numbers unfilled only in API calls (#8743)\n\n* A padded line of number references is read once again (#8686)\n\n#8686's check_segment filled each `$(echo 5)` in with its literal print and\nhanded the whole segment back to be read as a line, so the padded line of\na_shell_filled_forge_api_argument_is_held was read twice: linear, but about\n2.5 times its cost before #8686 (1.42 s against 0.56 s locally at 3,000\nreferences, 5.25 s on CI against a 4 s bound).\n\nA number past the words that may be the program, outside a push, is one\nword of digits however the shell fills it in, so it is no longer filled in\nand the segment is not read again for it. Any other value still is: a\ndifferential over 811 lines (each merge and release word replaced by a\nquoted, unquoted or partial substitution or name) answers as before, and\nthe narrower rule of leaving every quoted value unfilled was refused\nbecause it let `x=-c; bash \"$x\" 'gh pr merge 5'` through.\n\nAlso: each expansion's binding is worked out once for the hold and the\nreadings, a name is copied out of the text only when quotes split it, and\nthe line's map of names is no longer cloned. Locally the padded line now\ntakes 0.86 s.\n\nTests: the line is read once (counted with the work meter, seen red at\n367 KB against 209 KB), the padded line four times as long takes under six\ntimes as long (seen red at 7.8 times with each word compared to every\nother), and a value filled into a shell's option is still read.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\n\n(Applied from 27deb56599 onto main 858d508502: this sandbox cannot move its branch.)\n\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WP99RQ3BFWQYQA72J3G5DZ\nPurlis-Persona: steward\n\n* A number is left unfilled only where its digits cannot join code read again\n\n#8740 left every number past the lead words unfilled, so a name bound to digits\nthat joins the text beside it into code read again got through what main\nholds: `n=1; eval \"\\$$n\"` after `set -- 'gh pr merge 5'`, `bash -c \"\\$$n\"`,\n`sh -c \"eval \\\\\\$$n\"`, `git -c alias.x$n='!…' x1` (the review of #8740).\n\nNow a number is left as written only in a `gh api` or `glab api` call (a\ncertain program, nothing planted on the line, no IFS set), where no word is\nrun as code, and there only when it stands alone: not after a `$`, a\nbackslash or a `{` (quotes between removed), and not in a word with a `=`.\nAn allow-list of one call is what can be shown safe; a deny-list of programs\nthat run their words (eval, shells, git -c, source, wrappers) cannot.\n\nTests: the review's lines, for gh, glab and the REST merge and for gh release\ncreate against the release floor, are held by merge_reason and\nrelease_floor_reason (63 checks, all seen red on e34ba47a5f). A differential\nreads 451 lines (number spellings by places digits pick a request, release,\ntag, ref or key) with every number filled in and with the rule, and the 902\nverdicts agree.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WP99RQ3BFWQYQA72J3G5DZ\nPurlis-Persona: steward\n\n* The number rule is the API call alone, and the differential covers joined digits\n\nThe check that a number's digits stand alone inside a gh or glab api call\ncould change no answer: no word of an API call is run as code, and the\ndifferential agrees with it removed. Dropped, so what ships is what a test\nholds: without the api-call rule, 20 lines and 63 hold checks go red.\n\nThe differential also reads 31 lines where digits are written once and join\na name, a slice or a positional index read again (eval, bash -c, watch,\ndeclare, printf -v, read, alias, git config, gh alias, gh extension), and\nlines where a function, an alias or PATH may plant gh. 493 lines, 986\nverdicts, the same filled in or not.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WP99RQ3BFWQYQA72J3G5DZ\nPurlis-Persona: steward\n\n* The padded line's shape is counted with the work meter, and only the needed change stays\n\nThe wall-clock ratio test (four times the references in under six times\nthe time, named \"about four times\") is replaced by a unit test that counts\nwith the work meter, as the read-once test does: at four times the\nreferences, the floor reads no more per byte of line beyond the `echo`\nbodies, which grow faster than the line. Wall clock is never a gate (ADR\n0086, amended 2026-11-27). Seen red twice: by an extra reading only on the\nlong line (the per-byte count), and by a reading of every prefix of the\nline (cut short at the work meter's limit and refused).\n\nThe padded line is built by one helper for the unit tests, not once per\ntest. The bindings worked out once per expansion are `bound_to`. The\nallocation changes that ride along (the name map not cloned, names copied\nonly where quotes split them, outside_expansions borrowing) are back as\nmain has them: each, put back alone, moved the padded-line test by less\nthan its run-to-run noise (1.37-1.41 s), where working each binding out\nonce saves about 0.05 s.\n\nPadded-line test, debug, three runs each: main 1.92-1.97 s, #8740 1.37-1.40 s,\nthis branch 1.37-1.39 s (4 s bound).\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WP99RQ3BFWQYQA72J3G5DZ\nPurlis-Persona: steward\n\n* A test of #8740 says where a number is left unfilled now\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WP99RQ3BFWQYQA72J3G5DZ\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T11:08:49Z",
          "tree_id": "018a799fa58ae23f2a12452158424950a502f730",
          "url": "https://github.com/purlis/purlis/commit/3f3fa376b7b4c1851f0d8b5301736b2c685e7111"
        },
        "date": 1796299848067,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 44, 43, 37, 41, 39, 40, 42, 39, 45 ms; worst 47 ms; commit 3f3fa376b7b4c1851f0d8b5301736b2c685e7111, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 44, 41, 48, 43, 42, 44, 43, 43, 43 ms; worst 52 ms; commit 3f3fa376b7b4c1851f0d8b5301736b2c685e7111, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 50, 48, 50, 51, 50, 52, 49, 53, 49 ms; worst 53 ms; commit 3f3fa376b7b4c1851f0d8b5301736b2c685e7111, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 54, 50, 48, 50, 47, 49, 45, 52, 45 ms; worst 54 ms; commit 3f3fa376b7b4c1851f0d8b5301736b2c685e7111, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 41, 41, 43, 40, 39, 43, 38, 42, 46 ms; worst 46 ms; commit 3f3fa376b7b4c1851f0d8b5301736b2c685e7111, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 39, 38, 52, 40, 39, 39, 38, 36, 38 ms; worst 52 ms; commit 3f3fa376b7b4c1851f0d8b5301736b2c685e7111, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 40, 42, 44, 43, 44, 44, 38, 42 ms; worst 46 ms; commit 3f3fa376b7b4c1851f0d8b5301736b2c685e7111, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 36, 38, 42, 42, 42, 42, 42, 44, 41 ms; worst 58 ms; commit 3f3fa376b7b4c1851f0d8b5301736b2c685e7111, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "ad072c1dcab72fe44c500462fdc2bf8beaca2e63",
          "message": "Repos view R2.1: folder_restore re-cuts a removed folder from its kept branch or its hidden ref (#8147) (#8764)\n\n* R2.1: red tests for folder_restore (R-171..R-176, R-521, R-545, B-9/B-14), with its types and stubs\n\nPart of #7990, #8147.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WYJF415HK2W0SX14RSF5D3\nPurlis-Persona: steward\n\n* R2.1: the restore module's red tests and stubs (R-171..R-176, R-521, B-9/B-14)\n\nPart of #7990, #8147.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WYJF415HK2W0SX14RSF5D3\nPurlis-Persona: steward\n\n* R2.1: folder_restore re-cuts a removed folder from its kept branch or its hidden ref (#8147)\n\nsweep::restore reads the Removed line as untrusted (check_line), runs every git\nin the checked clone with the thread's isolation, keeps its own restore record\nand lock, settles a cut-short Restore (recover), and stops with the spec's\nsentences. worktree::readd checks a folder out on an existing branch or a\ndetached commit. restore::finish is the seam R2.2 fills.\n\nPart of #7990.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WYJF415HK2W0SX14RSF5D3\nPurlis-Persona: steward\n\n* R2.1 review: sanitised words, an honest checkout stop, fail-closed lstat, one strict branch check\n\nGit's, the broker's and a path's words reach a sentence on one line and capped.\n'Nothing was left behind.' is said only when it is true; otherwise restoring\nstays open for recovery. An lstat that cannot tell is not 'nothing there'.\nreadd takes the same plain-branch rule and never guesses a remote's branch.\nThe second window's stop is the spec's own sentence.\n\nPart of #7990, #8147.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WYJF415HK2W0SX14RSF5D3\nPurlis-Persona: steward\n\n* R2.1: \"purlis no longer\" is prose, not a command named no\n\nspec.md's Restore sentence \"Cannot restore: purlis no longer keeps its\ncommits.\" read as a suggestion after its colon. A backticked command is\nstill checked.\n\nPart of #7990, #8147.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WYJF415HK2W0SX14RSF5D3\nPurlis-Persona: steward\n\n* R2.1 review round 2: red tests for the partway stop, a branch open elsewhere, hidden characters, update-ref's refusal and the restore headroom\n\nPart of #7990, #8147.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WYJF415HK2W0SX14RSF5D3\nPurlis-Persona: steward\n\n* R2.1 review round 2: a partway stop, a branch open elsewhere kept, plain names, git's own refusal, 1 GB headroom\n\n- A stop that leaves a checked-out folder or a branch Restore made says so\n  (RestoreStop::Partway), never \"nothing was changed\".\n- Recovery never deletes Restore's branch while another folder is on it.\n- A name purlis did not choose reaches a sentence without control, bidi or\n  zero-width characters and cut at 60; plain_branch refuses them on a line.\n- update-ref's refusal is BranchTaken only when the name exists now.\n- D28.28: Limits.restore_headroom = 1 GB; Restore stops when free space is\n  under checkout_bytes plus it.\n- A note at finish: R2.2 enters the broker again for the folder readd made.\n\nPart of #7990, #8147.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WYJF415HK2W0SX14RSF5D3\nPurlis-Persona: steward\n\n* R2.1 review round 3: red tests for the live partway stops, an 80-character word cut, Unicode's format characters and an unreadable place\n\nPart of #7990, #8147.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WYJF415HK2W0SX14RSF5D3\nPurlis-Persona: steward\n\n* R2.1 review round 3: names cut at about 80 at a word, Unicode's Cf and Cc kept out, a doubt never says nothing changed\n\n- name::unseen reads Unicode's general categories Cf and Cc (and Zl, Zp),\n  plus the few other characters drawn as nothing; plain_words keeps line\n  breaks as spaces.\n- A name in a sentence is cut at about 80 characters, after a - _ . or /.\n- A failed checkout over something at the place names the branch Restore\n  made too.\n- Recovery that cannot read the place says Partway, not nothing changed.\n- A comment that the open-elsewhere check and the delete are separate steps.\n\nPart of #7990, #8147.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WYJF415HK2W0SX14RSF5D3\nPurlis-Persona: steward\n\n* R2.1: rustfmt\n\nPart of #7990, #8147.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WYJF415HK2W0SX14RSF5D3\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T11:29:40Z",
          "tree_id": "0da33e10be1c753875c1957777594d257d60b99c",
          "url": "https://github.com/purlis/purlis/commit/ad072c1dcab72fe44c500462fdc2bf8beaca2e63"
        },
        "date": 1796302257006,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 43, 43, 41, 40, 45, 42, 40, 39, 44 ms; worst 49 ms; commit ad072c1dcab72fe44c500462fdc2bf8beaca2e63, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 44, 42, 45, 43, 43, 43, 46, 41, 50 ms; worst 53 ms; commit ad072c1dcab72fe44c500462fdc2bf8beaca2e63, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 48, 47, 53, 66, 52, 65, 51, 51, 49 ms; worst 66 ms; commit ad072c1dcab72fe44c500462fdc2bf8beaca2e63, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 50, 49, 49, 50, 56, 47, 55, 52, 46 ms; worst 56 ms; commit ad072c1dcab72fe44c500462fdc2bf8beaca2e63, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 44, 41, 41, 38, 39, 42, 43, 38, 40 ms; worst 45 ms; commit ad072c1dcab72fe44c500462fdc2bf8beaca2e63, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 42, 40, 38, 40, 39, 40, 39, 39, 40 ms; worst 42 ms; commit ad072c1dcab72fe44c500462fdc2bf8beaca2e63, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 43, 44, 43, 43, 41, 43, 42, 44 ms; worst 47 ms; commit ad072c1dcab72fe44c500462fdc2bf8beaca2e63, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 34, 39, 43, 43, 42, 40, 42, 42, 40 ms; worst 58 ms; commit ad072c1dcab72fe44c500462fdc2bf8beaca2e63, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4",
          "message": "Window bench: L2 layout cases find a split tab by its name, and wait for the artifact's page (fixes main's budget run, #8795) (#8815)\n\n* Window bench: the L2 layout cases find a split tab by its name, and open the away tab after the artifact's page (#8795)\n\nMain's budget run (macos-max) failed from 842bd2d2da on: three L2 rows not recorded.\n\n- Three panes: the second move beside looked the heavy tab up by its whole text, which a split\n  tab's picture adds ', split, 2 panes' to, so it found no 'shell 8'. tabButton now reads the\n  tab's label part.\n- Artifact: the away tab was opened as soon as the artifact's frame was laid out, while its\n  page's first open was in flight, and the shell started in it reached no pane in 30 s (1 attempt\n  of 4 passed). A new 'layout shown' job waits, pressing nothing, until the tab is shown whole,\n  its page open, and the case waits for it first. 'next pane' now says which tab was in front\n  when no pane opened.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y7Y85EPXEQMX194PRQ2ANJ\nPurlis-Persona: steward\n\n* Window bench: the name of the tab in front is read as a tab is found, by its label (#8795)\n\nReview follow-up: selectedTab answered a split tab's whole text, which tabButton no longer finds,\nand an empty one as ''. Both now read the label part, and empty is undefined.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y7Y85EPXEQMX194PRQ2ANJ\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T16:50:07Z",
          "tree_id": "ea01ed5c239ce1226013476939d933bec56a549e",
          "url": "https://github.com/purlis/purlis/commit/7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4"
        },
        "date": 1796320549593,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 39, 44, 42, 42, 43, 40, 43, 39, 45 ms; worst 46 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 45, 42, 43, 44, 42, 42, 43, 42, 44 ms; worst 55 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 51, 53, 50, 51, 51, 51, 50, 53, 50 ms; worst 53 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 48,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 51, 50, 45, 50, 48, 48, 46, 51, 45 ms; worst 51 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 39, 52, 38, 42, 67, 45, 38, 53, 35 ms; worst 67 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 313,
            "unit": "ms",
            "extra": "median of 10 switches: 318, 313, 316, 306, 310, 309, 313, 323, 310, 335 ms; worst 335 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 45.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 48, 42, 44, 51, 41, 41, 53, 48, 47 ms; worst 53 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 124,
            "unit": "ms",
            "extra": "median of 10 switches: 129, 127, 121, 123, 142, 120, 123, 123, 125, 128 ms; worst 142 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 39, 40, 40, 38, 38, 38, 39, 40, 42 ms; worst 46 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 41, 37, 36, 39, 39, 41, 38, 38, 38 ms; worst 41 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 40, 43, 42, 44, 47, 43, 41, 44 ms; worst 47 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 45, 41, 47, 37, 41, 39, 44, 45, 41 ms; worst 58 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 40, 51, 38, 43, 45, 39, 40, 40, 43 ms; worst 51 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 264.5,
            "unit": "ms",
            "extra": "median of 10 switches: 264, 270, 261, 279, 265, 262, 271, 269, 258, 259 ms; worst 279 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 37, 53, 44, 48, 37, 42, 37, 53, 38 ms; worst 53 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 129,
            "unit": "ms",
            "extra": "median of 10 switches: 136, 132, 148, 136, 130, 124, 127, 126, 127, 128 ms; worst 148 ms; commit 7afc7e4fa3a975d47e6f51c4f7320ba8467c82d4, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "269b1c8ab6acc9a011086c98550c13c2d0a2134b",
          "message": "Runners: a driverless browser's end outlasts a link drop, and the #8782 review's follow-ups (#8805) (#8816)\n\n* Link: a program's end followed while no link is open is followed over the next one opened (#8805)\n\nWith no link of the project open as the routing followed a driverless\nbrowser's end, nothing was followed, so its BrowserOver and any fetch's\nhost over that link were held until the window quit. The end is now\nfollowed over the next link opened for the project (Connection::once_linked),\nstill never dialled or held for it. A link that ended tells a follower who\nasks after it at once, as with its host, so none waits on a link gone.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n* Link: a follower is told an end the link let go of before it asked (#8805)\n\nPast MOST_UNCLAIMED_ENDS the link lets the oldest end kept for nobody go,\nand a driverless browser's follower that asked after that waited for ever,\nits BrowserOver and link held until the window quit. Following a program's\nend now also asks the host whether it lists the program as ended, and\ntells the follower so. The bound is tested through hear and ended_before,\nnot only through UnclaimedEnds.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n* Routing: the app keeps no let-go pass's handle, which only tests join (#8805)\n\nShared::letting_go kept every let-go pass's JoinHandle in the app, though\nonly LetGoWaits, a test's, ever joined one. It is a test's field now; the\napp's passes run detached.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n* Link: a link down for a moment is no end of a program followed over it (#8805, D-8733-3)\n\nD-8733-3 says a link down for a moment is not the program's end, but a\nlink's end told every follower WithTheHost and when_a_program_ends passed\nit on as the end, so the routing let a link go while a driverless browser\nstill ran over it. A program's end is now followed by FollowedEnd: a link\nits host let go of moves the follow to the next link opened; one that ends\nfor good (the window ended it, or its runner or pool went, or its runner\nwas left behind) tells the follower. ADR 0068 amended (D-8805-1 to 3),\nchangelog fragment.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n* Routing: a RunnerLink says its draining runner, never inferring it from its name (#8805)\n\nRunnerLink::runner() took a link as a draining runner's wherever its name\nwas not the pool's. It now holds the draining runner it is reached by the\nname of, or none, and the name is read from that.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n* Routing: a host left on a draining runner holds its RunnerLink, not a pool and runner loose (#8805)\n\nLeft kept its pool and its runner as two fields, and host_over compared\nthem by hand. It holds the link it reaches that runner over now, as\nMovedOffHost and BrowserOver do, and StayedHost carries it.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n* Routing: MovedOffHost's link is read by its field alone (#8805)\n\nMovedOffHost had a link() accessor beside its link field, and both were in\nuse. The accessor is gone.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n* Link: past MOST_STARTS_KEPT only the oldest Start is let go of, as past MOST_UNCLAIMED_ENDS (#8805)\n\nThe registry calls MOST_STARTS_KEPT a backstop like MOST_UNCLAIMED_ENDS,\nbut it still cleared every Start it kept at once. Both are now an\nOldestGoFirst, which lets the oldest kept go past its bound.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n* Test: a routed pool's driverless browser's end is waited for, not slept for (#8805)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n* Review of #8805: a follower is told as the host lists its program no more or its pool goes, and holds no link\n\nFrom the code review: a program the host no longer lists (closed while no\nlink heard it) counts as ended, not only one listed with an exit; a\nfollower waiting for the next link is told as its pool is removed, since\nnone will open; the end of a draining runner's link a host stays on is the\nend there, never followed over the pool's next link, which reaches another\nrunner; the link stayed on is held weakly; a project with no id says it\nwill not ask. The test of a link that drops waits for the follow to move\non, not a fixed sleep. ADR amendment updated.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n* Routing: let-go passes are counted, not kept by handle, in the app and its tests alike (#8805)\n\nThe #8816 review: letting_go was split between cfg(test) and cfg(not(test))\narms. A pass now counts itself from before it is spawned and down as it\nends (PassEnds), and LetGoWaits waits for the count to reach none. No\nhandle is kept, and the shipped path is the tested one.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n* Review of #8816: an end heard while the link was down is told once the project is held again; unknown is never ended\n\nB1: the host was asked whether a program ended as the new link opened,\nbefore the project was held on it, and refused; the end of a browser that\nended while the link was down was never told. It is asked once the project\nis held on the link (HostLink::once_held).\nB2: Connection::of_project handed back a link its host let go of, so none\nwas dialled in its place and a follow waited for ever. An ended link is\nforgotten and the next ask dials anew (closes #8814).\nB3: a program the host does not list was told ended, though a host lists\nnothing to a link it does not know the window of and no browser to an\nolder window. Only one listed with an exit is.\nN1: a follower waiting for a link to a runner that went, or to a fresh\nrunner's connection that went, is told, as at a pool's removal.\nAlso: the tells go through the link's one async tell (no raw\nspawn_blocking, over the hand-off ceiling); EndsForGood and TellOnce name\nwhat travelled loose; tests drive the real sequences (a host-side drop\nwith no hand-made forget, a real eviction, the ended_before bound through\nhear) and none passes on the merge base without a reason.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n* Review of #8816: a program its host forgot is ended where the host lists all it holds; a runner's going tells only its own waiters\n\n(1) Counting only 'listed with an exit' left a follower waiting for ever\non a browser the runner closed, or forgot as its host quit or started\nagain, while the link was down: the host lists it no more and tells no\nnew link of it. Where the host lists every program it holds for the\nwindow (1.39 or later, and not relayed or named on the link), a program\nit leaves out has ended. Elsewhere, unknown is still never ended.\n(2) A runner's going told every waiter on the pool's connection, though\nanother project's browser ran on the runner still kept. Each waiter now\nremembers the runner its link reached, and only waiters after a link to\nthe runner gone are told, whether or not the window still held that link.\nAlso: when_it_ends is main's again for every other caller, and only a\nfollow is told WithTheHost on a link that ended; a NotHeld push and a\nlink's end clear what was held on it; a program's end is told off the\nruntime's workers; the listing decision is two pure functions, tested\nwithout racing two answers; #8814's re-dial is tested, and needs no\nbackoff, as one ask dials once.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y2WK9F5HAK8XXW50TMSE9D\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T19:32:33Z",
          "tree_id": "69613f6c80a56bc9bad7a76b9ff798cfa4099735",
          "url": "https://github.com/purlis/purlis/commit/269b1c8ab6acc9a011086c98550c13c2d0a2134b"
        },
        "date": 1796330500204,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 43, 41, 37, 43, 39, 39, 40, 41, 41 ms; worst 48 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 45, 43, 46, 45, 44, 43, 42, 43, 42 ms; worst 56 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 74, 50, 48, 51, 67, 53, 45, 51, 52, 55 ms; worst 74 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 54, 50, 50, 48, 57, 48, 51, 50, 46 ms; worst 57 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 37, 42, 42, 42, 32, 39, 40, 50, 45 ms; worst 50 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 309.5,
            "unit": "ms",
            "extra": "median of 10 switches: 309, 307, 313, 308, 313, 328, 308, 303, 310, 321 ms; worst 328 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 46,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 48, 46, 47, 49, 41, 43, 43, 46, 46 ms; worst 49 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 130.5,
            "unit": "ms",
            "extra": "median of 10 switches: 129, 129, 126, 136, 156, 131, 136, 130, 125, 145 ms; worst 156 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 44, 41, 42, 38, 37, 43, 42, 41, 39 ms; worst 47 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 38, 39, 34, 37, 38, 41, 37, 39, 39 ms; worst 41 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 39, 43, 43, 40, 45, 45, 43, 40, 43 ms; worst 47 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 40, 40, 42, 36, 41, 39, 42, 44, 42 ms; worst 57 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 59, 43, 46, 42, 38, 43, 37, 40, 38 ms; worst 59 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 263,
            "unit": "ms",
            "extra": "median of 10 switches: 265, 267, 262, 277, 262, 262, 273, 264, 254, 261 ms; worst 277 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 49, 50, 49, 50, 47, 42, 47, 49, 52 ms; worst 52 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 127,
            "unit": "ms",
            "extra": "median of 10 switches: 145, 134, 126, 123, 127, 128, 127, 127, 140, 121 ms; worst 145 ms; commit 269b1c8ab6acc9a011086c98550c13c2d0a2134b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "1574a95a6254f887e025bdd19ad5ac36e70543b0",
          "message": "Forge verdict census: the proxy's verdict on every GitHub repo route and Repository field, and schema.rs checked against GitHub's schema (#8827) (#8854)\n\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YMSDVEH5DZSJSTVC9WJBMZ\nPurlis-Persona: steward\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T20:44:10Z",
          "tree_id": "d4f383f862ac90702fc77369265091d940b44dc7",
          "url": "https://github.com/purlis/purlis/commit/1574a95a6254f887e025bdd19ad5ac36e70543b0"
        },
        "date": 1796338346517,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 44, 41, 40, 42, 40, 39, 41, 43, 42 ms; worst 46 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 44, 42, 44, 46, 44, 44, 44, 42, 43 ms; worst 57 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 52,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 69, 56, 46, 50, 68, 52, 47, 52, 44 ms; worst 69 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 51, 52, 54, 51, 50, 56, 50, 51, 49 ms; worst 56 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 40, 41, 51, 44, 45, 42, 40, 43, 47 ms; worst 51 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 310.5,
            "unit": "ms",
            "extra": "median of 10 switches: 315, 307, 309, 321, 306, 312, 309, 307, 331, 337 ms; worst 337 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 46.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 44, 47, 53, 64, 49, 46, 63, 41, 43 ms; worst 64 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 127.5,
            "unit": "ms",
            "extra": "median of 10 switches: 128, 126, 139, 154, 115, 135, 126, 127, 119, 141 ms; worst 154 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 43, 39, 39, 54, 39, 41, 41, 41, 40 ms; worst 54 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 39, 41, 38, 39, 39, 40, 39, 38, 40 ms; worst 41 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 40, 41, 44, 42, 45, 42, 44, 42, 44 ms; worst 45 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 37, 37, 43, 40, 42, 40, 43, 40, 44 ms; worst 44 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 40, 43, 53, 52, 40, 44, 44, 41, 50 ms; worst 53 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 265.5,
            "unit": "ms",
            "extra": "median of 10 switches: 267, 268, 261, 266, 258, 258, 269, 258, 265, 277 ms; worst 277 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 45,
            "unit": "ms",
            "extra": "median of 10 switches: 65, 46, 42, 52, 46, 45, 41, 44, 45, 44 ms; worst 65 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 128.5,
            "unit": "ms",
            "extra": "median of 10 switches: 155, 127, 123, 129, 127, 140, 138, 132, 123, 128 ms; worst 155 ms; commit 1574a95a6254f887e025bdd19ad5ac36e70543b0, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "3139c923894a2d3cf6fbd28b727f7d2cde328245",
          "message": "N2.1: the narrowed head, \"Only <name>\", its facts line and the chat count (#8810)\n\n* N2.1: the narrowed tree's name pins its repo, \"Files of one in svc\" (#8179)\n\nRed: since N1 every pick takes the cockpit path, whose tree was named\nby the folder alone. A repo's own folder stays \"Files of svc\".\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the narrowed tree is named by its folder and its repo (#8179)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: red tests for the narrowed head's words, its family and its cockpit tests (R-380, R-381, R-382, R-438, R-439, R-440)\n\nheadWords.test pins the title, its accessible name, the chat count and\nline two word for word. parts_explorer_head_tests pins the family in the\nmanifest, each step at 3:1 against the role in every shipped appearance\n(red with the ghost's surface.hover: 1.00:1), and a theme's step reaching\nthe head's buttons. The cockpit tests read the head in place of the\nbreadcrumb and header.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the narrowed head, and its explorer-head family (R-380, R-381, R-382, R-438, R-439, R-451, R-455)\n\nThe narrowed Explorer draws one head in place of the breadcrumb and the\nheader: \"Only <name>\" after its mark, cut at a word by L2's CutWords,\nthe chat count (its room kept with none) and Collapse all; line two's\nfacts, then Merge into main, Mark done and Copy branch name (none on a\nrepo's own folder, which reads \"on main\"); line three's New chat here\nand Whole workspace with its cap's room kept. All of it the real Button,\nIconButton and Menu.\n\nThe explorer-head family is the core's: its role (list.selected) and\nits hover and pressed steps (text.quiet, text.secondary), each over\n4.5:1 against the role in every shipped appearance, with the role's\ncolour for words on them. A theme's step reaches the head's buttons in\nthat state. More contrast never moves a ground on either side of a pair.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the sidebar's title is the narrowed head's \"Only <name>\" (R-438, R-439)\n\nWhile the Explorer is narrowed its head draws the title row, so the\nregion's own title, the workspace, gives way to it and the place is\nnamed once. A chat chosen from the head's count comes forward through\nthe window's showChat. The window test reads the title by its name\n\"Explorer: only one, svc\"; red with the region's title kept.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: red test, no lone Files row under the narrowed head (R-382)\n\nThe narrowed tree starts with its folder's own rows at level 1. The\ncockpit tests that walked from the Files row walk from src/ and\nREADME.md instead; the #3532 test holds the tree the plane lands into.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the narrowed tree is its folder's own rows, with no lone Files row (R-382)\n\nThe cockpit draws its folder's rows as the wide view does (TopItems,\nfileTreeRows), so the first file row sits right under the head. The\nreal-core e2e reads the new head and its rows.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: red tests, the head's steps are quiet fills with a 3:1 edge (D28.29, R-382); its stories and the cut's unit\n\nD28.29 reads R-382's 3:1 as each step's edge. The core test holds each\nedge at 3:1 against explorer-head in every shipped appearance over a\nfill that is no mark of its own, the stylesheet drawing each edge (red:\nno edge was drawn), and a theme's edge reaching the head's buttons.\n\nExplorerHead.test cuts the long name at a word with an injected measure\n(red when the head drops its measure). The window test holds the view's\nword, Explorer, while narrowed (R-507; red with the view renamed).\nExplorerHead.stories holds the head's plays on N1's stage, which now\ntakes chats, the head's offers and a width, and lets its title give way\nwhile narrowed as PlaneView does.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the head's steps, quiet fills with a 3:1 edge (D28.29, R-382)\n\nUnder the pointer and pressed, a head button takes the ghost's quiet\nfill with the primary words, and a 1px edge on its own border: the muted\ntier under the pointer, the secondary pressed, each held by the engine\nat 4.5:1 on list.selected. The inverted fills, their two pairs and the\nmore-contrast change they needed are gone: least.rs is main's again.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: changelog fragment for the narrowed head\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: review, tests for the count with no chats and pressed, its one room in every head story\n\nThe cut's unit waits with Testing Library's waitFor. A head with no\nchats draws no count and keeps its room; a chat chosen from the count\ncomes forward. Each head story holds the count to its one width, Y's\nwith none, and the own folder's buttons take the hover edge too.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: review, the count's room is one width, New chat here starts a chat, the head's words in one place\n\nThe count's room is a width, not a minimum, so a wider count never moves\nthe title's cut. New chat here is the window's New chat, which starts at\nthe narrowed spot (N3 gives it its slot). The head's name and \"Only\"\ncome from headWords; HeadPart takes only its empty mark. The e2e finds\nthe head by its role's name. docs/ui-primitives.md names the family.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: rustfmt, and the head's edges kept to the tests that read them\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: prettier on the head's words test\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: CI, the name's gap on a core token; the head's plays read what is drawn\n\nThe geometry guard refused the name's literal 0.3em gap: var(--space-1).\nIn the plays: the title is read by its drawn words, not with the copy a\nreader hears; the own folder's chats work under repos/site, where the\nstage puts it; the 135 px band is the comfortable density's, the compact\none only held under it; and at twice the text line three is held to one\nline with the cap's room, not inside the sidebar, which D28.26 lets the\nExplorer scroll sideways past.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: red tests, a null status, and a narrowed folder a kept fold shut (#8810 review)\n\nA status the core answers with null threw in the head's render, which\nunmounted the window (web part 1's WorkspaceLifecycle). A fold kept shut\nfor the narrowed folder (a one-repo workspace's repo row, or an earlier\ncockpit's Files row) left the narrowed tree reading for ever, with no\nrow to open it. Each red: TypeError reading 'folders'; no README row.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: a null status reads as no changes yet; the narrowed folder opens whatever fold was kept (#8810 review)\n\nchangesOf reads null as unread, as status?.folders did. No kept shut\nfold closes the narrowed top, which draws no row of its own. tools/\nci-scope.mjs names explorer-head.css among the window's files Rust\nreads (its family tests include it); without it, 'every file of the\nwindow's sources that Rust names is one Rust reads' fails.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: red tests, the place named once, Copy branch name, both troubles (#8810 review)\n\nThe head's region is named by its title, \"Explorer: only fix/one, svc\",\nin the units, the window tests, the plays and the e2e. Copy branch name\ncopies git's branch, and on a detached HEAD copies nothing (the folder's\nname was copied). Both troubles are said when both reads fail (only how\nfar it is was said). The hover play skips a button by aria-disabled, as\nthe family marks one.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the place named once, Copy branch name on a detached HEAD, both troubles, targets() by the family's name (#8810 review)\n\nThe head's region takes its title's name (aria-labelledby). The cockpit\ncarries git's branch apart from its name: Copy branch name is unavailable\non a detached HEAD, with why. Line two says each trouble. targets() reads\nthe family's declared name. FilesRow takes a name; the comments of the\ncockpit's Files row are gone with it.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* mutation probe: seven play mutations (reverted next)\n\nOne mutation aimed at each story's first check, to show each play red\n(#8810 review, item 4). Reverted in the next commit.\n- R-380 WaysBackOut: the branch's mark is not data-mark=\"branch\".\n- R-381 KeyboardOnly: Copy branch name before Merge in Tab order.\n- R-382 NarrowedToY: an empty count's room pushes the first row down.\n- R-394 OwnFolderHead: the title row's Collapse all below 24 px.\n- R-470 TheLongNameInTheHead: the hover edge border.subtle (<3:1).\n- R-471 HeadAtTwiceTheText: line three's cap loses its room.\n- R-464 shares HeadAtTwiceTheText, after the cap check fails first.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* Revert \"mutation probe: seven play mutations (reverted next)\"\n\nRun 47148463843 showed each aimed play red in Chromium and WebKit\n(stories 6/12 shards); the head is back as 1679d59ec0 left it.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the stories' baselines, as run 47155987078 drew them\n\nExplorerHead's six stories, new (144); ExplorerNarrowing's (144), whose\nsidebar title gives way to the head while narrowed. Pulled with\ntools/story-baselines-pull.mjs 8810 after a run whose plays all passed.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: red tests, a name never drawn empty and line three never clipped (D28.30)\n\nwordCut: a first word wider than its box is cut by characters (graphemes)\nand ends with \"…\", never clipped to nothing; a one-word name in a narrow\nbox draws its start and \"…\". Red: \"Supercalifragilistic…\" drawn whole\nand clipped. The testkit and the CutWords story take a character cut of a\nfirst word wider than its box, and refuse a name drawn as nothing.\nHeadAtTwiceTheText checks the name is drawn, and that New chat here and\nWhole workspace each lie whole in the head with their labels unclipped;\nline three keeps one line only at the text's own size. Run 47155987078's\npictures show the defects these name: \"Only\" with no name, \"Wh\".\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: cut a too-wide first word by characters; line three wraps (D28.30)\n\nwordCut cuts a first word wider than its box by grapheme clusters, its\ntrailing punctuation trimmed, never fewer than one, then \"…\": a name is\nnever drawn empty, and is clipped only where one character and \"…\" do\nnot fit. Intl.Segmenter needs ES2022.Intl in the app's lib. Line three's\nbuttons are the family's wrapping ButtonRow, spaced as the head's lines.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: changelog, a too-wide first word is cut with \"…\" (D28.30)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the title row wraps at twice the text, so the name keeps room (D28.30)\n\nAt 2x the count and Collapse all took the whole row and the name's room\nwas 0px wide, so it was never measured and never cut. The title asks for\nsix chromes; the count and Collapse go to a second line when it can't\nhave them.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the cut-at-words check knows a first word with its punctuation trimmed (D28.30)\n\n\"Runners…\" from \"Runners:\" is a cut at a word, not by characters: the\ncharacter-cut branch now compares against the word without its trailing\npunctuation. Run 47179530824's CutWords AtTwiceTheText showed it.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the stories' baselines, as run 47183172611 drew them (D28.30)\n\nAt twice the text the head's name is cut with \"…\" and Whole workspace\nis drawn whole; the 1x heads move by a pixel or two with the wrapping row.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the scenario finds the narrowed head by the region its title names\n\nSince the head's region took its title's name (1679d59ec0), wdio's aria/\nselector finds the title, which holds the name as its aria-label, and its\ntext has no line two: \"the header never counted the branch against main:\nOnly fix-loginfix-login\" (scenario tests part 3, runs on be2762e0ce and\ne46f0a5210). The spec now takes the region the title labels.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the head's stories spell the purlis name in their fixture paths\n\nThe old-name guard (rust tests part 4) found `charter/` in two fixture\npaths in ExplorerHead.stories.tsx.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the head's stories take their fixture paths from the stage\n\n0594b0527b's spelled-out purlis paths no longer matched the stage's plane,\nso a chat's folder was not the narrowed one and the count was not drawn\n(stories chromium 6/12: no \"2 chats in this folder\"). The stories now\nbuild them with the stage's own pathIn and STAGE_PLANE, and spell no old\nname themselves.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* PROBE (instruction 286): break the four checks never seen red, and R-464; reverted next\n\n- unit \"draws no count…\": the empty count is not marked empty.\n- unit \"brings a chat forward…\": the menu brings the next session forward.\n- the_title_is_cut_the_same_with_one_and_two_chats: the count grows with the room left.\n- D28.30 (2), at 2x in normal-density cells: line three's row cannot wrap.\n- R-464, at 2x in compact cells: each row lies over the one above.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* PROBE 2 (instruction 286): the title-cut check and R-464, aimed again; reverted next\n\nProbe 1 (77280cb1fd) showed both units and D28.30 (2) red. Its count probe\ncut the name, so WaysBackOut went red on the name first. Its row probe found\none row in the head's sidebar, which cannot overlap. Here the count's button\nruns past the count's fixed room, and at 2x in compact cells the page\nscrolls sideways.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: revert the probes of instruction 286 (77280cb1fd, d037642f19)\n\nExplorerHead.tsx and explorer-head.css are back as 9c725ea259 had them.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: the grapheme segmenter is made the first time a word is cut by characters (review nit)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: drop CutWords' first-word-wider pictures so the stories run draws them again (review)\n\n20 of the 24 still showed the clipped word with no \"…\" and passed only\ninside the comparator's 32-pixel allowance. With no reference the run fails\non them alone and draws them; they come back with story-baselines-pull.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n* N2.1: CutWords' first-word-wider baselines, as run 47214500010 drew them\n\nEach now shows the word cut by characters with its \"…\", none clipped.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXVA1H0G4KNXQFZSE90XMG\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-03T23:32:21Z",
          "tree_id": "ea19e9f7bf7ae92298dac80bb0bec64fa2f049df",
          "url": "https://github.com/purlis/purlis/commit/3139c923894a2d3cf6fbd28b727f7d2cde328245"
        },
        "date": 1796345787288,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 38, 57, 38, 37, 39, 38, 39, 39, 38 ms; worst 57 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 39, 43, 42, 42, 42, 42, 41, 42, 43 ms; worst 55 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 53,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 53, 48, 55, 53, 53, 54, 63, 53, 57 ms; worst 63 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 52.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 53, 52, 52, 52, 45, 53, 73, 53, 73 ms; worst 73 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 45,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 46, 48, 45, 41, 44, 38, 45, 37, 45 ms; worst 48 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 326.5,
            "unit": "ms",
            "extra": "median of 10 switches: 331, 324, 322, 338, 328, 328, 325, 323, 316, 335 ms; worst 338 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 43, 42, 42, 37, 44, 37, 50, 63, 41 ms; worst 63 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 127,
            "unit": "ms",
            "extra": "median of 10 switches: 142, 122, 145, 125, 127, 135, 129, 125, 127, 124 ms; worst 145 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 42, 43, 41, 39, 43, 43, 38, 40 ms; worst 45 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 39, 39, 41, 40, 37, 38, 39, 39, 40 ms; worst 41 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 41, 41, 42, 43, 44, 42, 43, 42, 44 ms; worst 44 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 40, 41, 42, 39, 43, 40, 43, 42, 43 ms; worst 57 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 43, 45, 41, 44, 39, 46, 49, 45 ms; worst 49 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 263,
            "unit": "ms",
            "extra": "median of 10 switches: 265, 270, 263, 255, 252, 286, 258, 264, 263, 253 ms; worst 286 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 42, 42, 42, 47, 50, 53, 43, 45, 43 ms; worst 53 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 127,
            "unit": "ms",
            "extra": "median of 10 switches: 122, 124, 124, 128, 128, 126, 128, 159, 128, 118 ms; worst 159 ms; commit 3139c923894a2d3cf6fbd28b727f7d2cde328245, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "e7583f2f95270ceccaa2dfbcd28262f585ba4b44",
          "message": "Leak guard allowlist, round 3: a hook skip found by its words alone is refused (replaces #8821) (#8870)\n\n* The guards read a parameter expansion's default as bash expands it (#7752, #7849)\n\nA file the default, assignment or alternate word of a ${…} names is opened as far as the leak guard is concerned, in every spelling the line can give it: cat ${x:-.charter}/vaults/f.json reads the vault while its text names none. A word that holds a default and has too many spellings to read is refused as too big to check; one with no default is read as written, as before.\n\nThe lexer reads a ${…} across lines, as bash, dash and zsh do, so a # line in it no longer hides a quote, and with it the commands after it, from every guard. The newline makes the line read the old way too, so a ${ a heredoc body leaves open still hides nothing after its delimiter.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8SEYF41XA9M0A3S9Z0TZ8ZZ\nPurlis-Persona: steward\n\n* The guards read every form of a ${…}, its source and its default (#8598 round 2, #7752, #7849)\n\nA ${…} that holds a substitution and spans lines is no longer read line by line where a\ncomment would hide what the shell runs: the call is refused as unreadable. The leak guard\nreads a path's expansions from its source (a quoted brace is no brace), reads array,\nreplacement and substring forms, refuses zsh's forms, reads $name, $@ and $(…) as empty,\nand spells the cd and env -C directory too. Every arm and the merge hold also read the line\nwith each default taken, so a program, verb or flag a default writes is seen.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TWSDW9WS05GK683XSHC27Z\nPurlis-Persona: steward\n\n* A word the lexer cuts at a substitution is read whole, and a case subject keeps its default (#8598 round 2)\n\nThe leak guard reads a ${…} that holds a substitution as the whole shell word it begins\n(paramword::word_end), so ${x:-.charter$(true)}/vaults/f.json is one path, and a ${\nwith no } after it is a bad substitution read as written, as before (no recorded row\nmoves). The line with each default taken leaves a case's subject as written, so\ncase ${1:-a b} in … is no unreadable header.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8TWSDW9WS05GK683XSHC27Z\nPurlis-Persona: steward\n\n* A line the defaults-taken rewrite cannot read is refused, and paths are read in linear time (#8657 round 3)\n\nFIX A: with_defaults_taken returns LineUnread where it cannot find a\n${…} or $(…)'s end for certain; the gate refuses with a sentence of its\nown and the merge hold holds the line on its own. FIX F: the leak guard\nindexes word sources once per line, caches spellings and spells cd moves\nlazily. FIX B-E: only a real case header keeps its subject's default,\nalternates are taken on a line of their own, a ' in a double-quoted\n${…} is a character, and cd/pushd/env -C directories, function bodies\nand part-word operands are read from their quotes.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VB5CG1HDG1CS8ZMZ5MB2PK\nPurlis-Persona: steward\n\n* A word cut at a substitution in front of the program places no program (#8693 round 4)\n\nThe lexer cuts env -C .charter$(true), --chdir=…$(true) and\nx=$(case …) at the $, and the substitution's words follow in the\nsegment, so the leak guard named true as the program and never saw the\ncat. Where an assignment or a wrapper's value ends at such a cut, every\nword after it is now read as a file the command may open, from the\ndirectory -C names. A backtick-only line's words are read from their\nsources, and a path opened through zsh's $name:h modifier is refused\nas unreadable. Generated corpus rows 1112, 1550 and 2216 move lr from\nnull to the read refusal: each is a line no shell runs.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8VZRCN0WK1384NXGBK0XJSA\nPurlis-Persona: steward\n\n* An expansion in front of the program leaves the next word the program (#8706)\n\n`$a cat <vault>` runs `cat` where `a` is unset, and every guard read\n`$a` as the program. The line read with every variable unset\n(paramword::with_defaults_taken, which the gate and the merge hold\nalready read) now takes off a `$name`, `${name}`, positional or `$@`\nthat stands where a command word begins: at the start, after an\noperator, a reserved word, an assignment, a redirection or a wrapper.\nWhere it is quoted alone (`\"$a\" cat`) an empty word stays, as the\nshell runs nothing then. A one-pass reader finds the command\nposition, so a line is read in linear time; a line with such a word\nand a part that cannot be read is refused as unreadable, as one with\na `${` is. No recorded corpus row moves.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8W4ZY6BE8XNDJYX187BHMAQ\nPurlis-Persona: steward\n\n* A word in front of the program hides it in no other way (#8723 round 2, #8724)\n\nThe guards now find the program behind more of the words that can stand in front of it:\n- an empty expansion inside a double-quoted substitution or backquote: each substitution is\n  read with a lead-word reader of its own;\n- a replacement and a form not read (zsh's flags among them), as giving nothing where the\n  variable is unset;\n- a wrapper by its path's last segment, lower-cased, from the guards' own wrapper table;\n- a redirection's &, |, ! and a descriptor (2>, {fd}>);\n- zsh's $=a, $~a, $^a, $a[1], $aé and $12.\nA subscript or modifier whose end is not read makes the line unreadable.\n\n#8724: a descriptor in front of its redirection is no program (2>/dev/null cat <vault>), and\nneither is an array element's or an array's assignment (a[0]=1, x=( 1 2 )). The leak guard\nreads a brace expansion that makes the command ({cat,<vault>}).\n\nRecorded corpus: lp, sec and gseg move on oracle row 156 and generated rows 1286 and 1712,\nand lr on row 156 from null to the read refusal (2>/dev/null env cat <vault> named 2 as the\nprogram). No verdict loosened.\n\nAlso fixes a panic in the leak guard's short-option tail on a wide letter (-Ïx), found by its\nproptest. eval, bash -c and sh -c stay for #8627.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WDVSGDDJH6ZZ5EARQ5PCRE\nPurlis-Persona: steward\n\n* An ordinary default's row quotes its split word; the split hold is #8686's (#8720 round 2)\n\nAfter main brought in merge guard round 4 (#8686), the row\nVERSION=${VERSION:-$(git describe --tags)} ... make VERSION=$VERSION was held.\nThe default reader plays no part: the same line with no ${...} is held too,\nbecause #8686's floor holds an unquoted word split from a value the line sets\nfrom a substitution, for any program that may run its words (make may).\n\nThe row now quotes the word, as the ordinary use does, and keeps the default\nitself in the line. A new test pins the unquoted form as held with and\nwithout its default, so the hold is seen to be #8686's.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WK4DBA01FBNFJ93VXB78KX\nPurlis-Persona: steward\n\n* The split-hold test opens unsteered (#8720 round 2)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WK4DBA01FBNFJ93VXB78KX\nPurlis-Persona: steward\n\n* A line that names a vault or a hook skip runs only programs written plainly (#8738 round 3)\n\nBehind the readers of each form a word in front of the program can take\nstands one rule (plainlead): where a line names a vault path, or\n--no-verify or -n with commit, every simple command's program and every\nword in front of it is plain text, or the line is refused as unreadable.\nA vault path built from unquoted braces or globs is refused wherever it\nstands. zsh's repeat N and env - are read as wrappers. A zsh modifier\nafter a plain $NAME is read only for zsh's letters before a non-word\ncharacter, so sudo chown $USER:staff f passes again. Twenty corpus rows'\nlr move to the new refusal (fixtures/corpora/README.md).\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WMB02ZEH5F7DW19BB9MSZ7\nPurlis-Persona: steward\n\n* Every zsh modifier letter is still read before a character that ends a word (#8738 round 3)\n\nSelf-review: following the brief's list dropped :P, :g, :w and :&, so\ncat .charter$y:P/vaults/f.json (y=/) passed. The word-character rule alone\nlets $USER:staff and $HOST:tmp through. And clippy's while-let.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8WMB02ZEH5F7DW19BB9MSZ7\nPurlis-Persona: steward\n\n* A scan in step with the shell, and a vault path the shell decides, near a vault (#8741 round 4)\n\nRe-records the s4seg key of oracle row 156 and generated rows 1286 and\n1712, which #8738 round 2's redirection step moved and did not record.\n\nInside double quotes and a heredoc's body, $' and $\" are letters; the\nscan opened a string there and swallowed the next command, which the\nshell ran (echo \"$'\"; \"$@\" cat <vault>; echo \"'\"). A heredoc body that\nstarts at a newline among an array's values is read as its body. A line\nthat ends open is no longer passed: bash runs the lines before such an\nerror, and a scan out of step ends open where the shell does not.\n\nA word with the state folder's name in it, or a glob that could match\nit, counts as naming a vault where the shell decides the entry after it\n(an expansion, a substitution, a brace, a glob that could match vaults,\nfingerprint.key or vault-links.json), read past ., .. and empty segments.\nThe leak-guard corpus moved lr toward refusing on 38 generated rows.\n\nDirectory changes, symlinks and a .. inside an expansion: #8742.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8WSAMZSDXKQNCY8PDDPC2H3\nPurlis-Persona: steward\n\n* Inside a backquote a comment ends at the backquote, and a heredoc a substitution cannot hold is unread (#8759)\n\nThe plain-words backstop read the line after `echo `cat <<E`` or `echo $(cat <<E)` as the\nheredoc's body, and a `#` inside a backquote as a comment to the end of the line. bash 3.2 and\nzsh 5.9 close the substitution first and run the next line as a command, so a vault read\nbehind `\"$@\"` passed every arm. Now a comment in a backquote ends at it, a heredoc opened in\na backquote is unread, a heredoc opened in a `$(…)` must have its body in it, a newline in a\nsubstitution with an outer heredoc pending is unread, and a `)` in a comment in a\nparenthesised list is unread. Thirteen corpus rows of the $(…) shape move `lr` to the\nbackstop's refusal (fixtures/corpora/README.md).\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8X0PHPSCKZ2BV69DVE0XMHK\nPurlis-Persona: steward\n\n* Inside a backquote, a quote that a backquote would end in bash is unread (#8775)\n\nIn bash 3.2 and 5 a ' or $' string opened inside a backquote ends at the closing backquote,\nwhile the plain-words backstop let it span past and took the vault read after it for quoted\ntext: `echo \\`echo '\\`; cat <vault>; echo \\`'\\`` and its double-quoted and arithmetic\nvariants passed all four gate arms. zsh does span, so the reader takes bash's stricter reading:\ninside a backquote, a single-quoted or ANSI-C string holding a backquote is unreadable, which\nis refused near a vault or a hook skip. A double-quoted string already held this rule. No\ncorpus row moves: the backstop answers alike on base and branch for all 442 rows that hold a\nbackquote.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XACQZ5VCAFZEPDYRZQTJ2Q\nPurlis-Persona: steward\n\n* Inside a backquote, a backslash before \\, $, a backquote or a double quote is unread (#8783)\n\nInside a backquote the shell turns \\\\ into \\ before it parses the text, so \\\\' is an escaped\nquote there. The plain-words backstop skipped \\\\ as a pair and then opened a quote that hid\nthe vault read after it: `echo \\`: \\\\'; \"$@\" cat <vault>; : \\\\'\\`` and its double-quoted and\n\\\\\" twins passed all four gate arms, while bash 3.2, bash 5.2 and zsh read the file. Inside a\nbackquote, a backslash before \\, $, a backquote or a double quote (which a double-quoted\nbackquote also un-escapes) is now unreadable, in words, double- and ANSI-C-quoted strings,\n${...} and arithmetic: refused near a vault or a hook skip. A \\\\ inside single quotes is read\nas before. All 67 lines of the reviewer's probe are refused, ordinary.txt keeps its verdicts,\nand no corpus row moves (the leak-guard mismatch lists are identical on base and branch).\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XERVNV7BH08HHFJ0HX7J51\nPurlis-Persona: steward\n\n* A `)` a `(` of the comment's own closes ends no substitution (#8770 round 6)\n\n`echo \"$(echo hi # $(cat <vault>)⏎)\"` was refused near a vault: round 5 read any `)` in a\ncomment in a parenthesised list as unreadable, since bash 3.2 ends a `<(…)` there. bash 3.2\nand 5.2, zsh, ksh and dash all read that line's comment to the newline and run nothing in it,\nand none of them ends a `$(…)` or a `<(…)` at a `)` that a `(` earlier in the same comment\nbalances. Such a `)` is now read; one no `(` of the comment's own balances stays unread.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XGCYF0NAZJHYRP1P2XGZ1V\nPurlis-Persona: steward\n\n* A comment holding a `)` inside a substitution is unread again (#8799 round 7)\n\nRound 6 (83fc94b263) read a `)` in such a comment when a `(` earlier in the comment balanced\nit. bash 3.2 (and macOS's /bin/sh) honours quotes and backslashes when it looks for a\nsubstitution's end, so a quoted or escaped `(` balanced the scan but not the shell, and\n`echo $(echo hi;# '(' ) ; cat <vault>⏎)` ran the read. By the person's ruling of 2026-12-03\nthe guard refuses what it cannot place near a vault, rather than imitate shell corners: the\nloosening is reverted, the review's twelve bypass lines join the four-arm test as read by\nbash 3.2, and `echo \"$(echo hi # $(cat <vault>)⏎)\"` moves to the accepted false refusals.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XT4J7EGEM6F7JG8PDXP2ZV\nPurlis-Persona: steward\n\n* Leak guard step 2: an allowlist near a vault (ADR 0125, amended 2026-12-03)\n\nWhere a line names a vault path, or a git commit hook skip, a hooks\ndirectory or git's config, the whole line must be plain words, simple\nquotes, ; && ||, plain redirections and the quoted commit-message\nheredoc, or it is refused with the construct and its position. The\nold backstop still runs behind it as tier 2, so nothing loosens.\ncherry-pick, revert, merge, rebase and am are no trigger: a known\npre-commit gap the ADR records.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8XXSGADDW3GC0D4NWTPPQFV\nPurlis-Persona: steward\n\n* Leak guard allowlist, round 2: the commit-message idiom only as git commit -m's value, quote-aware git words, zsh's -, git-<sub> binaries and git.exe, one walk per git run (#8812)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y9DVMX2MSHZ63PGAWEENC1\nPurlis-Persona: steward\n\n* Leak guard allowlist, round 2: a linear-time test of the git -c run, the ADR amendment and changelog fragment (#8812)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Y9DVMX2MSHZ63PGAWEENC1\nPurlis-Persona: steward\n\n* Leak guard allowlist, round 3: a hook skip found by its words alone is refused (#8821)\n\nTier 1's hook-skip trigger is now the commit guard's verdict, ahead of the grammar: a git\nword, later `commit`, later an -n cluster or --no-v in any abbreviation; or a git word with\n-c/--config-env/config of a key that moves the hooks or includes a file, or of an alias whose\ntext skips them. No reading of git's options, the program in front of git or the line's\ngrammar decides it.\n\ngit's words are read a third way, as the shell splits them with an empty quoted word kept and\na $(...) inside a word kept whole; round 2's two readings stay as they were. --shallow-file and\n--attr-source take a value. A git word with a later `commit` marks a commit line.\n\nThe replay over 167,057 commands outside guard work: 157 newly refused against #8821, none let\nthrough. Over the round's budget: held for a steward decision.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YKCF7MFHMJ78ZDJMCANTF6\nPurlis-Persona: steward\n\n* Leak guard allowlist, round 3: the hook-skip verdict reads one physical line (#8821)\n\nThe steward's decision: every word of a hook-skip, config or alias verdict stands on one\nphysical line of the command (a backslash-newline joins two). A command split across lines\nfalls back to round 2's trigger and the grammar, which now refuses a newline inside quotes on a\nline where a git word has `commit` after it. A commit-message heredoc's body is no longer\nspliced into the verdict's line.\n\nThe replay over 167,057 commands outside guard work: 22 newly refused against #8821, none let\nthrough (157 when the verdict read the whole command).\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YKCF7MFHMJ78ZDJMCANTF6\nPurlis-Persona: steward\n\n* Leak guard: read_by_the_arms answers before either tier again, so tier 1 refuses before tier 2 (#8856)\n\nThe merge def452bb8d carried main's unread_near_a_vault tail into\nleakguard::read_by_the_arms, so the tier-2 sentence answered 67 recorded\nlr rows ahead of the allowlist's refusal. leak_reason still applies tier 1\nand then tier 2 after it, so the backstop stays.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YX87C4KBZANK15FWXRAB64\nPurlis-Persona: steward\n\n* Leak guard it test: a heredoc near a vault is the allowlist's refusal, and the readers still take its body for data (#8870)\n\nThe allowlist near a vault (ADR 0125, amended 2026-12-03) holds no heredoc but\nthe quoted commit-message one as git commit -m's value, so the A7 cases (a body\ncat swallows, a git commit -F - message) are now refused by tier 1, as the\nPR's unit test of the same prose already says. The test now pins that the\nrefusal is the allowlist's own text: the readers answer first, so that text\nmeans they took the body for data, and a body a shell receives is still\nrefused by the readers.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Z0GGPMV8H2T90CQMVCHS86\nPurlis-Persona: steward\n\n* Licence header for tools/ucd/fold-to-ascii.py; the hook-skip it tests open with unsteered!() (#8870)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-04T00:34:54Z",
          "tree_id": "21f7f2bf71fb5aecd96c6c82c29c0a88413745b0",
          "url": "https://github.com/purlis/purlis/commit/e7583f2f95270ceccaa2dfbcd28262f585ba4b44"
        },
        "date": 1796348776750,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 39, 41, 42, 43, 41, 41, 39, 42 ms; worst 46 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 45, 45, 45, 43, 42, 43, 42, 43, 43 ms; worst 54 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 51, 47, 52, 64, 52, 47, 50, 67, 51 ms; worst 67 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 49, 50, 48, 50, 58, 47, 50, 50, 54 ms; worst 58 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 45,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 40, 45, 37, 44, 56, 45, 38, 50, 50 ms; worst 56 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 307.5,
            "unit": "ms",
            "extra": "median of 10 switches: 304, 305, 310, 299, 324, 318, 311, 305, 299, 324 ms; worst 324 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 48,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 53, 47, 42, 49, 46, 50, 49, 41, 45 ms; worst 53 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 131,
            "unit": "ms",
            "extra": "median of 10 switches: 134, 134, 119, 124, 124, 147, 128, 123, 136, 134 ms; worst 147 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 39, 39, 38, 38, 38, 38, 43, 44 ms; worst 46 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 41, 39, 37, 39, 39, 38, 38, 38, 38 ms; worst 41 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 42, 43, 41, 43, 42, 42, 41, 43 ms; worst 45 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 33, 39, 42, 38, 42, 38, 43, 43, 42 ms; worst 57 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 37, 49, 40, 51, 39, 52, 37, 43, 36 ms; worst 52 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 263,
            "unit": "ms",
            "extra": "median of 10 switches: 265, 256, 256, 275, 257, 267, 265, 253, 279, 261 ms; worst 279 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 68, 44, 39, 40, 50, 52, 37, 53, 43, 44 ms; worst 68 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 133.5,
            "unit": "ms",
            "extra": "median of 10 switches: 134, 143, 133, 130, 124, 126, 134, 141, 136, 133 ms; worst 143 ms; commit e7583f2f95270ceccaa2dfbcd28262f585ba4b44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "5c0457693f9c5cb75a3bc4e0f04065d14b767472",
          "message": "Guards: lex and place a segment with fewer allocations (#8790) (#8891)\n\n* Guards: lex and place a segment with fewer allocations (#8790)\n\nThe lexer keeps one token buffer as a String instead of growing and\nre-collecting a Vec<char> per token, and reads its inert WORDCHARS\ntable without a scan for an ASCII character. split_punctuation reads a\ntoken as characters only when it is a punctuation run, unbacktick is one\npass, and shellwrap::place borrows the front word instead of cloning it\nand asks the redirection patterns only of a word holding < or >.\n\nNo verdict moves: the shell-oracle, golden-rule, handoff and leak-guard\ncorpora and the toolgate lib tests answer as on base.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Z94B7W9R1J9QXWV3GB0T3B\nPurlis-Persona: steward\n\n* shellseg: say why the brace mark's byte cut stays on a char boundary (#8891 review)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-04T03:14:01Z",
          "tree_id": "40b7cc88d1f82691da37678ab92e1ae73d782243",
          "url": "https://github.com/purlis/purlis/commit/5c0457693f9c5cb75a3bc4e0f04065d14b767472"
        },
        "date": 1796358953585,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 39, 39, 41, 40, 44, 38, 40, 41, 43 ms; worst 48 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 43, 41, 45, 40, 42, 42, 45, 42, 44 ms; worst 59 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 51, 47, 66, 51, 68, 58, 47, 52, 66 ms; worst 68 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 49, 50, 49, 54, 50, 56, 52, 50, 49 ms; worst 56 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 39, 35, 44, 45, 51, 40, 46, 39, 48 ms; worst 51 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 306,
            "unit": "ms",
            "extra": "median of 10 switches: 306, 303, 317, 300, 302, 306, 307, 306, 316, 308 ms; worst 317 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 40, 37, 36, 48, 42, 44, 45, 47, 53 ms; worst 53 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 133,
            "unit": "ms",
            "extra": "median of 10 switches: 158, 119, 158, 133, 150, 133, 136, 124, 121, 128 ms; worst 158 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 44, 39, 41, 41, 39, 43, 40, 40, 38 ms; worst 45 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 39, 40, 37, 39, 38, 41, 39, 36, 40 ms; worst 41 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 40, 40, 47, 43, 44, 42, 44, 42, 43 ms; worst 47 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 34, 40, 44, 42, 43, 41, 43, 39, 43 ms; worst 44 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 36, 42, 45, 50, 41, 40, 46, 49, 49 ms; worst 50 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 263.5,
            "unit": "ms",
            "extra": "median of 10 switches: 263, 259, 260, 252, 285, 287, 265, 261, 266, 264 ms; worst 287 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 46,
            "unit": "ms",
            "extra": "median of 10 switches: 60, 46, 40, 44, 50, 40, 46, 47, 46, 44 ms; worst 60 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 138,
            "unit": "ms",
            "extra": "median of 10 switches: 147, 125, 138, 138, 160, 130, 134, 142, 140, 130 ms; worst 160 ms; commit 5c0457693f9c5cb75a3bc4e0f04065d14b767472, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "19d14c89eb33b49dc5775fe69aa3425d9c3a769b",
          "message": "CI speed: macOS scenario parts dealt from measured spec times, specs set up their own sides (#8823) (#8873)\n\n* macOS scenario parts are dealt by each spec's measured time, not cut by name (#8823)\n\nThe four macOS parts' cuts of 2026-10-28 had drifted to 18.9 / 13.8 / 9.9 / 9.1 min\nof specs, and part 1 sat on main's critical path. They are now dealt from\napp/e2e/spec-times.json (each spec's median over 8 green main runs): longest first\ninto the lightest part, each part in name order. 12.95 / 12.93 / 12.95 / 12.95 min.\n\ntools/spec-times.mjs writes that file again from the parts' job logs through gh.\nwdio.conf.ts deals only the specs the run runs, so excluded ones weigh nothing.\nLinux's 2- and 3-part cuts are unchanged.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Z0HMM96C4NT88P86EEYEER\nPurlis-Persona: steward\n\n* Scenario specs set up the sides, project and refusal they need, so a part dealt by time passes (#8823)\n\nThe first merge-queue run of the dealt parts (47207535434) failed five specs on macOS, each\nbecause a spec that used to run before it no longer did:\n\n- status-line: motion.e2e.ts leaves the right side away; under the old cuts motion ran in\n  part 1 and status-line in part 3. Its last case now opens both sides first, puts them back\n  in a finally (its retry had found the left one away too), and leaves them as found.\n- make-it-a-project: first-task.e2e.ts used to make this machine's project first. Now the\n  plain repo is the first one taken in, and with no origin the core asks which forge\n  (firstrun::local_plane_ensured), so the offer stays up. The repo gets an origin, as\n  first-task's has.\n- pane-crumbs: every green run measured it after motion had put the right side away. With it\n  out, roomForTwoPanes leaves each pane its 300 px floor and the narrow cases' state runs past\n  the line. It now sets the sides as they were measured (left out, right away) and puts them\n  back after.\n- skill-studio-approve-in-place: pressed the first Approve and start… on the status card,\n  which was curation-approve-in-place's refusal. It now presses its own, by cause\n  (result:skill-chat:). Its first after now clears a dialog left up, which had failed it and\n  skipped the hook that puts charter.local.toml back; and the profile is added once only,\n  since the retry's second table of that name left a Local file nothing could start in.\n- tab-strip-centre: failed only on that broken Local file.\n\nsides.ts gains sideAs / sideAsFound for a side as a spec needs it. parts.ts says what a spec\nmay rely on: one app process serves a part, so the window carries what the spec before left.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Z0HMM96C4NT88P86EEYEER\nPurlis-Persona: steward\n\n* skill-studio-approve-in-place finds its offer by the result's data-from, and starts with its profile unapproved (#8873)\n\nCause: the spec's XPath, //*[starts-with(@data-cause, \"result:skill-chat:\")]//button, could never match. A kept result is always drawn as a card (resultOf always gives a title), and a card's data-cause sits on its sentence (NoticeMessage), beside the ButtonRow of its ways and not around it. In the old order the unnarrowed XPath pressed whichever Approve and start… came first on the card. In the dealt part that was the curation spec's leftover offer. The narrowing in 09330b7439 then matched nothing, in any order.\n\nFix: the offer is the newest under the box ActionResultNotice draws with data-from=\"skill-chat\". SkillChatApproval.test.tsx renders the refusal as the status card does and holds that XPath. It was seen red with the data-cause XPath and green with data-from. The spec also takes its profile's approval out of the project's record before it starts and puts the record back after (acting.ts unapproved), waits until Try it's picker says the profile, and on a miss says what the card held and how many chats started.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8Z8N5RHP2ZWSGVMWDB70791\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-04T05:37:21Z",
          "tree_id": "92d6161e8055cd055d25e92ccba87a40e2f5e6db",
          "url": "https://github.com/purlis/purlis/commit/19d14c89eb33b49dc5775fe69aa3425d9c3a769b"
        },
        "date": 1796366891025,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 42, 39, 40, 42, 40, 42, 39, 44 ms; worst 47 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 45, 43, 57, 44, 43, 43, 43, 45, 43 ms; worst 57 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51.5,
            "unit": "ms",
            "extra": "median of 10 switches: 73, 50, 50, 52, 68, 52, 46, 51, 52, 50 ms; worst 73 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 55, 51, 50, 50, 57, 47, 51, 51, 46 ms; worst 57 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 39, 41, 49, 43, 46, 43, 46, 37, 42 ms; worst 49 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 312,
            "unit": "ms",
            "extra": "median of 10 switches: 312, 305, 332, 327, 310, 312, 312, 308, 321, 327 ms; worst 332 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 65, 45, 37, 38, 40, 44, 38, 42, 45, 40 ms; worst 65 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 127,
            "unit": "ms",
            "extra": "median of 10 switches: 157, 161, 148, 124, 126, 122, 141, 128, 118, 123 ms; worst 161 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 42, 38, 40, 41, 38, 44, 40, 38, 39 ms; worst 47 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 40, 41, 39, 39, 39, 40, 38, 37, 40 ms; worst 41 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 41, 39, 42, 40, 44, 42, 44, 41, 44 ms; worst 44 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 33, 43, 41, 44, 41, 40, 42, 45, 41 ms; worst 45 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 40, 42, 43, 42, 43, 39, 47, 42, 42 ms; worst 49 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 262.5,
            "unit": "ms",
            "extra": "median of 10 switches: 266, 263, 257, 253, 262, 258, 268, 268, 269, 261 ms; worst 269 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 47.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 45, 45, 48, 50, 67, 49, 45, 43, 47 ms; worst 67 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 125,
            "unit": "ms",
            "extra": "median of 10 switches: 151, 129, 125, 131, 129, 125, 121, 119, 121, 124 ms; worst 151 ms; commit 19d14c89eb33b49dc5775fe69aa3425d9c3a769b, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "75bd0595838cd49d8fa43f7f9f91511801520ff5",
          "message": "Verified forge A0: the fake forge crate, from the listener test's stand-in (#8859)\n\n* Verified forge A0: the fake forge crate, from the listener test's stand-in (#8826)\n\nThe listener test's in-process Forge moves into crates/fake-forge as FakeForge (impl Upstream),\ndev-only and publish = false. A request it has no answer for is a 404 naming it and an unknown\nrow; the real-clients listener test fails on any. tools/release-features.mjs fails if a build\nthat ships resolves fake-forge (TEST_ONLY_CRATES, with purlis-core's tests as its canary), and\none-login-proxy-listener.yml runs on a change to the crate.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YKWA0XGE8K389M2Z6CSFZP\nPurlis-Persona: steward\n\n* Verified forge A0: the fake forge runs git through purlis's one runner (#8826)\n\nevery_git_call_goes_through_the_runner found crates/fake-forge/src/lib.rs starting git\nitself. The fake now runs every git call through purlis_core::worktree::git, naming its\nbare repo with --git-dir (the runner's safe.bareRepository=explicit). It writes the one\ncommit it serves with plumbing in the bare repo, where it used to clone a work tree, because\nthe runner refuses a clone outside its network entry point. The guard's empty ALLOWED list\nis unchanged.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YKWA0XGE8K389M2Z6CSFZP\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-04T06:39:57Z",
          "tree_id": "56d2d82bd7a05e68ffdc75a6fa506a71ec5978cb",
          "url": "https://github.com/purlis/purlis/commit/75bd0595838cd49d8fa43f7f9f91511801520ff5"
        },
        "date": 1796370057522,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 44, 40, 40, 40, 42, 42, 40, 39, 38 ms; worst 48 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 70, 44, 44, 46, 44, 44, 43, 42, 48, 43 ms; worst 70 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 50, 47, 51, 47, 52, 46, 52, 48, 52 ms; worst 52 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 48, 50, 48, 49, 50, 45, 49, 51, 49 ms; worst 51 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 37, 53, 42, 42, 48, 52, 43, 45, 43 ms; worst 53 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 309,
            "unit": "ms",
            "extra": "median of 10 switches: 308, 310, 305, 312, 308, 312, 306, 320, 300, 314 ms; worst 320 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 49, 41, 42, 45, 49, 43, 45, 40, 47 ms; worst 49 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 127,
            "unit": "ms",
            "extra": "median of 10 switches: 152, 123, 125, 126, 142, 128, 122, 141, 148, 120 ms; worst 152 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 43, 39, 38, 37, 37, 37, 39, 39, 39 ms; worst 43 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 36.5,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 36, 38, 38, 36, 36, 36, 37, 37, 35 ms; worst 58 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 45,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 44, 45, 45, 44, 45, 44, 46, 52, 45 ms; worst 52 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 42, 44, 45, 43, 46, 41, 47, 46, 47 ms; worst 47 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 41, 42, 42, 42, 52, 41, 41, 41, 51 ms; worst 54 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 277.5,
            "unit": "ms",
            "extra": "median of 10 switches: 283, 273, 271, 278, 279, 277, 283, 276, 282, 273 ms; worst 283 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 39, 42, 44, 46, 72, 45, 41, 49, 43 ms; worst 72 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 130.5,
            "unit": "ms",
            "extra": "median of 10 switches: 145, 121, 120, 120, 136, 147, 161, 128, 133, 119 ms; worst 161 ms; commit 75bd0595838cd49d8fa43f7f9f91511801520ff5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "f1546a7b57654339a5550365e19439ee28921597",
          "message": "The spawn-count gate asks pool_setup_standing of a config home inside the test fence (#8972) (#8994)\n\n* The spawn-count gate asks pool_setup_standing of a config home inside the test fence (#8972)\n\npool_setup_standing read this machine's config home, which a fenced test\nbuild refuses: the door caught the fence's panic on each of the gate's\nasks and printed it beside whatever else failed. The command now runs\nthrough standing_under, which takes the config home it reads; the\ncommand hands it machine::config_root as before, and the gate hands it a\ntemp directory of its own. A guard test asserts the gate's ask is\nrefused in words for the pool it does not keep, not by the fence.\n\nCloses #8972\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M90X9QRJFAGGFKGG93RRQTRH\nPurlis-Persona: steward\n\n* pool_setup_standing calls its door from its own body again (#8972)\n\nThe command-shape guards read a command's source: the door call had moved\ninto standing_under, so every_answer_is_named_for_the_command_it_answers\nrefused it as outside a command, and a_commands_answer_class_is_what_its_source_does\nread the command as Uncounted. The command now calls crate::answer itself,\nwith standing_under(&config_root()?, &pool) as the work, and standing_under\nis the plain read. The spawn-count gate asks the same door with a temp\nconfig home of its own.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M9110VGC4J4RR4TTKY66DJK6\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-04T18:47:44Z",
          "tree_id": "2f2600e8cfb99073a94e4ca0538227f368f91d2a",
          "url": "https://github.com/purlis/purlis/commit/f1546a7b57654339a5550365e19439ee28921597"
        },
        "date": 1796415753416,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 61, 42, 41, 40, 39, 43, 42, 40, 38, 45 ms; worst 61 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 45, 42, 42, 42, 44, 44, 44, 43, 44 ms; worst 55 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 51, 48, 51, 66, 53, 48, 51, 52, 50 ms; worst 66 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 49, 51, 48, 50, 59, 47, 52, 50, 51 ms; worst 59 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 39, 44, 37, 44, 51, 45, 39, 40, 43 ms; worst 51 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 314,
            "unit": "ms",
            "extra": "median of 10 switches: 315, 322, 315, 304, 325, 313, 312, 305, 313, 347 ms; worst 347 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 44, 44, 44, 50, 55, 46, 42, 42, 50 ms; worst 55 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 129.5,
            "unit": "ms",
            "extra": "median of 10 switches: 149, 140, 131, 124, 138, 146, 123, 125, 128, 123 ms; worst 149 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 38, 41, 42, 38, 39, 43, 42, 43, 39 ms; worst 43 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 39, 39, 38, 42, 38, 38, 37, 36, 42 ms; worst 42 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 38, 40, 43, 40, 44, 43, 42, 40, 42 ms; worst 44 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 45, 41, 41, 44, 40, 40, 43, 44, 41 ms; worst 45 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 40, 40, 49, 44, 49, 45, 43, 49, 41 ms; worst 50 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 265,
            "unit": "ms",
            "extra": "median of 10 switches: 263, 269, 257, 275, 282, 260, 258, 267, 256, 288 ms; worst 288 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 47,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 48, 41, 41, 49, 47, 50, 51, 47, 43 ms; worst 51 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 127,
            "unit": "ms",
            "extra": "median of 10 switches: 133, 120, 130, 128, 143, 114, 121, 123, 127, 127 ms; worst 143 ms; commit f1546a7b57654339a5550365e19439ee28921597, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "4ee0ebd339ac6703c2e7f635b7832925d02c2a50",
          "message": "Pool setup: a dev desktop finds its own runner image, and Sign-ins offers Update runner (#8650) (#8709)\n\n* Pool setup: a dev desktop finds its own runner image, and Sign-ins offers Update runner (#8650)\n\nEach dev build also publishes its manifest as dev-<version>.json on the dev\nrelease, and Channel::release_endpoint points there, so a desktop the channel\nhas moved past still finds its own version's runner image. The follow and a\nnew pool's image both read it first. tools/dev-runner-assets.mjs prunes them\nwith the runner binaries.\n\nA sign-in refused because the pool's runner runs an older purlis names the\npool (runner_behind), and the strip offers Update runner, which runs the\nside-by-side follow and signs in again; where no image of this version is\nknown, it says why.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M8V39K3D2SDA8PW93SZ8XC67\nPurlis-Persona: steward\n\n* Merge main into pool-setup-dev-runner-follows-its-own-ve-fqa12gv6\n\n* Review of #8709: Replace the runner…, asked first, in the sign-in strip; a week of dev builds kept (#8650)\n\n- The strip offers the existing Replace the runner…/Replacing… through the same ReplaceRunner\n  dialog, which asks first and says what it costs running chats; Update runner is gone.\n- Stories for the strip's ready, replacing and not-replaced states, and the step's dialog.\n- A failed question about the runner says purlis could not ask, not the raw error.\n- tools/dev-runner-assets.mjs keeps the last 20 dev builds, about a week of them.\n- The older-runner help is the core's own exported constants; one ended() helper in\n  coreSentence.ts; runner_update's no-Docker-pool branch says what it means.\n- pool_setup_runner_update is listed as the window's alone; the strip's refusal line is listed in\n  the Notice guard.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V39K3D2SDA8PW93SZ8XC67\nPurlis-Persona: steward\n\n* Regenerate the bindings for #8709's review: pool_setup_runner_update is the window's alone (#8650)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V39K3D2SDA8PW93SZ8XC67\nPurlis-Persona: steward\n\n* SignInsStep's RunnerOfAnotherVersionAsked reads the dialog's words, not their visibility while it fades in (#8650)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V39K3D2SDA8PW93SZ8XC67\nPurlis-Persona: steward\n\n* Story baselines for #8709's runner stories, drawn by its stories run 47350576448 (#8650)\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code\nPurlis-Chat: 01M8V39K3D2SDA8PW93SZ8XC67\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-04T18:59:36Z",
          "tree_id": "f9521fb4ccb4d9f151d44433a9cfc1dc47fb70f1",
          "url": "https://github.com/purlis/purlis/commit/4ee0ebd339ac6703c2e7f635b7832925d02c2a50"
        },
        "date": 1796417038843,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 40, 40, 42, 42, 45, 42, 39, 40 ms; worst 47 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 45, 45, 44, 43, 44, 42, 42, 50, 42 ms; worst 54 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 52, 50, 50, 52, 52, 49, 51, 51, 51 ms; worst 55 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 55, 49, 51, 49, 51, 46, 47, 46, 51 ms; worst 55 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 46, 52, 40, 37, 53, 41, 43, 43 ms; worst 53 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 313.5,
            "unit": "ms",
            "extra": "median of 10 switches: 316, 312, 312, 306, 328, 314, 313, 307, 322, 322 ms; worst 328 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 46.5,
            "unit": "ms",
            "extra": "median of 10 switches: 60, 52, 37, 54, 40, 47, 37, 45, 52, 46 ms; worst 60 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 128,
            "unit": "ms",
            "extra": "median of 10 switches: 147, 128, 128, 126, 127, 128, 128, 125, 124, 141 ms; worst 147 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 41, 38, 39, 37, 41, 41, 39, 41 ms; worst 46 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 40, 39, 38, 39, 38, 39, 39, 38, 37 ms; worst 40 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 44, 42, 43, 42, 43, 50, 41, 43, 44 ms; worst 50 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 33, 39, 42, 37, 44, 40, 43, 45, 41 ms; worst 45 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 37, 43, 41, 41, 39, 44, 38, 42, 35 ms; worst 49 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 260.5,
            "unit": "ms",
            "extra": "median of 10 switches: 263, 258, 263, 276, 257, 254, 266, 253, 280, 257 ms; worst 280 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 50, 41, 47, 43, 43, 38, 49, 40, 45 ms; worst 50 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 128,
            "unit": "ms",
            "extra": "median of 10 switches: 135, 134, 125, 119, 140, 124, 125, 142, 129, 127 ms; worst 142 ms; commit 4ee0ebd339ac6703c2e7f635b7832925d02c2a50, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "d88acbaf87a655b41ebfee2f49be722d97df4557",
          "message": "Repos view: an open removal mark reaches the model, so a Removing row shows (#8803) (#8929)\n\n* Repos view: an open mark's start and end reach the model, tests first (#8803)\n\nRed tests for R-033 and R-301: a mark's start and end are told to its\nproject's holder, the sweeper keeps each workspace's open marks as last\nheard, and repos_model reads a marked row Removing with its bytes out of\nthe totals, then as before once the mark ends released.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8ZVBX01PHM9MH6KBM91TQ0D\nPurlis-Persona: steward\n\n* Repos view: an open mark's start and end reach the model, so a Removing row shows (#8803)\n\nA removal's marked, released, removed, deleted and set_aside lines, written\nthrough records that know their project's root (every removal path's do),\ntell that root's holder the workspace's open marks as F1.2's view_marks\nreads them (core's marksmoved, in-process, as foldermoved is). The app\nhands them to the project's sweeper as Heard::Marks, kept in Seen.marks,\nand the Repos view's event follows (R-301). The assembly reads them into\neach row's mark, so a marked folder is Removing, in no count and with its\nbytes out of the totals, and reads as before once the mark ends released\n(R-033). Nothing polls.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8ZVBX01PHM9MH6KBM91TQ0D\nPurlis-Persona: steward\n\n* Repos view: a mark not seen written is read with the listing (#8803, review)\n\nThe review found the marks a removal's line tells were the only ones heard:\na mark open before the project was held here, an earlier launch's or\nanother process's, read Finished, and could be offered for removal. Each\nlisting the sweeper hears now reads its workspace's open marks, outside\nthe lock and with no event of its own. marksmoved.rs, left out of the last\ncommit, is in this one, with a test of its letting go. A changelog\nfragment, and the docs say what the code does.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8ZVBX01PHM9MH6KBM91TQ0D\nPurlis-Persona: steward\n\n* Repos view: a mark's telling hands on only its workspace, and every read of the marks is ordered (#8803, review)\n\nThe telling now scans nothing and takes no lock under the claims lock (R-113): records take\nthe teller when built, and a line that changes the view sends only the workspace's name to\nthe sweeper's marks thread. Every read of the open marks, a telling's and each run's, takes a\nnumber before it scans, and a read begun earlier is never kept over a later one (MarksReads),\nso a stale snapshot can neither drop a mark nor bring back a released one. A run reads every\nworkspace's marks in one scan, once recovery has settled. The telling kinds are one list next\nto view_mark (changes_the_view), and all five are tested.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8ZVBX01PHM9MH6KBM91TQ0D\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-04T19:16:42Z",
          "tree_id": "a4b6df95a540f55462bb50c948f6c441e15fa266",
          "url": "https://github.com/purlis/purlis/commit/d88acbaf87a655b41ebfee2f49be722d97df4557"
        },
        "date": 1796418744329,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 40, 42, 43, 41, 41, 43, 39, 37, 44 ms; worst 46 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 45, 43, 43, 42, 45, 45, 42, 44, 42 ms; worst 56 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 49, 45, 51, 49, 52, 46, 51, 66, 52 ms; worst 66 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 49, 50, 48, 49, 50, 49, 45, 50, 54 ms; worst 54 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 36, 44, 41, 43, 37, 41, 44, 39, 44 ms; worst 45 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 310.5,
            "unit": "ms",
            "extra": "median of 10 switches: 310, 309, 311, 304, 326, 310, 313, 314, 306, 332 ms; worst 332 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 50, 38, 50, 35, 50, 71, 42, 39, 45 ms; worst 71 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 130,
            "unit": "ms",
            "extra": "median of 10 switches: 132, 128, 127, 139, 127, 123, 140, 125, 136, 139 ms; worst 140 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 41, 43, 41, 42, 38, 45, 43, 37, 42 ms; worst 50 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 38, 40, 39, 38, 39, 39, 39, 38, 38 ms; worst 51 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 42, 37, 43, 38, 44, 43, 43, 42, 41 ms; worst 44 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 37, 43, 41, 44, 41, 44, 47, 42, 39 ms; worst 47 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 50, 42, 42, 50, 42, 42, 37, 47, 41, 43 ms; worst 50 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 263.5,
            "unit": "ms",
            "extra": "median of 10 switches: 267, 268, 262, 262, 258, 259, 263, 264, 264, 282 ms; worst 282 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 52, 40, 41, 43, 40, 38, 50, 45, 44 ms; worst 52 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 127.5,
            "unit": "ms",
            "extra": "median of 10 switches: 146, 129, 121, 121, 128, 116, 127, 145, 137, 127 ms; worst 146 ms; commit d88acbaf87a655b41ebfee2f49be722d97df4557, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "d082e07f6e0cc0514de4c8fc60bf76d991847dbd",
          "message": "Leak guard: a read is read from where a cd, env -C or git -C moved, in either shell, through a link, or below an expansion that climbs (#8742, replaces #8979) (#8996)\n\n* Leak guard: a read is read from where a cd, env -C or git -C moved, through a link, or below an expansion that climbs (#8742)\n\nThe leak guard's arms now read a word a reader opens from the directory the\nline moved to, as the shell completes it there (a glob or an expansion\nwritten outside single quotes), and from the call's own directory when that\nis inside the state folder. Where the line moves somewhere it cannot know\n(cd -, popd, a directory in a variable), a later word that names a secret\nfrom the state folder is refused. git -C moves git's words the same way, ln\nand link to a secret are refused, and an expansion below the state folder on\na line that spells .. may climb back to the vaults. A place the shell stands\nin is kept normalised, which makes reads after a long run of cd ../a linear.\n\nTier 1 (the allowlist) is untouched. Six generated corpus rows' lr keys are\nre-recorded (fixtures/corpora/README.md).\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8ZKZW7JFDW4KTN7G6Y76FW2\nPurlis-Persona: steward\n\n* Leak guard round 2: moves back keep every known place, a second move below the state folder, nested wrapper folders, braces, links to the state folder, linear places (#8742)\n\nMoves back (cd -, popd, pushd alone) go to the place the line made, and\nadd the place made before the line and the stack where they cannot know,\nnever replacing a known place. A folder the shell completes below the state\nfolder is asked whether it may hold a secret. A wrapper's chdir inside\nanother's is joined. A brace the shell completes is read as each word it\nmakes, and below the state folder it may climb. A link to the state folder\nitself is refused. A climb is a .. path segment; an unknown folder's\nwritten tail is used, and only a secret entry's whole name counts from it.\nzsh's chdir, ~+/~- words, an operand glued to its option and git's\n--attr-source are read. A place keeps the first and the last few plain\nsegments of its run, so reads after a run of moves stay linear.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8ZXMPHWXFXA7ZA4A0738VM3\nPurlis-Persona: steward\n\n* Leak guard round 3 (#8742): a bounded carried place, the shell's own directories from a call in the state folder\n\n- A place carried along a run of moves stays bounded: a run of .. it begins\n  with is capped where further climbs land the same, plain segments taken out\n  are counted so later climbs land where the shell does, and past a few dozen\n  segments its start is cut and read as a folder that cannot be known, below\n  the state folder where the cut part could hold it.\n- ~-/$OLDPWD and ~+/$PWD are read from the shell's own places, joined onto the\n  call's directory where it stands in the state folder, not a wrapper's -C.\n- The unknown-folder guess's false positives are documented as its known cost.\n- Three hostile shapes join the linear-time tests.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M907KHJ6V7WK24642WM96ZNJ\nPurlis-Persona: steward\n\n* Leak guard round 4 (#8742): a place below a glob or an expansion climbs the plain segments after it, never the part itself\n\nA deep move below a part the shell decides kept its place unnormalised, so a run of plain\nsegments taken out of it was later counted as one segment, and climbs grouped two at a time\nlanded above the head that may be the state folder. The place is now normalised like any\nother, with a glob or an expansion never climbed out of.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M90E4SB6WDS6XPYQXVME93SW\nPurlis-Persona: steward\n\n* Leak guard round 5 (#8742): a move one shell makes and another does not is read both ways\n\nA move builtin that exists in one shell only, and a stack push that does not move, were\nfollowed as every shell follows a plain cd, so the shell that stayed was never read. Such\na move, and any cd, chdir, pushd or popd option other than -L and -P, now keeps the place\nthe shell stood in beside the one it moved to, OLDPWD as either shell's, and a stack the\nshells read apart as one a later move back may take anywhere.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M90P1CSW0NNNFGD63BGT4418\nPurlis-Persona: steward\n\n* Leak guard round 6 (#8742): each shell's moves, stack and last answer are followed on its own\n\nA stack op one shell refuses leaves that shell where it stood; the\ndirectory stack is read both ways, one per shell; a move behind && or ||\nruns, is skipped or is read both ways as that shell's last command\nanswered, and a subshell's moves end at its ). The place sets stay\nlinear, so everyday runs of moves that come back are allowed at any\nlength under the same budget.\n\nA generated differential test runs 6,048 lines in real bash and zsh and\nasserts the guard refuses every line either shell reads the secret with.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M90W66Q8M45V7DC0F3DE9KDA\nPurlis-Persona: steward\n\n* leak guard: open the generator-size test with unsteered!() like its siblings (#8742)\n\nAssisted-by: claude-code:claude-opus-5-5\nPurlis-Chat: 01M77RHDV9A4J8DP58V09TC1HA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-04T19:38:28Z",
          "tree_id": "3a96e77f68a88542741d91a963a618f6f3032915",
          "url": "https://github.com/purlis/purlis/commit/d082e07f6e0cc0514de4c8fc60bf76d991847dbd"
        },
        "date": 1796420057831,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 41, 40, 42, 43, 40, 41, 57, 43 ms; worst 57 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 45, 44, 43, 42, 44, 44, 43, 42, 44 ms; worst 55 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 51, 52, 49, 51, 59, 49, 54, 52, 48 ms; worst 59 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 50, 50, 45, 51, 66, 49, 67, 50, 50 ms; worst 67 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 39, 46, 43, 41, 39, 41, 44, 40, 50 ms; worst 50 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 309,
            "unit": "ms",
            "extra": "median of 10 switches: 308, 308, 304, 314, 307, 310, 302, 320, 312, 314 ms; worst 320 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 48,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 48, 36, 48, 51, 42, 52, 48, 39, 49 ms; worst 52 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 133,
            "unit": "ms",
            "extra": "median of 10 switches: 136, 132, 128, 120, 127, 126, 158, 134, 138, 140 ms; worst 158 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 44, 39, 39, 38, 40, 43, 40, 40, 40 ms; worst 45 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 41, 40, 38, 38, 39, 38, 38, 54, 40 ms; worst 54 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 41, 41, 44, 42, 42, 43, 44, 43, 44 ms; worst 44 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 35, 38, 44, 38, 44, 40, 44, 41, 43 ms; worst 44 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 38, 44, 40, 52, 44, 42, 39, 46, 51 ms; worst 52 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 265.5,
            "unit": "ms",
            "extra": "median of 10 switches: 273, 266, 263, 265, 279, 255, 265, 266, 258, 280 ms; worst 280 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 45, 41, 49, 41, 41, 39, 50, 61, 43 ms; worst 61 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 132.5,
            "unit": "ms",
            "extra": "median of 10 switches: 134, 131, 121, 126, 145, 142, 127, 143, 146, 127 ms; worst 146 ms; commit d082e07f6e0cc0514de4c8fc60bf76d991847dbd, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59",
          "message": "Guard linear-time test: the whole verdict held to its length by a CPU-time ratio, not to 20 s of a runner's clock (#8868) (#8925)\n\n* Guard linear-time test: the whole verdict held to its length by CPU-time ratio, not to 20 s of a runner's wall clock (#8868)\n\nThe whole-verdict test held every shape at 124 KB to an absolute 20 s in a debug\nbuild. On #8868 it failed by 18 ms on a runner where no guard had grown worse\nthan linear: measured at #8793, #8802 and #8870 (main), the slowest shape's verdict\ndoubles when the command does at every commit; #8802 made it about 1.5 times\nslower by a constant factor.\n\nNow, on every PR: each hostile shape's whole verdict at 16 KB and 32 KB, compared\nby the asking thread's CPU time, the larger held to 3 times the smaller (linear 2,\nsquare 4), with a 60 s wall-clock hang guard. Seen red against a quadratic leak\nguard mutation (1.23 s -> 4.62 s). About 85 s locally against the old 200 s.\n\nThe absolute budget (1 s at the cap, optimised) becomes an #[ignore]d test that\nstress.yml runs nightly in dev-release, evidence first.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8ZC1VNBBK5NE4MJERFM22WA\nPurlis-Persona: steward\n\n* Merge main into ci-guard-linear-time-test-flakes-at-20s-q4868gtj\n\n* Guard linear-time tests: each verdict timed cold on a thread of its own; 16 KB against 64 KB at 6x; the budget test names every shape over it\n\nThe guards keep what they read on the thread that read it, keyed by the text,\nso a second run on one thread read the first's: the min-of-two in the family\ntest and the retake in the whole-verdict test timed cache hits. Each verdict\nand each family's reading is now timed cold on its own thread.\n\nCommit-message heredocs one after another read in the square of their length\ncold (1.55 s at 16 KB, 6.07 s at 32 KB, debug): left out of both ratio tests\nand on the budget test's known-over list, citing #8941. The backquoted heredoc\nis left out of the ratio test, citing #7838. Nested arithmetic is known over\nthe budget, citing #2681; a listed shape back inside it fails the test.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8ZC1VNBBK5NE4MJERFM22WA\nPurlis-Persona: steward\n\n* Whole-verdict budget test: fail only on a shape over the bound that no issue names; groups piped into shells listed (#8960)\n\nA listed shape back inside the bound is a line in the job's summary, not a\nfailure: cold, several shapes sit near 1 s, and a list held both ways fails\non runners of one speed or the other. Groups piped into shells, one after\nanother, was over in three of three cold runs on a loaded Mac (1.10 to\n1.17 s), its growth linear: listed with #8960.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8ZC1VNBBK5NE4MJERFM22WA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-04T20:35:04Z",
          "tree_id": "336e16271f142545dbd6208c73a1de2df2394501",
          "url": "https://github.com/purlis/purlis/commit/46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59"
        },
        "date": 1796424209175,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 62, 41, 44, 38, 39, 40, 44, 42, 40, 45 ms; worst 62 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 45,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 48, 46, 44, 45, 45, 58, 43, 42, 43 ms; worst 58 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 74, 48, 50, 51, 67, 52, 47, 50, 68, 50 ms; worst 74 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 55, 49, 51, 50, 59, 47, 52, 51, 54 ms; worst 59 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 38, 43, 42, 42, 40, 41, 43, 40, 33 ms; worst 43 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 312,
            "unit": "ms",
            "extra": "median of 10 switches: 330, 319, 308, 306, 315, 306, 308, 316, 309, 316 ms; worst 330 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 41, 46, 42, 35, 52, 42, 44, 42, 41 ms; worst 52 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 129,
            "unit": "ms",
            "extra": "median of 10 switches: 143, 129, 140, 136, 129, 120, 143, 125, 125, 128 ms; worst 143 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 39, 41, 40, 41, 40, 41, 40, 43 ms; worst 45 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 40, 42, 38, 40, 37, 40, 39, 39, 39 ms; worst 42 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 40, 39, 43, 40, 45, 40, 43, 41, 42 ms; worst 45 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 36, 42, 41, 43, 40, 39, 43, 43, 40 ms; worst 43 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 59, 42, 37, 44, 48, 43, 42, 42, 43 ms; worst 59 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 259.5,
            "unit": "ms",
            "extra": "median of 10 switches: 267, 260, 252, 273, 254, 259, 263, 268, 258, 259 ms; worst 273 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 65, 46, 46, 53, 63, 50, 69, 51, 48, 49 ms; worst 69 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 129,
            "unit": "ms",
            "extra": "median of 10 switches: 129, 127, 131, 141, 128, 150, 126, 129, 145, 122 ms; worst 150 ms; commit 46d58fbcbe9f2f368fff4ebcf0e3a8c5d5c00a59, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "2f2b593a4aebcfbe0b0c260fee61094d8416ad58",
          "message": "A2a2: fake forge search/issues, compare, contents, git/trees, commits and rate_limit (#8984) (#9029)\n\n* Fake forge: GitHub REST for pull requests and issues, with mergeable null until computed (#8829)\n\nThe fake answers pulls (create, read, list, patch, files, commits, update-branch) and issues\n(create, read, list, patch, comments, labels, the timeline, sub_issues, dependencies/blocked_by),\nrepo labels and milestones, over one number sequence. mergeable is null on the first read after\na head or base move and git merge-tree's answer once the fake's clock has moved past it. Lists\npage with GitHub's Link header (repositories/41/...), every API GET carries an ETag and answers\n304 to a matching If-None-Match, and the merge queue is a static empty one until A2e.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M90XYG72ZSDHX4HTQQBGZF97\nPurlis-Persona: steward\n\n* A2a round 2: the fake forge's GitHub REST, fidelity fixes from the Fable review (#8829)\n\n- POST issues records a labeled event per label and milestoned, through set_labels.\n- A query key or value the fake does not model is a 404 naming it and an unknown row;\n  since (on updated_at), sort=comments for issues and sort/direction for pulls are modelled.\n- pulls?head=<branch> without an owner ignores the filter, as GitHub does (unverified, A7c).\n- Removing a label matches it case aside.\n- PATCH pulls checks the whole patch before moving the base, and ignores labels, a milestone\n  and a state reason.\n- state_reason is validated (422) and changes while an issue stays closed.\n- update-branch: GitHub's documented url and head-mismatch message (unverified, A7c).\n- mergeable: the first read after any move is null, even a tick after it; the answer comes a\n  tick after that read.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M90Z2RGRE33XJ83GZX8VWB3K\nPurlis-Persona: steward\n\n* A2a2: the fake forge's search/issues, compare, contents, git/trees, commits and rate_limit (#8984)\n\nsearch/issues reads q with a shared matcher (github/search.rs) that A2b's\nGraphQL search can reuse: repo:, is:issue|pr, is:open|closed, state:,\nlabel: (comma is either, two are both, quoted values), author:. A term it\ndoes not model is an unknown row naming it. compare takes slashes in both\nrefs; contents reads a file (base64, lines of 60) and a directory;\ngit/trees recurses on any recursive value; commits lists by sha and path;\ncommits/{ref} carries stats and files; rate_limit is static. A ref is a\nbranch, tag or hex id, never revision syntax. Unread query keys follow\nA2a's rule. Error bodies past Not Found are marked unverified for A7c.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M9106EX629ASHH0BXZMAV8ZQ\nPurlis-Persona: steward\n\n* fake-forge: cite #8831 on the check-runs deferral, so every_deferral_names_its_ticket passes\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M91B95VSQTJA5VZP0Y8W19GC\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-04T21:36:41Z",
          "tree_id": "840b5e4cec0ffaebf09436d5d8e2deb6d7a6dacb",
          "url": "https://github.com/purlis/purlis/commit/2f2b593a4aebcfbe0b0c260fee61094d8416ad58"
        },
        "date": 1796425604688,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 44, 40, 40, 41, 44, 43, 42, 38, 43 ms; worst 45 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 44, 44, 43, 43, 42, 44, 43, 42, 44 ms; worst 52 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 46, 45, 53, 48, 52, 46, 52, 51, 49 ms; worst 53 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 53, 51, 49, 50, 49, 51, 50, 50, 48 ms; worst 53 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 38, 43, 50, 44, 38, 40, 46, 40, 52 ms; worst 52 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 310.5,
            "unit": "ms",
            "extra": "median of 10 switches: 313, 311, 309, 308, 314, 324, 304, 303, 310, 317 ms; worst 324 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 40, 42, 44, 45, 43, 47, 45, 43, 40 ms; worst 47 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 130,
            "unit": "ms",
            "extra": "median of 10 switches: 139, 130, 126, 151, 138, 136, 121, 130, 129, 126 ms; worst 151 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 40, 41, 43, 42, 41, 41, 42, 58 ms; worst 58 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 40, 37, 38, 36, 40, 38, 39, 39, 38 ms; worst 40 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 41, 44, 41, 44, 43, 43, 42, 44 ms; worst 46 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 35, 36, 46, 40, 43, 40, 44, 40, 43 ms; worst 56 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 39, 44, 48, 50, 42, 42, 42, 48, 50 ms; worst 50 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 261,
            "unit": "ms",
            "extra": "median of 10 switches: 268, 260, 267, 258, 255, 257, 268, 258, 275, 262 ms; worst 275 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 49, 42, 54, 45, 43, 50, 42, 42, 53 ms; worst 54 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 130,
            "unit": "ms",
            "extra": "median of 10 switches: 100, 130, 117, 138, 152, 130, 130, 148, 126, 130 ms; worst 152 ms; commit 2f2b593a4aebcfbe0b0c260fee61094d8416ad58, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "6379a41963feeacdb00c6a9b373557f7ba55081c",
          "message": "J4's stand-ins get tests at their own seams; ObjectCache::wait_filled waits on a marked fill (#8959) (#9030)\n\n- token_check: a pasted token is checked over TLS at the forge's own address, never in the clear.\n- ChatGate: a run is served its project's confirmed clone only while enrolled.\n- context_of: its making and placing is context_in, tested on a held project; J4's gate context\n  is made by the same ProjectContext::new.\n- The Allow press's window proof: allowed() takes the scope; without it nothing is read or recorded.\n- ObjectCache::wait_filled(since, within) answers for a fill started after the mark, and the\n  outcome it reads is reset when a fill starts. wait_filled, fills and http::reply_of_for_a_test\n  are test-support only; reply_of is pub(crate).\n- The runner-git minimum from tools/forge-clients.toml is a J4 test (Linux), its parsing a test\n  everywhere.\n\n\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M916KYMCXACW55WTWEHK3X01\nPurlis-Persona: steward\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-04T22:02:10Z",
          "tree_id": "a40c82ba171a269ca6ac2cfe446d10c2b7b0f03f",
          "url": "https://github.com/purlis/purlis/commit/6379a41963feeacdb00c6a9b373557f7ba55081c"
        },
        "date": 1796426929537,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 38, 43, 40, 41, 41, 43, 41, 39, 40 ms; worst 47 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 44, 45, 45, 45, 43, 42, 43, 45, 41 ms; worst 55 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 51, 50, 51, 59, 50, 52, 50, 54, 50 ms; worst 59 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 49, 46, 49, 65, 51, 46, 50, 66, 50 ms; worst 66 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 36, 51, 45, 40, 37, 45, 38, 42, 34 ms; worst 51 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 309,
            "unit": "ms",
            "extra": "median of 10 switches: 314, 304, 308, 307, 308, 318, 316, 307, 310, 315 ms; worst 318 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 66, 51, 39, 51, 50, 46, 40, 52, 40, 52 ms; worst 66 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 127,
            "unit": "ms",
            "extra": "median of 10 switches: 144, 131, 147, 125, 126, 128, 124, 129, 123, 126 ms; worst 147 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 40, 40, 41, 36, 37, 39, 39, 41, 44 ms; worst 48 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 39, 39, 38, 40, 40, 40, 39, 38, 38 ms; worst 40 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 46, 39, 42, 42, 43, 45, 43, 40, 45 ms; worst 46 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 38, 42, 41, 37, 42, 43, 42, 43, 42 ms; worst 58 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 39, 42, 51, 43, 42, 42, 48, 44, 42 ms; worst 51 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 261.5,
            "unit": "ms",
            "extra": "median of 10 switches: 269, 259, 253, 250, 283, 254, 258, 267, 264, 278 ms; worst 283 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 41, 41, 40, 41, 40, 36, 50, 47, 43 ms; worst 50 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 136,
            "unit": "ms",
            "extra": "median of 10 switches: 135, 128, 142, 141, 135, 129, 129, 137, 139, 146 ms; worst 146 ms; commit 6379a41963feeacdb00c6a9b373557f7ba55081c, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "8ad130316ed27739a127fb84bf91d319bfb350db",
          "message": "A2d: the fake forge's GitLab mode, REST only, round 2 (#8832) (#9049)\n\n* Fake forge: GitHub REST for pull requests and issues, with mergeable null until computed (#8829)\n\nThe fake answers pulls (create, read, list, patch, files, commits, update-branch) and issues\n(create, read, list, patch, comments, labels, the timeline, sub_issues, dependencies/blocked_by),\nrepo labels and milestones, over one number sequence. mergeable is null on the first read after\na head or base move and git merge-tree's answer once the fake's clock has moved past it. Lists\npage with GitHub's Link header (repositories/41/...), every API GET carries an ETag and answers\n304 to a matching If-None-Match, and the merge queue is a static empty one until A2e.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M90XYG72ZSDHX4HTQQBGZF97\nPurlis-Persona: steward\n\n* A2a round 2: the fake forge's GitHub REST, fidelity fixes from the Fable review (#8829)\n\n- POST issues records a labeled event per label and milestoned, through set_labels.\n- A query key or value the fake does not model is a 404 naming it and an unknown row;\n  since (on updated_at), sort=comments for issues and sort/direction for pulls are modelled.\n- pulls?head=<branch> without an owner ignores the filter, as GitHub does (unverified, A7c).\n- Removing a label matches it case aside.\n- PATCH pulls checks the whole patch before moving the base, and ignores labels, a milestone\n  and a state reason.\n- state_reason is validated (422) and changes while an issue stays closed.\n- update-branch: GitHub's documented url and head-mismatch message (unverified, A7c).\n- mergeable: the first read after any move is null, even a tick after it; the answer comes a\n  tick after that read.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M90Z2RGRE33XJ83GZX8VWB3K\nPurlis-Persona: steward\n\n* A2d: the fake forge's GitLab mode, REST only (#8832)\n\nGitLab's REST for group/proj: projects by path and id, merge requests\n(create, read, list, update, merge, pipelines, approvals, notes) with an\niid per project and kind, pipelines and jobs (trace, play, retry),\nrepository files, compare, branches, tags and commits, protected branches\nwith push and merge access levels, x-next-page pagination and GitLab's\nerror bodies (each unverified until a capture). A GitLab GraphQL call is\nan unknown row; an unmodelled query or body parameter is one too.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M910V648HP6X6JPPX9MAVS3D\nPurlis-Persona: steward\n\n* A2d round 2: the real glab against GitLab mode in CI, and the Fable review's fidelity fixes (#8832)\n\n- Listener case drives glab mr view and glab ci get -b main, then assert_clean.\n- Merge: 405 for a conflict already known or a deleted source; 422 for one found at merge.\n- remove_source_branch_after_merge is false, as the MR default.\n- Pipeline status: panics on an unmodelled job status, all-skipped is skipped,\n  allow_failure applies to any job (gitlab_allow_failure).\n- gitlab.rs names the unenforced push levels and allow_force_push for A2e (#8833).\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M912RKJDRDM1P78EWF371C64\nPurlis-Persona: steward\n\n* glab_views_a_merge_request test opens with unsteered!() (PR #9007's red)\n\nThe steering gate wants purlis_core::unsteered!(); as each test's first\nstatement; a use line came before it.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M91BCVK6V3GJQHRD9W1FZX93\nPurlis-Persona: steward\n\n* fake-forge: name GitLab's repository compare and commit apart from GitHub's (#9028 after #9029)\n\nA2a2 (#9029) added FakeForge::compare and ::commit for GitHub's reads; A2d\nadded methods of the same names for GitLab's repository/compare and\nrepository/commits/:sha. Git merged both into one inherent impl set, which\ndoes not compile (E0592). They answer different forges with different\nsignatures, so neither can serve the other: GitHub's keep their names,\nGitLab's become repository_compare and repository_commit, after their paths.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M91K8DBASWD2CBZ9DC5J6EET\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-04T23:39:33Z",
          "tree_id": "d81a8a2a4419425145afc754aac890fc40abc7fb",
          "url": "https://github.com/purlis/purlis/commit/8ad130316ed27739a127fb84bf91d319bfb350db"
        },
        "date": 1796430084145,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 44, 42, 40, 43, 41, 40, 43, 41, 40 ms; worst 47 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 45,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 46, 44, 46, 45, 45, 43, 44, 46, 45 ms; worst 55 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 55, 51, 49, 50, 52, 50, 48, 53, 47 ms; worst 55 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 67, 50, 47, 50, 53, 49, 51, 49, 51 ms; worst 67 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 41, 48, 48, 42, 36, 44, 37, 41, 41 ms; worst 48 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 310,
            "unit": "ms",
            "extra": "median of 10 switches: 310, 305, 306, 329, 310, 310, 313, 338, 308, 320 ms; worst 338 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 66, 43, 41, 39, 42, 44, 42, 49, 41, 49 ms; worst 66 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 126,
            "unit": "ms",
            "extra": "median of 10 switches: 129, 126, 144, 140, 132, 126, 120, 126, 125, 126 ms; worst 144 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 41, 43, 42, 43, 59, 40, 35, 40 ms; worst 59 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 39, 38, 37, 38, 38, 38, 38, 39, 40 ms; worst 40 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 37, 39, 41, 43, 41, 43, 43, 44, 42 ms; worst 44 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 42, 42, 37, 44, 40, 39, 42, 43, 39 ms; worst 44 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 40, 51, 37, 41, 40, 35, 50, 40, 53 ms; worst 53 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 264.5,
            "unit": "ms",
            "extra": "median of 10 switches: 263, 268, 261, 264, 276, 255, 265, 260, 265, 279 ms; worst 279 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 48, 40, 49, 44, 41, 42, 48, 43, 45 ms; worst 49 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 127.5,
            "unit": "ms",
            "extra": "median of 10 switches: 143, 121, 135, 132, 123, 119, 128, 127, 116, 136 ms; worst 143 ms; commit 8ad130316ed27739a127fb84bf91d319bfb350db, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "407207aba7c39a98adc19ed91b17609481c3c363",
          "message": "J4 seam test follow-ups: a fill's wait answers for its own fill, a bounded TLS accept, test-only fill bookkeeping, no forge-journeys gate (#9033) (#9054)\n\n* J4's stand-ins get tests at their own seams; ObjectCache::wait_filled waits on a marked fill (#8959)\n\n- token_check: a pasted token is checked over TLS at the forge's own address, never in the clear.\n- ChatGate: a run is served its project's confirmed clone only while enrolled.\n- context_of: its making and placing is context_in, tested on a held project; J4's gate context\n  is made by the same ProjectContext::new.\n- The Allow press's window proof: allowed() takes the scope; without it nothing is read or recorded.\n- ObjectCache::wait_filled(since, within) answers for a fill started after the mark, and the\n  outcome it reads is reset when a fill starts. wait_filled, fills and http::reply_of_for_a_test\n  are test-support only; reply_of is pub(crate).\n- The runner-git minimum from tools/forge-clients.toml is a J4 test (Linux), its parsing a test\n  everywhere.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M916KYMCXACW55WTWEHK3X01\nPurlis-Persona: steward\n\n* J4 seam test follow-ups: a fill's wait answers for the fill it waits on, the TLS test's accept is bounded, ended is test-only, the dead forge-journeys gate goes (#9033)\n\n- wait_filled reads a fill after the mark before the filled-and-idle short cut, and takes the short cut only while no fill after the mark has started: a failed top-up of a filled cache says so.\n- The fill-reset test looks while the second fill is held, so without the reset it fails every time.\n- The TLS test's accept gives up after 30 s instead of hanging.\n- The fill bookkeeping only a test's wait reads (ended, the count, the condvar) is cfg(any(test, feature = \"test-support\")).\n- tools/ci-scope.mjs loses its forge-journeys gate (no job has that name since #8993 closed unmerged).\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M91DPMTQS7GPVVEJQQG8YNSX\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-05T00:42:30Z",
          "tree_id": "47a9a41582f46f11c9651338f09e112ed9998842",
          "url": "https://github.com/purlis/purlis/commit/407207aba7c39a98adc19ed91b17609481c3c363"
        },
        "date": 1796434921178,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 42, 42, 40, 40, 40, 41, 39, 43, 41 ms; worst 44 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 53, 46, 41, 41, 43, 44, 44, 42, 43, 42 ms; worst 53 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 47, 48, 50, 51, 51, 52, 51, 50, 52 ms; worst 52 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 53, 52, 49, 51, 48, 50, 52, 47, 51 ms; worst 53 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 39, 44, 42, 48, 37, 44, 41, 41, 40 ms; worst 48 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 310,
            "unit": "ms",
            "extra": "median of 10 switches: 315, 309, 311, 309, 316, 322, 308, 305, 308, 335 ms; worst 335 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 46.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 46, 45, 47, 44, 67, 48, 67, 43, 37 ms; worst 67 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 129,
            "unit": "ms",
            "extra": "median of 10 switches: 150, 125, 140, 139, 123, 123, 126, 133, 131, 127 ms; worst 150 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 39, 41, 41, 41, 40, 40, 39, 43 ms; worst 47 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 38, 40, 41, 38, 41, 38, 39, 40, 39, 40 ms; worst 41 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 64, 42, 39, 45, 40, 44, 39, 45, 39, 45 ms; worst 64 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 40, 41, 43, 43, 42, 42, 42, 45, 41 ms; worst 45 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 41, 52, 50, 41, 41, 42, 41, 44, 41 ms; worst 52 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 268.5,
            "unit": "ms",
            "extra": "median of 10 switches: 272, 270, 262, 267, 262, 281, 286, 270, 262, 263 ms; worst 286 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 68, 41, 41, 53, 50, 51, 52, 52, 45, 43 ms; worst 68 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 132.5,
            "unit": "ms",
            "extra": "median of 10 switches: 145, 124, 134, 131, 126, 129, 145, 141, 136, 118 ms; worst 145 ms; commit 407207aba7c39a98adc19ed91b17609481c3c363, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": false,
          "id": "f2b454f307f0b63ec260c6bec955498459c7e8cf",
          "message": "A2e: fake forge merging by method and the merge queue, and the real gh's listener reds (#8833, replaces #9051) (#9057)\n\n* Fake forge: GitHub REST for pull requests and issues, with mergeable null until computed (#8829)\n\nThe fake answers pulls (create, read, list, patch, files, commits, update-branch) and issues\n(create, read, list, patch, comments, labels, the timeline, sub_issues, dependencies/blocked_by),\nrepo labels and milestones, over one number sequence. mergeable is null on the first read after\na head or base move and git merge-tree's answer once the fake's clock has moved past it. Lists\npage with GitHub's Link header (repositories/41/...), every API GET carries an ETag and answers\n304 to a matching If-None-Match, and the merge queue is a static empty one until A2e.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M90XYG72ZSDHX4HTQQBGZF97\nPurlis-Persona: steward\n\n* A2a round 2: the fake forge's GitHub REST, fidelity fixes from the Fable review (#8829)\n\n- POST issues records a labeled event per label and milestoned, through set_labels.\n- A query key or value the fake does not model is a 404 naming it and an unknown row;\n  since (on updated_at), sort=comments for issues and sort/direction for pulls are modelled.\n- pulls?head=<branch> without an owner ignores the filter, as GitHub does (unverified, A7c).\n- Removing a label matches it case aside.\n- PATCH pulls checks the whole patch before moving the base, and ignores labels, a milestone\n  and a state reason.\n- state_reason is validated (422) and changes while an issue stays closed.\n- update-branch: GitHub's documented url and head-mismatch message (unverified, A7c).\n- mergeable: the first read after any move is null, even a tick after it; the answer comes a\n  tick after that read.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M90Z2RGRE33XJ83GZX8VWB3K\nPurlis-Persona: steward\n\n* A2a2: the fake forge's search/issues, compare, contents, git/trees, commits and rate_limit (#8984)\n\nsearch/issues reads q with a shared matcher (github/search.rs) that A2b's\nGraphQL search can reuse: repo:, is:issue|pr, is:open|closed, state:,\nlabel: (comma is either, two are both, quoted values), author:. A term it\ndoes not model is an unknown row naming it. compare takes slashes in both\nrefs; contents reads a file (base64, lines of 60) and a directory;\ngit/trees recurses on any recursive value; commits lists by sha and path;\ncommits/{ref} carries stats and files; rate_limit is static. A ref is a\nbranch, tag or hex id, never revision syntax. Unread query keys follow\nA2a's rule. Error bodies past Not Found are marked unverified for A7c.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M9106EX629ASHH0BXZMAV8ZQ\nPurlis-Persona: steward\n\n* A2b: the fake forge's GitHub GraphQL, executed by selection against GitHub's public schema (#8830)\n\nAn executor over graphql-parser replaces the text-matched answers: aliases, fragments (on a\nrepo and again on its parent), several operations in one document, nullable variables,\n@skip/@include, and null propagation from a non-null field. A document GitHub would refuse is\nrefused in graphql-ruby's words with no data (Field 'x' doesn't exist on type 'Y', arguments,\nselections, variables, fragments, input fields). A schema field with no resolver, or an argument\nvalue a resolver does not read, is a NOT_MODELLED error naming it and an unknown row, never a\nsilent null.\n\nResolvers over A2a's model: repository (pullRequest, pullRequests, issue, issues,\nissueOrPullRequest, mergeQueue, milestones, labels, ref, templates, settings), search(type:\nISSUE) with A2a2's matcher, viewer, node, nodes, user, organization, rateLimit and\nintrospection. Mutations through the REST routes: createPullRequest, createIssue,\nupdatePullRequest, updatePullRequestBranch, markPullRequestReadyForReview, addComment,\nclosePullRequest; the merge and queue mutations name ticket A2e.\n\nThe schema is A0b's vendored copy in purlis-core, read in place. Found: it lacks Issue.issueType,\nblockedBy and blocking (public preview), which the captured gh issue view sends; a PREVIEW\noverlay carries them, with a test that fails once the pinned schema has them.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M911FS4DF5XPGXK4DYX1V10H\nPurlis-Persona: steward\n\n* A2b round 2: fragment cycles refused, a [T!] item's null stops at the list, nodes(ids:) per slot, typed paging errors, mark-ready checks (#8830)\n\nFable review of #8998:\n- validate: graphql-ruby's FragmentsAreFinite ('Fragment F contains an infinite loop',\n  infiniteLoop); exec: a depth bound of 64 objects answers an error, never a stack overflow.\n- exec: list items complete in a helper, so a failed non-null item nulls a nullable list,\n  not its parent.\n- nodes(ids:): an unknown id is null in its slot with NOT_FOUND; the others are read.\n- variable errors: extensions.problems as [{path, explanation}] (unverified, A7c).\n- paging: MISSING_PAGINATION_BOUNDARIES, EXCESSIVE_PAGINATION, INVALID_CURSOR_ARGUMENTS\n  (unverified); nodes/edges seen through fragments; first with last refused.\n- updatePullRequest: why it cannot half-happen, written down, with a guard test.\n- markPullRequestReadyForReview: an open draft only, through the model's ready_for_review,\n  with a ready_for_review event on REST's timeline (GraphQL timelineItems: A7c).\n- cursors documented as positions.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M913ZPB213BHBF86TJCCN8EM\nPurlis-Persona: steward\n\n* A2c: the fake forge's scripted CI (#8831)\n\nci.on_push(pattern, plan), moved by the fake's clock: workflow runs, jobs,\nsteps, check runs and suites, statuses and annotations per head sha, with\nno check run until the plan's first tick, then queued, then the outcome.\nLogs and artifacts as a 302 to the blob host's real name, artifacts as\nstored zips (purlis-core's zip crate), rerun and rerun-failed-jobs,\nbot_commit's action_required runs, and statusCheckRollup, a commit's\nstatus and checkSuites through A2b's executor. The executor also stops\nafter 100,000 fields with one error (A2b review: alias fan-out).\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M9158CC1BVJCBPVEH8QHE1DK\nPurlis-Persona: steward\n\n* A2c round 2: the Fable review's fixes for #9008\n\n- The field budget's stop is NOT_MODELLED with an unknown row. graphql-js's full\n  IntrospectionQuery (about 120,000 fields) now answers, directives included; the\n  budget is 1,000,000, and introspection is counted, not exempt.\n- A run's, check run's and suite's pull_requests (and matchingPullRequests) name the\n  open pulls whose head is the run's branch at its sha; exclude_pull_requests honoured.\n- The blob host refuses a request carrying Authorization: 400, XML body, unknown row.\n- A held run's actor is github-actions[bot], and the blob host has no log zip for it.\n- The combined status and the rollup keep the latest status per context.\n- A check run and its job start at the same moment.\n- The A7c capture list names the rerun refusals, the held rollup and the conclusion\n  precedence.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M918738F75DZNPZ3EAMW4WAZ\nPurlis-Persona: steward\n\n* A2e: fake forge merging by method and the merge queue (#8833)\n\nPUT pulls/{n}/merge by merge, squash or rebase with GitHub's default\ncommit text; the base moves, the pull request is merged and closed, and\nthe head branch is deleted where the repo says so. A queue per base:\nentries, gh-readonly-queue/... merge groups checked by the scripted CI,\na drop with its reason on the timeline (removed_from_merge_queue), a\nmerge when the group is green, positions renumbered. GraphQL's\nenqueuePullRequest, dequeuePullRequest and mergePullRequest replace the\nA2e errors, with expectedHeadOid refused in GitHub's words. Auto-merge\nstays not modelled with an unknown row.\n\nA2c review follow-up: a per-execution git read cache and a cost per\nuncached git read against the field budget, so a fan-out cannot spawn\ngit per field.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M919RFVXASQ382JVKPR301Q8\nPurlis-Persona: steward\n\n* A2e round 2: retarget stacked pulls, group branch named for its parent, refuse a non-string sha, settle on git reads, merge_group runs, clock-dated commits (#8833)\n\nFable review of #9034 (FIX): a merge that deletes its head moves the open\npull requests based on it to its base, with base_ref_changed; the merge\ngroup's branch suffix is the commit it was built on; a sha that is not a\nstring is a 422 plus an unknown row; info/refs and git-upload-pack settle\nthe queue; Plan::merge_group runs a group as a merge_group event; the\nforge's commits are dated by its clock, so their shas are deterministic.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M91DQVF7CZPJRWAAJ1AJRAGJ\nPurlis-Persona: steward\n\n* Real gh 2.106 through the listener: seed PR #1 and an issue, a variable inside an input literal, exclude_pull_requests on one run, pr status refused for its protection rule (#9036)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M91G53YXA2GAYEC57Q7KPXKK\nPurlis-Persona: steward\n\n* Listener tests: the proxy places a node id by asking the fake forge, as the app's does, so gh pr checks' node(id:) read is carried (#9040)\n\ngh 2.106 reads a pull request's checks by node(id:). The listener tests'\nWorld built its proxy with NoObjects, which places no id, so the read was\nrefused as GraphqlOtherRepo. The app asks the forge (forgeroute ForgeLookup);\nAsksTheForge sends the fake forge the same query. A proxy-seam test pins\ngh 2.106's PullRequestStatusChecks, and the introspection test replays its\ntwo __type documents.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M91J1XF736PFKE15GGV0KQ5N\nPurlis-Persona: steward\n\n* Listener test: the closing nothing-refused check lets through only gh pr status's own refusals (#9041)\n\ngh_reads_pull_requests_issues_releases_and_repos_through_the_socket asks for\ngh pr status's GraphqlFieldNotCarried refusal before its loop, and its closing\nassert_clean then counted that same refusal as unexpected (CI job 145423404974,\n:405). The test now counts the refusals pr status made, and the closing check\nlets through exactly that many GraphqlFieldNotCarried refusals. Any other\nrefusal still fails. The proxy's carried list is unchanged.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M91MX1JFFXPFRJTK2CB5F8VA\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-05T01:49:38Z",
          "tree_id": "a67ee0fb62213fafdc5612d11dfd7cfecbc08a0b",
          "url": "https://github.com/purlis/purlis/commit/f2b454f307f0b63ec260c6bec955498459c7e8cf"
        },
        "date": 1796438455792,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 39, 43, 40, 43, 41, 41, 40, 40 ms; worst 46 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 43, 43, 41, 44, 42, 42, 43, 43, 44 ms; worst 54 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 47, 50, 52, 50, 52, 54, 50, 49, 51 ms; worst 54 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 49, 46, 51, 45, 52, 46, 51, 51, 49 ms; worst 52 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 37, 44, 40, 41, 35, 49, 38, 43, 39 ms; worst 49 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 311.5,
            "unit": "ms",
            "extra": "median of 10 switches: 311, 310, 312, 305, 324, 309, 318, 311, 323, 313 ms; worst 324 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 46, 45, 49, 43, 51, 43, 44, 42 ms; worst 51 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 128.5,
            "unit": "ms",
            "extra": "median of 10 switches: 133, 125, 141, 140, 131, 125, 126, 129, 108, 128 ms; worst 141 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 44, 41, 40, 56, 41, 43, 42, 39, 41 ms; worst 56 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 41, 41, 39, 39, 38, 39, 38, 37, 38 ms; worst 41 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 37, 42, 43, 42, 45, 41, 44, 41, 43 ms; worst 46 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 57, 38, 41, 42, 36, 42, 39, 44, 40, 44 ms; worst 57 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 40, 41, 45, 50, 45, 42, 44, 40, 47 ms; worst 50 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 262,
            "unit": "ms",
            "extra": "median of 10 switches: 266, 262, 258, 262, 255, 267, 272, 261, 257, 287 ms; worst 287 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 47, 42, 45, 42, 40, 40, 44, 47, 46 ms; worst 47 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 137.5,
            "unit": "ms",
            "extra": "median of 10 switches: 145, 133, 142, 120, 143, 128, 128, 143, 152, 125 ms; worst 152 ms; commit f2b454f307f0b63ec260c6bec955498459c7e8cf, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "5be802e05f808721c3cea6a0a815efa59b316c44",
          "message": "Merge hold: the watch settles an ask whose request was already queued or merged at its head (#9038) (#9059)\n\n* Merge hold: the watch settles an ask whose request was already queued or merged at its head (#9038)\n\nThe merge-hold watch now reads, pinned to the ask's own head, whether the forge has\nthe request in its merge queue or train, or merged (Requests::landing_at: GitHub's\nmerged/headRefOid/mergeQueueEntry by GraphQL; GitLab's MR state and sha, then its\nmerge-train car). Where it has, the ask goes and the chat's Chat log records an\nask.answered with the new closed words already_queued / already_merged by forge.\nThe watch only reads: it never merges or queues. A request at another head is\nasked again there as before.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M91PSJMJKGQXYCRP0EGS1VHW\nPurlis-Persona: steward\n\n* forge_contract network log: GitLab's landing_at adds two recorded REST calls (#9038)\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M91V2VH1QKTFRQMW2GYW7RGP\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-05T01:56:19Z",
          "tree_id": "0fac5a577fb58543295c06a8f5452eb06ed9e57f",
          "url": "https://github.com/purlis/purlis/commit/5be802e05f808721c3cea6a0a815efa59b316c44"
        },
        "date": 1796439716509,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 42, 45, 39, 40, 40, 44, 43, 39, 44 ms; worst 47 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 46, 42, 42, 46, 43, 45, 43, 44, 43 ms; worst 55 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 50, 49, 50, 51, 59, 51, 51, 52, 46 ms; worst 59 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 47, 51, 46, 51, 64, 50, 45, 50, 49 ms; worst 64 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 45,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 39, 51, 43, 46, 44, 46, 36, 40, 57 ms; worst 57 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 311,
            "unit": "ms",
            "extra": "median of 10 switches: 308, 309, 311, 298, 317, 311, 307, 314, 329, 319 ms; worst 329 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 47,
            "unit": "ms",
            "extra": "median of 10 switches: 70, 43, 37, 46, 53, 40, 48, 48, 55, 45 ms; worst 70 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 130.5,
            "unit": "ms",
            "extra": "median of 10 switches: 136, 133, 122, 125, 145, 129, 130, 131, 129, 144 ms; worst 145 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 38, 40, 39, 39, 43, 40, 41, 42 ms; worst 47 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 40, 41, 38, 40, 38, 38, 38, 38, 41 ms; worst 41 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 45, 41, 42, 41, 45, 43, 43, 42, 44 ms; worst 47 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 59, 33, 42, 43, 38, 43, 39, 42, 41, 43 ms; worst 59 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 42.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 39, 42, 45, 48, 43, 41, 42, 39, 50 ms; worst 50 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 264.5,
            "unit": "ms",
            "extra": "median of 10 switches: 268, 266, 264, 278, 261, 256, 265, 252, 285, 258 ms; worst 285 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 46, 40, 49, 39, 41, 36, 44, 60, 44 ms; worst 60 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 128,
            "unit": "ms",
            "extra": "median of 10 switches: 135, 126, 119, 126, 146, 131, 121, 124, 130, 136 ms; worst 146 ms; commit 5be802e05f808721c3cea6a0a815efa59b316c44, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "e07c1067a7c7c251563657ce25be334c8c91c6f7",
          "message": "hookwire serve test: keep the parked connection before telling (#9058)\n\n* hookwire serve test: widen the window between telling and keeping (red first, to be reverted)\n\nThe stand-in app tells the dialler {taken:true} before it keeps the slot,\nso the test can pop an empty list. A 200 ms sleep between the two makes\nthat race deterministic, to see the test red in CI before the fix.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M91TSG0DQ1W0S9YKXC0GC1N4\nPurlis-Persona: steward\n\n* hookwire serve test: keep the parked connection before telling\n\nThe stand-in app told the dialler {taken:true} before it kept the slot,\nso the test could pop an empty list, panic holding the guard and poison\nthe mutex for the serving thread. It now takes the lock first and tells\nand keeps under it, as Slots::park does. Drops the red-first sleep.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M91TSG0DQ1W0S9YKXC0GC1N4\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-05T02:50:47Z",
          "tree_id": "a29c0b09fe8e495a65033105950be99d8ac45367",
          "url": "https://github.com/purlis/purlis/commit/e07c1067a7c7c251563657ce25be334c8c91c6f7"
        },
        "date": 1796442173273,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 41, 38, 39, 37, 39, 40, 43, 41 ms; worst 46 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 44, 43, 44, 43, 43, 44, 42, 43, 41 ms; worst 51 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 50, 50, 50, 50, 53, 51, 51, 50, 52 ms; worst 56 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 54, 49, 50, 49, 46, 51, 45, 50, 47, 51 ms; worst 54 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 45,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 37, 45, 45, 51, 34, 41, 45, 48, 41 ms; worst 51 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 309.5,
            "unit": "ms",
            "extra": "median of 10 switches: 316, 309, 310, 307, 321, 311, 309, 309, 303, 342 ms; worst 342 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 42, 40, 44, 45, 42, 45, 43, 45, 45 ms; worst 45 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 129.5,
            "unit": "ms",
            "extra": "median of 10 switches: 141, 130, 131, 129, 141, 128, 128, 145, 128, 122 ms; worst 145 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 41, 43, 42, 40, 42, 41, 37, 41 ms; worst 46 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 38.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 39, 39, 38, 39, 36, 41, 37, 38, 39 ms; worst 41 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 41, 41, 43, 39, 44, 41, 43, 40, 44 ms; worst 44 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 34, 42, 42, 43, 41, 40, 43, 44, 41 ms; worst 44 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 41, 44, 37, 43, 50, 44, 42, 43, 43 ms; worst 50 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 261,
            "unit": "ms",
            "extra": "median of 10 switches: 273, 260, 259, 276, 258, 257, 262, 253, 262, 262 ms; worst 276 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 45.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 54, 46, 41, 48, 42, 50, 46, 42, 45 ms; worst 54 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 129.5,
            "unit": "ms",
            "extra": "median of 10 switches: 131, 141, 143, 120, 126, 132, 133, 126, 118, 128 ms; worst 143 ms; commit e07c1067a7c7c251563657ce25be334c8c91c6f7, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "3f782474e62570265d0e457df43e1267246c5ed8",
          "message": "CI: the apt wrapper repairs a dpkg left interrupted and tries again, and names dpkg, not the mirror (#8999) (#9004)\n\nAn install cut off by its limit left dpkg mid-unpack; the repair after it found the\ncut-off dpkg still holding the lock, and the second attempt's update refused with\n\"dpkg was interrupted\". The step then blamed the mirrors, which had answered in 4 s\n(job 145213642048). Now an attempt apt-get refuses so runs dpkg --configure -a once\nand runs again, while the step has time for it; when dpkg stays interrupted the\nerror says so and does not blame the mirror. Real mirror failures keep the fallback.\n\n\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M915BJYNTBQC9C6TAPFNDMND\nPurlis-Persona: steward\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-05T03:35:07Z",
          "tree_id": "6d9cc06d548bc0ec90850df9d864f047ff8569b3",
          "url": "https://github.com/purlis/purlis/commit/3f782474e62570265d0e457df43e1267246c5ed8"
        },
        "date": 1796444944942,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 44, 44, 40, 46, 39, 39, 41, 41, 42 ms; worst 48 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 44, 45, 53, 45, 42, 44, 43, 44, 42 ms; worst 58 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 48, 51, 66, 52, 49, 51, 47, 51, 48 ms; worst 66 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 51, 51, 46, 54, 50, 51, 50, 51, 51 ms; worst 54 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 44, 51, 43, 43, 34, 38, 52, 41, 45 ms; worst 52 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 313.5,
            "unit": "ms",
            "extra": "median of 10 switches: 311, 311, 313, 312, 319, 315, 314, 305, 322, 316 ms; worst 322 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 50, 44, 40, 44, 44, 42, 45, 46, 43 ms; worst 50 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 135,
            "unit": "ms",
            "extra": "median of 10 switches: 145, 122, 153, 131, 134, 132, 137, 141, 136, 121 ms; worst 153 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 42, 41, 37, 56, 53, 37, 38, 38, 41 ms; worst 56 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 41, 39, 35, 39, 37, 40, 38, 39, 39 ms; worst 42 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 42, 40, 44, 40, 42, 46, 44, 41, 44 ms; worst 46 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 43, 43, 39, 43, 43, 40, 44, 44, 41 ms; worst 44 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 38, 44, 40, 44, 45, 45, 42, 40, 48 ms; worst 49 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 265.5,
            "unit": "ms",
            "extra": "median of 10 switches: 272, 269, 260, 280, 257, 267, 264, 264, 270, 256 ms; worst 280 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 48,
            "unit": "ms",
            "extra": "median of 10 switches: 48, 48, 44, 44, 49, 49, 50, 41, 44, 53 ms; worst 53 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 126.5,
            "unit": "ms",
            "extra": "median of 10 switches: 140, 130, 128, 121, 124, 129, 125, 127, 126, 126 ms; worst 140 ms; commit 3f782474e62570265d0e457df43e1267246c5ed8, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "9745de8071d7aa00d91bbd592cbb6450d617c700",
          "message": "F2.1: every kept reason has its words and its next step, and the person's commands answer only the person (#8886)\n\n* F2.1 (#8152): red tests for every kept reason's window words (R-297, R-630, R-435)\n\nTypes the cause a forge was not asked (D28.31 Q1) and the hold's chat and\nhost cause through Kept, so each reason can be worded; reasons.rs is a stub.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YPHZPH0JSX125F63NTMTC0\nPurlis-Persona: steward\n\n* F2.1 (#8152): every kept reason has its window words and next step (R-297, R-630, R-435)\n\nreposmodel::reasons words design §7.1's table row for row from Limits and\nthe typed causes, with the steward's rulings (D28.31); the held sentence has\none copy, which M1's second line now reads. Rows carry their reasons.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YPHZPH0JSX125F63NTMTC0\nPurlis-Persona: steward\n\n* F2.1 (#8152): add reasons.rs and its tests, which the last two commits left out; red tests for folder_why_kept (R-310, R-502, R-539) over a stub\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YPHZPH0JSX125F63NTMTC0\nPurlis-Persona: steward\n\n* F2.1 (#8152): wip: ActResult types, the person-command registry and its route tests, prune dry-run's every-kept-folder test\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YPHZPH0JSX125F63NTMTC0\nPurlis-Persona: steward\n\n* F2.1 (#8152): folder_why_kept, act results to the asking window alone, the person-command registry and its routes, the newer-version sentence\n\n- folder_why_kept (R-310, R-502, R-539): class Model, answers the row's reasons at once and\n  hands the folder to its sweeper to read again; served on a link as repos_model is.\n- ActResult { id, outcome: Applied | Refused } (R-303): the emitter queues each act by the\n  window that asked and sends even when the model did not move; only that window's copy\n  carries it.\n- personcommands (R-319, R-522): every design §7.3 command with its person_only flag; the\n  fifteen are built from it, and tests read the link list, child webviews, chat tools, hook\n  asks, subcommands and trash readers for each route.\n- prune --dry-run prints every kept folder; a newer store reads the newer-purlis sentence.\n- plane-format: the kept readings' new kept shapes.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YPHZPH0JSX125F63NTMTC0\nPurlis-Persona: steward\n\n* F2.1 (#8152): a reason names at most Limits::reason_names_at_most paths; a hold naming no chat is not quoted; tests pinned to Held move to HeldBy and HeldNotKnown; the tracer snapshot carries each row's reasons\n\n- reasons.rs is under the no-limit-literal guard; the grace's hours come through jiff.\n- \"An open chat holds it.\" where the hold names no chat: quoting \"a chat\" read as a title.\n- folder_why_kept is measured with the other Model reads.\n- The one emit site sends through one emit_to again.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YPHZPH0JSX125F63NTMTC0\nPurlis-Persona: steward\n\n* F2.1 (#8152): review fixes: an unread cause loses only the purlis command clause; offline reads \"the forge could not be reached\"; a young folder names the day it was cut and its grace in hours or minutes; a nameless path is counted; a link naming no folder and a chat named by its number read plainly; an act result no window holds is logged; the changelog fragment\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YPHZPH0JSX125F63NTMTC0\nPurlis-Persona: steward\n\n* F2.1 (#8152): route check covers every crate; a served call reads the cache; causes and paths said as one plain line\n\n- The person-command route check scans every crate's sources and the app, with each allowed\n  call named by its file and function, so a wrapper beside an allowed call fails too; the\n  registry check reads every module of ipc_commands; the trash readers match trash::leftovers(.\n- folder_why_kept asked over a link answers from the readings held and hands no pass; asked by\n  the window, repeated asks before a run takes the folder are one pass (Sweeper::hand_once).\n- A FailWhy's words, an unread cause and a set-aside path are said as one plain line, and git's\n  record of a branch folder (.git/worktrees/...) is said as \"git's record of it\".\n- An unread folder's next step is \"Check who owns it.\" for git's dubious ownership, not any\n  cause naming an owner.\n- An act's result told as the Repos view's events stop is logged by its id; tests for both logs.\n- The window's typed fixture holds a reason of every kind; the step-six test from main pins\n  HeldBy; ci-scope names the new route check as walking only code; the not-asked-yet sentence\n  cites its ticket.\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YPHZPH0JSX125F63NTMTC0\nPurlis-Persona: steward\n\n* F2.1 (#8152): the route check reads names as whole words; a git path is found after the line is made plain; a listed folder's reason names no command\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M8YPHZPH0JSX125F63NTMTC0\nPurlis-Persona: steward\n\n---------\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-05T04:21:50Z",
          "tree_id": "8370eddbc08d30f8cbf080631d4a704d070231b5",
          "url": "https://github.com/purlis/purlis/commit/9745de8071d7aa00d91bbd592cbb6450d617c700"
        },
        "date": 1796447608364,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 45, 40, 38, 39, 41, 40, 40, 43, 41 ms; worst 47 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 43.5,
            "unit": "ms",
            "extra": "median of 10 switches: 55, 45, 44, 43, 43, 43, 43, 42, 48, 44 ms; worst 55 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 50.5,
            "unit": "ms",
            "extra": "median of 10 switches: 58, 51, 49, 49, 50, 59, 51, 51, 50, 44 ms; worst 59 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49.5,
            "unit": "ms",
            "extra": "median of 10 switches: 43, 50, 49, 46, 51, 65, 51, 44, 51, 49 ms; worst 65 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 48, 42, 43, 42, 40, 42, 42, 36 ms; worst 48 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 307,
            "unit": "ms",
            "extra": "median of 10 switches: 306, 304, 299, 298, 327, 321, 305, 308, 320, 318 ms; worst 327 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 40, 37, 46, 49, 43, 53, 51, 42, 37, 45 ms; worst 53 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 128.5,
            "unit": "ms",
            "extra": "median of 10 switches: 137, 126, 129, 146, 128, 124, 135, 127, 128, 146 ms; worst 146 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 44, 39, 42, 44, 39, 33, 45, 40, 42, 40 ms; worst 45 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 37,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 39, 40, 37, 40, 37, 37, 37, 37, 42 ms; worst 42 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 42,
            "unit": "ms",
            "extra": "median of 10 switches: 41, 40, 38, 42, 42, 44, 42, 44, 41, 44 ms; worst 44 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 36, 42, 40, 43, 38, 42, 40, 43, 40, 44 ms; worst 44 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 46,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 38, 42, 49, 48, 41, 48, 41, 44, 51 ms; worst 51 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 260.5,
            "unit": "ms",
            "extra": "median of 10 switches: 266, 265, 259, 251, 282, 255, 260, 261, 252, 275 ms; worst 282 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 50,
            "unit": "ms",
            "extra": "median of 10 switches: 51, 40, 40, 52, 50, 65, 50, 58, 50, 44 ms; worst 65 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 128.5,
            "unit": "ms",
            "extra": "median of 10 switches: 128, 127, 125, 144, 128, 155, 129, 149, 126, 129 ms; worst 155 ms; commit 9745de8071d7aa00d91bbd592cbb6450d617c700, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "aaron.yor@gmail.com",
            "name": "Aaron Yordanyan",
            "username": "diazoxide"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "a2f1655f50ff83356aab040368bcf36d7da7f1c5",
          "message": "Guard: the heredoc layout's close reading steps past later bodies (#8970) (#9066)\n\nThe layout settles where every heredoc body lies before it reads what\nruns them, and the reading of the lines after a header steps past later\nbodies as the layout does. A reading from one point is then the same\nwhichever header began it, and the memo keeps it by the innermost of the\nheader's substitutions still open, with the end of the text kept too.\nAn outer substitution left unclosed, later bodies holding a quote or a\nsubstitution, and a chain of inner reopens are read in time proportional\nto the command's length.\n\nWhere GNU bash 3.2 would read a later body for its brackets otherwise\nthan the other shells, the lines from there are read as before, spending\na per-layout budget of four times the command plus 64 K characters; past\nit the layout reports a string too deep to check, and the command is\nrefused at once.\n\nCommit-message heredocs, one after another, go back into the ratio tests\nand off the known-over list.\n\n\nAssisted-by: claude-code:claude-sonnet-5-5\nPurlis-Chat: 01M925SSFSZGGCRRPK3AYEDJ0X\nPurlis-Persona: steward\n\nCo-authored-by: Claude Sonnet 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-05T06:51:37Z",
          "tree_id": "f5af658350466b1c1e52e5d3fffc16bdd9682554",
          "url": "https://github.com/purlis/purlis/commit/a2f1655f50ff83356aab040368bcf36d7da7f1c5"
        },
        "date": 1796457321423,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "L2 tab switch to a light tab (dom)",
            "value": 41.5,
            "unit": "ms",
            "extra": "median of 10 switches: 45, 43, 40, 42, 41, 39, 43, 40, 41, 42 ms; worst 45 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (dom)",
            "value": 44,
            "unit": "ms",
            "extra": "median of 10 switches: 56, 46, 45, 45, 44, 42, 44, 43, 43, 44 ms; worst 56 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (dom)",
            "value": 51,
            "unit": "ms",
            "extra": "median of 10 switches: 52, 51, 47, 51, 64, 52, 45, 50, 51, 50 ms; worst 64 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (dom)",
            "value": 49,
            "unit": "ms",
            "extra": "median of 10 switches: 39, 49, 50, 48, 49, 58, 47, 51, 50, 46 ms; worst 58 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (dom)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 47, 40, 41, 42, 40, 34, 40, 51, 40, 49 ms; worst 51 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (dom)",
            "value": 313,
            "unit": "ms",
            "extra": "median of 10 switches: 313, 308, 311, 309, 314, 329, 313, 311, 313, 320 ms; worst 329 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (dom)",
            "value": 41,
            "unit": "ms",
            "extra": "median of 10 switches: 42, 40, 38, 65, 39, 42, 37, 54, 39, 45 ms; worst 65 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (dom)",
            "value": 130,
            "unit": "ms",
            "extra": "median of 10 switches: 134, 121, 126, 136, 129, 119, 143, 131, 128, 141 ms; worst 143 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a light tab (webgl)",
            "value": 40.5,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 43, 38, 41, 42, 39, 40, 36, 39, 45 ms; worst 46 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab with 5000 lines of history (webgl)",
            "value": 39.5,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 41, 41, 38, 40, 38, 40, 39, 37, 41 ms; worst 41 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a light pane (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 40, 43, 42, 43, 43, 44, 41, 43 ms; worst 46 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 pane switch to a pane with 5000 lines of history (webgl)",
            "value": 40,
            "unit": "ms",
            "extra": "median of 10 switches: 37, 35, 40, 44, 38, 43, 39, 43, 40, 44 ms; worst 44 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an empty tab (webgl)",
            "value": 43,
            "unit": "ms",
            "extra": "median of 10 switches: 46, 41, 43, 45, 49, 41, 37, 41, 45, 43 ms; worst 49 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a tab of three panes, one with 5000 lines of history (webgl)",
            "value": 260.5,
            "unit": "ms",
            "extra": "median of 10 switches: 266, 265, 255, 255, 262, 256, 264, 257, 282, 259 ms; worst 282 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to a view tab (webgl)",
            "value": 44.5,
            "unit": "ms",
            "extra": "median of 10 switches: 49, 40, 44, 50, 41, 47, 49, 44, 45, 43 ms; worst 50 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          },
          {
            "name": "L2 tab switch to an artifact's tab (webgl)",
            "value": 129,
            "unit": "ms",
            "extra": "median of 10 switches: 129, 125, 140, 121, 131, 115, 123, 145, 135, 129 ms; worst 145 ms; commit a2f1655f50ff83356aab040368bcf36d7da7f1c5, MacBookPro18,4, macOS 27.2.1, screen 3024x1964 HiDPI"
          }
        ]
      }
    ]
  }
}