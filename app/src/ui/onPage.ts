// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Whether what is drawn stands on a settings page** (#2919), whose rows are laid out in the
 * page's columns (`settings/components.tsx`, which says so for all its page holds).
 *
 * A dialog, a popover and a menu are drawn elsewhere in the document, where none of the page's
 * styles reach, and React still hands them the contexts of where they were opened. So the two
 * places that draw them all, the dialog family's modal (`dialog/Dialog.tsx`) and the popover
 * family's surface (`popover/Popover.tsx`), say no for what is in them: a row in one is drawn the
 * same wherever it was opened from (#10937).
 */
import { createContext } from "react";

export const OnPage = createContext(false);
