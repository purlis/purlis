# Can purlis's window be recorded with every text hidden? (#10723)

Throwaway prototype, 2026-12-27. It never merges.

## Answer

**Do not build recording now. Build the closed step list first.**

- Hiding text works in the test: 0 of 43 planted markers left with our own rule. No library setting got there: the best left 12.
- That was shown in jsdom, not in a real browser engine. The ruling says "if text cannot be shown to be hidden, it is not built", and for the real window it is not yet shown.
- What only a recording can give (layout, overlap, cut text, pointer paths) needs a drawn page. **I have no picture of a replay**, so its extra value is unproven.
- The step list already showed the hesitation, wrong turn, dead press and refusal in the three journeys, and it holds far less.

Where a decision was missing I took the option that records less, as asked.

### What was not measured

The sandbox refused the download of a test browser and refused to open a local port. Nobody had answered the request to allow the download when this was written. So these are open:

- screenshots of a replay (there are none; text outlines stand in for them)
- the WebGL terminal, and stylesheets built in script
- CPU, memory and frames in a real window
- layout and overlap in a masked replay

Everything below ran the real `App` in jsdom, on a stand-in core with invented data. jsdom builds the page but draws nothing.

## 1. Hiding

47 markers were planted; 43 reached the page. Four never appeared and are untested: the todo, the vision, an ask and the workspace diff. Diff lines were tested through the diff tab. The search covers the first snapshot and every later change, ignores case, and looks for base64 forms.

| Recorder and settings | Markers that leaked | Bytes |
|---|---|---|
| rrweb 2.4.2, defaults | 43 of 43 | 286,822 |
| rrweb 2.4.2, every hiding option on | 30 of 43 | 197,565 |
| PostHog's recorder (posthog-js 1.467.13), defaults | 43 of 43 | 287,312 |
| PostHog's recorder, strict, attributes masked except class and style | 12 of 43 | 200,420 |
| Our rule, exact fixed strings allowed | 0 of 43 | 109,055 |
| Our rule, compiler ids allowed | 0 of 43 | 109,070 |

### Each leak, and whether a default closes it

| Leak | rrweb, all options on | PostHog, strict | Our rule |
|---|---|---|---|
| Text of chats, terminals, diffs, inputs | hidden | hidden | hidden |
| Names of chats, branches, files, projects, personas, repos, vaults and secret keys, through attributes | **leaks** | hidden | hidden |
| aria-label, title, placeholder, option and input values, id, data- values | **leaks** | hidden | hidden |
| Names used as attribute names or custom tag names | **leaks** | **leaks** | hidden |
| Class names, inline style, URLs in style, CSS variables, CSS content, grid names | **leaks** | **leaks** | hidden |
| Text inside a shadow root | **leaks** | hidden | hidden |
| The page's address | **leaks** | **leaks** | hidden |
| Images, SVG text, iframes, canvas | hidden | hidden | hidden |

- **A revealed vault value** leaked with both libraries' defaults, as a later change and not in the first snapshot. The strict settings and our rule hid it.
- **The terminal** ships with the DOM renderer, not WebGL (`app/src/renderer.ts:18`), so its text is ordinary page text and leaks by default. Our rule leaves the whole terminal out. WebGL is untested.
- PostHog's documented options for attributes are `maskAllElementAttributes` and `maskAttributeFn` (`@posthog/types/dist/posthog-config.d.ts`). Upstream rrweb-snapshot 2.4.2 has no such hook (`dist/rrweb-snapshot.js`, `serializeElementNode`).

### Exact strings or compiler ids

An allowed list of exact strings is **not safe**. With 367 of our button and heading words allowed, a chat named "Cancel" was recorded as "Cancel", a vault value "Remove" as "Remove", and a rename to "Stop" as "Stop". The marker test alone does not catch this, because no marker is one of our words.

With compiler ids all of these stayed hidden. The build gives an id only to literal text in our source with no `{expression}` in it. The recording carries the number, and the words stay in a file on our side.

### What still says something

- Pressing a control with a known label shows which choice was made. Vault, sandbox and permission settings must be left out whole.
- Text length is kept in steps (4, 8, 16, 32, 64), and some element sizes follow the text's width.
- An input event also appears when a field is first drawn, so "typed" in a recording is not always typing.

## 2. Usefulness

Three journeys were recorded both ways at once, with none of the markers in any of the three recordings. rrweb's own player took each masked recording to its end with 0 warnings. The replayed pages are in `out/replay-setup.txt`, `out/replay-chat.txt` and `out/replay-setting.txt`, as outlines.

### What the step list said

**First setup.** Done: waited 4 s, took a wrong door and went back, pressed a button that was off, was refused once, tried again.

```
at once: Opened “Welcome to purlis~”
after a few seconds: Pressed “Get a project from your forge~”
at once: Opened “Get a project from your forge~”
at once: Left “Welcome to purlis~”
after a few seconds: Pressed “Back”
at once: Opened “Welcome to purlis~”
at once: Left “Get a project from your forge~”
at once: Pressed “Create a project~”
at once: Opened “Create a project~”
at once: Left “Welcome to purlis~”
at once: Pressed “Create project”, which was off
at once: Typed in a field with no fixed name
at once: Pressed “Create project”, it was refused
after a few seconds: Pressed “Create project”
at once: Left “Create a project~”
```

**Starting a chat.** Done: waited 5 s over the personas, changed the choice, was refused once, tried again.

```
at once: Pressed “New chat~”
at once: Opened “Start a chat~”
after a few seconds: Pressed a option with no fixed name
at once: Pressed “No persona”
at once: Pressed “Start chat~”, it was refused
after a few seconds: Pressed “Start chat~”
at once: Left “Start a chat~”
```

**Changing a setting.** Done: opened Settings, looked in two wrong places, waited 4 s over the list of themes, picked one.

```
at once: Opened “Workspace”
after a few seconds: Pressed “Repos~”
after a few seconds: Pressed “Extensions~”
after a few seconds: Pressed “Appearance~”
after a few seconds: Pressed a button with no fixed name
after a few seconds: Pressed “purlis~”
```

`~` marks a word that has no id today; the prototype matched it by its text. That matching has the exact-string leak described above, so a real build must use ids only. The last line also shows a choice being given away (the theme picked): the list needs to say "picked an option".

### What each one shows

| Problem | Step list | Masked recording |
|---|---|---|
| Which screen it is | Yes, by name | Weak today: most names are blocks, so a maintainer would have to know the layout |
| What was pressed | Yes, if the control has a fixed name | Yes, always the exact element and place |
| Hesitation | Yes, coarse; not where the person was looking | Yes, exact times, and the pointer's path |
| Wrong turns | Yes, and quick to read | Yes, but somebody has to watch it |
| Dead presses on a control that is off | Yes | Partly: a press with no change after it |
| Presses on something that is not a control | **Missed** (not listened for) | Yes |
| Refusals | Yes, but not why. The prototype guesses from the page; a build would take the core's answer | Partly: a block of text appears |
| Layout, overlap, cut text, wrong size | **Missed** | Should show it, **not proven**: no page was drawn. Text is replaced by blocks of a different width, so cut text may look wrong or be invented |
| Scrolling, resizing, wandering pointer | **Missed** | Yes |
| Problems inside a terminal | Missed | Missed (left out) |

So the step list covers what people did. Recording's own ground is how the window looked. A bug report with a screenshot the person chooses to send may cover that ground too; I did not test it.

### Which words would have to be shown

The names of screens, dialogs, tabs, menu items, buttons and settings rows, by id.

| Page | Controls and headings | Have an id today | Would, if every one of our own words had one |
|---|---|---|---|
| Main window | 51 | 2 | 27 |
| Settings | 30 | 3 | 15 |

Most of the rest hold a person's names or a built sentence ("More for <chat>"), or are icon buttons whose name is in an aria-label. So the shared components (Button, Tab, MenuItem, headings, SettingRow) must take a label id from one catalogue.

**How to prove a label never carries a person's text:** the id comes from the compiler or the catalogue, the type accepts only an id, a build check refuses an `{expression}`, and only the number leaves. No code ever compares screen text with a list.

## 3. What the library sends or fetches by itself

Tested with every network exit stubbed, so nothing left the machine.

| posthog-js 1.467.13 | What it asked for |
|---|---|
| Defaults | Remote config; four scripts (surveys, web vitals, dead clicks, and **one whose name the server chooses**); `/flags/`; `/e/` with a page view. Wrote a cookie and localStorage |
| Flags, autocapture and outside scripts off | Nothing, but recording stays `disabled`: it needs the remote config to start |
| Recorder bundled in | Remote config, `/flags/`, `/e/`, heatmaps, then `/s/` with the recording |

- The page view holds the user agent, time zone, language, screen size, address, title and a device id.
- Source, in the `posthog-js` package: `lib/src/remote-config.js`; `lib/src/entrypoints/external-scripts-loader.js:152`; `lib/src/extensions/replay/session-recording.js` (`_isRecordingEnabled`, `_scriptName`); `lib/src/extensions/replay/external/lazy-loaded-session-recorder.js:117` (`/s/`) and `:2818` (`_captureSnapshot`).
- **Content policy:** `app/src-tauri/tauri.conf.json:27` allows only `'self'`. posthog-js would need PostHog's hosts for connections, and for scripts unless the recorder is bundled. That weakens the policy, so it is a finding against posthog-js. rrweb needs no change. Our own sender would go through the Rust side and also needs none.
- **The format:** a `$snapshot` event posted to `/s/`, holding `$snapshot_data` (rrweb events, some fields gzipped, marked `cv: "2024-10"`), `$session_id` and `$window_id`. I found no description of it in the npm package, so I treat it as internal: it could change without notice. I could not read PostHog's website docs from here (the request was refused), so check them before relying on this.

| | posthog-js | rrweb and our own sender |
|---|---|---|
| Asks on its own | Yes, see above | None found |
| Content policy | Must be weakened | Unchanged |
| Server decides what runs | Yes | No |
| Format risk | PostHog's | Ours: we would copy an internal format |

## 4. Cost

Machine: 11 cores, shared, **load 18 to 23 during these runs**, so it was overloaded. Size figures are not affected much; CPU figures are.

**Size**, 8 chats open, from 30 s samples doubled:

| | First snapshot | Idle, per minute | Busy, per minute |
|---|---|---|---|
| rrweb defaults | 242 KB (26 KB gzipped) | 3.6 KB | 1,478 KB (121 KB gzipped) |
| Our rule | 94 KB (8 KB gzipped) | 0 | 4 to 6 KB (about 1 KB gzipped) |

"Busy" is one terminal writing and a moving pointer. It is small because the terminal is left out. The journeys, with whole screens opening, were 161 to 220 KB each (13 to 17 KB gzipped) for about 20 s.

**CPU, in jsdom only:** idle showed no clear difference (13.8% off and 12.9% on; then 6.5% and 7.9%). Busy did, in both runs: the same loop got through 146 writes with recording off and 89 with it on, then 208 and 122. That is **about 40% less work done**, even though the terminal is left out, because the recorder still looks at each change. jsdom is much slower than a real engine at this, so it is a warning to measure, not a figure for the window. Starting took 0.3 s.

**Memory:** not measured.

**Files**, minified and gzipped:

| | Minified | Gzipped |
|---|---|---|
| `@rrweb/record` | 77 KB | 24 KB |
| PostHog's recorder alone | 263 KB | 82 KB |
| posthog-js with the recorder's loader, no outside scripts (`module.no-external.js`) | 437 KB | 129 KB |

The class and attribute vocabulary adds 33 KB before compression.

**When off:** the recorder is loaded only when recording starts, so by construction no listener or observer exists before that. The cost left is the file on disk and the `data-fixed` attributes. I did not measure this in a real window.

## The exact hiding rule, if recording is ever built

Library: **`@rrweb/record` with our own sender**, not posthog-js.

1. Turn on all of rrweb's own masking.
2. Leave out, keeping only a size: terminals, editors, `[contenteditable]`, images, canvas, video, iframes, and any SVG that is not one of our icons. Leave vault, sandbox and permission settings out whole (this last part is **not in the prototype**).
3. **Rebuild every event; copy nothing.** A tag, role, class, attribute, CSS word or variable passes only if it is in a list made at build time from our own stylesheet. Numbers pass. Everything else is dropped, including event kinds we do not know.
4. All text becomes blocks in five lengths. Typing becomes an empty event, at most one a second for each field.
5. The address becomes `about:blank`. Stylesheets, titles, fonts, selections and custom events are dropped.
6. Which choice is made is dropped, except on tabs.
7. A fixed word is shown only by its id. No list of allowed strings.

The code is `src/hide.ts`.

## Tickets

**Build now: the step list**

1. One catalogue of label ids, taken by the shared components, with the build check.
2. The step list: closed names, order and coarse gaps. Refusals come from the core's answer. No choices, and nothing from vault, sandbox or permission settings. Also count presses on things that are not controls.
3. The marker test in CI against the step list, including names equal to our own words.
4. The first-run question, the notice, the Settings switch and the deletion of what waits, as ruled on #10723.
5. The ADR 0083 change, before any of the above ships.

**Only if recording is taken up again**

6. Finish this prototype in a real engine: the marker test with both terminal renderers, screenshots of the three journeys, CPU and memory. This decides it. Stop here if any marker leaks, or if a maintainer cannot see a layout fault in the replay.
7. The rule in `src/hide.ts` as real code, with the marker test in CI on the app's real engine.
8. The sender in Rust, and a check with PostHog on whether the format may be relied on.
9. The sign in the window that recording is on, and proof that no chat can start, read or send one.

## Run it again

From `app/prototype-recording`: `npm ci`, then `npx vite build -c vite.config.ts`. Then from `app/`:

```
ARM=ours-ids npx vitest run -c prototype-recording/vitest.config.ts hiding
ARM=setup npx vitest run -c prototype-recording/vitest.config.ts journeys
npx vitest run -c prototype-recording/vitest.config.ts replay
ARM=ours-ids npx vitest run -c prototype-recording/vitest.config.ts cost
```

`journeys` also takes `chat` and `setting`, and has to run for all three before `replay`. `node prototype-recording/leaks.mjs` prints the full leak table once `hiding` has run for each arm in `test/arms.ts`. Raw recordings go to `out/` and are not committed.
