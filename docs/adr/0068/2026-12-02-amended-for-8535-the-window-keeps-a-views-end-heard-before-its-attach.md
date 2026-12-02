# Amended for #8535, the window keeps a view's end heard before its attach, 2026-12-02

This adds to the 2026-12-01 amendment for #8488, which has the relay tell a view's end only after
that view's last byte, and keep an end the runner says before the attach's answer.

1. **The window keeps a `view_ended` it hears before it has the attach's answer, and applies it
   once the view is drawn.** A host may say a view ended before it answers `attach_view`: at once
   for a program that has already ended, on this machine's host as on a relayed runner. The
   window read the end, found no pane for the view yet, and dropped it, so the pane waited for an
   end that had come (#8535). It now keeps the view's number, and the pane registered for it is
   drawn as a view the host has ended: told so once its stream has drained. An end kept this way
   is let go of when the window closes the view before drawing it, when the link ends, or as the
   oldest past the most kept (D-8535-3). *D-8535-1, decided in implementation.*
2. **The window is right whichever order a view's end and its last byte reach it in.** It tells a
   pane its view ended only once both the host's end and the end of the view's current stream
   have come, as it already did for a view it was drawing; an end kept from before the attach
   joins that rule, so an end heard first never cuts off what its stream still carries. The relay
   holds the end behind the last byte (#8488), but the window does not count on it. This is the
   window's side of what #8594's D-8488-5 asks of the relay, and agrees with it. *D-8535-2,
   decided in implementation.*
3. **At most `MOST_EARLY_VIEW_ENDS` (1024) such ends are kept for a link**, and one more lets the
   oldest go, so an end whose attach's answer is still on its way is kept. A host numbers each
   view of a link once and in order, so a kept end never ends a later view and the lowest number
   is the oldest. What is left in it is only the end of a view never drawn: one the window closed
   just before its answer came, or one whose watch failed after the answer. *D-8535-3, decided in
   implementation.*
