// PROTOTYPE (#10905), throwaway: never merged. Measures and proves the last round: rows, squares, the
// selection, the workspace's colour, and that nothing opens under a pointer that only passes.
//   node prototype/whole/prove.mjs [part of a step's name …]     V=d for round two
import { PNG } from "pngjs";
import { launch, serve, show } from "../shoot.mjs";

const wanted = process.argv.slice(2);
const V = process.env.V ?? "m";
const browser = await launch("chromium");
let wrong = 0;
const check = (says, ok, more = "") => { if (!ok) wrong += 1; console.log(`${ok ? "  ok  " : "  NO  "} ${says}${more ? ` (${more})` : ""}`); };
const page = await serve(browser);
const at = (query = {}) => show(page, { v: V, ...query });
const settle = (ms = 150) => page.waitForTimeout(ms);
const read = (fn, ...more) => page.evaluate(fn, ...more);
const size = (width, height) => page.setViewportSize({ width, height });
const LOOKS = ["dark", "light", "dark-high-contrast", "light-high-contrast", "custom"];
const PICKS = ["was", "a", "b", "c"];
const WAS = { pitch: "30", icons: "20" };

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const light = (c) => { const [r, g, b] = c.map((v) => { const x = v / 255; return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
const ratio = (a, b) => { const [x, y] = [light(a), light(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
/** How far two colours are apart to the eye: OKLab, times 100. */
const lab = (c) => {
  const [r, g, b] = c.map((v) => { const x = v / 255; return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; });
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s];
};
const apart = (a, b) => 100 * Math.hypot(...lab(a).map((v, i) => v - lab(b)[i]));
const shot = async (clip) => PNG.sync.read(await page.screenshot({ clip }));
const pixel = (png, x, y) => [0, 1, 2].map((i) => png.data[(Math.round(y) * png.width + Math.round(x)) * 4 + i]);

const steps = {
  async "rows: pitch, square, plate, and how many are in sight"() {
    for (const pick of PICKS) for (const [pitch, icons, tight] of pick === "was" ? [["30", "20", "no"]] : pick === "c" ? [["36", "16", "no"], ["34", "18", "no"], ["36", "16", "yes"]] : [["36", "16", "no"]]) {
      await size(1440, 900);
      await at({ pick, pitch, icons, tight });
      const got = await read(() => {
        const rows = [...document.querySelectorAll('[data-view="chats"] [data-row]')];
        const y = (one) => one.getBoundingClientRect().y;
        const plate = getComputedStyle(rows[0].querySelector('[role="gridcell"]'), "::before");
        const who = rows.map((one) => one.querySelector(".calm-mark")).filter(Boolean).map((one) => ({ who: one.querySelector(".calm-who").getBoundingClientRect(), shape: one.querySelector(".calm-shape")?.getBoundingClientRect() }));
        const gaps = who.slice(1).map((one, i) => one.who.top - Math.max(who[i].who.bottom, who[i].shape?.height ? who[i].shape.bottom : 0));
        return { pitch: y(rows[1]) - y(rows[0]), square: who[0].who.width, letters: getComputedStyle(rows[0].querySelector(".calm-who")).fontSize, plate: plate.height, gap: Math.min(...gaps) };
      });
      const seen = [];
      for (const low of [true, false]) for (const height of [900, 1117]) {
        await size(1440, height);
        await at({ pick, pitch, icons, tight });
        await read((open) => window.whole.set({ byHand: { left: open, right: open } }), low);
        await settle(120);
        const n = await read(() => {
          const box = document.querySelector('[data-view="chats"] .w-scroll').getBoundingClientRect();
          const rows = [...document.querySelectorAll('[data-view="chats"] [data-row]')];
          return Math.floor((box.bottom - rows[0].getBoundingClientRect().top) / (rows[1].getBoundingClientRect().top - rows[0].getBoundingClientRect().top));
        });
        seen.push(`${height}${low ? " lower part open" : " folded"}: ${n}`);
      }
      console.log(`    ${pick} ${pitch}/${icons}${tight === "yes" ? " compact" : ""}: pitch ${got.pitch}, square ${got.square}, letters ${got.letters}, shape ${got.plate}, square to the next ${got.gap.toFixed(1)}; chats in sight ${seen.join(", ")}`);
      check("no square or mark touches the next", got.gap > 4, `${got.gap.toFixed(1)} px`);
    }
  },
  async "selection: its contrast, and nothing moves"() {
    await size(1440, 900);
    for (const theme of LOOKS) for (const pick of PICKS) {
      await at({ theme, pick, ...(pick === "was" ? { pitch: "30", icons: "20" } : {}) });
      const r = await read(() => { const b = document.querySelector('[data-view="chats"] [data-row][aria-current]').getBoundingClientRect(); return { x: b.x, y: b.y, width: b.width, height: b.height }; });
      const png = await shot({ x: r.x - 6, y: r.y - 6, width: r.width + 6, height: r.height + 12 });
      const ground = pixel(png, 1, 1);
      const mid = 6 + r.height / 2;
      const fill = pixel(png, r.width - 30, 6 + r.height / 2 - 11);
      let edge = ground;
      for (let y = 4; y < mid; y += 1) { const now = pixel(png, r.width - 40, y); if (ratio(now, ground) > ratio(edge, ground)) edge = now; if (y > 6 + r.height / 2 - 11) break; }
      let accent = ground;
      for (let x = 0; x < 34; x += 1) { const now = pixel(png, x, mid); if (ratio(now, ground) > ratio(accent, ground)) accent = now; }
      console.log(`    ${theme} ${pick}: ground of it ${ratio(fill, ground).toFixed(2)}, its line ${ratio(edge, ground).toFixed(2)}, strongest at its left ${ratio(accent, ground).toFixed(2)}`);
    }
    for (const pick of PICKS) {
      await at({ pick });
      const places = () => read(() => [...document.querySelectorAll('[data-view="chats"] [data-row]')].flatMap((row) => { const range = document.createRange(); range.selectNodeContents(row.querySelector('[data-part="label"]')); const a = row.getBoundingClientRect(), b = range.getBoundingClientRect(), c = row.querySelector(".calm-who")?.getBoundingClientRect(); return [a.x, a.y, a.height, b.x, b.y, b.width, c?.x, c?.y].map((v) => Math.round((v ?? 0) * 10) / 10); }).join());
      await page.mouse.move(700, 5);
      const row = page.locator('[data-view="chats"] [data-row]').nth(1);
      const before = await places();
      await row.click();
      await page.mouse.move(700, 5);
      await settle();
      check(`${pick}: no row, square or letter moves when the selection does`, (await places()) === before);
    }
  },
  async "lines meet their squares"() {
    for (const icons of ["20", "18", "16"]) for (const tight of ["no", "yes"]) {
      await at({ icons, tight });
      const off = await read(() => [...document.querySelectorAll('[data-view="chats"] [data-row][data-turn]')].filter((row) => {
        const who = row.querySelector(".calm-who").getBoundingClientRect(), box = row.getBoundingClientRect(), turn = getComputedStyle(row, "::after");
        const end = box.x + parseFloat(turn.insetInlineStart) + parseFloat(turn.inlineSize), low = box.y + parseFloat(turn.blockSize);
        return Math.abs(end - who.x) > 1 || Math.abs(low - (who.y + who.height / 2)) > 1.5;
      }).length);
      check(`${icons} px squares${tight === "yes" ? ", compact" : ""}`, off === 0, `${off} off`);
    }
  },
  async "letters: size, contrast, and what a mark takes of them"() {
    for (const icons of ["20", "18", "16"]) for (const theme of ["dark", "light"]) {
      await at({ icons, theme });
      // Every pair that is hard, in every state, in the list's own row.
      const boxes = await read(() => {
        const row = document.querySelector('[data-view="chats"] [data-row]');
        const shapes = {};
        for (const one of document.querySelectorAll(".calm-mark .calm-shape")) shapes[one.dataset.state] ??= one.outerHTML;
        const lead = row.querySelector('[data-part="lead"]');
        const label = row.querySelector('[data-part="label"]');
        label.remove();
        lead.style.gap = "6px";
        const who = lead.querySelector(".calm-who").getAttribute("style");
        lead.innerHTML = ["WR", "AN", "BU", "WW", "QG", "OO"].flatMap((name) => ["needs"].map((state) => `<span class="calm-mark" data-state="${state}"><span class="calm-who" data-initials="${name}" style="${who}"></span>${shapes[state]}</span>`)).join("");
        document.body.insertAdjacentHTML("beforeend", "<style id=ink>[data-row]>[role=gridcell]>:not([data-part=lead]),[data-row]::before,[data-row]::after{display:none!important}.calm-who{border-color:transparent!important;background:none!important;color:#fff!important}.calm-shape{visibility:hidden}.w-window *{--front:#000!important;box-shadow:none!important}.w-window{background:#000!important}</style>");
        return [...lead.children].map((one) => { const r = one.getBoundingClientRect(); return { x: r.x - 1, y: r.y - 1, width: r.width + 3, height: r.height + 3, says: one.querySelector(".calm-who").dataset.initials }; });
      });
      const bitten = [];
      for (const { says: _, ...clip } of boxes) bitten.push(await shot(clip));
      await page.addStyleTag({ content: ".calm-who{mask-image:none!important}" });
      const lost = [];
      for (const [i, { says, ...clip }] of boxes.entries()) {
        const whole = await shot(clip);
        let ink = 0, gone = 0;
        for (let p = 0; p < whole.data.length; p += 4) if (whole.data[p] > 60) { ink += 1; if (whole.data[p] - bitten[i].data[p] > 40) gone += 1; }
        if (gone) lost.push(`${says} ${gone} of ${ink}`);
      }
      await at({ icons, theme });
      const inks = await read(() => [...new Set([...document.querySelectorAll('[data-view="chats"] .calm-who')].map((one) => { const c = getComputedStyle(one); return JSON.stringify([c.color, c.backgroundColor]); }))].map((one) => JSON.parse(one)));
      const paint = await read((all) => { const c = document.createElement("canvas").getContext("2d", { willReadFrequently: true }); const desk = getComputedStyle(document.querySelector(".w-window")).backgroundColor; return all.map(([ink, ground]) => { c.fillStyle = desk; c.fillRect(0, 0, 1, 1); c.fillStyle = ground; c.fillRect(0, 0, 1, 1); const g = [...c.getImageData(0, 0, 1, 1).data].slice(0, 3); c.fillStyle = ink; c.fillRect(0, 0, 1, 1); return [[...c.getImageData(0, 0, 1, 1).data].slice(0, 3), g]; }); }, inks);
      console.log(`    ${icons} px, ${theme}: letters at least ${Math.min(...paint.map(([a, b]) => ratio(a, b))).toFixed(1)} to 1; lost to a hand: ${lost.join(", ") || "nothing"}`);
    }
  },
  async "the workspace's colour, in every colour and look"() {
    for (const theme of LOOKS) {
      await at({ theme });
      const { tints, vars } = await read(() => { const c = getComputedStyle(document.documentElement); const w = getComputedStyle(document.querySelector(".w-window")); const v = (n) => w.getPropertyValue(n).trim() || c.getPropertyValue(n).trim(); return { tints: window.whole.tints(), vars: Object.fromEntries(["--surface-deep", "--surface-raised", "--front", "--surface-overlay", "--window-background", "--needs-you-base", "--state-failed", "--state-unreadable", "--state-running", "--accent-base", "--focus-ring", "--ground-back"].map((n) => [n, v(n)])), ground: null }; });
      const base = await read(() => ({ "--accent-base": document.documentElement.style.getPropertyValue("--accent-base"), "--focus-ring": document.documentElement.style.getPropertyValue("--focus-ring"), "--accent-fill": document.documentElement.style.getPropertyValue("--accent-fill"), "--accent-fill-text": document.documentElement.style.getPropertyValue("--accent-fill-text") }));
      const hex = (v) => (/^#[0-9a-f]{6}$/i.test(v) ? rgb(v) : null);
      const real = async (name) => hex(vars[name]) ?? rgb(await read((n) => { const c = document.createElement("canvas").getContext("2d"); c.fillStyle = getComputedStyle(document.querySelector(".w-window")).getPropertyValue(n); return c.fillStyle; }, name));
      const grounds = [];
      for (const name of ["--ground-back", "--front", "--surface-overlay"]) grounds.push(await real(name));
      const red = await real("--needs-you-base"), fail = await real("--state-failed"), stuck = await real("--state-unreadable");
      const says = [];
      let low = 99;
      for (const [colour, given] of Object.entries(tints)) {
        const all = { ...base, ...given };
        const ring = rgb(all["--focus-ring"]), accent = rgb(all["--accent-base"]);
        const least = Math.min(...grounds.flatMap((g) => [ratio(ring, g), ratio(accent, g)]));
        const near = Math.min(apart(accent, red), apart(accent, fail), apart(accent, stuck));
        const fill = ratio(rgb(all["--accent-fill"]), rgb(all["--accent-fill-text"]));
        low = Math.min(low, least);
        says.push(`${colour} ${least.toFixed(1)}/${near.toFixed(0)}/${fill.toFixed(1)}`);
      }
      console.log(`    ${theme} (least contrast of ring and accent / distance to the nearest of hand, ✕, ? / words on the main button): ${says.join("; ")}`);
      check(`${theme}: ring and accent 3 to 1 on every ground`, low >= 3, low.toFixed(2));
    }
  },
  async "nothing opens under a pointer that passes or rests"() {
    await size(1440, 900);
    await at();
    const covered = () => read(() => {
      // Anything over the window's own content that was not there at rest.
      const over = [...document.querySelectorAll('.w-card, [data-scope="tooltip"][data-part="root"], [role="tooltip"]')].filter((one) => one.getBoundingClientRect().width > 0);
      return over.map((one) => one.textContent.slice(0, 40));
    });
    const seen = new Set();
    const look = async () => { for (const one of await covered()) seen.add(one); };
    const list = await page.locator('[data-view="chats"] .w-scroll').boundingBox();
    for (const x of [90, 180, 255]) for (const [step, wait] of [[3, 16], [24, 8]]) for (let y = list.y + 4; y < list.y + list.height - 4; y += step) { await page.mouse.move(x, y); if (step === 3) await page.waitForTimeout(wait); await look(); }
    check("down the chats, slowly and fast, at three places", seen.size === 0, [...seen].join(" | "));
    for (const n of [0, 2, 4, 6]) { await page.locator('[data-view="chats"] [data-row]').nth(n).hover(); await settle(1300); await look(); }
    check("at rest on four rows, 1.3 s each", seen.size === 0, [...seen].join(" | "));
    const tabs = await page.locator(".w-strip").boundingBox();
    for (let x = tabs.x + 4; x < tabs.x + tabs.width * 0.7; x += 6) { await page.mouse.move(x, tabs.y + 14); await page.waitForTimeout(12); await look(); }
    await page.locator('.w-tab [role="tab"]').first().hover({ position: { x: 60, y: 12 } });
    await settle(1300); await look();
    check("across the tabs, and at rest on one", seen.size === 0, [...seen].join(" | "));
    for (const y of [120, 200, 300]) { for (let x = 120; x < 640; x += 14) { await page.mouse.move(x, y); await look(); } await settle(700); await look(); }
    check("from the list into the terminal", seen.size === 0, [...seen].join(" | "));
    for (const [view, says] of [["updates", V === "m" ? "Log" : "Updates"], ["search", "Search"], ["explorer", "Explorer"]]) {
      await page.locator(`button[aria-label="${says}"]`).click();
      await page.mouse.move(700, 5); await settle(200);
      const row = page.locator(`.w-view[data-view="${view}"] [role="row"]`).nth(1);
      await row.hover(); await settle(1200); await look();
    }
    check("at rest in Log, search and files", seen.size === 0, [...seen].join(" | "));
  },
  async "a cut name is whole on its own row"() {
    await at();
    for (const n of [0, 1, 7]) {
      const row = page.locator('[data-view="chats"] [data-row]').nth(n);
      await row.hover();
      if (n === 0) { await settle(450); check("nothing before 0.7 s", (await page.locator(".w-over").count()) === 0); }
      await settle(1000);
      const got = await read(() => { const one = document.querySelector(".w-over"); if (!one) return null; const r = one.getBoundingClientRect(); return { top: r.top, bottom: r.bottom, says: one.textContent, through: getComputedStyle(one).pointerEvents === "none" }; });
      const cut = await row.evaluate((one) => { const l = one.querySelector('[data-part="label"]'); return l.scrollWidth > l.clientWidth + 1; });
      const box = await row.boundingBox();
      check(`row ${n + 1}: ${cut ? "whole, over no other row, and takes no press" : "not cut, so nothing"}`, cut ? got !== null && got.top >= box.y && got.bottom <= box.y + box.height && got.through : got === null, got?.says ?? "");
      await page.evaluate(() => { globalThis.__left = null; addEventListener("pointermove", () => { globalThis.__left = document.querySelectorAll(".w-over").length; }, { once: true }); });
      await page.mouse.move(700, 5);
      check("gone in the same frame", (await read(() => document.querySelectorAll(".w-over").length)) === 0);
    }
  },
  async "six things about a chat, by pointer and by keyboard"() {
    const SIX = ["Persona", "Harness", "Context", "From", "Sandbox"];
    const has = async () => { const says = await page.locator(".w-card").innerText().catch(() => ""); const doing = (await page.locator(".w-card-top span:not([class])").count()) > 0; return SIX.filter((one) => !says.includes(one)).concat(doing ? [] : ["what it does"]); };
    await at();
    await page.locator('.w-pane[data-front] .w-who').click(); await settle(200);
    check("the open chat: 1 press on its square", (await has()).length === 0, (await has()).join());
    await page.keyboard.press("Escape"); await settle(100);
    check("Escape closes it", (await page.locator(".w-card").count()) === 0);
    const row = page.locator('[data-view="chats"] [data-row]').nth(3);
    await row.hover(); await row.locator(".calm-more button").click(); await settle(200);
    await page.getByRole("menuitem", { name: "Details" }).click(); await settle(400);
    check("another chat, by pointer: 2 presses (⋯, Details)", (await has()).length === 0, (await has()).join());
    const [card, side] = [await page.locator(".w-card").boundingBox(), await page.locator('.w-side[data-side="left"]').boundingBox()];
    check("beside its row, on no other row", card !== null && card.x >= side.x + side.width - 1, JSON.stringify(card));
    await page.mouse.click(700, 5); await settle(150);
    check("a press anywhere else closes it", (await page.locator(".w-card").count()) === 0);
    await at();
    await page.locator('[data-view="chats"] [data-row]').first().focus();
    await page.keyboard.press("ArrowDown"); await page.keyboard.press("Space"); await settle(200);
    check("by keyboard: Space on the row", (await has()).length === 0, (await has()).join());
    const first = await page.locator(".w-card b").innerText();
    await page.keyboard.press("ArrowDown"); await settle(200);
    check("an arrow moves it on, one at a time", (await page.locator(".w-card").count()) === 1 && (await page.locator(".w-card b").innerText()) !== first);
    await page.keyboard.press("Space"); await settle(150);
    check("Space again closes it, with the keyboard still on the row", (await page.locator(".w-card").count()) === 0 && (await read(() => document.activeElement.getAttribute("role"))) === "row");
  },
  async "a selection knows where the keyboard is"() {
    await at();
    await page.locator('[data-view="asks"] button').first().focus(); await settle();
    check("in Asks, Chats is away", (await page.locator('[data-view="chats"][data-away]').count()) === 1);
    await page.locator(".w-pane[data-front] .w-term").focus(); await settle();
    check("in its own pane it is not", (await page.locator('[data-view="chats"][data-away]').count()) === 0);
  },
  async "the lower part folds by itself"() {
    const state = () => read(() => { const box = document.querySelector('[data-view="chats"] .w-scroll').getBoundingClientRect(); const rows = [...document.querySelectorAll('[data-view="chats"] [data-row]')]; return { open: document.querySelectorAll(".w-shelf[data-open]").length, line: document.querySelectorAll(".w-low-line").length, n: Math.floor((box.bottom - rows[0].getBoundingClientRect().top) / (rows[1].getBoundingClientRect().top - rows[0].getBoundingClientRect().top)) }; });
    for (const [width, height] of [[1440, 1117], [1440, 900], [1024, 900], [1280, 800], [1024, 768], [1024, 700]]) {
      await size(width, height); await at();
      const got = await state();
      console.log(`    ${width} by ${height}: ${got.open ? "open" : "folded"}, room for ${got.n} chats`);
    }
    await size(1440, 900); await at();
    await size(1440, 760); await settle(250);
    check("less room folds both", (await state()).line === 2);
    await size(1440, 900); await settle(250);
    check("room again opens them again", (await state()).open === 2);
    await page.locator('[aria-label="Navigation"]').first().focus().catch(() => undefined);
    await page.keyboard.press("Meta+j"); await settle();
    await size(1440, 760); await settle(200); await size(1440, 900); await settle(250);
    check("folded by hand it stays folded", (await state()).open === 1);
    await size(1440, 760); await settle(250);
    await page.locator('.w-side[data-side="right"] .w-low-line').click(); await settle();
    check("opened by hand with little room, one press", (await state()).open === 1);
    await size(1440, 740); await settle(250);
    check("and it stays open", (await state()).open === 1);
    await size(1440, 900);
  },
  async "icons at both ends"() {
    const lit = (part) => read((p) => [...document.querySelectorAll(`.w-bar .w-end[data-part="${p}"]`)].map((end) => [...end.querySelectorAll('[data-lit]')].map((one) => `${one.dataset.viewIcon}:${one.dataset.lit}`).join()), part);
    const views = () => read(() => [...document.querySelectorAll('[aria-label="Navigation"] .w-view')].map((one) => one.dataset.view).join());
    const icon = (id) => page.locator(`[data-view-icon="${id}"] > [data-scope="button"]`);
    await at();
    check("one lit in each group", (await lit("up")).join(" ") === "chats:open asks:open" && (await lit("low")).join(" ") === "repos:open memory:open", `${await lit("up")} / ${await lit("low")}`);
    await icon("skills").click(); await settle();
    check("a lower icon changes only the lower part", (await views()) === "chats,skills", await views());
    await icon("search").click(); await settle();
    check("an upper icon changes only the upper part", (await views()) === "search,skills", await views());
    await icon("skills").click(); await settle();
    check("the lit lower icon folds it, and says so", (await views()) === "search" && (await lit("low"))[0] === "skills:away" && (await icon("skills").getAttribute("aria-pressed")) === "false", (await lit("low"))[0]);
    await icon("skills").click(); await settle();
    check("and opens it again", (await views()) === "search,skills");
    await icon("search").click(); await settle();
    check("the lit upper icon hides the column", (await page.locator('[aria-label="Navigation"]').count()) === 0 && (await lit("up"))[0] === "search:away");
    await icon("search").click(); await settle();
    check("and brings it back as it was", (await views()) === "search,skills", await views());
    await page.keyboard.press("Meta+Shift+c"); await settle();
    check("a view's key shows it", (await views()) === "chats,skills", await views());
    const drag = async (id, part, side) => { const from = await icon(id).boundingBox(); const to = await page.locator(`.w-bar[aria-label="${side}"] .w-end[data-part="${part}"]`).boundingBox(); await page.mouse.move(from.x + 14, from.y + 14); await page.mouse.down(); for (let n = 1; n <= 12; n += 1) await page.mouse.move(from.x + 14, from.y + 14 + ((to.y + to.height / 2 - from.y - 14) * n) / 12); await page.mouse.up(); await settle(250); };
    await drag("search", "low", "Projects and views");
    check("dragged to the foot it opens below", (await views()) === "chats,search" && (await page.locator('.w-end[data-part="low"] [data-view-icon="search"]').count()) === 1, await views());
    await at();
    check("and that is remembered", (await page.locator('.w-end[data-part="low"] [data-view-icon="search"]').count()) === 1);
    await icon("search").focus(); await page.keyboard.press("Shift+F10"); await settle(300);
    await page.getByRole("menuitem", { name: "Move to the upper part" }).click(); await settle(400);
    check("its menu moves it back", (await page.locator('.w-end[data-part="up"] [data-view-icon="search"]').count()) === 1);
    for (const id of ["repos", "skills"]) { await icon(id).click({ button: "right" }); await settle(300); await page.getByRole("menuitem", { name: "Move to the upper part" }).click(); await settle(400); }
    check("the last one gone leaves one view of full height", (await page.locator('.w-side[data-side="left"] .w-shelf').count()) === 0 && (await page.locator('.w-side[data-side="left"] .w-view').count()) === 1);
    await read(() => localStorage.clear());
  },
  async "the rail at every height"() {
    for (const height of [700, 900, 1117]) for (const projects of [3, 8, 15]) {
      await size(1440, height); await at({ projects });
      const got = await read(() => {
        const body = document.querySelector(".w-body").getBoundingClientRect();
        const icons = [...document.querySelectorAll(".w-bar .w-view-icon > :is([data-scope=button], span:not(.w-end-menu))")].map((one) => one.getBoundingClientRect());
        const out = icons.filter((r) => r.top < body.top || r.bottom > body.bottom + 1).length;
        const bar = [...document.querySelector(".w-joined").children].map((one) => one.getBoundingClientRect()).filter((r) => r.height > 0);
        const over = bar.slice(1).filter((r, i) => r.top < bar[i].bottom - 0.5).length;
        const box = document.querySelector(".w-projects");
        return { icons: icons.length, out, over, seen: Math.min(box.children.length, Math.floor((box.clientHeight - 4 + 4) / 40)), all: box.children.length };
      });
      check(`${height} px, ${projects} projects: every icon in reach, nothing overlaps`, got.out === 0 && got.over === 0, `${got.icons} icons, ${got.seen} of ${got.all} projects without scrolling`);
    }
    await size(1440, 900);
  },
};

try {
  for (const [name, step] of Object.entries(steps)) {
    if (wanted.length && !wanted.some((one) => name.includes(one))) continue;
    console.log(` ${name}`);
    const from = Date.now();
    try { await step(); } catch (error) { check(name, false, String(error).split("\n")[0]); }
    if (page.troubles.length) check("no error in the console", false, page.troubles[0]);
    console.log(`    ${((Date.now() - from) / 1000).toFixed(0)} s`);
  }
} finally { await browser.close().catch(() => undefined); }
console.log(wrong ? `${wrong} did not hold` : "all held");
