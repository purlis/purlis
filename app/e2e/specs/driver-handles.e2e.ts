// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { $, $$, browser, expect } from "@wdio/globals";

/**
 * **The driver lets go of an element that has left the page** (#10589).
 *
 * The WebDriver server inside the `e2e` build keeps each element it finds as a property of the
 * page's `window`. Upstream never deletes one, so every dialog a scenario found stayed in memory
 * after it closed, and the stress run measured the driver's memory with the app's. purlis's patch
 * drops the detached ones each time another element is found
 * (`vendor/tauri-plugin-wdio-webdriver/PURLIS.md`).
 *
 * The elements are this spec's own, put in the page and taken out of it, so nothing the app draws
 * or removes meanwhile changes the answer.
 */

const PROBE = "e2e-driver-handle";

/** How many of the driver's handles hold one of this spec's elements, in the page or out of it. */
const handlesHeld = () =>
  browser.execute((probe: string) => {
    const held = window as unknown as Record<string, unknown>;
    return Object.keys(held).filter((name) => {
      const value = name.startsWith("__wd_") ? held[name] : undefined;
      return value instanceof Element && value.classList.contains(probe);
    }).length;
  }, PROBE);

const putInThePage = () =>
  browser.execute((probe: string) => {
    for (let nth = 0; nth < 2; nth++) {
      const one = document.createElement("div");
      one.className = probe;
      one.textContent = probe;
      document.body.append(one);
    }
  }, PROBE);

const takeOutOfThePage = () =>
  browser.execute((probe: string) => {
    for (const one of document.querySelectorAll(`.${probe}`)) one.remove();
  }, PROBE);

describe("the driver's element handles", () => {
  afterEach(takeOutOfThePage);

  it("are dropped once their elements have left the page and another is found", async () => {
    await putInThePage();
    await $(`.${PROBE}`).getElement();
    expect(await $$(`.${PROBE}`).length).toBe(2);
    // Held while they are in the page, or the count below would say nothing.
    expect(await handlesHeld()).toBeGreaterThan(0);

    await takeOutOfThePage();
    await $("body").getElement();

    expect(await handlesHeld()).toBe(0);
  });

  it("are kept while their elements are in the page, however many are found after", async () => {
    await putInThePage();
    const one = await $(`.${PROBE}`).getElement();
    await $("body").getElement();
    await $$("body").getElements();

    expect(
      await browser.execute((el: HTMLElement) => el.textContent, one as unknown as HTMLElement),
    ).toBe(PROBE);
  });

  it("leave a removed element read as not displayed, so a wait for it to go ends", async () => {
    await putInThePage();
    const one = await $(`.${PROBE}`).getElement();
    await one.waitForDisplayed({ timeout: 10_000 });

    await takeOutOfThePage();
    await $("body").getElement();

    await one.waitForDisplayed({ reverse: true, timeout: 10_000 });
  });
});
