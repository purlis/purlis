# Amended (2027-01-02): closing a tab goes back to the one you came from (#11176)

The record said closing a tab brings forward the tab beside it in its own workspace. Where the
person came from was not kept, so a view opened from one chat and closed could leave another chat
in front, and what was typed next went to it.

**Closing the tab in front brings back the tab of its workspace that was in front most recently.**
Closing several walks back through them. Where no tab left there has been in front, it is the tab
beside it, as before. Closing a tab that is not in front moves nothing, and a close still never
leaves the workspace.

The same holds where the front tab goes because its program ended, or because it moved to another
window. A pane dragged into another tab brings that tab to the front, as before.

**The history is the window's own and is not recorded.** After a launch it starts at the tab in
front, so the first closes there go to the tab beside, until the person has moved between tabs.
Each window keeps its own. Closing a pane of a split is unchanged: the keyboard goes to the pane
that takes its space.
