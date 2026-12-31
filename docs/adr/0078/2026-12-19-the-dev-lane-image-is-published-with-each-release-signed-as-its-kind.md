# The dev-lane image is published with each release, signed as its kind, 2026-12-19

The amendment of 2026-12-15 left publishing the dev-lane image undecided (#9610). This is
**decided in implementation, to be confirmed**, as the plan on #9610 lays it out.

1. **Each release builds it, on its own runner image.** `release.yml` calls
   `runner-image-dev-lane.yml` with the line `runner-image.yml` handed back, once that image
   was checked, pushed, signed and checked from outside. The image is built on that line for
   amd64 and arm64, after its provenance verifies as `runner-image.yml`'s on the ref the release
   is from. So a dev-lane image is always of its release's version and its runner image's
   bytes.
2. **The runner image's package, under tags of its own.** It is pushed into
   `ghcr.io/purlis/purlis-runner`, which is public and is checked public before each push, as
   `dev-lane-sha-<commit>`, and `dev-lane` moves last, only forward, by those tags alone
   (`tools/image-registry.mjs order SHA dev-lane`). A new package would start private and
   would need someone to open it.
3. **Published as the runner image is.** It is built once into a file. It passes the contract
   and `tools/runner-image-dev-check.sh`. Only then is it pushed by digest, indexed, signed
   keyless by its own workflow, attested with provenance and an SBOM of each architecture, and
   pulled and checked with no sign-in.
4. **The manifest names it as `devLaneImage`, and its signature names its kind.** The release
   signs its line with the updater's key in the `release` environment, as the runner image's,
   with `file:dev-lane-image` in the trusted comment where the runner image's has
   `file:runner-image`. The app takes a line only under the key its signature names
   (`purlis_core::runnerimage::Kind`), so neither image can stand in for the other, though both
   are lines of one package. Every runner image signed since #2749 says `file:runner-image`, so
   no manifest an app reads changes meaning.
5. **It never holds a release back.** Nothing the desktop or the runner image waits on waits on
   it. Where it fails to build, check, publish or sign, or the app would not take its line,
   the manifest names none. `release-manifest` leaves such a line out with a warning rather
   than refusing the release, and the run's summary says which images the manifest names.

The exception in point 6 of the amendment of 2026-12-15 stands for a pull request's build. A
release's build asks Ubuntu's archive, as the release's runner image base does (#8248).

**Not decided here:** offering the image in Pool setup and a pool following it (PR 2 of the
plan on #9610), and sccache.

**Rejected:**
- A package of its own. It would start private, someone would have to open it, and a puller
  would need a second name.
- Building it inside `runner-image.yml`. Any failed job there fails the release's call, so the
  runner image would wait on it.
- Telling the two images apart by their tag. The manifest names lines by digest, and a tag is
  not signed.
