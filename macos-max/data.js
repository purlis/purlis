window.BENCHMARK_DATA = {
  "lastUpdate": 1796006092652,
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
      }
    ]
  }
}