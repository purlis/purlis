# A busy window, for judging

**Prototype (#10888). Throwaway: this branch is never merged.** It answers one question for the
map #10887: what does the window look like on a busy day? It is the real window, `src/main.tsx`
with nothing under `app/src` changed, on an invented core. Every project, chat, person, host and
file in it is made up.

[`AUDIT.md`](AUDIT.md) is the list surfaces are judged by.

## Start it

In `app/`, with `node_modules` there (`npm ci`):

```
npm run window
```

It opens `http://localhost:4788/window.html`. Add what you want to see:

| In the address | What it takes |
| --- | --- |
| `scene` | a name below; `busy` when left out |
| `theme` | `dark` or `light` |
| `settings` | a page of Settings, as `project.sandbox` |

Example: `/window.html?scene=busy&theme=light&settings=you.theme`.

## Scenes

| Scene | What it shows |
| --- | --- |
| `busy` | 7 projects, 466 chats in all. The one in front has 8 workspaces, 238 chats with sub-chats three levels deep, 30 asks, split panes, Repos and Memory |
| `unfolded` | `busy` with every sub-chat shown |
| `live` | `busy`, and chats change state every second or so |
| `calm` | the same window on a quiet day |
| `one` | one project, a few chats |
| `empty` | a project with no chats yet |
| `welcome` | no project open |
| `left-chats`, `left-explorer`, `left-search`, `left-skills` | `busy` with that view on the left |
| `right-asks`, `right-updates`, `right-personas`, `right-vaults` | `busy` with that view on the right |
| `panel-repos`, `panel-changes`, `panel-notices`, `panel-memory`, `panel-todos`, `panel-sessions` | `busy` with that panel below |

Settings pages are the addresses in `src/settings/catalogue.ts`. Useful ones: `you.text`,
`you.theme`, `you.chats`, `you.notifications`, `you.accounts`, `you.profiles`,
`you.machine.pools`, `project.general`, `project.saving`, `project.sandbox`,
`project.dispatch`, `project.extensions`, `workspace.live`, `workspace.repos`.

## Pictures and numbers, with no server and no screen

```
npm run window:shoot -- --scene busy,calm --theme dark,light --browser chromium,webkit
npm run window:shoot -- --settings you.theme,project.sandbox --size 1440x900 --out /tmp/pictures
npm run window:count -- --scene busy --surface chats
```

- Pictures land in `prototype/shots` (ignored by git), or in `--out`.
- `--surface chats` takes one surface alone (the names are in `shoot.mjs`). `--press "<selector>"`
  presses something in it first. `--squint` blurs. `--errors` prints the page's
  errors.
- It builds once into `prototype/dist` and uses that again. **After changing anything, or after a
  pull, add `--rebuild`** to `window:shoot`.
- The browsers are Playwright's: `npx playwright install chromium webkit` if they are missing.
- One browser is opened for a whole list, so ask for many pictures in one command.

## What has been tried

Every scene, in dark or light, and every Settings page in dark: Chromium on a Mac, with
`window:shoot`. **Not tried: the server (`npm run window`), WebKit and Linux.** The sandbox this was built
in allows no local port, and Playwright's WebKit does not start there.

## What it cannot show

- **A core that acts.** A press is answered, and an ask you answer goes away. A new chat, a
  rename, a save or a changed setting is not kept, and reloading starts again.
- **A real terminal.** Its text is a written page; typing does nothing.
- **The system's own parts**: window buttons, the menu bar, system notifications, file pickers,
  the browser view, a tab moved to its own window.
- **Real speed.** Every answer comes at once, so loading states pass too fast to judge, and
  slowness is not measured here.
- **Every Settings page with full data.** Pages with little invented data show their empty state.
- **WebKit as the app uses it.** Playwright's WebKit is close to the Mac's, not the same.

## Files

`scenes.ts` the scenes, `world.ts` the invented data, `core.ts` and `more.ts` the hand-written
answers, `answers.plugin.ts` the quietest valid answer to every other command, read from
`src/bindings.ts`. `answer-types.ts` holds the hand-written ones to their command's type: run
`npx tsc -p prototype` after changing one.
