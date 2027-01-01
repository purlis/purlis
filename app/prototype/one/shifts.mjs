// PROTOTYPE (#10909): a copy of protection-speed.mjs with longer limits for a busy Mac.
// What moved, and what was redrawn, after each press of a built page.
//
//   APP=<folder with node_modules/playwright> [ENGINE=webkit] node protection-speed.mjs <page.html> <out.json> [shift|redraw]
//
// `shift` and `redraw` press a copy with one fault planted, written beside <out.json>.
//
// Three choices make the numbers the same on a busy machine:
//   1. the page's clock is held (Playwright's `clock`), so a timer fires because the script moved
//      the time on, never because the machine was slow;
//   2. everything is read at rest: finite animations are finished, endless ones are cancelled;
//   3. only counts and whole boxes are compared, never a duration.
// HELD, the same in every run: boxes moved, nodes added and removed, components drawn.
// SAID ONLY, they differ by one or two between runs: commits, nodes touched, values written again.
import { createRequire } from "node:module";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { pathToFileURL } from "node:url";

const [page0, out, seed] = process.argv.slice(2);
const { chromium, webkit } = createRequire(`${process.env.APP}/package.json`)("playwright");

let file = page0;
if (seed) {
  let html = readFileSync(page0, "utf8");
  if (seed === "shift")
    // The classic: the chosen one of a row gets a little wider, so its neighbours step aside.
    html = html.replace("</head>", `<style>[role=group] button[aria-pressed=true],[role=tab][aria-selected=true]{padding-inline-end:16px!important}</style></head>`);
  if (seed === "redraw") {
    // The classic: something at the top is new on every press, so what hangs from it draws again.
    const from = /\(0, import_client\.createRoot\)\(document\.getElementById\("root"\)\)\.render\((\/\* @__PURE__ \*\/ jsx\$3\(App, \{\}\))\);/;
    if (!from.test(html)) throw new Error("the page's start is not where it was: nothing planted");
    html = html.replace(from, (_, app) => `const seeded = (0, import_client.createRoot)(document.getElementById("root")); seeded.render(${app}); addEventListener("click", (e) => { if (e.target.closest?.("[role=tab]")) seeded.render(${app}); });`);
  }
  file = out.replace(/\.json$/, ".html");
  writeFileSync(file, html);
}

/** Runs in the page before anything of its own. */
function watcher() {
  const w = (window.__watch = { commits: 0, sum: 0, drawn: new Map(), changes: [], shifts: 0 });

  // Every commit, and every component it drew, from the hook React calls for its DevTools. It is
  // there in a production build too, so the product needs no change. A component was drawn when
  // React marked it so (`PerformedWork`, 1); a part React skipped keeps its old child, unvisited.
  const drew = (now, was) => {
    if ([0, 1, 11, 14, 15].includes(now.tag) && (!was || now.flags & 1)) {
      const type = now.type?.type ?? now.type?.render ?? now.type;
      const name = now.type?.displayName ?? type?.displayName ?? type?.name ?? "?";
      w.drawn.set(name, (w.drawn.get(name) ?? 0) + 1);
      w.sum += 1;
    }
    if (was && now.child === was.child) return;
    for (let one = now.child; one; one = one.sibling) drew(one, one.alternate);
  };
  window.__REACT_DEVTOOLS_GLOBAL_HOOK__ = {
    supportsFiber: true, renderers: new Map(), checkDCE() {},
    inject: () => 1, onCommitFiberUnmount() {}, onPostCommitFiberRoot() {},
    onCommitFiberRoot(_, root) { const n = w.sum; drew(root.current, root.current.alternate); if (w.sum > n) w.commits += 1; },
  };

  new MutationObserver((all) => w.changes.push(...all)).observe(document, {
    subtree: true, childList: true, attributes: true, characterData: true, attributeOldValue: true, characterDataOldValue: true,
  });
  // Chromium's own word on shifts, only to compare the tracker with. WebKit has none.
  try { new PerformanceObserver((l) => (w.shifts += l.getEntries().length)).observe({ type: "layout-shift", buffered: false }); } catch {}

  const words = (e) => (e.getAttribute("aria-label") || e.innerText || "").replace(/\s+/g, " ").trim().slice(0, 44);
  const place = (e) => e.closest("[role=region],[role=dialog],[role=menu],[role=tablist],[role=treegrid],[role=toolbar],nav,aside,header,footer,section")?.getAttribute("aria-label");
  /** What a person calls it: its label or words, then the part it is, then the place it is in. */
  const called = (e) => {
    const part = [e.dataset.scope, e.dataset.part].filter(Boolean).join("/") || e.className?.baseVal || e.classList[0] || e.tagName.toLowerCase();
    return `${words(e) ? `“${words(e)}” ` : ""}${e.getAttribute("role") ?? part}${place(e) && place(e) !== words(e) ? ` in ${place(e)}` : ""}`;
  };
  const scroller = (e) => {
    for (let up = e.parentElement; up; up = up.parentElement) if (/auto|scroll/.test(getComputedStyle(up).overflowY + getComputedStyle(up).overflowX)) return up;
    return document.documentElement;
  };

  w.loops = () => document.getAnimations().filter((a) => a.effect?.getComputedTiming().iterations === Infinity).map((a) => a.animationName ?? "?");
  w.rest = () => { for (const a of document.getAnimations()) { try { a.effect?.getComputedTiming().iterations === Infinity ? a.cancel() : a.finish(); } catch {} } };

  /** Every box, by its own element, so that two rows of one name are never mixed up. */
  w.boxes = () => {
    w.rest();
    const all = new Map();
    for (const e of document.body.querySelectorAll("*")) {
      if (e.ownerSVGElement) continue;
      const r = e.getBoundingClientRect();
      if (!r.width || !r.height || !e.checkVisibility({ visibilityProperty: true, opacityProperty: true })) continue;
      // Scrolling is not a shift: a box is held to its place in what scrolls.
      let sx = 0, sy = 0;
      for (let up = e.parentElement; up; up = up.parentElement) { sx += up.scrollLeft; sy += up.scrollTop; }
      all.set(e, { x: r.x + sx, y: r.y + sy, w: r.width, h: r.height, top: r.y });
    }
    return all;
  };

  /** The outermost boxes that moved between two readings, and what of it an opening explains. */
  w.moved = (was, now, pressed, opened, may) => {
    const by = new Map();
    for (const [e, a] of was) {
      const b = now.get(e);
      if (b && (Math.abs(b.x - a.x) > 0.5 || Math.abs(b.y - a.y) > 0.5)) by.set(e, [b.x - a.x, b.y - a.y]);
    }
    const found = [];
    for (const [e, [dx, dy]] of by) {
      let over = e.parentElement;
      while (over && !(was.has(over) && now.has(over))) over = over.parentElement; // a box with no size says nothing
      const up = by.get(over);
      if (up && Math.abs(up[0] - dx) < 0.6 && Math.abs(up[1] - dy) < 0.6) continue; // it went along
      const p = was.get(pressed);
      const below = opened && p && Math.abs(dx) < 0.6 && was.get(e).y >= p.y && scroller(e) === scroller(pressed);
      found.push({ who: called(e), dx: Math.round(dx), dy: Math.round(dy), why: below ? "below what was opened" : may && place(e) === may ? "the press table lets it" : null });
    }
    return found;
  };

  /** What changed in the page since `w.changes` was emptied. */
  w.changed = () => {
    const size = (n) => (n.nodeType === 1 ? 1 + n.querySelectorAll("*").length : 1);
    let added = 0, removed = 0, same = 0;
    const touched = new Set(), what = {};
    for (const c of w.changes) {
      if (c.type === "childList") { for (const n of c.addedNodes) added += size(n); for (const n of c.removedNodes) removed += size(n); }
      else {
        const v = c.type === "attributes" ? c.target.getAttribute(c.attributeName) : c.target.data;
        const k = `${c.target.nodeType === 1 ? called(c.target).slice(0, 60) : "words"} ${c.attributeName ?? ""}${v === c.oldValue ? " =" : ""}`;
        what[k] = (what[k] ?? 0) + 1;
        if (v === c.oldValue) same += 1; else touched.add(c.target);
      }
    }
    return { added, removed, touched: touched.size, same, what };
  };
}

// The presses. `may`: the places this press is there to change, said once, in the press table.
const b = (name, may) => ({ name, may, at: (p) => p.getByRole("button", { name, exact: true }).first() });
const key = (keys, name, may) => ({ name, keys, may });
// A view of Asks says its number in its name: "In view , 1 ask".
const chosen = (says) => { const name = new RegExp(`^${says}( ?, |$)`); return { name: says, at: (p) => p.getByRole("button", { name }).or(p.getByRole("radio", { name })).or(p.getByRole("tab", { name })).first() }; };
const tab = (start) => ({ name: `tab ${start}`, at: (p) => p.getByRole("tab", { name: new RegExp(`^${start}`) }).first() });
const PRESSES = [
  chosen("Project"), chosen("In view"), chosen("Workspace"),
  tab("Move the search index"), tab("Make the basket"),
  b("Explorer"), b("Search"), b("Chats"),
  b("More for Chats"), key("Escape", "Escape, menu"),
  b("More for Asks"), key("Escape", "Escape, menu 2"),
  b("Find a chat", "Chats"), key("Escape", "Escape, find", "Chats"),
  b("Log"), b("Notices"), b("Asks"),
  b("Every workspace"), key("Escape", "Escape, workspaces"),
  b("Fold this ask away"),
  key("Meta+k", "Command K"), key("Escape", "Escape, Command K"),
  b("Settings"), key("Escape", "Escape, Settings"),
  { name: "fold a chat's children", at: (p) => p.getByRole("row", { name: /^Write the failing test/ }).first().getByRole("button", { name: "Collapse" }) },
  { name: "unfold them", at: (p) => p.getByRole("row", { name: /^Write the failing test/ }).first().getByRole("button", { name: "Expand" }) },
  { name: "more tabs", at: (p) => p.getByRole("button", { name: /^\d+ more tabs/ }).first() }, { name: "First-run screens, from the menu", at: (p) => p.getByRole("menuitem", { name: /First-run screens/ }).first() },
];

const cache = `${homedir()}/Library/Caches/ms-playwright`;
const newest = (start) => readdirSync(cache).filter((one) => one.startsWith(start)).sort().at(-1);
const started = Date.now();
const browser = process.env.ENGINE === "webkit"
  ? await webkit.launch({ executablePath: `${cache}/${newest("webkit-")}/pw_run.sh` })
  : await chromium.launch({ executablePath: `${cache}/${newest("chromium_headless_shell-")}/chrome-headless-shell-mac-arm64/chrome-headless-shell`, args: ["--single-process", "--no-sandbox", "--disable-gpu", "--allow-file-access-from-files"] });
// Never leaves a browser behind: past two minutes it is closed, and the run has failed.
setTimeout(async () => { console.log("gave up after seven minutes"); await Promise.race([browser.close(), new Promise((go) => setTimeout(go, 5000))]); process.exit(1); }, 420_000);
const result = { page: page0, seed: seed ?? null, presses: [], errors: [] };
try {
  const page = await (await browser.newContext({ viewport: { width: 1440, height: 900 }, reducedMotion: "no-preference" })).newPage();
  page.setDefaultTimeout(30000);
  page.on("pageerror", (e) => result.errors.push(e.message));
  await page.clock.install({ time: new Date("2026-12-30T12:00:00Z") });
  await page.addInitScript(watcher);
  await page.goto(pathToFileURL(file).href);
  await page.waitForFunction(() => document.querySelectorAll("button").length > 50, null, { polling: 100 });
  await page.clock.pauseAt(new Date("2026-12-30T12:01:00Z"));
  /** Moves the page's time on by 1.2 s in steps, with a real turn between for observers. */
  const settle = async () => { for (let i = 0; i < 6; i += 1) { await page.clock.runFor(200); await page.waitForTimeout(40); } };
  await settle();
  result.nodes = await page.evaluate(() => document.querySelectorAll("*").length);
  result.loops = await page.evaluate(() => window.__watch.loops());

  for (const press of PRESSES) {
    const spot = press.at?.(page);
    const row = { press: press.name };
    result.presses.push(row);
    try {
      const target = spot ? await spot.elementHandle() : await page.evaluateHandle(() => document.activeElement);
      // The pointer goes there first: what moves then moved for a hover, which opens nothing.
      await page.evaluate(() => { const w = window.__watch; w.before = w.boxes(); });
      if (spot) { await spot.hover(); await settle(); }
      row.hover = await page.evaluate((e) => { const w = window.__watch; const now = w.boxes(); const m = w.moved(w.before, now, e, false); w.before = now; w.commits = 0; w.drawn.clear(); w.changes.length = 0; w.shifts = 0; w.open = e.getAttribute("aria-expanded"); return m; }, target);
      if (spot) await spot.click({ noWaitAfter: true }); else await page.keyboard.press(press.keys);
      await settle();
      Object.assign(row, await page.evaluate(([e, may]) => {
        const w = window.__watch;
        const now = w.boxes();
        const opened = e.isConnected && (w.open !== e.getAttribute("aria-expanded") || /^(Collapse|Expand)$/.test(e.getAttribute("aria-label") ?? ""));
        const drawn = [...w.drawn].sort((a, z) => z[1] - a[1] || (a[0] < z[0] ? -1 : 1));
        return { moved: w.moved(w.before, now, e, opened, may), nodes: w.changed(), commits: w.commits, drawn: drawn.reduce((n, d) => n + d[1], 0), parts: Object.fromEntries(drawn), chromium: w.shifts };
      }, [target, press.may]));
    } catch (e) { row.failed = String(e.message).split("\n")[0]; }
  }
} finally { await browser.close(); }
result.seconds = Math.round((Date.now() - started) / 1000);
writeFileSync(out, JSON.stringify(result, null, 1));

for (const p of result.presses) {
  if (p.failed) { console.log(`${p.press}: NOT PRESSED, ${p.failed}`); continue; }
  const bad = p.moved.filter((m) => !m.why);
  console.log(`${p.press}: commits ${p.commits}, drawn ${p.drawn}, nodes +${p.nodes.added} -${p.nodes.removed} ~${p.nodes.touched} =${p.nodes.same}, moved ${bad.length} (${p.moved.length - bad.length} explained), hover ${p.hover.length}, chromium ${p.chromium}`);
  for (const m of [...p.hover.map((m) => ({ ...m, on: "hover" })), ...bad].slice(0, 4)) console.log(`    ${m.on ?? "press"}: ${m.who} moved ${m.dx}, ${m.dy}`);
}
console.log(`page ${result.nodes} nodes; loops ${result.loops.join(" ") || "none"}; errors ${result.errors.length}; ${result.seconds} s`);
process.exit(0);
