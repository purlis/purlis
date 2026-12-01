# The runner image's base is built on main and pinned by digest, 2026-11-29

Every build of the runner image ran `apt-get update && apt-get install …` against Ubuntu's
archive: the release's, and each CI job's that builds a test image of it (parity, Pool setup's run,
the operator's kind run). On 2026-11-29 the archive did not answer, and main went red twice in a
row from outside the code (runs 46242047198 and 46242796504, #8248), as the parity fixtures had
from Alpine's CDN the day before (#7983, ADR 0123 as amended 2026-11-28). Items 1 to 3 are
**decided in implementation, to be confirmed** (D-8248-1 to D-8248-3). Item 4 was decided in the
review of #8250, which found that the pin it first gave the release has no bound on its age
(D-8248-4), and was confirmed by the operator on 2026-11-29: a release takes current packages, CI takes the pin, and the steward lands each week's pin pull request once its checks are green.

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
3. **Every CI build is handed the pin.** Each CI job that builds a test image of the runner
   image, and `runner-image.yml`'s run of a pull request or by hand, is given `BASE=<the pin>`
   while the pin is current, and adds only the last stage, so no pull request's run and no CI job
   of main asks the archive for anything. `runner-image.yml`'s test build first verifies the
   base's provenance as `runner-image-base.yml`'s on `main`, on a GitHub-hosted runner; one that
   does not verify stops the build. A pin the base stage has moved past, or none, hands nothing
   in: the job builds the base itself, from the archive, and warns that it did. *D-8248-3.*
4. **A release takes the archive's packages of its day; only CI uses the pin.** The release's
   build of the runner image is handed no pin: it builds the `base` stage itself, from Ubuntu's
   archive, as before this amendment, so a released image carries the security fixes of the day
   it was released. The pin moves only when a person merges its pull request from
   `runner-image-base/pins`, so its age has no bound, and a release built on it could carry
   fixes of any age. A release whose build cannot reach the archive fails on that one cause, as
   every build of the apt layer does ("the Ubuntu archive is unreachable": `runner-image.yml`,
   `runner-image-base.yml`, `runner-image/build-here.sh`), and a failed runner image never holds
   back the desktop's release (ADR 0078, as amended 2026-10-21). The release's image keeps its
   own provenance and its SBOM, read from the pushed image, which lists the base's packages.
   Rejected: building the release on the pin, which takes the archive out of the release but
   ships packages as old as the last pin merged; and an `apt-get upgrade` of the security pocket
   on top of the pin, which brings the archive back into the release and adds an unpinned layer.
   *D-8248-4.*
