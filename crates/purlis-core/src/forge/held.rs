// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The held acts' forge adapters** (one login F2; ADR 0128 D8): [`HeldForge`] for GitHub and for
//! GitLab, over REST, **always as the person**: the transport they are built on carries the
//! person's sign-in ([`CredentialTokens`]), never a chat's.
//!
//! | Act | GitHub | GitLab |
//! |---|---|---|
//! | tag | `POST git/refs` (`refs/tags/<name>` at the commit): a tag that exists is a 422, never moved | `POST repository/tags` with `ref` the commit |
//! | release | `POST releases` with `tag_name` and **no `target_commitish`** | `POST releases` with `tag_name` and no `ref` |
//! | CI-file push | blobs, a tree on the base's tree, **one commit whose parent is the base**, then `PATCH git/refs/heads/<branch>` with `force: false` (the lease: a branch that moved is no fast-forward and is refused) or `POST git/refs` for a branch that is not there | `POST repository/commits` with `actions`; the branch's tip is read right before and again after, and a branch that moved is said |
//! | fork | `POST forks` with no organization | `POST fork` with no namespace |
//!
//! **A push through the API is one commit** whose tree is the tip's and whose parent is the base:
//! the commits between are not sent, and its id is not the tip's. The ask showed the tip's changes
//! against the base, and this makes exactly those. ([`TipFiles`] reads them from the clone.)
//!
//! **GitHub's push uses the second credential** ([`WorkflowTransports`]) for every call it makes,
//! because a tree that changes a workflow needs the `workflow` scope. **Seam "G"**: slice G's
//! `accounts::workflow` becomes a [`WorkflowTransports`] when it lands; until then the app builds
//! none, and a held CI-file push on GitHub is asked but its press pushes nothing, saying
//! [`NoWorkflowCredential`]'s sentence (#8265).
//!
//! **Tier** (ADR 0069): nothing is stored here.
//!
//! [`NoWorkflowCredential`]: crate::heldact::NoWorkflowCredential

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use base64::Engine as _;
use secrecy::SecretString;
use serde_json::Value;

use super::credential::CredentialSource;
use super::gitlab::lock::{PAGES, PER_PAGE, group_of, groups_from_the_top, next_page, x_next_page};
use super::http::TokenSource;
use super::transport::{Call, Field, Method, NoAnswer, Reply, Transport};
use super::{Forge, ForgeError, Kind, LIST_TIMEOUT, quote};
use crate::heldact::{Forked, HeldForge, PushError, TagName, TipChange, TipFiles, valid_rev};
use crate::mergehold::{Base, HeadSha, Repo};
use crate::secrets::keyring::Secret;

/// **The person's sign-in as a [`TokenSource`]**: read from the credential source for each
/// request, so a renewal is picked up and nothing is held.
pub struct CredentialTokens {
    host: String,
    source: Arc<dyn CredentialSource>,
}

impl CredentialTokens {
    pub fn new(host: &str, source: Arc<dyn CredentialSource>) -> CredentialTokens {
        CredentialTokens {
            host: host.to_owned(),
            source,
        }
    }
}

impl TokenSource for CredentialTokens {
    fn token(&self) -> Result<SecretString, ForgeError> {
        self.source
            .credential_for(&self.host)
            .map(|credential| credential.token().clone())
            .map_err(|why| ForgeError::of(super::Failure::Auth, why.to_string()))
    }
}

/// **A transport that carries the second credential** for one push. A seam: slice G's workflow
/// account makes the real one, through the resolver like every native transport
/// (`only_the_resolver_builds_the_native_transport`).
pub trait WorkflowTransports: Send + Sync {
    fn with(&self, forge: &Forge, secret: &Secret) -> Result<Arc<dyn Transport>, String>;
}

/// **The held-act forge for `forge`**, as the person: `person` is the native transport the resolver
/// built with the person's sign-in ([`CredentialTokens`] is the token source it gives it). `files`
/// reads a held push's changes from the quarantine. `chat` is the id of the chat whose ask this
/// forge reads and performs, when it is one: each write it makes is listed in the forge-write log
/// as the window's, with that chat ([`super::writelog`], #741).
pub fn held_forge(
    forge: Forge,
    person: Arc<dyn Transport>,
    files: Arc<dyn TipFiles>,
    workflow: Arc<dyn WorkflowTransports>,
    chat: Option<String>,
) -> Box<dyn HeldForge> {
    let rest = Rest {
        forge: forge.clone(),
        person,
        files,
        workflow,
        chat,
    };
    match forge.kind {
        Kind::GitHub => Box::new(GitHubHeld(rest)),
        Kind::GitLab => Box::new(GitLabHeld(rest)),
    }
}

struct Rest {
    forge: Forge,
    person: Arc<dyn Transport>,
    files: Arc<dyn TipFiles>,
    workflow: Arc<dyn WorkflowTransports>,
    /// The chat whose ask this is, for the forge-write log.
    chat: Option<String>,
}

/// An answer: its JSON, or `None` for a 404.
type Answer = Result<Option<Value>, String>;

impl Rest {
    fn kind(&self) -> Kind {
        self.forge.kind
    }

    /// Every call a held act makes passes here: a write is listed in the forge-write log, as the
    /// window's, since the person pressed it.
    fn send(&self, over: &dyn Transport, call: &Call) -> Answer {
        let reply = super::writelog::send_listed(
            over,
            &self.forge,
            call,
            super::writelog::WINDOW,
            self.chat.as_deref(),
        )
        .map_err(|why| why.said().to_owned())?;
        if reply.ok() {
            return Ok(Some(json_of(&reply)));
        }
        if not_there(&reply) {
            return Ok(None);
        }
        Err(reply.said(self.kind()))
    }

    /// A read that must answer.
    fn get(&self, over: &dyn Transport, path: &str, doing: &str) -> Result<Value, String> {
        self.send(over, &Call::get(path, LIST_TIMEOUT))?
            .ok_or_else(|| format!("{doing}: the forge has no such thing"))
    }

    /// A read where there being nothing is an answer.
    fn find(&self, over: &dyn Transport, path: &str) -> Answer {
        self.send(over, &Call::get(path, LIST_TIMEOUT))
    }

    fn write(
        &self,
        over: &dyn Transport,
        method: Method,
        path: &str,
        fields: Vec<Field>,
        doing: &str,
    ) -> Result<Value, String> {
        self.send(over, &Call::write(method, path, fields))?
            .ok_or_else(|| format!("{doing}: the forge has no such thing"))
    }

    fn person(&self) -> &dyn Transport {
        self.person.as_ref()
    }

    /// **Every entry of the GitLab list at `path`**, a page at a time, to where GitLab's
    /// `x-next-page` says it ends ([`next_page`], #10046): never a page shorter than the one
    /// asked, which a host may serve, and never a full page with nothing said. A failed read,
    /// an answer that is no list and a list longer than [`PAGES`] pages are errors.
    fn gitlab_pages(
        &self,
        over: &dyn Transport,
        path: &str,
        doing: &str,
    ) -> Result<Vec<Value>, String> {
        let mut all = Vec::new();
        for page in 1..=PAGES + 1 {
            let call = Call::get(
                format!("{path}?per_page={PER_PAGE}&page={page}"),
                LIST_TIMEOUT,
            );
            let reply = super::writelog::send_listed(
                over,
                &self.forge,
                &call,
                super::writelog::WINDOW,
                self.chat.as_deref(),
            )
            .map_err(|why| why.said().to_owned())?;
            if !reply.ok() {
                return Err(format!("{doing}: {}", reply.said(self.kind())));
            }
            let Value::Array(entries) = json_of(&reply) else {
                return Err(format!("{doing}: the forge's answer is not a list"));
            };
            let ends = next_page(x_next_page(&reply.headers), page, entries.len())
                .map_err(|why| format!("{doing}: {why}"))?;
            if page > PAGES && !entries.is_empty() {
                break;
            }
            all.extend(entries);
            if ends {
                return Ok(all);
            }
        }
        Err(format!(
            "{doing}: GitLab listed more than {PAGES} pages, more than purlis reads"
        ))
    }
}

fn json_of(reply: &Reply) -> Value {
    serde_json::from_str(&reply.out).unwrap_or(Value::Null)
}

/// Whether the forge answered that the thing asked is not there: a `404`, the transport's status
/// where it saw one, else the one said last on its line after the forge's message (#10261), never
/// one a message quotes, nor the CLI's bare `HTTP 404` (#10346).
fn not_there(reply: &Reply) -> bool {
    reply.refused_in_words() == Some(404)
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn sha_in(value: &Value, what: &str) -> Result<HeadSha, String> {
    let said = value.as_str().unwrap_or_default();
    HeadSha::try_from(said).map_err(|_| format!("the forge gave no commit for {what}"))
}

/// **The tips of the branches of `listed` that `protected` keeps**, each the commit `tip` names:
/// one the forge gave no commit for is an error, as is a reply that is no list.
fn tips_of(
    listed: &Value,
    tip: impl Fn(&Value) -> &Value,
    protected: impl Fn(&Value) -> bool,
) -> Result<Vec<HeadSha>, String> {
    let branches = listed
        .as_array()
        .ok_or_else(|| "the forge's list of branches is not a list".to_owned())?;
    branches
        .iter()
        .filter(|branch| protected(branch))
        .map(|branch| sha_in(tip(branch), "a protected branch"))
        .collect()
}

/// **Whether GitLab's protected-branch wildcard `pattern` covers `branch`**: each `*` stands for
/// any run of characters, slashes included, and every other character for itself.
pub(crate) fn wildcard_matches(pattern: &str, branch: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = branch.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        // No `*`: the name itself.
        return rest.is_empty();
    };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

/// **Whether GitLab's protected branch `rules` stop a direct push to `branch`, and its making**
/// (#8728, #8737): a rule of its own exact name lets only maintainers (40) or no one (0) push and
/// merge, by role alone, never a named user, group or deploy key. Merging counts because a user
/// allowed to merge may create the protected branch through the API, as deleting and making a
/// branch again does on GitHub. Its unprotect levels, where the rule lists them (Premium; absent,
/// GitLab keeps unprotecting to maintainers), are held to the same, since lifting the rule lets
/// anyone allowed to push. Where several rules match a branch GitLab grants the most permissive,
/// so a wildcard rule that matches it decides against it, whatever that rule allows: a chat's new
/// branch may match the same wildcard. A rule with no name, or no push or merge levels, says no.
/// `rules` are the project's and its groups' together (#10188): where several of them carry the
/// branch's own name, as a project's and a group's may, each must keep it.
fn gitlab_stops_a_push(rules: &[Value], branch: &str) -> bool {
    let mut own = Vec::new();
    for rule in rules {
        let Some(name) = text(rule, "name") else {
            return false;
        };
        if name == branch {
            own.push(rule);
        } else if name.contains('*') && wildcard_matches(name, branch) {
            return false;
        }
    }
    !own.is_empty() && own.into_iter().all(gitlab_rule_keeps)
}

/// The keys of a GitLab access level that grant nothing: its id, its role and the role's name.
pub(super) const GITLAB_LEVEL_KEYS: [&str; 3] = ["id", "access_level", "access_level_description"];

/// Whether one protected branch `rule` keeps a push, a merge and its lifting to maintainers or
/// no one, by role alone ([`gitlab_stops_a_push`]). A level vouches by its role only: every key
/// of it but [`GITLAB_LEVEL_KEYS`] must be absent or null (#10209), so a grant key GitLab adds
/// later (a custom role, say) never vouches, as a named user, group or deploy key does not.
fn gitlab_rule_keeps(rule: &Value) -> bool {
    let kept = |levels: &Vec<Value>| {
        levels.iter().all(|level| {
            matches!(level["access_level"].as_u64(), Some(0 | 40))
                && level.as_object().is_some_and(|keys| {
                    keys.iter().all(|(key, value)| {
                        GITLAB_LEVEL_KEYS.contains(&key.as_str()) || value.is_null()
                    })
                })
        })
    };
    let listed = |key: &str| {
        rule[key]
            .as_array()
            .is_some_and(|levels| !levels.is_empty() && kept(levels))
    };
    listed("push_access_levels")
        && listed("merge_access_levels")
        && (rule["unprotect_access_levels"].is_null()
            || rule["unprotect_access_levels"].as_array().is_some_and(kept))
}

/// **A ref name that is safe in a path**, by `git check-ref-format`'s rules: a branch is a chat's
/// words, `quoted_path` keeps its slashes, and a `..` segment would walk the request out of the
/// repository's `git/refs` to another route.
fn ref_name(name: &str) -> Result<(), String> {
    if valid_rev(name) {
        Ok(())
    } else {
        Err("the branch's name is not a name git allows, so nothing was sent".to_owned())
    }
}

/// A path's segments, each quoted: a branch's slashes stay slashes. Only for a name [`ref_name`]
/// has passed.
pub(super) fn quoted_path(name: &str) -> String {
    name.split('/').map(quote).collect::<Vec<_>>().join("/")
}

// ---------------------------------------------------------------------------------------
// GitHub                                                                                  #
// ---------------------------------------------------------------------------------------

struct GitHubHeld(Rest);

impl GitHubHeld {
    fn repo_path(repo: &Repo) -> String {
        format!("repos/{}", quoted_path(repo.as_str()))
    }

    /// **Whether `branch`'s rules stop a direct push, and its making** (#8728): rulesets that
    /// require a pull request (`pull_request`) or restrict updates (`update`), **and** restrict
    /// creations (`creation`), each of them naming the branch ([`Self::names_the_branch`]); or
    /// classic protection that restricts who pushes **and** blocks creations (`block_creations`).
    /// Protection against deletion or force pushes, or one that only requires checks, does not
    /// stop a push: a chat could still push the branch's content.
    /// Nor is stopping a push enough. A chat may make a branch under a pattern while its CI files
    /// equal `main`'s, and a branch deleted and made again under its old name keeps the rules of
    /// the old one. Only a rule against creating it keeps the branch one the person made.
    /// Fails closed: a name git does not allow, rules the forge does not show (an error, a missing
    /// permission) or that are no list, and classic protection it does not show, all say no.
    fn stops_a_push(&self, repo: &Repo, branch: &str) -> bool {
        if ref_name(branch).is_err() {
            return false;
        }
        let at = quoted_path(branch);
        let rules = format!("{}/rules/branches/{at}?per_page=100", Self::repo_path(repo));
        let Ok(Some(rules)) = self.0.find(self.0.person(), &rules) else {
            return false;
        };
        let Some(rules) = rules.as_array() else {
            return false;
        };
        // One read of each ruleset, and none for a rule that could not count.
        let mut named = HashMap::new();
        let mut has = |kinds: &[&str]| {
            rules.iter().any(|rule| {
                text(rule, "type").is_some_and(|kind| kinds.contains(&kind))
                    && rule["ruleset_id"].as_u64().is_some_and(|id| {
                        *named
                            .entry(id)
                            .or_insert_with(|| self.names_the_branch(repo, id, branch))
                    })
            })
        };
        if has(&["pull_request", "update"]) && has(&["creation"]) {
            return true;
        }
        let classic = format!("{}/branches/{at}/protection", Self::repo_path(repo));
        match self.0.find(self.0.person(), &classic) {
            Ok(Some(protection)) => {
                protection["restrictions"].is_object()
                    && protection["block_creations"]["enabled"].as_bool() == Some(true)
            }
            _ => false,
        }
    }

    /// **Whether ruleset `id` targets `branch` by its own name** (#8735): `refs/heads/<branch>`
    /// spelled out in its `ref_name` condition's `include`, and not in its `exclude`.
    /// `rules/branches/<b>` has already applied the conditions, patterns and exclusions
    /// included, but does not say whether a `~ALL` or `release/*` pattern is what matched. The
    /// repository's route also gives an organization's ruleset. A ruleset the forge does not
    /// show, or shows without both lists, names nothing.
    fn names_the_branch(&self, repo: &Repo, id: u64, branch: &str) -> bool {
        let path = format!("{}/rulesets/{id}", Self::repo_path(repo));
        let Ok(Some(ruleset)) = self.0.find(self.0.person(), &path) else {
            return false;
        };
        let name = format!("refs/heads/{branch}");
        let lists = |key: &str| {
            ruleset["conditions"]["ref_name"][key]
                .as_array()
                .map(|refs| refs.iter().any(|r| r.as_str() == Some(name.as_str())))
        };
        lists("include") == Some(true) && lists("exclude") == Some(false)
    }

    fn repo_record(&self, repo: &Repo) -> Result<Value, String> {
        self.0.get(
            self.0.person(),
            &Self::repo_path(repo),
            &format!("reading {}", repo.as_str()),
        )
    }

    /// The commit a ref of `kind` (`heads` or `tags`) names, or `None` where there is no such ref.
    /// An annotated tag is followed to the commit it tags.
    fn ref_commit(
        &self,
        over: &dyn Transport,
        repo: &Repo,
        kind: &str,
        name: &str,
    ) -> Result<Option<HeadSha>, String> {
        ref_name(name)?;
        let path = format!(
            "{}/git/ref/{kind}/{}",
            Self::repo_path(repo),
            quoted_path(name)
        );
        let Some(record) = self.0.find(over, &path)? else {
            return Ok(None);
        };
        let object = &record["object"];
        let sha = sha_in(&object["sha"], name)?;
        if object["type"].as_str() == Some("tag") {
            let tag = self.0.get(
                over,
                &format!("{}/git/tags/{}", Self::repo_path(repo), sha.as_str()),
                "reading the tag",
            )?;
            return sha_in(&tag["object"]["sha"], name).map(Some);
        }
        Ok(Some(sha))
    }

    /// The push, as the transport `over` carries it.
    fn push(
        &self,
        over: &Watching,
        repo: &Repo,
        branch: &Base,
        tip: &HeadSha,
        base: &HeadSha,
        new_branch: bool,
    ) -> Result<HeadSha, PushError> {
        ref_name(branch.as_str()).map_err(PushError::NotSent)?;
        let path = Self::repo_path(repo);
        // The lease, read before anything is sent: the branch must be where the ask showed it (or
        // not be there at all). A forge's non-forced update accepts any fast-forward of the
        // branch's *current* tip, so a branch rewound to an ancestor of the base would take the
        // commit, and this refuses that.
        let now = self.ref_commit(over, repo, "heads", branch.as_str())?;
        match (new_branch, &now) {
            (false, Some(at)) if at == base => {}
            (false, _) => {
                return Err(PushError::NotSent(format!(
                    "the branch is no longer at {}, so nothing was pushed",
                    &base.as_str()[..12]
                )));
            }
            (true, Some(_)) => {
                return Err(PushError::NotSent(
                    "the branch exists now, so nothing was pushed".to_owned(),
                ));
            }
            (true, None) => {}
        }
        let parent = base.clone();
        // purlis's own reads: a refusal here is purlis's, and the forge was asked nothing (#8275).
        let changes = self
            .0
            .files
            .changes(&parent, tip)
            .map_err(PushError::NotSent)?;
        if changes.is_empty() {
            return Err(PushError::NotSent(
                "the tip changes nothing against the base".to_owned(),
            ));
        }
        let message = self.0.files.message(tip).map_err(PushError::NotSent)?;
        let base_commit = self.0.get(
            over,
            &format!("{path}/git/commits/{}", parent.as_str()),
            "reading the base commit",
        )?;
        let base_tree = base_commit["tree"]["sha"]
            .as_str()
            .ok_or_else(|| "the forge gave no tree for the base".to_owned())?
            .to_owned();
        let mut tree_fields = vec![Field::text("base_tree", &base_tree)];
        for change in &changes {
            tree_fields.extend(self.tree_entry(over, &path, change)?);
        }
        let tree = self.0.write(
            over,
            Method::Post,
            &format!("{path}/git/trees"),
            tree_fields,
            "making the tree",
        )?;
        let tree = tree["sha"]
            .as_str()
            .ok_or_else(|| "the forge gave no tree".to_owned())?;
        let commit = self.0.write(
            over,
            Method::Post,
            &format!("{path}/git/commits"),
            vec![
                Field::text("message", &message),
                Field::text("tree", tree),
                Field::text("parents[]", parent.as_str()),
            ],
            "making the commit",
        )?;
        let commit = commit["sha"]
            .as_str()
            .ok_or_else(|| "the forge gave no commit".to_owned())?;
        let published = HeadSha::try_from(commit)
            .map_err(|_| "the forge named the commit it made oddly".to_owned())?;
        over.moving();
        match new_branch {
            // The lease: not forced, so a branch that is no longer at the base is no fast-forward.
            false => self.0.write(
                over,
                Method::Patch,
                &format!("{path}/git/refs/heads/{}", quoted_path(branch.as_str())),
                vec![Field::text("sha", commit), Field::typed("force", "false")],
                "moving the branch",
            ),
            // A branch that was not there: creating it is refused if it is now.
            true => self.0.write(
                over,
                Method::Post,
                &format!("{path}/git/refs"),
                vec![
                    Field::text("ref", &format!("refs/heads/{}", branch.as_str())),
                    Field::text("sha", commit),
                ],
                "making the branch",
            ),
        }
        .map(|_| published)
        .map_err(PushError::from)
    }

    fn tree_entry(
        &self,
        over: &dyn Transport,
        path: &str,
        change: &TipChange,
    ) -> Result<Vec<Field>, String> {
        let mut entry = vec![
            Field::text("tree[][path]", &change.path),
            Field::text(
                "tree[][mode]",
                if change.executable {
                    "100755"
                } else {
                    "100644"
                },
            ),
            Field::text("tree[][type]", "blob"),
        ];
        match &change.content {
            None => entry.push(Field::typed("tree[][sha]", "null")),
            Some(content) => {
                let blob = self.0.write(
                    over,
                    Method::Post,
                    &format!("{path}/git/blobs"),
                    vec![
                        Field::text(
                            "content",
                            &base64::engine::general_purpose::STANDARD.encode(content),
                        ),
                        Field::text("encoding", "base64"),
                    ],
                    "making a file",
                )?;
                let sha = blob["sha"]
                    .as_str()
                    .ok_or_else(|| "the forge gave no blob".to_owned())?;
                entry.push(Field::text("tree[][sha]", sha));
            }
        }
        Ok(entry)
    }
}

impl HeldForge for GitHubHeld {
    fn kind(&self) -> Kind {
        Kind::GitHub
    }

    fn host(&self) -> String {
        self.0.forge.host.clone()
    }

    fn rev_commit(&self, repo: &Repo, rev: &str) -> Result<HeadSha, String> {
        if !valid_rev(rev) {
            return Err("that is not a commit id or a ref name".to_owned());
        }
        // The whole rev is one path segment: a slash in it never becomes another route.
        let record = self.0.get(
            self.0.person(),
            &format!("{}/commits/{}", Self::repo_path(repo), quote(rev)),
            &format!("reading {rev}"),
        )?;
        sha_in(&record["sha"], rev)
    }

    fn default_branch(&self, repo: &Repo) -> Result<(Base, HeadSha), String> {
        let record = self.repo_record(repo)?;
        let name = text(&record, "default_branch")
            .ok_or_else(|| "the forge named no default branch".to_owned())?;
        let base =
            Base::try_from(name).map_err(|_| "the default branch's name is odd".to_owned())?;
        let tip = self
            .ref_commit(self.0.person(), repo, "heads", name)?
            .ok_or_else(|| "the default branch has no tip".to_owned())?;
        Ok((base, tip))
    }

    fn branch_tip(&self, repo: &Repo, branch: &Base) -> Result<Option<HeadSha>, String> {
        self.ref_commit(self.0.person(), repo, "heads", branch.as_str())
    }

    fn on_branch(&self, repo: &Repo, branch: &Base, commit: &HeadSha) -> Result<bool, String> {
        // Compared as the commit then the branch: the branch is ahead of, or at, the commit
        // exactly where the commit is reachable from it.
        ref_name(branch.as_str())?;
        let path = format!(
            "{}/compare/{}...{}?per_page=1",
            Self::repo_path(repo),
            commit.as_str(),
            quoted_path(branch.as_str())
        );
        let record = self.0.get(self.0.person(), &path, "comparing")?;
        Ok(matches!(
            record["status"].as_str(),
            Some("ahead" | "identical")
        ))
    }

    fn tag_at(&self, repo: &Repo, name: &TagName) -> Result<Option<HeadSha>, String> {
        self.ref_commit(self.0.person(), repo, "tags", name.as_str())
    }

    fn ci_config_path(&self, _: &Repo) -> Result<Option<String>, String> {
        // GitHub's CI files are by convention only: `.github/workflows` and its kin.
        Ok(None)
    }

    fn protected_tips(&self, repo: &Repo) -> Result<Vec<HeadSha>, String> {
        // `protected=true` lists every branch any branch protection or ruleset covers, a `~ALL`
        // or `release/*` pattern's included: only the candidates, each then read for its rules.
        let path = format!(
            "{}/branches?protected=true&per_page=100",
            Self::repo_path(repo)
        );
        let listed = self
            .0
            .get(self.0.person(), &path, "reading the protected branches")?;
        tips_of(
            &listed,
            |branch| &branch["commit"]["sha"],
            |branch| text(branch, "name").is_some_and(|name| self.stops_a_push(repo, name)),
        )
    }

    fn source_id(&self, repo: &Repo) -> Result<String, String> {
        let record = self.repo_record(repo)?;
        record["id"]
            .as_u64()
            .map(|id| id.to_string())
            .ok_or_else(|| "the forge gave the repo no id".to_owned())
    }

    fn account(&self) -> Result<String, String> {
        let record = self
            .0
            .get(self.0.person(), "user", "reading who is signed in")?;
        text(&record, "login")
            .map(str::to_owned)
            .ok_or_else(|| "the forge named no account".to_owned())
    }

    fn may_fork(&self, repo: &Repo) -> Result<bool, String> {
        let record = self.repo_record(repo)?;
        Ok(record["allow_forking"].as_bool() != Some(false))
    }

    fn create_tag(&self, repo: &Repo, name: &TagName, at: &HeadSha) -> Result<(), String> {
        self.0
            .write(
                self.0.person(),
                Method::Post,
                &format!("{}/git/refs", Self::repo_path(repo)),
                vec![
                    Field::text("ref", &format!("refs/tags/{}", name.as_str())),
                    Field::text("sha", at.as_str()),
                ],
                "making the tag",
            )
            .map(|_| ())
    }

    fn create_release(
        &self,
        repo: &Repo,
        tag: &TagName,
        title: &str,
        notes: &str,
        draft: bool,
        prerelease: bool,
    ) -> Result<(), String> {
        // No `target_commitish`: the tag is the only thing the release names.
        self.0
            .write(
                self.0.person(),
                Method::Post,
                &format!("{}/releases", Self::repo_path(repo)),
                vec![
                    Field::text("tag_name", tag.as_str()),
                    Field::text("name", title),
                    Field::text("body", notes),
                    Field::typed("draft", &draft.to_string()),
                    Field::typed("prerelease", &prerelease.to_string()),
                ],
                "making the release",
            )
            .map(|_| ())
    }

    fn make_fork(&self, source: &Repo, source_id: &str) -> Result<Forked, String> {
        // GitHub forks by name: the repo must still be the one the ask showed (a name can be
        // renamed or taken over between the ask and the press).
        if self.source_id(source)? != source_id {
            return Err("the repo is not the one the ask showed (its id differs)".to_owned());
        }
        let record = self.0.write(
            self.0.person(),
            Method::Post,
            &format!("{}/forks", Self::repo_path(source)),
            Vec::new(),
            "making the fork",
        )?;
        let path = text(&record, "full_name")
            .ok_or_else(|| "the forge named no fork".to_owned())?
            .to_owned();
        let id = record["id"]
            .as_u64()
            .map(|id| id.to_string())
            .unwrap_or_default();
        Ok(Forked { path, id })
    }

    fn push_tip(
        &self,
        repo: &Repo,
        branch: &Base,
        tip: &HeadSha,
        base: &HeadSha,
        new_branch: bool,
        workflow: Option<&Secret>,
    ) -> Result<HeadSha, PushError> {
        let Some(secret) = workflow else {
            return Err(
                "a push to GitHub that changes CI files needs the second sign-in"
                    .to_owned()
                    .into(),
            );
        };
        let over = Watching::over(self.0.workflow.with(&self.0.forge, secret)?);
        match self.push(&over, repo, branch, tip, base, new_branch) {
            Ok(published) => Ok(published),
            // A 401 on the second token is the forge ending it: it says so with the status, not
            // with words, and the status is what decides (nothing here reads a message).
            Err(PushError::Failed(said)) if over.refused() => {
                Err(PushError::SecondSignInRefused(said))
            }
            // What purlis refused to send keeps its own words: the forge was asked nothing.
            Err(PushError::Failed(said)) => Err(over.failed(said)),
            Err(why) => Err(why),
        }
    }
}

/// **A transport that watches one push's calls** (#7691), told apart by the status and by
/// whether an answer came at all, never by the forge's words: whether the forge answered 401 to
/// anything it carried (the second token's refusal), and how its last call went, so a push that
/// failed says whether pressing again may work.
struct Watching {
    inner: Arc<dyn Transport>,
    refused: AtomicBool,
    /// Set just before the call that moves the branch: the one whose outcome may be unknown.
    moving: AtomicBool,
    /// How the last call went: [`ANSWERED`], [`NOT_TAKEN`] or [`LOST`].
    last: AtomicU8,
}

/// The forge answered, yes or no: what it said stands.
const ANSWERED: u8 = 0;
/// The forge did not take the call (a rate limit, a request held back): nothing it did changed.
const NOT_TAKEN: u8 = 1;
/// The forge may or may not have done it: no HTTP answer at all, or a server error.
const LOST: u8 = 2;

impl Watching {
    fn over(inner: Arc<dyn Transport>) -> Watching {
        Watching {
            inner,
            refused: AtomicBool::new(false),
            moving: AtomicBool::new(false),
            last: AtomicU8::new(ANSWERED),
        }
    }

    fn refused(&self) -> bool {
        self.refused.load(Ordering::Relaxed)
    }

    /// The next call moves the branch.
    fn moving(&self) {
        self.moving.store(true, Ordering::Relaxed);
    }

    /// **A failed push, in `said`'s words, as what pressing again could do**: nothing was taken
    /// and it may work ([`PushError::Again`]), the branch may have moved ([`PushError::Unknown`]),
    /// or the forge's answer stands ([`PushError::Failed`]).
    fn failed(&self, said: String) -> PushError {
        match (
            self.last.load(Ordering::Relaxed),
            self.moving.load(Ordering::Relaxed),
        ) {
            (LOST, true) => PushError::Unknown(said),
            (LOST | NOT_TAKEN, _) => PushError::Again(said),
            _ => PushError::Failed(said),
        }
    }
}

impl Transport for Watching {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let reply = match self.inner.send(forge, call) {
            Ok(reply) => reply,
            Err(why) => {
                // `Http` says every timeout, reset, DNS or TLS error as `Missing` (#8254): no
                // HTTP answer came, so the forge may have done it. A call never sent (`Unsent`) is
                // lost too, which is no worse: before the branch moves it waits, and on the move
                // it is checked. Only a call purlis itself refused is a definite no.
                let last = match &why {
                    NoAnswer::Timeout(_) | NoAnswer::Missing(_) | NoAnswer::Unsent(_) => LOST,
                    NoAnswer::HeldBack { .. } => NOT_TAKEN,
                    NoAnswer::Refused(_) => ANSWERED,
                };
                self.last.store(last, Ordering::Relaxed);
                return Err(why);
            }
        };
        if reply.status == Some(401) {
            self.refused.store(true, Ordering::Relaxed);
        }
        let last = match (reply.status, reply.failure()) {
            (Some(500..), _) => LOST,
            (Some(429), _) | (_, super::Failure::RateLimited { .. }) => NOT_TAKEN,
            _ => ANSWERED,
        };
        self.last.store(last, Ordering::Relaxed);
        Ok(reply)
    }

    fn check_auth(&self, forge: &Forge) -> Result<(), ForgeError> {
        self.inner.check_auth(forge)
    }
}

// ---------------------------------------------------------------------------------------
// GitLab                                                                                  #
// ---------------------------------------------------------------------------------------

struct GitLabHeld(Rest);

impl GitLabHeld {
    fn project(repo: &Repo) -> String {
        format!("projects/{}", quote(repo.as_str()))
    }

    fn project_record(&self, repo: &Repo) -> Result<Value, String> {
        self.0.get(
            self.0.person(),
            &Self::project(repo),
            &format!("reading {}", repo.as_str()),
        )
    }

    fn commit_id(value: &Value, what: &str) -> Result<HeadSha, String> {
        sha_in(&value["id"], what)
    }

    /// The tip of `branch`, read over `over`: `None` where there is no such branch.
    fn branch_tip_over(
        &self,
        over: &dyn Transport,
        repo: &Repo,
        branch: &Base,
    ) -> Result<Option<HeadSha>, String> {
        ref_name(branch.as_str())?;
        let path = format!(
            "{}/repository/branches/{}",
            Self::project(repo),
            quote(branch.as_str())
        );
        match self.0.find(over, &path)? {
            None => Ok(None),
            Some(record) => Self::commit_id(&record["commit"], branch.as_str()).map(Some),
        }
    }
}

impl HeldForge for GitLabHeld {
    fn kind(&self) -> Kind {
        Kind::GitLab
    }

    fn host(&self) -> String {
        self.0.forge.host.clone()
    }

    fn rev_commit(&self, repo: &Repo, rev: &str) -> Result<HeadSha, String> {
        if !valid_rev(rev) {
            return Err("that is not a commit id or a ref name".to_owned());
        }
        let record = self.0.get(
            self.0.person(),
            &format!("{}/repository/commits/{}", Self::project(repo), quote(rev)),
            &format!("reading {rev}"),
        )?;
        Self::commit_id(&record, rev)
    }

    fn default_branch(&self, repo: &Repo) -> Result<(Base, HeadSha), String> {
        let record = self.project_record(repo)?;
        let name = text(&record, "default_branch")
            .ok_or_else(|| "the forge named no default branch".to_owned())?;
        let base =
            Base::try_from(name).map_err(|_| "the default branch's name is odd".to_owned())?;
        let tip = self
            .branch_tip(repo, &base)?
            .ok_or_else(|| "the default branch has no tip".to_owned())?;
        Ok((base, tip))
    }

    fn branch_tip(&self, repo: &Repo, branch: &Base) -> Result<Option<HeadSha>, String> {
        self.branch_tip_over(self.0.person(), repo, branch)
    }

    fn on_branch(&self, repo: &Repo, branch: &Base, commit: &HeadSha) -> Result<bool, String> {
        // The merge base of the two is the commit itself exactly where the branch contains it.
        ref_name(branch.as_str())?;
        let path = format!(
            "{}/repository/merge_base?refs[]={}&refs[]={}",
            Self::project(repo),
            commit.as_str(),
            quote(branch.as_str())
        );
        let record = self.0.get(self.0.person(), &path, "comparing")?;
        Ok(Self::commit_id(&record, "the merge base")
            .map(|base| base == *commit)
            .unwrap_or(false))
    }

    fn tag_at(&self, repo: &Repo, name: &TagName) -> Result<Option<HeadSha>, String> {
        let path = format!(
            "{}/repository/tags/{}",
            Self::project(repo),
            quote(name.as_str())
        );
        match self.0.find(self.0.person(), &path)? {
            None => Ok(None),
            Some(record) => Self::commit_id(&record["commit"], name.as_str()).map(Some),
        }
    }

    fn ci_config_path(&self, repo: &Repo) -> Result<Option<String>, String> {
        let record = self.project_record(repo)?;
        // `null` and an empty string are the default pipeline file; a record that does not carry
        // the key at all is one purlis cannot read the path from, and a guess is never made.
        if record.get("ci_config_path").is_none() {
            return Err("the project's record does not say where its pipeline file is".to_owned());
        }
        Ok(text(&record, "ci_config_path").map(str::to_owned))
    }

    fn protected_tips(&self, repo: &Repo) -> Result<Vec<HeadSha>, String> {
        // Each branch says whether a protected branch rule, wildcards included, covers it, and
        // whether developers may push to it or merge into it (#10084); a branch vouches only
        // where both say no. Whether GitLab works those two flags out from a group's rules too,
        // or from the project's alone, is unconfirmed (#8842). What holds is the explicit read:
        // the rules of the project and of every group above it (#10188) say which branches
        // keep a push to maintainers or no one. A group rule may let developers, a named user, a
        // group or a deploy key push while both flags say no, so a group list unread, of any
        // cause, vouches for nothing.
        let record = self.project_record(repo)?;
        let group = group_of(&record["namespace"])
            .map_err(|why| format!("reading which group {} is in: {why}", repo.as_str()))?;
        let path = format!("{}/repository/branches?per_page=100", Self::project(repo));
        let listed = self
            .0
            .get(self.0.person(), &path, "reading the protected branches")?;
        // Every rule, to where GitLab's `x-next-page` says the list ends (#10046): a wildcard
        // rule on a later page that matches a branch decides against it, so not reading it
        // would vouch where GitLab lets a developer push. The branches' page, cut short, only
        // vouches for fewer.
        let mut rules = self.0.gitlab_pages(
            self.0.person(),
            &format!("{}/protected_branches", Self::project(repo)),
            "reading the protected branch rules",
        )?;
        let groups = match &group {
            Some(group) => groups_from_the_top(&group.name)
                .map_err(|why| format!("reading which group {} is in: {why}", repo.as_str()))?,
            None => Vec::new(),
        };
        for at in groups {
            rules.extend(self.0.gitlab_pages(
                self.0.person(),
                &format!("groups/{}/protected_branches", quote(&at)),
                &format!("reading the protected branch rules of the group {at}"),
            )?);
        }
        let rules = rules.as_slice();
        tips_of(
            &listed,
            |branch| &branch["commit"]["id"],
            |branch| {
                branch["protected"].as_bool() == Some(true)
                    && branch["developers_can_push"].as_bool() == Some(false)
                    && branch["developers_can_merge"].as_bool() == Some(false)
                    && text(branch, "name").is_some_and(|name| gitlab_stops_a_push(rules, name))
            },
        )
    }

    fn source_id(&self, repo: &Repo) -> Result<String, String> {
        let record = self.project_record(repo)?;
        record["id"]
            .as_u64()
            .map(|id| id.to_string())
            .ok_or_else(|| "the forge gave the project no id".to_owned())
    }

    fn account(&self) -> Result<String, String> {
        let record = self
            .0
            .get(self.0.person(), "user", "reading who is signed in")?;
        text(&record, "username")
            .map(str::to_owned)
            .ok_or_else(|| "the forge named no account".to_owned())
    }

    fn may_fork(&self, repo: &Repo) -> Result<bool, String> {
        let record = self.project_record(repo)?;
        Ok(record["forking_access_level"].as_str() != Some("disabled"))
    }

    fn create_tag(&self, repo: &Repo, name: &TagName, at: &HeadSha) -> Result<(), String> {
        self.0
            .write(
                self.0.person(),
                Method::Post,
                &format!("{}/repository/tags", Self::project(repo)),
                vec![
                    Field::text("tag_name", name.as_str()),
                    Field::text("ref", at.as_str()),
                ],
                "making the tag",
            )
            .map(|_| ())
    }

    fn create_release(
        &self,
        repo: &Repo,
        tag: &TagName,
        title: &str,
        notes: &str,
        draft: bool,
        prerelease: bool,
    ) -> Result<(), String> {
        if draft || prerelease {
            return Err("GitLab has no draft or pre-release releases".to_owned());
        }
        // No `ref`: the tag exists, and it is the only thing the release names.
        let mut fields = vec![Field::text("tag_name", tag.as_str())];
        if !title.is_empty() {
            fields.push(Field::text("name", title));
        }
        fields.push(Field::text("description", notes));
        self.0
            .write(
                self.0.person(),
                Method::Post,
                &format!("{}/releases", Self::project(repo)),
                fields,
                "making the release",
            )
            .map(|_| ())
    }

    fn make_fork(&self, source: &Repo, source_id: &str) -> Result<Forked, String> {
        // By numeric id where the ask has one, so a project renamed since is not forked instead.
        let project = if !source_id.is_empty() && source_id.bytes().all(|b| b.is_ascii_digit()) {
            format!("projects/{source_id}")
        } else {
            Self::project(source)
        };
        let record = self.0.write(
            self.0.person(),
            Method::Post,
            &format!("{project}/fork"),
            Vec::new(),
            "making the fork",
        )?;
        let path = text(&record, "path_with_namespace")
            .ok_or_else(|| "the forge named no fork".to_owned())?
            .to_owned();
        let id = record["id"]
            .as_u64()
            .map(|id| id.to_string())
            .unwrap_or_default();
        Ok(Forked { path, id })
    }

    fn push_tip(
        &self,
        repo: &Repo,
        branch: &Base,
        tip: &HeadSha,
        base: &HeadSha,
        new_branch: bool,
        _: Option<&Secret>,
    ) -> Result<HeadSha, PushError> {
        let over = Watching::over(self.0.person.clone());
        self.push_commit(&over, repo, branch, base, tip, new_branch)
            .map_err(|why| match why {
                // What purlis refused to send keeps its own words: the forge was asked nothing.
                PushError::Failed(said) => over.failed(said),
                why => why,
            })
    }
}

impl GitLabHeld {
    fn push_commit(
        &self,
        over: &Watching,
        repo: &Repo,
        branch: &Base,
        base: &HeadSha,
        tip: &HeadSha,
        new_branch: bool,
    ) -> Result<HeadSha, PushError> {
        ref_name(branch.as_str()).map_err(PushError::NotSent)?;
        // The lease: the branch is read right before, and must be where the ask said.
        let now = self.branch_tip_over(over, repo, branch)?;
        match (new_branch, &now) {
            (false, Some(at)) if at == base => {}
            (false, _) => {
                return Err(PushError::NotSent(format!(
                    "the branch is no longer at {}, so nothing was pushed",
                    &base.as_str()[..12]
                )));
            }
            (true, Some(_)) => {
                return Err(PushError::NotSent(
                    "the branch exists now, so nothing was pushed".to_owned(),
                ));
            }
            (true, None) => {}
        }
        // The commit's parent is the base the ask showed, never the default branch read again.
        let parent = base.clone();
        // purlis's own reads: a refusal here is purlis's, and the forge was asked nothing (#8275).
        let changes = self
            .0
            .files
            .changes(&parent, tip)
            .map_err(PushError::NotSent)?;
        if changes.is_empty() {
            return Err(PushError::NotSent(
                "the tip changes nothing against the base".to_owned(),
            ));
        }
        let message = self.0.files.message(tip).map_err(PushError::NotSent)?;
        let mut fields = vec![
            Field::text("branch", branch.as_str()),
            Field::text("commit_message", &message),
        ];
        if new_branch {
            fields.push(Field::text("start_sha", parent.as_str()));
        }
        for change in &changes {
            let action = match (&change.content, change.added) {
                (None, _) => "delete",
                (Some(_), true) => "create",
                (Some(_), false) => "update",
            };
            fields.push(Field::text("actions[][action]", action));
            fields.push(Field::text("actions[][file_path]", &change.path));
            if let Some(content) = &change.content {
                fields.push(Field::text("actions[][content]", content));
                fields.push(Field::text("actions[][encoding]", "text"));
                fields.push(Field::typed(
                    "actions[][execute_filemode]",
                    &change.executable.to_string(),
                ));
            }
        }
        // The commit moves the branch in the same call.
        over.moving();
        let made = self.0.write(
            over,
            Method::Post,
            &format!("{}/repository/commits", Self::project(repo)),
            fields,
            "making the commit",
        )?;
        // A branch that moved between the read and the commit takes the commit on its new tip:
        // said, since the push is then not on the base the person was shown.
        let on = made["parent_ids"]
            .as_array()
            .is_some_and(|parents| parents.iter().any(|p| p.as_str() == Some(parent.as_str())));
        if on {
            // The commit is made: an id that does not parse is the forge's answer, never NotSent.
            Self::commit_id(&made, "the commit it made").map_err(PushError::Failed)
        } else {
            Err(format!(
                "the branch moved while the push was made, so the commit is on its new tip and \
                 not on {}. Look at the branch before anything else",
                &parent.as_str()[..12]
            )
            .into())
        }
    }
}

#[cfg(test)]
mod tests;
