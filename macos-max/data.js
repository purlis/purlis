window.BENCHMARK_DATA = {
  "lastUpdate": 1796008985373,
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
      }
    ]
  }
}