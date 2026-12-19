# Amended 2026-12-16: the desktop's kept bundles are no chat's

*Built by E4 (#9356) of the code-to-runners effort (#9337), under its decisions D6 and D10.* The
amendment of 2026-12-15 (the runner's code store is no chat's) adds `<data>/code-store/` to the
folders the second class always denies. This one adds one more:

- **`<app data>/code-kept/`**, the bundles the desktop keeps of sends that did not land, with
  everything below it, denied to every chat, reading and writing, in every harness, under every
  spelling of the app's identifier, **held before the folder exists**.

*Why:* a kept bundle is sent to a runner as this project's code. A chat that wrote one, with its
record, would choose what a runner's clone holds; one that read one would read another project's
code.
