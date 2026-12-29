// PROTOTYPE (#10913), throwaway: never merged. The bar that switches versions. Striped, square and
// in the system's own font, so nobody takes it for the product. `?bar=off` hides it (pictures).
export type Switch = {
  key: string;
  says: string;
  options: readonly (readonly [value: string, says: string])[];
  live?: (value: string) => void;
};

const CSS = `
.proto-bar{position:fixed;z-index:2147483000;inset:auto auto 4px 50%;transform:translateX(-50%);display:flex;gap:10px;align-items:center;padding:3px 10px;font:12px/18px system-ui,sans-serif;color:#111;background:repeating-linear-gradient(135deg,#ffd84d 0 14px,#ffe27a 14px 28px);border:2px solid #111;width:max-content;max-width:96vw;flex-wrap:wrap}
.proto-bar label{display:flex;gap:4px;align-items:center;font-weight:600}
.proto-bar select{font:inherit;font-weight:400;color:#111;background:#fff;border:1px solid #111;border-radius:0;height:22px;min-height:0;padding:0 4px;line-height:18px;box-shadow:none}`;

/** Each switch is a part of the address; one with `live` changes at once, another loads again. */
export function bar(switches: readonly Switch[]): void {
  const asked = new URLSearchParams(location.search);
  if (asked.get("bar") === "off") return;
  document.head.appendChild(document.createElement("style")).textContent = CSS;
  const root = document.createElement("div");
  root.className = "proto-bar";
  root.append("PROTOTYPE");
  for (const one of switches) {
    const label = root.appendChild(document.createElement("label"));
    label.append(one.says);
    const pick = label.appendChild(document.createElement("select"));
    for (const [value, says] of one.options) pick.add(new Option(says, value));
    pick.value = asked.get(one.key) ?? one.options[0][0];
    pick.onchange = () => {
      const to = new URL(location.href);
      to.searchParams.set(one.key, pick.value);
      if (one.live === undefined) {
        location.assign(to);
        return;
      }
      history.replaceState(null, "", to);
      one.live(pick.value);
    };
  }
  document.body.append(root);
}

export const LOOK_SWITCH: Switch = {
  key: "theme",
  says: "Theme",
  options: [
    ["dark", "dark"],
    ["light", "light"],
    ["dark-high-contrast", "dark, high contrast"],
    ["light-high-contrast", "light, high contrast"],
    ["custom", "a custom one: square, lines"],
  ],
};
