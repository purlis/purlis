# Amendment (2026-11-29, #8113): a pull request that changes a story runs Chromium too

Taken by the steward under D24.13 (the Repos view effort's spec round-2 grilling, Q1; map #7990),
with D22.4 standing: a story's baselines come from its own pull request's `stories` run.

- **The ready gate keeps WebKit alone, except for a pull request that changes a story or a
  picture.** A pull request whose diff (added, changed or deleted paths) holds a story file
  (`app/src/**/*.stories.tsx`) or a path under an `__screenshots__/` folder under `app/src` runs
  Chromium's `stories` shards as well, so its own run draws both browsers' baselines and its lane
  pulls both with `node tools/story-baselines-pull.mjs <pull request>`. `storiesBrowsers` in
  `tools/ci-scope.mjs` reads the change's paths for it, and a change that cannot be read runs both
  browsers, as it runs every job.
- **Why.** The amendment of 2026-11-23 left Chromium's baselines to the `update-baselines` label,
  which a chat never puts on (#7879). About thirty tickets of the effort add stories, and each
  would otherwise push WebKit's pictures alone, go green, and be dropped from the queue when
  Chromium's run found no baseline.
- **The label stays**, for a Chromium-only picture change that touches neither a story nor a
  picture (a stylesheet or a token). Every other run answers as before: the queue, main and the
  nightly run run both browsers.
- **Cost.** Chromium's shards on those pull requests alone, on free standard runners
  (`ubuntu-24.04`, as WebKit's). A PR run is still a subset of the queue run, which runs both.
