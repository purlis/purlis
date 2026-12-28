# Amended 2026-12-28: a bundle's own heads are commits, and a refused take keeps others' cuts

Amends §7 (code to the runner and back), after the amendments of 2026-12-19 (a first send is the
tip) and 2026-12-25 (held commits join only where their history is there). Issue #10490. The
session protocol does not change.

1. **What a bundle carries is held to the same rule as what it leaves out.** Item 2 of 2026-12-25
   moves no branch onto what is no commit, but only a ref the bundle did not carry was checked. git
   itself refuses a file or a folder under `refs/heads/` alone, so a bundle could leave a snapshot
   on the runner, or a runner's branch under `refs/remotes/<pool>/` on the desktop, at one. Now a
   bundle's objects are brought with no ref moved, each head it carries is checked to be a commit,
   and the refs then move all together or not at all. A move, both ways, checks the same before
   anything but its own scratch refs has moved. Such a bundle is refused as `not_allowed`, naming
   the ref.
2. **A refused take takes out of the `shallow` file only the lines it added.** Item 2 of 2026-12-19
   put the whole file back as it was. An update of the clone that cut a commit while the take was
   under way lost its line, and that commit's history then ended in one that is missing. The file
   is read again under `shallow.lock`, and every other line stays.
