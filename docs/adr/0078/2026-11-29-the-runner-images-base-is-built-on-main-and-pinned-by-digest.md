# The runner image's base is built on main and pinned by digest, 2026-11-29

Every build of the runner image ran `apt-get update && apt-get install …` against Ubuntu's
archive: the release's, and each CI job's that builds a test image of it (parity, Pool setup's run,
the operator's kind run). On 2026-11-29 the archive did not answer, and main went red twice in a
row from outside the code (runs 46242047198 and 46242796504, #8248), as the parity fixtures had
from Alpine's CDN the day before (#7983, ADR 0123 as amended 2026-11-28). Items 1 to 4 are
**decided in implementation, to be confirmed** (D-8248-1 to D-8248-4).

1. **Two parts, and only the first asks the archive.** `runner-image/Dockerfile`'s `base` stage
   is the OS, its packages, `gh` and `glab`, and the image's user. Its last stage, `FROM ${BASE}`,
   is purlis's binary, its plugin, and the user, home and entrypoint the image runs with, and
   fetches nothing. `BASE` defaults to the `base` stage, so a build that is handed nothing builds
   the image whole, as before. Rejected: a second Dockerfile for the base, which every fallback
   would have had to build, tag and hand to the next build, on every kind of builder. *D-8248-1.*
2. **Built on main, pinned beside its source.** `runner-image-base.yml` builds the base for
   linux/amd64 and linux/arm64, each on a GitHub-hosted runner of that architecture, pushes both
   by digest under one index in `ghcr.io/purlis/purlis-runner-base` (a public package), checks it
   pulls without signing in, attests its SLSA build provenance, and pushes the new pin to
   `runner-image-base/pins` for a person to open and merge. `runner-image/base.json` holds the pin
   beside the digest of the Dockerfile's text through the `base` stage, in the shape of the parity
   fixtures' manifest, and `tools/fixture-images.mjs` reads both. It runs on a push that moves that
   text and each Monday whether or not it moved. A pull request builds it and pushes nothing.
   *D-8248-2.*
3. **Every build is handed the pin.** The release's build and each CI job's are given
   `BASE=<the pin>` while the pin is current, and add only the last stage, so no run of a pull
   request or of main asks the archive for anything. The release's build, and its pull request's,
   first verify the base's provenance as `runner-image-base.yml`'s on `main`, on a GitHub-hosted
   runner; one that does not verify stops the build. A pin the base stage has moved past, or none,
   hands nothing in: the job builds the base itself, from the archive, warns that it did, and a
   CI job whose apt could not reach the archive fails on that one cause ("the Ubuntu archive is
   unreachable", `runner-image/build-here.sh`). The release's image keeps its own provenance and
   its SBOM, read from the pushed image, which lists the base's packages as before. *D-8248-3.*
4. **The packages are a week old at most, not a day.** Before this, every build of main carried
   the archive's security fixes of that day. Now a released image carries those of the day its
   base was last built: each Monday's build, once its pin is merged, or the build of a change to
   the base. A fix that cannot wait is a run of `runner-image-base.yml` by hand on `main`, and its
   pin merged. Rejected: building the release's base from the archive and pinning only the CI
   builds', which keeps a release hostage to the archive and builds the shipped image from other
   bytes than the image its pull request tested. *D-8248-4.*
