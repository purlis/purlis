# The operator image's CI builds take their certificates from the pinned runner base, 2026-11-30

The amendment of 2026-11-29 ([the runner image's base is built on main and pinned by
digest](2026-11-29-the-runner-images-base-is-built-on-main-and-pinned-by-digest.md)) took Ubuntu's
archive out of every CI build of the runner image. The cluster operator image's builds kept
asking it: `operator/Dockerfile` ran `apt-get update && apt-get install ca-certificates` in every
build. The archive did not answer again, and main's `Pool setup on Docker run (ubuntu-24.04)`
failed while building the operator's image (run 46421240189, at dc9a8dc2d:
`Failed to fetch http://security.ubuntu.com/ubuntu/dists/resolute-security/InRelease Unable to
connect`). An earlier merge-queue run, for #8420, timed out in the same step (#8026). This is
**decided in implementation, to be confirmed**.

1. **The certificates come two ways, and the image is otherwise the same.** The operator needs
   one file from the `ca-certificates` package, the CA bundle at
   `/etc/ssl/certs/ca-certificates.crt`, which rustls's native roots read. `operator/Dockerfile`
   takes `CERTIFICATES`, which names the stage the image is built on:
   - `archive`, the default, installs `ca-certificates` from the archive, as before this
     amendment.
   - `pinned` copies the bundle, and nothing else, out of `RUNNER_BASE`: the runner base
     `runner-image/base.json` pins by digest, which installs `ca-certificates` itself.

   Both ways start from the same `ubuntu:26.04` digest (and so the same C library), add the one
   binary, and run as user 65532. BuildKit builds only the stages the last one needs, so neither
   way builds the other's stage.
2. **Every CI build takes the pin.** The operator's kind run (`operator.yml`) and Pool setup's run
   (`ci.yml`, through `tests/kind-cluster/up.sh`) build through `operator/build-here.sh`. That
   script pulls the pin by digest (`tools/fixture-images.mjs … from runner-base --pull`) and builds
   with `CERTIFICATES=pinned`. A pull request's run of `operator-image.yml` takes the pin too, once
   its provenance verifies as `runner-image-base.yml`'s on `main`, as `runner-image.yml`'s does. A
   pull request that moves the pin runs `operator-image.yml`, so the new pin is built on before it
   merges. With no current pin, a build installs from the archive, warns that it did, and, if apt
   could not reach the archive, names that as the one cause.
3. **The published image installs its certificates on the day it is built.** `operator-image.yml`'s
   publishing run, called by `operator.yml` on a push to `main`, builds with
   `CERTIFICATES=archive`. This follows D-8248-4: a published image carries the bundle current
   when it was built, and its SBOM lists `ca-certificates`, which the `sbom` job of the publish
   asks of it. The image a pull request checks differs from the published one only in how its CA
   bundle arrived, and one of its checks depends on that:
   - `tools/operator-image-check.mjs` reads the image's config and starts its binary, the same
     on either stage.
   - The SBOM check asks for `pkg:deb/ubuntu/ca-certificates@` only of an image built from the
     archive. A pinned image copies the bundle and no dpkg entry, so syft lists no such package
     in it. The check reads which stage was built from the output of the step that chose it,
     not from the image.

**Rejected:**
- Building the operator image `FROM` the pinned runner base. Its C library is the same, but the
  base also carries git, the browser engine's libraries, gh and glab. CI's image would then be
  much larger than the published one and would differ from it in far more than the bundle.
- Copying the bundle into the published image too. The package would leave the image's SBOM, and
  the bundle would be as old as the last pin merged, which D-8248-4 refuses for a release.
