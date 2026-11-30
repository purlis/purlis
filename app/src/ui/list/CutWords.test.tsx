// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **`CutWords` in a list** (#8116; design UI.2, C96): a reader hears a cut name whole, and a
 * width change costs no layout read and no measure it has made before.
 *
 * jsdom lays nothing out and has no canvas, so both are this file's own: a `ResizeObserver` that
 * fires when a test says the list's width moved (in the pattern of `stripRoom.testkit.ts`, whose
 * own observer fires only for the chat strip), and a canvas whose pen measures seven pixels a
 * character and counts what it is asked.
 */
import { act, cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { countReactsCommits, renderedBy } from "../../reactCommits.testkit";
import { drawPerson, personInForce } from "../../theme/theme";
import { A_VERY_LONG_BRANCH_NAME, NAMES, ROWS } from "./cutWords.testkit";
import { CutRoom, CutWords } from "./CutWords";
import { List, ListRow } from "./List";
import { RowLabel, RowTrail } from "./Row";

countReactsCommits();

/** The observers the page put up, each with what it watches. */
type Watching = { callback: ResizeObserverCallback; targets: Element[]; gone: boolean };

/** **A `ResizeObserver` that fires when the test says so**, and the measures the pen made. */
function aRoom() {
  const live: Watching[] = [];
  const was = globalThis.ResizeObserver;
  globalThis.ResizeObserver = class {
    private readonly mine: Watching;
    constructor(callback: ResizeObserverCallback) {
      this.mine = { callback, targets: [], gone: false };
      live.push(this.mine);
    }
    observe(target: Element) {
      this.mine.targets.push(target);
    }
    unobserve() {}
    disconnect() {
      this.mine.gone = true;
    }
  } as unknown as typeof ResizeObserver;
  const measured: string[] = [];
  const pen = {
    font: "",
    measureText: (text: string) => {
      measured.push(text);
      return { width: [...text].length * 7 } as TextMetrics;
    },
  };
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(
    pen as unknown as CanvasRenderingContext2D,
  );
  return {
    measured,
    /** The observers still watching something. */
    watching: () => live.filter((one) => !one.gone && one.targets.length > 0),
    /** Tells every observer of `target` it is now `width` px wide. */
    widthTo(target: Element, width: number) {
      for (const one of live) {
        if (one.gone || !one.targets.includes(target)) continue;
        const entry = { target, contentRect: { width } } as unknown as ResizeObserverEntry;
        one.callback([entry], undefined as unknown as ResizeObserver);
      }
    },
    stop: () => {
      globalThis.ResizeObserver = was;
    },
  };
}

/** `document.fonts`, which jsdom has not: something to say a face has loaded on. */
const fonts = new EventTarget();

let room: ReturnType<typeof aRoom>;
beforeEach(() => {
  Object.defineProperty(document, "fonts", { configurable: true, value: fonts });
  room = aRoom();
});
afterEach(() => {
  cleanup();
  room.stop();
  vi.restoreAllMocks();
  Reflect.deleteProperty(document, "fonts");
});

/** The element a `CutRoom` watches: the one its observer was handed. */
const roomOf = (): Element => {
  const [only] = room.watching();
  if (only === undefined) throw new Error("no observer watches the list's width");
  return only.targets[0];
};

/** The words a row draws for its name, as a sighted person reads them. */
const drawnIn = (row: HTMLElement): string =>
  row.querySelector('[data-part="cut-words"] [aria-hidden="true"]')?.textContent ?? "";

describe("CutWords", () => {
  it("a_cut_name_is_heard_whole (R-338)", () => {
    render(
      <CutRoom>
        <List aria-label="Folders">
          <ListRow id="long" textValue={A_VERY_LONG_BRANCH_NAME}>
            <RowLabel>
              <CutWords text={A_VERY_LONG_BRANCH_NAME} less={0} />
            </RowLabel>
          </ListRow>
        </List>
        <h2>
          <CutWords text={A_VERY_LONG_BRANCH_NAME} less={0} />
        </h2>
      </CutRoom>,
    );
    act(() => room.widthTo(roomOf(), 120));
    const row = screen.getByRole("row");
    expect(drawnIn(row)).toBe("when a person…");
    expect(row).toHaveAccessibleName(A_VERY_LONG_BRANCH_NAME);
    // Heard whole by its words alone, whatever its row is named by.
    expect(screen.getByRole("heading")).toHaveAccessibleName(A_VERY_LONG_BRANCH_NAME);
    expect(within(row).getByText("when a person…")).toHaveAttribute("aria-hidden", "true");
  });

  it("asks for a canvas once where there is none, and draws every name whole", () => {
    const asked = vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
    render(
      <CutRoom>
        {ROWS.slice(0, 20).map((row) => (
          <p key={row.id}>
            <CutWords text={row.name} less={0} />
          </p>
        ))}
      </CutRoom>,
    );
    act(() => room.widthTo(roomOf(), 120));
    act(() => room.widthTo(roomOf(), 200));
    expect(asked).toHaveBeenCalledTimes(1);
    expect(screen.getAllByText(ROWS[0].name, { selector: '[aria-hidden="true"]' })).not.toEqual([]);
  });

  it("draws the whole name until its list's width is known", () => {
    render(
      <CutRoom>
        <h2>
          <CutWords text={A_VERY_LONG_BRANCH_NAME} less={0} />
        </h2>
      </CutRoom>,
    );
    expect(
      screen.getByText(A_VERY_LONG_BRANCH_NAME, { selector: '[aria-hidden="true"]' }),
    ).toBeInTheDocument();
  });

  it("a_width_change_reads_no_layout_and_measures_each_name_once (R-335, R-338)", () => {
    let layoutReads = 0;
    const offsetWidth = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetWidth");
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (
      this: HTMLElement,
    ) {
      layoutReads += 1;
      return offsetWidth?.get?.call(this) ?? 0;
    });
    render(
      <CutRoom>
        <List aria-label="Folders">
          {ROWS.map((row) => (
            <ListRow key={row.id} id={row.id} textValue={row.name}>
              <RowLabel>
                <CutWords text={row.name} less={row.repo === "site" ? 40 : 0} />
              </RowLabel>
              <RowTrail>{row.repo}</RowTrail>
            </ListRow>
          ))}
        </List>
      </CutRoom>,
    );
    // One observer for the whole list, never one a row.
    expect(room.watching()).toHaveLength(1);
    const list = roomOf();
    const timesMeasured = (text: string) => room.measured.filter((one) => one === text).length;
    const drawnPer = () => renderedBy.get("CutWords") ?? 0;

    for (const width of [600, 300, 120]) {
      layoutReads = 0;
      const before = drawnPer();
      act(() => room.widthTo(list, width));
      expect(layoutReads, `${width} px: offsetWidth reads`).toBe(0);
      // W1 (ADR 0086, exact): each of the 168 in sight drew once for it, and only once.
      expect(drawnPer() - before, `${width} px: CutWords drawn`).toBe(ROWS.length);
    }
    const rows = screen.getAllByRole("row");
    expect(drawnIn(rows[1])).toMatch(/…$/u);
    // Each distinct name measured once in the font, across every width; nothing measured twice.
    for (const name of NAMES) expect(timesMeasured(name), name).toBe(1);
    expect(room.measured.length).toBe(new Set(room.measured).size);

    // A face arrives: every name is measured again, once, and the rows drawn once more.
    const before = drawnPer();
    act(() => {
      fonts.dispatchEvent(new Event("loadingdone"));
    });
    for (const name of NAMES) expect(timesMeasured(name), `${name}, after a face`).toBe(2);
    expect(drawnPer() - before).toBe(ROWS.length);
    expect(layoutReads).toBe(0);
  });

  it("measures every name once more when the person's layer is drawn again, where a font is chosen", () => {
    render(
      <CutRoom>
        {ROWS.slice(0, 24).map((row) => (
          <p key={row.id}>
            <CutWords text={row.name} less={0} />
          </p>
        ))}
      </CutRoom>,
    );
    act(() => room.widthTo(roomOf(), 200));
    const names = [...new Set(ROWS.slice(0, 24).map((row) => row.name))];
    const timesMeasured = (text: string) => room.measured.filter((one) => one === text).length;
    for (const name of names) expect(timesMeasured(name), name).toBe(1);
    // Settings draws the person's layer again (a font chosen): the widths kept are dropped.
    act(() => drawPerson(personInForce()));
    for (const name of names) expect(timesMeasured(name), `${name}, after the layer`).toBe(2);
  });

  it("listens with one observer a list and one font listener for every list (W2)", () => {
    const listening = vi.spyOn(fonts, "addEventListener");
    const twoLists = (
      <>
        {(["purlis", "site"] as const).map((repo) => (
          <CutRoom key={repo}>
            <List aria-label={repo}>
              {ROWS.filter((row) => row.repo === repo).map((row) => (
                <ListRow key={row.id} id={row.id} textValue={row.name}>
                  <RowLabel>
                    <CutWords text={row.name} less={0} />
                  </RowLabel>
                </ListRow>
              ))}
            </List>
          </CutRoom>
        ))}
      </>
    );
    const { unmount } = render(twoLists);
    // W2 (ADR 0086, exact): one ResizeObserver a list, whatever its rows; one `loadingdone`
    // listener for every list in the window.
    expect(room.watching()).toHaveLength(2);
    expect(listening.mock.calls.filter(([kind]) => kind === "loadingdone")).toHaveLength(1);
    const leaving = vi.spyOn(fonts, "removeEventListener");
    unmount();
    expect(room.watching()).toHaveLength(0);
    expect(leaving.mock.calls.filter(([kind]) => kind === "loadingdone")).toHaveLength(1);
  });
});
