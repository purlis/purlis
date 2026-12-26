# PROTOTYPE: every screen for Usage data (#10705, spec #10702)

Throwaway. It stays on this branch and never merges to main. Nothing in it sends anything: every
ID, date and count is made up, and answers are kept in memory only.

## Open it

`app/src/UsageData.prototype.html` is the whole prototype in one file. It opens with a double-click
and works offline. The dashed bar on top is the prototype's own: it switches the surface, the
variant, the state, Light or Dark, and the width. The address keeps what you picked, so a view can
be linked to.

## The surfaces

1. The question about reports, with Usage data as a third choice. **Today** is what ships now.
2. The one-time Notice in the Inbox, for people who already answered about reports.
3. Settings › You › Usage data, in four states: not answered, on, just turned off, `DO_NOT_TRACK`.
4. The iPhone's question after pairing, and its settings.

The privacy notice opens inside the app everywhere, and holds placeholder text marked as a draft.

`screenshots/<surface>-<variant>[-<state>]-<light|dark>.png` pictures each one.

## Build it again

```bash
cd app
npm ci
node node_modules/vite/bin/vite.js build -c src/prototype-usage-data/vite.config.ts
node src/prototype-usage-data/capture.mjs
```

It is drawn from the app's own components, stylesheet, themes and fonts, so it looks as the app
does at the commit this branch started from.

## What is recommended

| Surface         | Variant              | Why                                                                                                                                                                                |
| --------------- | -------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Question        | A Rows               | It is today's dialog with one more row, so it stays one prompt, and each explanation is beside its choice. B is wide and shows JSON to everyone; C feels like three prompts.       |
| Inbox Notice    | B Opens the question | Two short lines in the Inbox, and Choose… opens the same row a new person sees, with nothing chosen. A is a wall of text there; C takes the person away from the Inbox.            |
| Settings        | A Rows               | It reads like every other settings page, and the offer to delete sent data comes at the moment it is turned off. B's bytes beside the list help only somebody checking many sends. |
| iPhone question | B Card in the Inbox  | Pairing still ends in the Inbox, and nothing stands in the way until the person answers. A adds a screen to pairing; C interrupts, and closing it means no.                        |
| iPhone settings | B A page of its own  | Settings stays short: one row says On or Off and opens everything else.                                                                                                            |

## What only a person can decide

1. Where a request to delete is written to. The pages show a placeholder address.
2. How long the ID is kept when the offer to delete is not answered. Settings A forgets it when the
   dialog closes; B, C and the iPhone keep it until the person answers.
3. Whether Delete my data also gives the previous ID. The ID is replaced after 13 months and data is
   kept up to 14, so for a month two IDs can have data.
4. Whether the question shows Usage data at all when `DO_NOT_TRACK` is already set.
5. Whether the dialog's title may change from "Help fix purlis" to "Choose what purlis may send".

## What building it will meet

- No dialog may open another (#2897), so the sample and the privacy notice are read inside the
  question's own dialog. What ships now opens its sample as a second dialog.
- Notice A uses the `consent` Notice, whose answers are drawn at equal weight. An ordinary Notice
  tints its first answer.
