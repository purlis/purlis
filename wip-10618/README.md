Unfinished work of #10618's first part. This folder comes out before the pull request.

The tree holds stubs with their tests. The real code is here, never compiled yet:

1. `TMPDIR=$PWD/wip-10618 node wip-10618/lifetime.mjs` puts in `at_home.rs` and edits `hosting.rs`.
2. `TMPDIR=$PWD/wip-10618 node wip-10618/corestub.mjs real` puts in `homeprojects.rs` and the digest.

Against the stubs: the 6 host tests (`a_home_holds_its_projects`) were seen failing, each for its
own reason. The core tests (`homeprojects::`, `projectgate::`) were not yet: their fixtures were
changed to need no `.claude` folder, and that run was stopped.
Then: `every_named_limit` (new constants `FILE` and `VERSION`), `cargo fmt --all --check`, the PR.
