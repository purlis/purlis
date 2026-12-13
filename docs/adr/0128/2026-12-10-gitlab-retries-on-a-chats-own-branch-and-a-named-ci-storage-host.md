# Amendment, 2026-12-10: GitLab retries on a chat's own branch, and a named CI storage host (G9b-D, G9b-I)

Amends the amendment of 2026-11-22, "the route carries GitLab CI and land reads", in two places:
its one GitLab CI write (a pipeline's retry, carried on any ref) and its rule that "a self-hosted
GitLab's redirect is not followed". Part of #7795; the person's rulings of 2026-12-10 on it.

## G9b-D: a retry, of a job or a pipeline, on a branch the chat owns

**Decision.** The route carries GitLab's `POST projects/:id/jobs/:job_id/retry` and
`POST projects/:id/pipelines/:pipeline_id/retry` **only where GitLab says the job or pipeline ran
on a branch the chat owns, at the commit the chat owns**, decided as a workflow dispatch's branch is
(amendment of 2026-12-01, #8381):

- the ref is read from GitLab at the retry, through the app's object lookup
  (`ObjectRepo::ci_ref`: REST's `projects/<path>/jobs/<id>` or `pipelines/<id>`, asked in that
  project's own terms). The answer must name the id asked and, where the project's forge id is on
  record, that project. A job of another project is GitLab's 404 in this one. A ref GitLab does not
  name, or a lookup that could not ask, refuses (`RetryRef::Unread`);
- the ref is a branch: not a tag (GitLab's `tag`, read as one unless it says `false`), not a
  merge request's ref (`refs/merge-requests/…`) nor anything under `refs/`, and not a name that reads
  as a commit SHA (`RetryRef::NotABranch`);
- it is neither the default branch nor a protected one (`DefaultBranch`, `Protected`);
- the forge's tip of it now is the one the record holds for this chat, or the chat holds it in a
  branch folder of its own at that tip (`NotOwned` otherwise). The dispatch's check and this one
  share `owned_branch` in `rest.rs`.
- the commit GitLab says the job or pipeline ran on (a pipeline's `sha`; a job's `commit.id`, or
  its `pipeline.sha`, which must agree where both are given) is that very tip. A job or pipeline
  that ran on an earlier commit of the branch, under a name the chat owns today, would re-run code
  the chat never pushed; it, and one whose commit GitLab does not name, is refused
  (`RetryRef::NotTheOwnedCommit`).

The body stays empty, as before. Each refusal is `Refusal::CiRetry(RetryRef)`, whose advice says
why and what a chat may retry.

**What moved.** A pipeline's retry was carried on any ref of the project. It is now carried on
the chat's own branch, at the commit it owns there, only: a narrowing. A job's retry, refused before because it can put a manual
or delayed job in the queue at once, is carried on the same terms: on a branch the chat owns,
whatever it starts runs the chat's own code. GitHub's `rerun` and `rerun-failed-jobs` are
unchanged (any run of the repo).

**What stays refused.** The pipeline triggers (`trigger/pipeline`, `ref/{ref}/trigger/pipeline`)
and a new pipeline (`POST pipeline`) are `WorkflowDispatch(GitLab)`, and `POST pipelines` is
`NotOnList`, as before: each starts a pipeline with variables of the caller's choosing. `play` is
still an approval, and every cancel is still refused.

## G9b-I: one CI storage host per GitLab instance, named in the committed settings

**Decision.** The project's committed settings file may name, in a `[gitlab_ci_storage]` table,
one storage host per GitLab instance: `"git.corp.example" = "objects.corp.example"`, or
`"git.corp.example:8443" = "…"` for an instance on another port. When a credentialed read of that
instance's API is answered with a redirect to that host, the listener follows it exactly as it
follows gitlab.com's to its bucket: once, by a GET, with no credential, only `accept`, `range`,
`if-none-match` and `if-modified-since` sent on, over `https` on port 443 with no login in the
address, never after a write, never a second redirect. The address is never handed to the chat to
tunnel to.

- **Nothing is guessed.** A host the table does not name is not followed. A host named for
  instance A is not followed for instance B, and the same host at another port is another instance.
  A self-managed instance does not follow gitlab.com's bucket.
- **Read as `[policy]` is** (`enforcement::gitlab_ci_storage_in_force`): from the file at the plane
  root's `HEAD`, never the working tree's or the local file's, and never more than this person
  accepted. A named host waits for the press (*`gitlab_ci_storage instance=storage`, from refused
  to followed*); one the project drops stops being followed at once, in a running chat too, since
  the route reads it at every redirect. A file or a `[policy]` that does not read names none.
- One host per instance: two keys for one instance (`host` and `host:443`) name none, and a value
  that is not one host name (a list, a URL, a host with a port, an address) names nothing.
- The acceptance keeps it as `gitlab_ci_storage`, one `instance=storage` per line. The policy's
  digest names it only where one is named, so a project that names none keeps the digest it had.

## Rejected

- **A storage host kept per machine, or read from the confirmed repos.** The ruling puts it in the
  project's committed settings, where the person reviews it with the rest of the policy, and every
  machine reads the same one.
- **Following a write, or a host the instance's own answer suggests.** The follow is the one place
  the listener fetches an address the forge named; it stays a read, to a host a person named.
