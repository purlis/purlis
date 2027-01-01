# Amendment, 2026-12-31 (#11105): what scrolls in a dialog is a stop of the keyboard's

Amends [ADR 0104](../0104-the-window-is-built-from-component-families-on-react-aria-each-primitive-wrapped-once.md)
and its [dialog family](2026-10-22-the-dialog-family-and-the-top-layer.md).

**A body that scrolls is a Tab stop, in every dialog.** It was one only in an alert the app raises
and where a dialog asked for it (`reachableBody`), so text taller than the window could not be read
by the keyboard alone (WCAG 2.2, 2.1.1). The prop is gone: no dialog has a reason to say no. The
stop comes before the answers, is named by the title, and draws the window's own focus ring. A body
that fits is no stop. Text that fills the body and has the keyboard itself (`ReadingPane`) is that
stop in the body's place (`useBodyStop`), so there is one for it and not two.

**A box inside a dialog that scrolls by itself is a `ScrollBox`** (`app/src/ui/dialog/ScrollBox.tsx`),
which is a stop by the same rule, named for what it holds. A `List`, a `Table` and a field scroll by
keys of their own and need none. It is a component and not a search of the dialog for what scrolls,
because only the screen knows what to call it. It draws nothing of its own, so it has no parts for a
theme: its height, and that it scrolls, are the screen's class, as they were.

**A dialog never opens on such a stop.** What has the keyboard as it opens is what had it before:
its first field, else the first thing in it that does something; an alert's safe answer. Return on
the stop answers nothing, as it is no field.

**An alert dialog always says what describes it.** Its type asks for `description` or
`aria-describedby`, and `alsoDescribedBy` adds what in the body says what else is lost (WCAG 1.3.1).
