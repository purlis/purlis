// PROTOTYPE (#10888), throwaway: never merged. The numbers the audit list (AUDIT.md) asks for.
//
//   npm run window:count -- --scene busy --surface chats
//   npm run window:count -- --scene busy --surface asks --press "text=Deny"   what one press does
//   npm run window:count -- --scene busy --keys 60                            the Tab walk
//
// Also --theme and --settings, as `window:shoot` takes them. Prints JSON.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { build, launch, openWindow } from "./shoot.mjs";

/** The surfaces by name, each the element that holds it. */
export const SURFACES = {
  window: "body",
  "title-bar": "header.title-bar",
  rail: 'nav[aria-label="Projects"]',
  left: '[role="region"][aria-label="Navigation"]',
  chats: '[role="region"][aria-label="Navigation"]',
  tabs: "header.bar",
  pane: '[role="region"][aria-label="Left pane"], [role="region"][aria-label="Editor"]',
  right: '[role="region"][aria-label="Attention"]',
  asks: '[role="region"][aria-label="Attention"]',
  "panel-left": '[role="region"][aria-label="Panel, left half"]',
  "panel-right": '[role="region"][aria-label="Panel, right half"]',
  "status-bar": 'footer[aria-label="Status"]',
  settings: '.view-pane[aria-label="Settings"]',
};

const given = {};
const argv = process.argv.slice(2);
for (let at = 0; at < argv.length; at++) {
  const key = argv[at].replace(/^--/, "");
  given[key] = argv[at + 1] === undefined || argv[at + 1].startsWith("--") ? true : argv[++at];
}
const surface = String(given.surface ?? "window");
const selector = SURFACES[surface] ?? surface;

/** Runs in the page: everything counted inside `selector`, of what is on screen. */
function count(selector) {
  const root = document.querySelector(selector);
  if (root === null) return { missing: selector };
  const box = root.getBoundingClientRect();
  const inSight = (r) =>
    r.width > 0 && r.height > 0 &&
    r.right > Math.max(0, box.left) && r.left < Math.min(innerWidth, box.right) &&
    r.bottom > Math.max(0, box.top) && r.top < Math.min(innerHeight, box.bottom);
  const drawn = (e) => {
    if (!inSight(e.getBoundingClientRect())) return false;
    // Words for a screen reader alone are a box of a pixel or two.
    if (e.getBoundingClientRect().width < 3 || e.getBoundingClientRect().height < 3) return false;
    if (e.closest('[style*="clip"], .sr-only, .visually-hidden')) return false;
    if (e.checkVisibility && !e.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false;
    const r = e.getBoundingClientRect();
    // Under something else, as a page behind Settings is: not seen.
    const x = Math.min(innerWidth - 1, Math.max(0, r.x + r.width / 2));
    const y = Math.min(innerHeight - 1, Math.max(0, r.y + r.height / 2));
    const top = document.elementFromPoint(x, y);
    return top === null || e.contains(top) || top.contains(e) || root.contains(top);
  };
  const all = [root, ...root.querySelectorAll("*")].filter((e) => !e.closest(".xterm") && drawn(e));
  const canvas = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  const rgba = (colour) => {
    canvas.clearRect(0, 0, 1, 1);
    canvas.fillStyle = "#0000";
    canvas.fillStyle = colour;
    canvas.fillRect(0, 0, 1, 1);
    return [...canvas.getImageData(0, 0, 1, 1).data];
  };
  /** A colour that is a signal and not a grey or a tinted ground: strong and well apart. */
  const loud = (colour) => {
    const [r, g, b, a] = rgba(colour);
    return a > 120 && Math.max(r, g, b) - Math.min(r, g, b) > 60;
  };
  const tally = (list) => {
    const by = {};
    for (const one of list) by[one] = (by[one] ?? 0) + 1;
    return Object.fromEntries(Object.entries(by).sort((a, b) => b[1] - a[1]));
  };
  const words = (e) => [...e.childNodes].filter((n) => n.nodeType === 3 && n.data.trim() !== "");
  const texts = all.filter((e) => words(e).length > 0);
  const style = new Map(all.map((e) => [e, getComputedStyle(e)]));
  const said = (e) => (e.getAttribute("aria-label") ?? e.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 60);
  const control = 'button,a[href],input,select,textarea,summary,[role="button"],[role="tab"],[role="switch"],[role="checkbox"],[role="radio"],[role="menuitem"],[role="option"],[role="combobox"],[role="separator"][tabindex]';
  const controls = all.filter((e) => e.matches(control));
  const rows = all.filter((e) => e.matches('[role="row"],[role="listitem"],li'));
  const starts = texts.map((e) => {
    const range = document.createRange();
    range.selectNodeContents(words(e)[0]);
    const r = range.getBoundingClientRect();
    return Math.round(r.left - box.left);
  });
  const edges = tally(starts);
  const badges = all.filter((e) => /badge|count|pill/i.test(`${e.className?.baseVal ?? e.className} ${e.dataset.scope ?? ""}`) && e.textContent.trim().length <= 12 && !e.parentElement?.closest('[class*="badge"],[class*="count"],[class*="pill"]'));
  const signals = all.filter((e) => {
    const s = style.get(e);
    const ownText = words(e).length > 0 && loud(s.color);
    const fill = loud(s.backgroundColor);
    const mark = e.tagName === "svg" && (loud(s.color) || loud(s.stroke) || loud(s.fill));
    return ownText || fill || mark;
  });
  const cut = texts.filter((e) => e.scrollWidth > e.clientWidth + 1 && /hidden|clip/.test(style.get(e).overflowX) && e.clientWidth > 0);
  return {
    size: `${Math.round(box.width)}x${Math.round(box.height)}`,
    noise: {
      controls: controls.length,
      icons: all.filter((e) => e.tagName === "svg").length,
      badges: badges.length,
      signals: signals.length,
      signalColours: Object.keys(tally(signals.map((e) => {
        const s = style.get(e);
        return rgba(loud(s.backgroundColor) ? s.backgroundColor : s.color).slice(0, 3).join(",");
      }))).length,
      words: texts.reduce((n, e) => n + words(e).reduce((m, w) => m + w.data.trim().split(/\s+/).length, 0), 0),
      boxes: all.filter((e) => ["Top", "Right", "Bottom", "Left"].some((side) => parseFloat(style.get(e)[`border${side}Width`]) > 0 && rgba(style.get(e)[`border${side}Color`])[3] > 20)).length,
    },
    alignment: {
      leftEdges: Object.keys(edges).length,
      strayEdges: Object.values(edges).filter((n) => n === 1).length,
      edges,
      rowHeights: tally(rows.map((e) => Math.round(e.getBoundingClientRect().height))),
      gaps: tally(all.map((e) => style.get(e).columnGap).filter((g) => g !== "normal" && g !== "0px")),
      paddings: tally(controls.map((e) => style.get(e).paddingInlineStart)),
    },
    type: {
      sizes: tally(texts.map((e) => `${parseFloat(style.get(e).fontSize)}px`)),
      weights: tally(texts.map((e) => style.get(e).fontWeight)),
      colours: tally(texts.map((e) => rgba(style.get(e).color).join(","))),
      steps: tally(texts.map((e) => `${parseFloat(style.get(e).fontSize)}px/${style.get(e).fontWeight}`)),
      under12px: texts.filter((e) => parseFloat(style.get(e).fontSize) < 12).length,
    },
    shape: {
      radii: tally(all.map((e) => style.get(e).borderTopLeftRadius).filter((r) => r !== "0px")),
      shadows: Object.keys(tally(all.map((e) => style.get(e).boxShadow).filter((s) => s !== "none"))).length,
    },
    reading: {
      texts: texts.length,
      cut: cut.length,
      cutWithNoOtherWay: cut.filter((e) => !e.closest("[title],[aria-label],[aria-describedby]")).length,
      cutSaid: cut.slice(0, 12).map(said),
    },
    targets: {
      under24px: controls.filter((e) => Math.min(e.getBoundingClientRect().width, e.getBoundingClientRect().height) < 23.5).length,
      under24pxSaid: controls.filter((e) => Math.min(e.getBoundingClientRect().width, e.getBoundingClientRect().height) < 23.5).slice(0, 12).map(said),
      unnamed: controls.filter((e) => said(e) === "" && !e.getAttribute("aria-labelledby") && !e.labels?.length).length,
      iconOnly: controls.filter((e) => e.textContent.trim() === "" && e.querySelector("svg")).length,
    },
    motion: {
      loopsAtRest: document.getAnimations().filter((one) => root.contains(one.effect?.target ?? null) && one.effect.getComputedTiming().iterations === Infinity).length,
      durations: tally(all.flatMap((e) => style.get(e).transitionDuration.split(", ")).filter((d) => d !== "0s")),
    },
  };
}

/** AUDIT.md's counted checks, scored: the first limit `n` is within gives 3, then 2, then 1. */
function score(out, big) {
  if (out.missing) return out;
  const by = (n, ...limits) => {
    const at = limits.findIndex((limit) => n <= limit);
    return at < 0 ? 0 : 3 - at;
  };
  const kinds = (tallied) => Object.keys(tallied).length;
  const nodes = (out.wcag ?? []).reduce((n, one) => n + Number(one.split(": ")[1]), 0);
  return {
    "1 signals": by(out.noise.signals, 3 * big, 7 * big, 14 * big),
    "2 controls at rest": by(out.noise.controls, 6 * big, 12 * big, 20 * big),
    "4 left edges": by(out.alignment.strayEdges, 1 * big, 4 * big, 8 * big),
    "5 spacing": by(kinds(out.alignment.gaps), 3, 5, 7),
    "7 text steps": by(kinds(out.type.steps), 3, 4, 6),
    "12 cut words": by(out.reading.cut / Math.max(1, out.reading.texts), 0.05, 0.15, 0.3),
    "13 WCAG": by(nodes, 0, 2, 5),
    "14 small targets": by(out.targets.under24px, 0, 2 * big, 6 * big),
  };
}

build();
const browser = await launch(typeof given.browser === "string" ? given.browser : "chromium");
try {
  const page = await openWindow(browser, {
    scene: given.scene ?? "busy",
    theme: given.theme,
    settings: given.settings,
  });
  let out;
  if (given.keys !== undefined) {
    // The Tab walk: each stop, and whether anything about it changes to show the focus.
    out = [];
    for (let at = 0; at < Number(given.keys === true ? 60 : given.keys); at++) {
      // Tab is the terminal's own key there; Ctrl+Tab is the window's way out of it.
      const inTerminal = await page.evaluate(() => document.activeElement?.closest(".xterm") !== null);
      await page.keyboard.press(inTerminal ? "Control+Tab" : "Tab");
      out.push(
        await page.evaluate(() => {
          const e = document.activeElement;
          if (e === null || e === document.body) return "nothing";
          const s = getComputedStyle(e);
          const ring = (s.outlineStyle !== "none" && parseFloat(s.outlineWidth) > 0) || s.boxShadow !== "none";
          const r = e.getBoundingClientRect();
          const where = e.closest('[role="region"][aria-label],nav[aria-label],header,footer')?.getAttribute("aria-label") ?? "";
          const said = (e.getAttribute("aria-label") ?? e.textContent ?? "").trim().slice(0, 50);
          return `${where} › ${e.getAttribute("role") ?? e.tagName.toLowerCase()} "${said}" at ${Math.round(r.x)},${Math.round(r.y)}${ring ? "" : " (no ring on it: look)"}`;
        }),
      );
    }
  } else if (typeof given.press === "string") {
    // One press: what was asked of the core, what moved, how soon and for how long.
    const target = page.locator(selector).first().locator(given.press).first();
    await target.evaluate((e) => {
      const seen = { first: null, last: null, changes: 0, moving: {} };
      globalThis.__press = seen;
      globalThis.__askedBefore = globalThis.purlisPrototype.asked.length;
      e.addEventListener("pointerdown", () => {
        const from = performance.now();
        new MutationObserver((list) => {
          seen.first ??= Math.round(performance.now() - from);
          seen.last = Math.round(performance.now() - from);
          seen.changes += list.length;
        }).observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });
        const look = () => {
          for (const one of document.getAnimations()) {
            const name = one.transitionProperty ?? one.animationName ?? "?";
            seen.moving[name] = one.effect?.getComputedTiming().duration ?? 0;
          }
          if (performance.now() - from < 1200) requestAnimationFrame(look);
        };
        look();
      }, { once: true, capture: true });
    });
    await target.click();
    await page.waitForTimeout(1500);
    out = await page.evaluate(() => ({
      firstChangeMs: globalThis.__press.first,
      lastChangeMs: globalThis.__press.last,
      changes: globalThis.__press.changes,
      moving: globalThis.__press.moving,
      asked: globalThis.purlisPrototype.asked.slice(globalThis.__askedBefore),
      focusNow: (document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent ?? "").trim().slice(0, 60),
      dialogs: [...document.querySelectorAll('[role="dialog"],[role="menu"],[role="alertdialog"]')].map((e) => e.getAttribute("aria-label") ?? e.textContent.trim().slice(0, 60)),
    }));
  } else {
    out = await page.evaluate(`(${count})(${JSON.stringify(selector)})`);
    // WCAG, by axe-core, in the surface.
    const axe = createRequire(import.meta.url).resolve("axe-core/axe.min.js");
    await page.evaluate(readFileSync(axe, "utf8"));
    out.wcag = await page.evaluate(async (inside) => {
      const e = document.querySelector(inside);
      if (e === null) return null;
      const found = await globalThis.axe.run(e, { runOnly: ["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"] });
      return found.violations.map((one) => `${one.id}: ${one.nodes.length}`);
    }, selector);
    out = { scores: score(out, surface === "window" || surface === "settings" ? 4 : 1), ...out };
  }
  console.log(JSON.stringify(out, null, 1));
} finally {
  await browser.close().catch(() => undefined);
}
