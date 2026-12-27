// PROTOTYPE for #10723. Throwaway, never merged.
/**
 * The hiding rule. Every event the recorder emits is REBUILT from a closed vocabulary; nothing is
 * copied through. A string that is not in the vocabulary cannot leave, whatever field it is in.
 *
 * The vocabulary (`vocab.ts`) is made at build time from purlis's own compiled stylesheet: class
 * names, attribute selectors and custom property names. What the stylesheet does not name does not
 * change how the window looks, so it is not needed and not recorded. Beside it: label ids, which
 * only the compiler issues, for literal text in our own source (`labels.plugin.ts`).
 */
export type Vocab = {
  classes: ReadonlySet<string>;
  /** `name` or `name=value`, as the stylesheet's selectors write them. */
  attrs: ReadonlySet<string>;
  vars: ReadonlySet<string>;
  icons: ReadonlySet<string>;
  /** How many labels the compiler issued: an id is an integer under this. */
  labels: number;
  /** The other way to show a word, to compare: text that IS one of these exact strings. */
  strings?: ReadonlySet<string>;
};

const TAGS = new Set(
  ("html head body div span p a button input textarea select option optgroup label form fieldset legend " +
    "ul ol li dl dt dd table thead tbody tfoot tr td th caption colgroup col h1 h2 h3 h4 h5 h6 section " +
    "article aside header footer main nav dialog details summary pre code kbd strong em b i small sub sup " +
    "hr br img canvas video audio iframe object embed picture svg style link meta title script template " +
    "output progress meter time figure figcaption blockquote del ins mark s u").split(" "),
);
/** Nothing under these is kept, and nothing of theirs but a size. */
export const LEFT_OUT = [
  "canvas", "img", "picture", "video", "audio", "iframe", "object", "embed", "svg:not(.lucide)",
  ".xterm", ".cm-editor", "[contenteditable]",
].join(",");
const EMPTY_TAGS = new Set(
  "canvas img picture video audio iframe object embed style link meta title script template svg".split(" "),
);
const ROLES = new Set(
  ("alert alertdialog button cell checkbox columnheader combobox complementary dialog form grid gridcell " +
    "group heading img link list listbox listitem log main menu menubar menuitem menuitemcheckbox " +
    "menuitemradio navigation none note option presentation progressbar radio radiogroup region row " +
    "rowgroup rowheader search searchbox separator slider spinbutton status switch tab table tablist " +
    "tabpanel textbox timer toolbar tooltip tree treegrid treeitem").split(" "),
);
const INPUT_TYPES = new Set("text password search checkbox radio button submit range number".split(" "));
/** Which choice is made is a person's setting, not our layout: kept on a tab alone. */
const CHOICE = /^(aria-(checked|pressed|selected)|data-(selected|state|checked|on|value))$/;

const PROPS = new Set(
  ("width height min-width min-height max-width max-height top left right bottom inset position display " +
    "flex flex-grow flex-shrink flex-basis transform translate opacity overflow overflow-x overflow-y " +
    "visibility z-index gap padding padding-top padding-left padding-right padding-bottom margin " +
    "margin-top margin-left pointer-events").split(" "),
);
const WORDS = new Set(
  ("auto none block inline flex grid contents absolute relative fixed sticky static hidden visible " +
    "scroll clip fit-content min-content max-content inherit initial calc min max clamp var translate " +
    "translatex translatey translate3d scale px rem em vh vw fr deg important").split(" "),
);

const num = (value: unknown): number =>
  typeof value === "number" && Number.isFinite(value) ? Math.round(value * 100) / 100 : 0;

/** How long a text is, in steps, never what it says nor where its words break. */
export function block(text: unknown): string {
  if (typeof text !== "string") return "";
  const length = text.replace(/\s/g, "").length;
  if (length === 0) return text.length > 0 ? " " : "";
  for (const step of [4, 8, 16, 32]) if (length <= step) return "▇".repeat(step);
  return "▇".repeat(64);
}

type N = Record<string, any>;

export function hider(vocab: Vocab) {
  const kept = new Set<number>();
  const tabs = new Set<number>();
  /** Ids of the nodes under a style, a title and so on: their text is dropped, not blocked. */
  const lastInput = new Map<number, number>();
  const shown = (text: unknown): string =>
    typeof text === "string" && vocab.strings?.has(text.trim()) === true
      ? text.trim()
      : block(text);

  const style = (text: string): string =>
    text
      .split(";")
      .map((one) => {
        const at = one.indexOf(":");
        if (at < 0) return "";
        const name = one.slice(0, at).trim();
        const value = one.slice(at + 1).trim().toLowerCase();
        if (!PROPS.has(name) && !(name.startsWith("--") && vocab.vars.has(name))) return "";
        return measure(value) ? `${name}: ${value}` : "";
      })
      .filter(Boolean)
      .join("; ");

  /** Whether a CSS value is only numbers, our words and our custom properties. */
  const measure = (value: string): boolean => {
    if (value.length > 200 || !/^[-\w\s.,%()+*/!]*$/.test(value)) return false;
    for (const word of value.match(/--[-\w]+|[a-z_][-\w]*/g) ?? []) {
      if (word.startsWith("--") ? !vocab.vars.has(word) : !WORDS.has(word)) return false;
    }
    return !/\d{7,}/.test(value);
  };

  const attribute = (id: number, name: string, value: unknown): string | number | null | undefined => {
    // An attribute taken away: only its name leaves, and only a name we know.
    const text = typeof value === "string" ? value : value === true ? "" : undefined;
    if (name === "rr_scrollLeft" || name === "rr_scrollTop") return num(value);
    if (name === "rr_width" || name === "rr_height")
      return text !== undefined && /^\d+(\.\d+)?px$/.test(text) ? `${num(parseFloat(text))}px` : undefined;
    if (name === "data-fixed") {
      if (text === undefined || !/^\d{1,5}$/.test(text)) return undefined;
      return Number(text) < vocab.labels ? text : undefined;
    }
    if (name === "class") {
      if (text === undefined) return undefined;
      return text
        .split(/\s+/)
        .filter((one) => vocab.classes.has(one) || vocab.icons.has(one))
        .join(" ");
    }
    if (name === "style") {
      if (value !== null && typeof value === "object") {
        const diff = Object.entries(value as N).map(([key, to]) => {
          const said = Array.isArray(to) ? to[0] : to;
          return `${key}: ${said === false ? "initial" : String(said)}`;
        });
        // rrweb takes a style diff as an object; hand back one made of what passed.
        const passed = style(diff.join(";"));
        return Object.fromEntries(
          passed.split("; ").filter(Boolean).map((one) => one.split(/:\s*/, 2)),
        ) as never;
      }
      return text === undefined ? undefined : style(text);
    }
    if (name === "role") return text !== undefined && ROLES.has(text) ? text : undefined;
    if (name === "type") return text !== undefined && INPUT_TYPES.has(text) ? text : undefined;
    if (name === "colspan" || name === "rowspan") return /^\d{1,3}$/.test(text ?? "") ? text : undefined;
    if (CHOICE.test(name) && !tabs.has(id)) return undefined;
    if (value === null) return vocab.attrs.has(name) || namesValue(name) ? null : undefined;
    if (text === undefined) return undefined;
    if (vocab.attrs.has(`${name}=${text}`)) return text;
    if (vocab.attrs.has(name)) return "";
    return undefined;
  };
  const names = new Set([...vocab.attrs].map((one) => one.split("=")[0]));
  const namesValue = (name: string) => names.has(name);

  const attributes = (id: number, given: N): N => {
    const out: N = {};
    for (const [name, value] of Object.entries(given ?? {})) {
      const said = attribute(id, name, value);
      if (said !== undefined) out[name] = said;
    }
    return out;
  };

  const node = (given: N, bare = false): N | undefined => {
    const id = num(given.id);
    const base: N = given.rootId === undefined ? { id } : { id, rootId: num(given.rootId) };
    switch (given.type) {
      case 0:
        kept.add(id);
        return { type: 0, childNodes: nodes(given.childNodes), ...base };
      case 1:
        kept.add(id);
        return { type: 1, name: "html", publicId: "", systemId: "", ...base };
      case 2: {
        kept.add(id);
        const tag = TAGS.has(given.tagName) ? (given.tagName as string) : "div";
        if (given.attributes?.role === "tab") tabs.add(id);
        const empty = EMPTY_TAGS.has(tag) || given.needBlock === true;
        // A stylesheet, a title or a script keeps its place in the tree and nothing else.
        const own = tag === "style" || tag === "link" || tag === "meta" || tag === "title" || tag === "script";
        const out: N = {
          type: 2,
          tagName: own ? "template" : tag,
          attributes: own ? {} : attributes(id, given.attributes),
          childNodes: empty ? [] : nodes(given.childNodes),
          ...base,
        };
        if (given.isSVG === true) out.isSVG = true;
        if (given.needBlock === true) out.needBlock = true;
        return out;
      }
      case 3:
        kept.add(id);
        return { type: 3, textContent: bare ? "" : shown(given.textContent), ...base };
      default:
        // A comment and CDATA hold their place, since a later change may name them as a sibling.
        kept.add(id);
        return { type: 3, textContent: "", ...base };
    }
  };
  const nodes = (given: unknown): N[] =>
    (Array.isArray(given) ? given : []).map((one) => node(one)).filter((one): one is N => one !== undefined);

  const points = (given: unknown) =>
    (Array.isArray(given) ? given : []).map((one: N) => ({
      x: num(one.x), y: num(one.y), id: num(one.id), timeOffset: num(one.timeOffset),
    }));

  const change = (data: N, at: number): N | undefined => {
    switch (data.source) {
      case 0: {
        const removes = (data.removes ?? [])
          .filter((one: N) => kept.has(one.id) && kept.has(one.parentId))
          .map((one: N) => ({ parentId: num(one.parentId), id: num(one.id) }));
        const adds: N[] = [];
        for (const one of data.adds ?? []) {
          if (!kept.has(one.parentId)) continue;
          const made = node(one.node);
          if (made === undefined) continue;
          adds.push({
            parentId: num(one.parentId),
            nextId: one.nextId !== null && kept.has(one.nextId) ? num(one.nextId) : null,
            node: made,
          });
        }
        const texts = (data.texts ?? [])
          .filter((one: N) => kept.has(one.id))
          .map((one: N) => ({ id: num(one.id), value: shown(one.value) }));
        const changed = (data.attributes ?? [])
          .filter((one: N) => kept.has(one.id))
          .map((one: N) => ({ id: num(one.id), attributes: attributes(num(one.id), one.attributes) }))
          .filter((one: N) => Object.keys(one.attributes).length > 0);
        if (removes.length + adds.length + texts.length + changed.length === 0) return undefined;
        return { source: 0, texts, attributes: changed, removes, adds };
      }
      case 1:
      case 6:
      case 12:
        return { source: data.source, positions: points(data.positions) };
      case 2:
        return {
          source: 2, type: num(data.type), id: num(data.id),
          ...(data.x === undefined ? {} : { x: num(data.x), y: num(data.y) }),
        };
      case 3:
        return { source: 3, id: num(data.id), x: num(data.x), y: num(data.y) };
      case 4:
        return { source: 4, width: num(data.width), height: num(data.height) };
      case 5: {
        // That something was typed, once a second at most: not each key, whose rhythm says more.
        const last = lastInput.get(data.id) ?? -Infinity;
        if (at - last < 1000) return undefined;
        lastInput.set(data.id, at);
        return { source: 5, id: num(data.id), text: "", isChecked: false };
      }
      default:
        // Stylesheets, fonts, canvases, selections, media and whatever a later version adds.
        return undefined;
    }
  };

  return (event: N): N | undefined => {
    const timestamp = num(event.timestamp);
    switch (event.type) {
      case 0:
      case 1:
        return { type: event.type, data: {}, timestamp };
      case 2:
        kept.clear();
        tabs.clear();
        return {
          type: 2,
          data: {
            node: node(event.data.node),
            initialOffset: {
              left: num(event.data.initialOffset?.left), top: num(event.data.initialOffset?.top),
            },
          },
          timestamp,
        };
      case 3: {
        const data = change(event.data, timestamp);
        return data === undefined ? undefined : { type: 3, data, timestamp };
      }
      case 4:
        return {
          type: 4,
          data: { href: "about:blank", width: num(event.data.width), height: num(event.data.height) },
          timestamp,
        };
      default:
        return undefined;
    }
  };
}
