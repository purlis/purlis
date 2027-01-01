# Amendment, 2027-01-01: the weekly count has a switch of its own in Settings (#10709)

Status: **proposed**, for the operator to accept by merging #10709's pull request. It builds the
switch that D-OB17c of [the weekly count's amendment](2026-10-05-the-weekly-count-carries-no-identifier.md)
left for later, and holds to what
[the Usage data amendment](2026-12-27-usage-data-goes-to-posthog-eu-after-a-yes.md) says of it:
changing one does not change the other.

An app opened from the Dock does not see a shell's `DO_NOT_TRACK`, so a person who opens purlis that
way had no plain way to opt out.

- **Settings › You › Usage data has a Weekly count switch.** Off, the update check never reads the
  weekly file. It reads the usual manifest, so updates still arrive.
- **It stays on for a person who changes nothing**, as V13 rules. The count sends no identifier, so
  it is not asked about.
- **It is no part of Usage data.** It stands on that page so that both are decided in one place. The
  two are kept in different files, and no act on one writes the other.
- **It is this machine's**, kept in `machine.json` (`weeklyOff`) beside the week last counted, and
  asked under that file's lock as the week is claimed. Only the window changes it: no link serves its
  commands, no command of the `purlis` binary names it, and a chat's sandbox denies writing the file.
- **`DO_NOT_TRACK` still wins.** Settings says that it is set whatever the switch says, and the switch
  can still be moved: what it says holds once the variable is gone.
- **Turning it off keeps the week last counted**, so turning it off and on again counts no week twice.
- **Where it cannot be read, nobody is counted**, as D-OB17b already has it: a store that cannot be
  read cannot be claimed in. A value purlis did not write reads as off.

## What this costs

- The estimate leaves out the machines that turned it off, as it does those with `DO_NOT_TRACK`. It
  cannot say how many they are.
- A store that reads and does not parse is replaced, and the switch is on again with it, as the
  update channel is back to stable.
