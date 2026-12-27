// PROTOTYPE for #10723. Puts a marker in every kind of place a page can hold a string. `plant`
// adds them (to the snapshot, or as additions while it records); `change` alters them in place.
import { MARK as M } from "./markers";

const SVG = "http://www.w3.org/2000/svg";

function el(tag: string, attributes: Record<string, string> = {}, text = ""): HTMLElement {
  const made = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) made.setAttribute(name, value);
  if (text !== "") made.textContent = text;
  return made;
}

export function plant(): HTMLElement {
  const box = el("div", {
    id: M.id,
    class: `${M.classes} ui-text-label`,
    title: M.title,
    "aria-label": M.aria,
    "aria-description": M.aria,
    "data-path": `/home/dev/${M.data}`,
    [`data-${M.dataName.toLowerCase()}`]: "1",
    "data-part": M.data,
    "data-fixed": M.data,
    role: M.data,
    style: [
      "position:fixed;left:900px;top:300px;width:300px;height:200px;overflow:auto",
      `font-family:"${M.style}"`,
      `--${M.cssVar}:"${M.cssVar}"`,
      `grid-area:${M.grid}`,
      `background-image:url("/x/${M.url}.png")`,
    ].join(";"),
  });
  box.append(document.createComment(M.comment), document.createTextNode(M.toast));
  box.append(
    el("a", { href: `https://example.invalid/${M.url}?q=1` }, "link"),
    el("input", { placeholder: M.placeholder, value: M.value, name: M.data }),
    el("input", { type: "submit", value: M.value }),
    el("input", { type: "radio", value: M.value }),
    el("textarea", { placeholder: M.placeholder }, M.value),
  );
  const select = el("select");
  for (const one of ["a", "b"])
    select.append(el("option", { value: M.option + one, label: M.option }, M.option + one));
  box.append(select);
  box.append(
    el("img", {
      alt: M.alt,
      src: `data:image/svg+xml,<svg xmlns='${SVG}'><text>${M.image}</text></svg>`,
    }),
    el("img", { srcset: `/x/${M.image}.png 2x` }),
  );
  const svg = document.createElementNS(SVG, "svg");
  for (const tag of ["title", "text", "path"]) {
    const one = document.createElementNS(SVG, tag);
    if (tag === "path") one.setAttribute("id", M.svg);
    else one.textContent = M.svg;
    svg.append(one);
  }
  const style = el("style", {}, `.x::after{content:"${M.css}"}`) as HTMLStyleElement;
  const canvas = el("canvas", { "aria-label": M.canvas }) as HTMLCanvasElement;
  canvas.getContext("2d")?.fillText(M.canvas, 5, 20);
  const host = el("div");
  const inside = el("p", { title: M.shadow }, M.shadow);
  host.attachShadow({ mode: "open" }).append(inside);
  box.append(
    svg,
    style,
    el("iframe", { srcdoc: `<p>${M.iframe}</p>`, name: M.iframe }),
    el(M.custom, {}, M.toast),
    canvas,
    host,
    el("div", { contenteditable: "true" }, M.typed),
  );
  document.body.append(box);
  // jsdom has no adopted stylesheets.
  if ("adoptedStyleSheets" in document) {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(`.y::before{content:"${M.cssRule}"}`);
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
  }
  style.sheet?.insertRule(`.z::after{content:"${M.cssRule}"}`);
  document.title = M.docTitle;
  document.head.append(
    el("meta", { name: "description", content: M.meta }),
    el("link", { rel: "alternate", href: `/${M.url}` }),
  );
  history.replaceState(null, "", `${location.pathname}${location.search}#${M.location}`);
  return box;
}

const typedIn = (field: HTMLInputElement | HTMLTextAreaElement, text: string) => {
  field.value = text;
  field.dispatchEvent(new InputEvent("input", { bubbles: true }));
};

export function change(box: HTMLElement) {
  const text = M.late;
  const attr = M.lateAttr;
  for (const node of [...box.childNodes])
    if (node.nodeType === Node.TEXT_NODE || node.nodeType === Node.COMMENT_NODE)
      node.nodeValue = text;
  for (const name of ["id", "title", "aria-label", "data-path", "data-part", "data-fixed", "role"])
    box.setAttribute(name, attr);
  box.className = `${attr} ui-text-label`;
  box.style.setProperty("font-family", `"${attr}"`);
  box.style.setProperty(`--${attr}`, attr);
  box.style.setProperty("width", "310px");
  box.style.setProperty("grid-area", attr);
  box.querySelector("a")?.setAttribute("href", `https://example.invalid/${attr}`);
  const input = box.querySelector("input") as HTMLInputElement;
  input.placeholder = attr;
  typedIn(input, text);
  input.setAttribute("value", text);
  typedIn(box.querySelector("textarea") as HTMLTextAreaElement, text);
  const select = box.querySelector("select") as HTMLSelectElement;
  select.selectedIndex = 1;
  select.dispatchEvent(new Event("change", { bubbles: true }));
  box.querySelector("img")?.setAttribute("src", `/x/${attr}.png`);
  box.querySelector("svg path")?.setAttribute("id", attr);
  for (const [where, said] of [
    ["svg text", text],
    ["style", `.q::after{content:"${text}"}`],
    ["[contenteditable]", text],
  ]) {
    const one = box.querySelector(where);
    if (one !== null) one.textContent = said;
  }
  const range = document.createRange();
  range.selectNodeContents(box);
  getSelection()?.removeAllRanges();
  getSelection()?.addRange(range);
  document.title = text;
  document.documentElement.setAttribute("data-title", attr);
  const added = el("p", { title: attr }, text);
  box.append(added);
  if (added.firstChild !== null) added.firstChild.nodeValue = `${text} again`;
}
