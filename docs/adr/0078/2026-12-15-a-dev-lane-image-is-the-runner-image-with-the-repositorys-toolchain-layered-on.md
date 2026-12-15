# A dev-lane image is the runner image with the repository's toolchain layered on, 2026-12-15

Remote probe 1b ran on docker-local's runner on 2026-12-14 (#9610). The runner had git, gh and
purlis, and no cargo, rustc, cc, node, npm or curl, so a lane there could not build purlis, or
install what it needed to. This is **decided in implementation, to be confirmed**.

1. **A separate image that a pool opts into.** `runner-image/dev.Dockerfile` is built `FROM`
   purlis's runner image, named by digest. It adds `build-essential`, `pkg-config`, `curl`, Rust
   and Node, and changes nothing else. It runs as the same user, has the same entrypoint and keeps
   the same contract. The runner image's base is not made larger.
2. **The versions follow the repository.** The build context is the repository's
   `rust-toolchain.toml`, and rustup installs the toolchain and components that file names. A
   Dependabot bump of the file needs no edit to the image. rustup-init and Node's release are
   pinned by version and SHA-256, as gh and glab are. The check refuses a Node whose major is not
   `.nvmrc`'s.
3. **A chat finds the toolchain through `PATH` alone.** A chat's environment is a keep-list
   (`chatenv.rs`) that holds `PATH` and `HOME` and not `RUSTUP_HOME`. So the toolchain's own
   `bin` is on `PATH` through `/usr/local/rust`, and rustup is removed once it has installed the
   toolchain. With a read-only root, a runner could not install another toolchain anyway.
4. **Caches are where the runner's home is.** `CARGO_HOME` is not set, so cargo's caches, a
   sandboxed chat's cache home and a clone's `target/` all sit on the runner's home volume, and a
   second build is incremental. No new store: they are the existing home volume and the cache
   homes of `sandbox/caches.rs`.
5. **Checked as a pool runs it.** On a pull request, `runner-image.yml` builds the dev-lane image
   on each architecture's candidate and runs the contract on it. Then
   `tools/runner-image-dev-check.sh` runs it confined as a pool's runner, with no network and with
   only `PATH` and `HOME`. A release's run does not build it, so the runner image a release names
   never waits on it.

6. **An exception to "no CI build asks the archive", until the image is published.** The
   amendment of 2026-11-29 holds that no pull request's run asks Ubuntu's archive. The dev-lane
   layer's build does ask it, and asks static.rust-lang.org and nodejs.org too. It runs only in
   `runner-image.yml`, on a pull request that touches the image, the toolchain file or `.nvmrc`,
   so an outage holds up those pull requests only, never main or a release. A build whose apt
   could not reach the archive names that as its one cause (`tools/fixture-images.mjs cause`).
   When the image is published, its toolchain layer becomes a base built on `main` and pinned
   by digest, as the runner's base is, and this exception ends.

**Not decided here:** publishing the image (its package, signature, provenance and a
`runnerDevImage` the update manifest names, so a pool follows it), offering it in Pool setup,
and sccache.

**Rejected:**
- Growing the runner image's base. Every pool would then carry about a gigabyte of compilers, as
  would every cluster runner and every chat's attack surface, for lanes that a few pools run.
- Copying Rust from the official `rust` image by digest. Its version would then follow
  Dependabot's bump of that image, not `rust-toolchain.toml`, and the two could drift.
- Keeping rustup's proxies with `RUSTUP_HOME` in the image's environment. A chat never sees that
  variable, so `cargo` would find no toolchain inside a chat even though the check passed.
- pnpm. purlis's app installs with npm from `package-lock.json`. Corepack, which ships with Node,
  can fetch pnpm for a project that names it.
