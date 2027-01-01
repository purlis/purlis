// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A Docker pool on this machine** (spec #2041, #2044): each runner is a container of the
//! runner image (`docs/runner-image.md`), whose `purlis serve` is the runner's session host,
//! reached through `docker exec -i` (ADR 0078 §2's container preset) and linked like any runner.
//!
//! **Every runner container is confined the same way, and nothing loosens it** ([`Runner`]):
//!
//! - Docker's default seccomp profile with what purlis needs added ([`SECCOMP_PROFILE`]):
//!   `pidfd_getfd`, which the Linux sandbox's supervisor takes a chat's socket with to make its
//!   `listen` (#3410), and what the browser engine's own sandbox needs to start (#3298); the
//!   runtime's default AppArmor profile; and never `--privileged`;
//! - every capability dropped (`--cap-drop ALL`), none added, and no new privileges
//!   (`no-new-privileges`), so nothing in it gains a power its user does not have;
//! - a user who is not root, by number ([`User`]);
//! - the image by its digest alone ([`Image`]), never by a tag;
//! - its home on a volume of its own, and no folder, device or socket of this machine;
//! - its own network namespace on Docker's default bridge, never the machine's;
//! - a read-only root file system, so its home volume is the only place it can write that may
//!   hold a program it runs: `/tmp` is a `tmpfs` (`nosuid`, `nodev`, `noexec`), and Docker's
//!   own `/dev/shm` is memory-backed and `noexec` too, a quarter of the runner's memory, which
//!   the browser engine shares its pages' memory through (#3298);
//! - the pool's limits ([`Limits`]): CPUs, memory with no swap beyond it, processes, and the
//!   size of `/tmp`.
//!
//! purlis's Linux sandbox needs nothing more (`docs/runner-image.md`, #1040).
//!
//! **A container is checked before it is paired and before every link** ([`check`]): what
//! `docker inspect` says of it must be exactly the confinement above, for the container, the
//! image and the user pinned when it was made. Anything else, a field missing or one that
//! cannot be read included, refuses the link.
//!
//! **What each engine writes is measured** (#2680, `.github/workflows/docker-pool-hosts.yml`):
//! Docker on an AppArmor host, and Podman, rootful and rootless, each write the same
//! confinement in words of their own, recorded in `dockerpool/hosts/`, and the check holds each
//! to its own. An SELinux host is not measured: what it writes (a process label) is refused.
//!
//! **Each runner has its own link key, pinned** ([`pair_args`]): the runner makes its key at
//! its one pairing, inside the container, and the desktop keeps its public half with the
//! runner's device id; a new container is a new runner with a new key.

use std::fmt;

/// The label every runner container of the pool carries: its runner's name.
pub const LABEL: &str = "purlis.runner";

/// **The label naming the desktop that made a runner's container** (#2869): what tells this
/// desktop's leftovers from another's on a Docker daemon two config homes share. Internal: a
/// hash of the config home, never a path.
pub const DESKTOP_LABEL: &str = "purlis.desktop";

/// Every runner container's and volume's name starts with this.
pub const PREFIX: &str = "purlis-runner-";

/// **The label a runner's container carries for the desktop that made it** (#7192): the
/// [`device_tag`] its names carry, so another desktop on the engine counts it by what it says
/// and not by how it is named.
pub const DEVICE_LABEL: &str = "purlis.device";

/// Whether the container `name` is one that serves the runner named `runner` by its label
/// (the sign-in carry's `-copy`, the read's `-read`, the conversations' `-carry`, the seed's
/// `-seed` or the clearing's `-clear`, [`Made::copy_container`], [`Made::read_container`],
/// [`Made::carry_container`], [`Made::seed_container`], [`Made::clear_container`]), not a
/// runner's own.
/// Where its runner label is unknown, a name that ends so is taken for one.
fn serves_a_runner(name: &str, runner: Option<&str>) -> bool {
    let Some(base) = ["-copy", "-read", "-seed", "-carry", "-clear"]
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix))
    else {
        return false;
    };
    let Some(runner) = runner else {
        return true;
    };
    let own = format!("{PREFIX}{runner}");
    base == own
        || base
            .strip_prefix(&own)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|tag| crate::runnerlink::is_lower_hex(tag, 8))
}

/// **The volume `made`'s own container mounts at its home** (#9359, D13), as `inspected`
/// (`docker container inspect`) says: only of the container pinned when it was made, carrying its
/// runner's label and its desktop's device label. A volume found by its name proves nothing on an
/// engine two desktops share (#7192).
fn home_it_mounts(inspected: &serde_json::Value, made: &Made) -> Option<String> {
    let one = inspected.get(0)?;
    let labelled = |label: &str| {
        one.pointer("/Config/Labels")?
            .get(label)
            .and_then(serde_json::Value::as_str)
    };
    let ours = one.get("Id").and_then(serde_json::Value::as_str) == Some(made.container.as_str())
        && labelled(LABEL) == Some(made.runner.name())
        && made.runner.tag().is_some()
        && labelled(DEVICE_LABEL) == made.runner.tag();
    if !ours {
        return None;
    }
    one.get("Mounts")?.as_array()?.iter().find_map(|mount| {
        let at = |key: &str| mount.get(key).and_then(serde_json::Value::as_str);
        (at("Type") == Some("volume") && at("Destination") == Some(made.runner.home()))
            .then(|| at("Name"))
            .flatten()
            .filter(|name| !name.contains(','))
            .map(str::to_owned)
    })
}

/// **A container paused for as long as this is held**, and unpaused when it is dropped, a panic
/// included. Each call is held to the time a read is.
struct Paused<'a> {
    docker: &'a Docker,
    prepared: &'a settings::Prepared,
    container: &'a str,
}

impl<'a> Paused<'a> {
    fn of(
        docker: &'a Docker,
        prepared: &'a settings::Prepared,
        container: &'a str,
    ) -> Result<Self, Refused> {
        // Made before the answer is looked at: a pause that did not answer may still have
        // happened, so it is undone like one that did. One the engine refused paused nothing.
        let paused = Paused {
            docker,
            prepared,
            container,
        };
        match paused.asked("pause") {
            Ok(()) => Ok(paused),
            Err(why @ Failed::Late(_)) => Err(why.into()),
            Err(why) => {
                std::mem::forget(paused);
                Err(why.into())
            }
        }
    }

    fn asked(&self, verb: &str) -> Result<(), Failed> {
        self.docker
            .ran_prepared(
                self.prepared,
                &[verb.to_owned(), self.container.to_owned()],
                None,
                MOST_INSPECTED,
                Some(&self.docker.reads_within),
            )
            .map(|_| ())
    }
}

impl Drop for Paused<'_> {
    fn drop(&mut self) {
        if let Err(why) = self.asked("unpause") {
            tracing::warn!(
                step = "code_seed",
                "purlis: container {} was left paused; `docker unpause` it: {}",
                self.container,
                Refused::from(why)
            );
        }
    }
}

/// Where `purlis` is in a runner image (`docs/runner-image.md`).
pub const PURLIS: &str = "/usr/local/bin/purlis";

/// **The shell script a drained runner's sign-ins are carried with** (#4011, #4055): `sh -c`
/// hands it the old home, the new home, the folder under the new home they go to where its data
/// home has the purlis spelling ([`crate::profilestore::carried_under_a_runner_home`]), the one
/// where it does not ([`crate::profilestore::carried_under_an_old_runner_home`]), so a running
/// runner's data home never moves under it, and each `<from>=<to>` pair
/// ([`crate::profilestore::carried_in_a_runner_home`]). A `*` in a pair is a profile's name:
/// each one found under the old home goes to the same name. The new runner serves chats as it
/// runs, so nothing is written where they could have put something first: the folder is walked
/// to one folder at a time, never through a link, and held by its real path, and the files go
/// into a batch folder of its own that no one knew the name of before it was made, each written
/// only where nothing is (`set -C`) and put in place whole, by a link. Only a plain file inside
/// the old home is carried, never a link or what a folder linked out of it holds. An image that
/// names its data home or Codex's by a variable carries nothing, since the runner reads it
/// elsewhere. A harness's default folder is carried only from a runner that left
/// [`crate::profilestore::DEFAULTS_HELD`], and opencode's only from one that left
/// [`crate::profilestore::OPENCODE_DEFAULT_HELD`] too, each in its data home under one of its
/// spellings (`crate::names::DATA_HOME`), never in another folder a chat could make. What
/// it makes is the runner's user's alone. A file that cannot be carried is said and passed over:
/// the profile is then signed in again, as before any was carried, and the drain goes on. A
/// profile named in the colon-separated list after the two folders is not carried at all (#4145).
pub const COPY_PROFILES: &str = r#"set -u
umask 077
[ -z "${PURLIS_DATA_HOME:-}${XDG_DATA_HOME:-}${CODEX_HOME:-}" ] || exit 1
from=$1 to=$2 stage=$3 old_stage=$4 skip=$5
shift 5
from=$(cd -P "$from" && pwd -P) || exit 1
held= opencode_held=
for data in purlis charter; do
  mark=$from/.local/share/$data/profiles/.default-folders-held
  [ -f "$mark" ] && [ ! -L "$mark" ] && held=1
  mark=$from/.local/share/$data/profiles/.opencode-default-folder-held
  [ -f "$mark" ] && [ ! -L "$mark" ] && opencode_held=1
done
cd -P "$to" || exit 1
here=$(pwd -P)
data=${stage%/*/*}
if [ -L "$data" ] || { [ -e "$data" ] && [ ! -d "$data" ]; }; then exit 1; fi
[ -d "$data" ] || stage=$old_stage
set -f
IFS=/
for part in $stage; do
  [ -n "$part" ] || continue
  [ ! -L "$part" ] || exit 1
  [ -d "$part" ] || mkdir "$part" || exit 1
  cd -P "$part" || exit 1
  here=$here/$part
  [ "$(pwd -P)" = "$here" ] || exit 1
done
unset IFS
set +f
batch=$(mktemp -d ./XXXXXXXX) || exit 1
batch=${batch#./}
cd -P "$batch" || exit 1
[ "$(pwd -P)" = "$here/$batch" ] || exit 1
set -C
for pair in "$@"; do
  src=${pair%%=*} dst=${pair#*=}
  case $src in *'*'*) ;; *) [ -n "$held" ] || continue ;; esac
  case $src in .local/share/opencode/*) [ -n "$opencode_held" ] || continue ;; esac
  for found in "$from"/$src; do
    rel=${found#"$from/"}
    [ -f "$found" ] && [ ! -L "$found" ] && [ -r "$found" ] || continue
    [ "$(realpath -- "$found")" = "$from/$rel" ] || continue
    out=$dst
    case $src in
      *'*'*)
        name=${rel#"${src%%\**}"}
        name=${name%"${src#*\*}"}
        case $name in ''|*/*|.*) continue ;; esac
        out=${dst%%\**}$name${dst#*\*}
        ;;
    esac
    case ":$skip:" in *":${out%%/*}:"*) continue ;; esac
    { mkdir -p "${out%/*}" && [ ! -e "$out" ] && [ ! -L "$out" ] && cat "$found" > "$out.part" \
        && ln "$out.part" "$out"; } || echo "not carried: $rel" >&2
    rm -f "$out.part"
  done
done
cd .. && rmdir "$batch" 2>/dev/null
exit 0
"#;

/// How long carrying a runner's sign-ins may take before it is ended (#4011): a few small files.
pub const CARRIED_WITHIN: std::time::Duration = std::time::Duration::from_secs(120);

/// **What a runner's home holds of its chats' conversations, and bringing them back** (#4633,
/// ruled 2026-11-02): the shell a container of the pool's runner's image runs
/// ([`Made::conversations_args`]), handed [`CONVERSATION_FILES`], `seen` or `bring`, the old home,
/// the new home (`-` when only seen), and each folder or file a harness keeps its conversations
/// in ([`CONVERSATIONS_IN_A_RUNNER_HOME`]), under the home, `*` any one name. Every plain file
/// under one counts, a transcript and what its harness keeps beside it (Claude Code's subagents'
/// transcripts and tool results, Codex's archived rollouts), never a link or what a folder linked
/// out of the home holds. It ends by printing `conversations <found> <left> <seen>`: how many
/// files it found, how many of those it did not bring back, and how many of those it only sees.
/// Before that it prints `left <why> <profile> <id>` of each conversation it left (#10753), once
/// for the files that follow each other and two thousand lines at most, `-` for a profile or an id
/// that is not one: a name made of anything but letters, digits, `-` and `_` is never printed.
///
/// **It brings back a profile's only where the runner keeps that profile**: its `config` must be in
/// the new home already. A profile not made there yet leaves its conversations where they are, so no
/// folder a bring back made stands in the way of the profile purlis makes there later; a look has
/// the runner keep it first ([`crate::pools::carry_conversations`]). A harness's default folder is
/// made where there is none (#10753): purlis makes no profile there.
///
/// **It fails closed.** A program it needs that the image lacks, a folder it cannot read, or a
/// file whose real path it cannot read ends it with no answer, which says nothing of the home
/// ([`Docker::conversations`] refuses), so the runner stays. A home is never taken for an empty one
/// on a read that did not finish.
pub const CONVERSATIONS: &str = r#"set -u
umask 077
for needed in cat cksum cmp find head ln mkdir mktemp realpath rm wc; do
  command -v "$needed" >/dev/null 2>&1 || exit 1
done
one=$1 mode=$2 from=$3 to=$4
shift 4
from=$(cd -P "$from" && pwd -P) || exit 1
if [ "$mode" = bring ]; then
  to=$(cd -P "$to" && pwd -P) || exit 1
fi
found=0 left=0 seen=0 named=0 last=
for place in "$@"; do
  only_seen=
  case $place in '!'*) only_seen=1 place=${place#?} ;; esac
  for at in "$from"/$place; do
    [ -e "$at" ] || [ -L "$at" ] || continue
    [ ! -L "$at" ] || continue
    real=$(realpath -- "$at") || exit 1
    [ "$real" = "$at" ] || continue
    how=$mode
    rel=${at#"$from/"}
    profile=-
    case $rel in
      .local/share/*/profiles/*)
        profile=${rel#.local/share/*/profiles/}
        profile=${profile%%/*}
        case $profile in ''|*[!A-Za-z0-9_-]*) profile=- ;; esac
        up=${rel%/*}
        if [ "$mode" = bring ] && { [ ! -d "$to/$up" ] || [ -L "$to/$up" ]; }; then
          how=noplace
          [ -n "$only_seen" ] || echo "not brought back: $rel, as the runner has no $up yet" >&2
        fi
        ;;
    esac
    said=$(find "$at" -type f -exec sh -c "$one" sh "$how" "$from" "$to" "$only_seen" {} +) \
      || exit 1
    for word in $said; do
      found=$((found + 1))
      case $word in
        brought) continue ;;
        seen:*) seen=$((seen + 1)) why=opencode ;;
        noplace:*) why=profile ;;
        differs:*) why=differs ;;
        failed:*) why=failed ;;
        *) why=read ;;
      esac
      left=$((left + 1))
      line="left $why $profile ${word#*:}"
      if [ "$line" != "$last" ] && [ "$named" -lt 2000 ]; then
        named=$((named + 1)) last=$line
        echo "$line"
      fi
    done
  done
done
echo "conversations $found $left $seen"
"#;

/// **What [`CONVERSATIONS`] does with each file it finds**, run by `find` over a batch of them:
/// handed the mode, the old home, the new home, whether its place is only seen, and the files. It
/// prints one word a file: `brought`, or why not and the id of the conversation it is of, `-` where
/// its place says none (`seen:`, `found:` where it only reads, `noplace:`, `differs:`, `failed:`). A
/// file's name goes only to its error stream, so no name can be read as an answer. Bringing one back puts it at the same place under the new
/// home, where the harness resumes it by its id. The new runner serves chats as it runs, so its
/// folders are walked to one at a time, never through a link, and held by their real path; a file
/// goes only where nothing is, whole, by a link from a file `mktemp` made under a name no one knew
/// before and held to the old one, byte for byte. One already there counts as brought back only
/// where it is the same, or, for a transcript, which is only ever added to, where it begins with the
/// whole of the old one: its chat was resumed there and went on (#10753). Claude Code's memory of a
/// folder, which chats on both runners write, is no conversation: where the two differ, the old
/// one is put beside the new under a name of its own, so neither is lost and no runner waits for it. What it makes is the
/// runner's user's alone.
pub const CONVERSATION_FILES: &str = r#"set -u
umask 077
mode=$1 from=$2 to=$3 only_seen=$4
shift 4
bring() (
  rel=$1
  cd -P "$to" || exit 1
  here=$to
  name=${rel##*/}
  set -f
  IFS=/
  for part in ${rel%/*}; do
    [ -n "$part" ] || continue
    [ ! -L "./$part" ] || exit 1
    [ -d "./$part" ] || mkdir "./$part" || exit 1
    cd -P "./$part" || exit 1
    here=$here/$part
    [ "$(pwd -P)" = "$here" ] || exit 1
  done
  unset IFS
  if [ -e "./$name" ] || [ -L "./$name" ]; then
    [ ! -L "./$name" ] && [ -f "./$name" ] || exit 1
    cmp -s -- "$from/$rel" "./$name" && exit 0
    case $rel in
      */projects/*/memory/*)
        sum=$(cksum < "$from/$rel") || exit 1
        name=older-runner-${sum%% *}-$name
        if [ -e "./$name" ] || [ -L "./$name" ]; then
          [ ! -L "./$name" ] && [ -f "./$name" ] || exit 1
          cmp -s -- "$from/$rel" "./$name" && exit 0
          exit 2
        fi
        ;;
      *.jsonl)
        size=$(wc -c < "$from/$rel") || exit 1
        head -c "$((size))" < "./$name" | cmp -s -- "$from/$rel" - && exit 0
        exit 2
        ;;
      *) exit 2 ;;
    esac
  fi
  part=$(mktemp ./.purlis-brought-XXXXXXXX) || exit 1
  cat -- "$from/$rel" > "$part" && cmp -s -- "$from/$rel" "$part" && ln "$part" "./$name"
  ok=$?
  rm -f "$part"
  [ "$ok" -eq 0 ] || exit 1
  exit 0
)
id_of() {
  id=-
  case $1 in
    */storage/*/ses_*) id=${1#*/storage/*/ses_} id=ses_${id%%/*} id=${id%.json} ;;
    */projects/*) id=${1#*/projects/} id=${id#*/} id=${id%%/*} id=${id%.jsonl} ;;
    */rollout-*) id=${1##*/rollout-} id=${id#????-??-??T??-??-??-} id=${id%.jsonl} ;;
  esac
  # Claude Code's own memory of a folder is beside its conversations, and is none.
  case $id in ''|memory|*[!A-Za-z0-9_-]*) id=- ;; esac
  [ "${#id}" -le 64 ] || id=-
}
for at in "$@"; do
  [ -f "$at" ] && [ ! -L "$at" ] || continue
  rel=${at#"$from/"}
  real=$(realpath -- "$at") || exit 1
  [ "$real" = "$from/$rel" ] || continue
  id_of "$rel"
  if [ -n "$only_seen" ]; then
    echo "seen:$id"
  elif [ "$mode" = noplace ]; then
    echo "noplace:$id"
  elif [ "$mode" != bring ]; then
    echo "found:$id"
  else
    bring "$rel"
    case $? in
      0) echo brought ;;
      2) echo "differs:$id" ;;
      *) echo "failed:$id" ;;
    esac
  fi
done
"#;

/// **Where under a runner's home a harness keeps its chats' conversations** (#4633), for
/// [`CONVERSATIONS`], each folder whole: Claude Code's `projects` and Codex's `sessions` and
/// `archived_sessions`, in a made profile's folder under either spelling of the data home and in
/// each harness's default folder, and opencode's storage and database, seen alone (`!`): opencode
/// keeps a conversation over many files that only its own import reads, so they stay where they
/// are. Each harness's own layout, as `harness_declaration` reads it.
pub const CONVERSATIONS_IN_A_RUNNER_HOME: [&str; 10] = [
    ".local/share/*/profiles/*/config/projects",
    ".claude/projects",
    ".local/share/*/profiles/*/config/sessions",
    ".local/share/*/profiles/*/config/archived_sessions",
    ".codex/sessions",
    ".codex/archived_sessions",
    "!.local/share/*/profiles/*/data/opencode/storage",
    "!.local/share/opencode/storage",
    "!.local/share/*/profiles/*/data/opencode/opencode.db",
    "!.local/share/opencode/opencode.db",
];

/// **What [`CONVERSATIONS`] found in a runner's home** (#4633): how many files of its chats'
/// conversations, how many of them it did not bring back (all of them, where it only looked), and
/// how many of those are opencode's, which it only ever sees.
///
/// `which` names the conversations left, each once and with why (#10753), as far as
/// [`CONVERSATIONS`] says them: a home with very many left names the first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conversations {
    pub found: u32,
    pub left: u32,
    pub seen: u32,
    pub which: Vec<LeftConversation>,
}

/// **A conversation [`CONVERSATIONS`] left where it was** (#10753): its harness's id for it, where
/// its place says one, and the made profile it is of, where it is of one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LeftConversation {
    pub id: Option<String>,
    pub profile: Option<String>,
    pub why: NotCopied,
}

/// **Why a conversation is not in the pool's runner's home** (#10753).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotCopied {
    /// The home was only read, so nothing was copied.
    OnlyRead,
    /// opencode keeps it over files that only its own import reads.
    Opencode,
    /// The runner does not keep its profile, so it has no place for it.
    NoProfile,
    /// The runner has another file at its place, which is not written over.
    Differs,
    /// It could not be written there: no room, or a link in its way.
    NotWritten,
}

impl NotCopied {
    /// Its word in what [`CONVERSATIONS`] prints.
    fn said(word: &str) -> Option<Self> {
        Some(match word {
            "read" => Self::OnlyRead,
            "opencode" => Self::Opencode,
            "profile" => Self::NoProfile,
            "differs" => Self::Differs,
            "failed" => Self::NotWritten,
            _ => return None,
        })
    }
}

/// [`Conversations`], from what [`CONVERSATIONS`] printed: its last line, or `None` where it did
/// not end as it does.
pub fn conversations_said(printed: &str) -> Option<Conversations> {
    let last = printed.lines().rfind(|line| !line.trim().is_empty())?;
    let mut words = last.split_whitespace();
    if words.next() != Some("conversations") {
        return None;
    }
    let mut numbers = [0_u32; 3];
    for number in &mut numbers {
        *number = words.next()?.parse().ok()?;
    }
    let [found, left, seen] = numbers;
    let which: std::collections::BTreeSet<LeftConversation> =
        printed.lines().filter_map(left_said).collect();
    (words.next().is_none() && left <= found && seen <= left).then(|| Conversations {
        found,
        left,
        seen,
        which: which.into_iter().collect(),
    })
}

/// One line [`CONVERSATIONS`] printed of a conversation it left: `left <why> <profile> <id>`, each
/// `-` where it is not known.
fn left_said(line: &str) -> Option<LeftConversation> {
    let known = |word: &str| (word != "-").then(|| word.to_owned());
    match line.split_whitespace().collect::<Vec<_>>()[..] {
        ["left", why, profile, id] => Some(LeftConversation {
            id: known(id),
            profile: known(profile),
            why: NotCopied::said(why)?,
        }),
        _ => None,
    }
}

/// How long reading or bringing back a home's conversations may take before it is ended (#4633).
pub const CONVERSATIONS_WITHIN: std::time::Duration = std::time::Duration::from_secs(300);

/// The longest runner name: a pool's longest, and the dash and eight hex digits a runner made
/// beside it after an update adds ([`successor_name`], #2749).
const MOST_NAME: usize = 49;

/// **purlis's own runner image** (`docs/runner-image.md`): the one image a pool is moved along
/// with the desktop's version after an update (#2749). A team's own image never is.
pub const PURLIS_RUNNER_IMAGE: &str = "ghcr.io/purlis/purlis-runner";

/// **The name of the runner made beside `pool`'s after an update to `image`** (#2749): the
/// pool's name, a dash and the first eight hex digits of the image's digest.
pub fn successor_name(pool: &str, image: &Image) -> String {
    format!("{pool}-{}", &image.digest()[..8])
}

/// **The name of a runner made again for `pool`** (#4149), after its runner was removed outside
/// purlis: the pool's name, a dash and eight hex digits drawn at random, as long as a name made
/// after an update ([`successor_name`]), so it fits wherever that one does.
pub fn remade_name(pool: &str) -> Result<String, Refused> {
    let mut drawn = [0u8; 4];
    getrandom::fill(&mut drawn)
        .map_err(|why| refused(format!("purlis could not draw a runner's name: {why}")))?;
    let hex: String = drawn.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{pool}-{hex}"))
}

/// **The short, public tag a desktop's runners carry in their names** (#7192): the first eight
/// hex digits of a SHA-256 of its device id (a ULID, which is public: it is what every runner
/// pins), so a name never holds a key nor a part of an id that two desktops made at the same
/// moment share. Case never matters, as for any device id.
pub fn device_tag(device: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(device.to_ascii_lowercase().as_bytes())
        .iter()
        .take(4)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// **Whether `volume` is a name a runner's home volume can have** (#7192): one of purlis's
/// ([`PREFIX`]) and one Docker's own rule allows, `[a-zA-Z0-9][a-zA-Z0-9_.-]*`. It is handed to
/// `--mount type=volume,source=<name>`, where a `,` or `:` would add an option of its own.
pub fn is_runner_volume_name(volume: &str) -> bool {
    volume.len() > PREFIX.len()
        && volume.starts_with(PREFIX)
        && volume
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

/// The name `made`'s container has once `device`'s desktop adopts it.
fn adopted_container(made: &Made, device: &str) -> String {
    container_named(made.runner.name(), Some(&device_tag(device)))
}

/// A runner container's name: `purlis-runner-<name>`, and `-<tag>` for one a desktop owns.
fn container_named(name: &str, tag: Option<&str>) -> String {
    match tag {
        Some(tag) => format!("{PREFIX}{name}-{tag}"),
        None => format!("{PREFIX}{name}"),
    }
}

/// Why a runner container was not made, checked or linked, in words a person reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub String);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

fn refused(why: impl Into<String>) -> Refused {
    Refused(why.into())
}

/// A runner image named by its digest: `<name>[:<tag>]@sha256:<64 hex>`. A tag can move, so
/// a pool names the image it runs by digest alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image(String);

impl Image {
    /// `reference`, when it names its image by a SHA-256 digest of lower-case hex, and its name
    /// is a registry path of the characters one may hold.
    pub fn pinned(reference: &str) -> Result<Image, Refused> {
        let not_pinned = || {
            refused(format!(
                "the runner image \"{reference}\" is not named by its digest; name it as \
                 <image>@sha256:<digest>"
            ))
        };
        let (name, digest) = reference.rsplit_once('@').ok_or_else(not_pinned)?;
        let hex = digest.strip_prefix("sha256:").ok_or_else(not_pinned)?;
        if !crate::runnerlink::is_lower_hex(hex, 64) {
            return Err(not_pinned());
        }
        let first = name.bytes().next().ok_or_else(not_pinned)?;
        let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-/:".contains(&b);
        if !first.is_ascii_alphanumeric() || !name.bytes().all(allowed) {
            return Err(not_pinned());
        }
        Ok(Image(reference.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Its name, without its tag or digest: `ghcr.io/purlis/purlis-runner`.
    pub fn name(&self) -> &str {
        let named = self
            .0
            .rsplit_once('@')
            .map_or(self.0.as_str(), |(name, _)| name);
        // A tag follows the last `:` after the last `/`; a registry's port comes before it.
        match named.rsplit_once(':') {
            Some((name, tag)) if !tag.contains('/') => name,
            _ => named,
        }
    }

    /// It by its name and digest alone, with no tag: what an engine keeps it under once it is
    /// pulled by its digest.
    #[must_use]
    pub fn untagged(&self) -> Image {
        Image(format!("{}@sha256:{}", self.name(), self.digest()))
    }

    /// Its digest's 64 hex digits.
    pub fn digest(&self) -> &str {
        self.0
            .rsplit_once("@sha256:")
            .map_or("", |(_, digest)| digest)
    }

    /// **Whether it is purlis's own runner image** ([`PURLIS_RUNNER_IMAGE`], #2749), by name.
    pub fn is_purlis_own(&self) -> bool {
        self.name() == PURLIS_RUNNER_IMAGE
    }
}

/// **The version `purlis --version` says in `line`** (#2749): `purlis <version> (<profile>
/// profile)`, or nothing where the line is not one.
pub fn version_in(line: &str) -> Option<&str> {
    let rest = line.trim().strip_prefix("purlis ")?;
    let (version, profile) = rest.split_once(' ')?;
    (profile.starts_with('(') && profile.ends_with(" profile)") && !version.is_empty())
        .then_some(version)
}

/// The user a runner container runs as, by number: never root's user or group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct User {
    uid: u32,
    gid: u32,
}

impl User {
    pub fn new(uid: u32, gid: u32) -> Result<User, Refused> {
        if uid == 0 || gid == 0 {
            return Err(refused(
                "a runner never runs as root: its image's user must be another user and group",
            ));
        }
        Ok(User { uid, gid })
    }

    /// `uid:gid`, as `docker run --user` and `docker inspect` spell it.
    pub fn spelled(&self) -> String {
        format!("{}:{}", self.uid, self.gid)
    }

    pub fn uid(&self) -> u32 {
        self.uid
    }
}

/// What a runner of the pool may use (spec #2041: a pool's limits, configurable per pool): its
/// CPUs, in thousandths; its memory, in MiB, with no swap beyond it; how many processes it may
/// run; and the size of its `/tmp`, in MiB, which counts against its memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    millicpus: u32,
    memory_mib: u64,
    pids: u32,
    tmp_mib: u64,
}

impl Default for Limits {
    /// Two CPUs, 4 GiB of memory, 1024 processes and 1 GiB of `/tmp`.
    fn default() -> Limits {
        Limits {
            millicpus: 2000,
            memory_mib: 4096,
            pids: 1024,
            tmp_mib: 1024,
        }
    }
}

impl Limits {
    /// The fewest processes a runner may be limited to: its host, a chat, its harness and its
    /// sandbox's supervisor, with room for a build.
    pub const FEWEST_PIDS: u32 = 64;
    /// The least CPU a runner may be limited to, in thousandths: Docker's own least, 0.01.
    pub const FEWEST_MILLICPUS: u32 = 10;
    /// The least memory a runner may be limited to, in MiB.
    pub const LEAST_MEMORY_MIB: u64 = 512;

    /// A pool's limits: each at least what a runner needs to start a chat, and `/tmp` no larger
    /// than the memory it counts against.
    pub fn new(
        millicpus: u32,
        memory_mib: u64,
        pids: u32,
        tmp_mib: u64,
    ) -> Result<Limits, Refused> {
        if !(Limits::FEWEST_MILLICPUS..=1_000_000).contains(&millicpus) {
            return Err(refused(
                "a pool's CPU limit is at least 0.01 CPU and at most 1000 CPUs",
            ));
        }
        if !(Limits::LEAST_MEMORY_MIB..=16 * 1024 * 1024).contains(&memory_mib) {
            return Err(refused(format!(
                "a pool's memory limit is at least {} MiB and at most 16 TiB",
                Limits::LEAST_MEMORY_MIB
            )));
        }
        if pids < Limits::FEWEST_PIDS {
            return Err(refused(format!(
                "a pool's process limit is at least {}",
                Limits::FEWEST_PIDS
            )));
        }
        if tmp_mib == 0 || tmp_mib > memory_mib {
            return Err(refused(
                "a pool's /tmp is more than none and no larger than its memory limit",
            ));
        }
        Ok(Limits {
            millicpus,
            memory_mib,
            pids,
            tmp_mib,
        })
    }

    /// Its CPUs, in thousandths.
    pub fn millicpus(&self) -> u32 {
        self.millicpus
    }

    /// Its memory, in MiB.
    pub fn memory_mib(&self) -> u64 {
        self.memory_mib
    }

    /// How many processes it may run.
    pub fn pids(&self) -> u32 {
        self.pids
    }

    /// The size of its `/tmp`, in MiB.
    pub fn tmp_mib(&self) -> u64 {
        self.tmp_mib
    }

    /// `--cpus`'s value: whole CPUs, with thousandths where there are any.
    fn cpus(&self) -> String {
        let (whole, part) = (self.millicpus / 1000, self.millicpus % 1000);
        if part == 0 {
            whole.to_string()
        } else {
            format!("{whole}.{part:03}")
        }
    }

    fn memory_bytes(&self) -> u64 {
        self.memory_mib * 1024 * 1024
    }

    /// What `--tmpfs` mounts at `/tmp`, as `docker inspect` writes it back.
    fn tmp_options(&self) -> String {
        format!("rw,nosuid,nodev,noexec,size={}m", self.tmp_mib)
    }

    /// **The size of a runner's `/dev/shm`, in MiB** (#3298): a quarter of its memory. The
    /// browser engine shares its pages' memory through it, and Docker's own 64 MiB is too
    /// little for a busy page, which then ends. It is memory-backed and counted against the
    /// runner's memory, so it gives the runner nothing past its limit.
    pub fn shm_mib(&self) -> u64 {
        self.memory_mib / 4
    }
}

/// **How long a pool's runner is left without a link from its desktop before it suspends
/// itself, by default** (#2051): a day, as the host's own `UNLINKED_FOR`. A pool sets its own
/// (`suspendAfter`, #3471) within [`LEAST_SUSPEND_AFTER`] and [`MOST_SUSPEND_AFTER`].
pub const SUSPEND_AFTER: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// The shortest a pool's runner may be left without a link before it suspends: a minute, so a
/// link that drops and comes back does not suspend it.
pub const LEAST_SUSPEND_AFTER: std::time::Duration = std::time::Duration::from_secs(60);

/// The longest a pool's runner may be left without a link before it suspends: 30 days.
pub const MOST_SUSPEND_AFTER: std::time::Duration =
    std::time::Duration::from_secs(30 * 24 * 60 * 60);

/// `duration`, where it is a time a pool's runner may be left without a link before it
/// suspends: whole seconds, [`LEAST_SUSPEND_AFTER`] to [`MOST_SUSPEND_AFTER`].
pub fn suspend_after(duration: std::time::Duration) -> Result<std::time::Duration, Refused> {
    if duration.subsec_nanos() == 0
        && (LEAST_SUSPEND_AFTER..=MOST_SUSPEND_AFTER).contains(&duration)
    {
        Ok(duration)
    } else {
        Err(refused(
            "a pool's runner suspends after at least a minute and at most 30 days without a link",
        ))
    }
}

/// One runner of the pool, as it is made: its name, its image, its user, its home, its
/// pool's limits, and how long it is left without a link before it suspends itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runner {
    name: String,
    image: Image,
    user: User,
    home: String,
    limits: Limits,
    suspends_after: std::time::Duration,
    /// Which desktop's runner it is, in its container's and volume's names ([`device_tag`]):
    /// `None` for a runner made before names carried one (#7192), which keeps the names it was
    /// made under until its desktop adopts it ([`Docker::adopt`]).
    tag: Option<String>,
    /// The name of its home volume where that is not the one its names give: a runner adopted
    /// under a desktop's tag keeps the volume it was made with, which Docker cannot rename.
    home_volume: Option<String>,
}

impl Runner {
    /// A runner called `name` (lower-case letters, digits and dashes, at most 49, starting and
    /// ending with a letter or digit), of `image`, run as `user`, whose home is `home` (the
    /// image's `HOME`: an absolute path of plain names).
    pub fn new(name: &str, image: Image, user: User, home: &str) -> Result<Runner, Refused> {
        let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
        let named = !name.is_empty()
            && name.len() <= MOST_NAME
            && name.bytes().all(|b| plain(b) || b == b'-')
            && name.bytes().next().is_some_and(plain)
            && name.bytes().last().is_some_and(plain);
        if !named {
            return Err(refused(format!(
                "\"{name}\" cannot name a runner: use lower-case letters, digits and dashes, \
                 at most {MOST_NAME}"
            )));
        }
        let segments: Vec<&str> = home.split('/').skip(1).collect();
        let plain_path = home.starts_with('/')
            && !segments.is_empty()
            && segments.iter().all(|segment| {
                !segment.is_empty()
                    && *segment != "."
                    && *segment != ".."
                    && segment
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            });
        if !plain_path {
            return Err(refused(format!(
                "the runner image's home \"{home}\" is not an absolute path of plain names"
            )));
        }
        Ok(Runner {
            name: name.to_owned(),
            image,
            user,
            home: home.to_owned(),
            limits: Limits::default(),
            suspends_after: SUSPEND_AFTER,
            tag: None,
            home_volume: None,
        })
    }

    /// This runner, made by the desktop whose device id is `device` (#7192): its container and
    /// its home volume carry [`device_tag`] after its name, so two desktops on one Docker engine
    /// each have a runner of a pool under names of their own.
    pub fn of_desktop(self, device: &str) -> Runner {
        Runner {
            tag: Some(device_tag(device)),
            ..self
        }
    }

    /// This runner, as `device`'s desktop adopts it (#7192): named for that desktop from now on,
    /// and its home volume kept under the name it has ([`Runner::volume`]).
    pub fn adopted_by(self, device: &str) -> Runner {
        let home_volume = Some(self.home_volume.clone().unwrap_or_else(|| self.volume()));
        Runner {
            tag: Some(device_tag(device)),
            home_volume,
            ..self
        }
    }

    /// This runner with its tag and home volume as they were kept (`None` where it was kept
    /// without): what a row of `runners.json` says.
    pub fn named_as_kept(self, tag: Option<String>, home_volume: Option<String>) -> Runner {
        Runner {
            tag,
            home_volume,
            ..self
        }
    }

    /// The desktop tag its names carry, where they carry one.
    pub fn tag(&self) -> Option<&str> {
        self.tag.as_deref()
    }

    /// The home volume's name where it is not the one its names give.
    pub fn home_volume_kept(&self) -> Option<&str> {
        self.home_volume.as_deref()
    }

    /// This runner, held to its pool's `limits` in place of the defaults.
    pub fn limited(self, limits: Limits) -> Runner {
        Runner { limits, ..self }
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// This runner, suspending itself after `after` without a link from its desktop, its
    /// pool's `suspendAfter` (#3471), in place of [`SUSPEND_AFTER`].
    pub fn suspending_after(self, after: std::time::Duration) -> Runner {
        Runner {
            suspends_after: after,
            ..self
        }
    }

    /// How long it is left without a link from its desktop before it suspends itself.
    pub fn suspends_after(&self) -> std::time::Duration {
        self.suspends_after
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn image(&self) -> &Image {
        &self.image
    }

    pub fn user(&self) -> User {
        self.user
    }

    /// The image's `HOME`, where the runner's home volume is mounted.
    pub fn home(&self) -> &str {
        &self.home
    }

    /// The container's name.
    pub fn container(&self) -> String {
        container_named(&self.name, self.tag.as_deref())
    }

    /// The volume that holds the container's home.
    pub fn volume(&self) -> String {
        match (&self.home_volume, &self.tag) {
            (Some(kept), _) => kept.clone(),
            (None, tag) => format!("{}-home", container_named(&self.name, tag.as_deref())),
        }
    }

    /// `docker`'s arguments that make and start the runner's container, confined as the
    /// module says, with [`SECCOMP_PROFILE`] read from `seccomp`. Its id is what `docker`
    /// prints.
    pub fn create_args(&self, seccomp: &std::path::Path) -> Vec<String> {
        self.create_args_for(None, seccomp)
    }

    /// [`Runner::create_args`], the container also labelled as made by `desktop`
    /// ([`DESKTOP_LABEL`], #2869), where one is named.
    pub fn create_args_for(&self, desktop: Option<&str>, seccomp: &std::path::Path) -> Vec<String> {
        let mut args: Vec<String> = Vec::new();
        let mut pair = |flag: &str, value: String| {
            args.push(flag.to_owned());
            args.push(value);
        };
        pair("--name", self.container());
        pair("--label", format!("{LABEL}={}", self.name));
        if let Some(desktop) = desktop {
            pair("--label", format!("{DESKTOP_LABEL}={desktop}"));
        }
        if let Some(tag) = &self.tag {
            pair("--label", format!("{DEVICE_LABEL}={tag}"));
        }
        // Said back to the person if a declared tool's program is not in the image (#4354).
        pair(
            "--env",
            format!(
                "{}={}",
                crate::sandbox::tools::POOL_IMAGE_VAR,
                self.image.as_str()
            ),
        );
        pair("--user", self.user.spelled());
        pair("--cap-drop", "ALL".into());
        pair("--security-opt", "no-new-privileges".into());
        pair("--security-opt", format!("seccomp={}", seccomp.display()));
        pair("--network", "bridge".into());
        pair("--ipc", "private".into());
        pair("--shm-size", format!("{}m", self.limits.shm_mib()));
        pair("--cgroupns", "private".into());
        pair(
            "--mount",
            format!("type=volume,source={},target={}", self.volume(), self.home),
        );
        pair("--tmpfs", format!("/tmp:{}", self.limits.tmp_options()));
        pair("--cpus", self.limits.cpus());
        pair("--memory", format!("{}m", self.limits.memory_mib));
        pair("--memory-swap", format!("{}m", self.limits.memory_mib));
        pair("--pids-limit", self.limits.pids.to_string());
        args.push("--read-only".to_owned());
        // The `purlis` the check asks whether it holds its programs from namespaces is the one
        // that serves (D-2050-26, #3702): whatever the image's own entrypoint, with the runtime's
        // init as PID 1 to reap what a chat's programs leave behind, as the image's `tini` did.
        args.push("--init".to_owned());
        args.push("--entrypoint".to_owned());
        args.push(PURLIS.to_owned());
        let mut all = vec!["run".to_owned(), "--detach".to_owned()];
        all.extend(args);
        all.push(self.image.as_str().to_owned());
        // It suspends itself after its pool's time without a link from its desktop, keeping its
        // home (#2051, #3471). The bare flag is the default, a day, so a runner image of a
        // purlis before #3471 starts as it did for a pool that keeps it.
        all.push("serve".to_owned());
        all.push(
            match crate::spelledtime::spelled(self.suspends_after, crate::spelledtime::UP_TO_HOURS)
            {
                Some(after) if self.suspends_after != SUSPEND_AFTER => {
                    format!("--suspends-unlinked={after}")
                }
                _ => "--suspends-unlinked".to_owned(),
            },
        );
        all
    }
}

/// A container's full id, as `docker run` prints it: 64 lower-case hex. A name can be taken
/// by another container once this one is gone; the id cannot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerId(String);

impl ContainerId {
    pub fn new(id: &str) -> Result<ContainerId, Refused> {
        if crate::runnerlink::is_lower_hex(id, 64) {
            Ok(ContainerId(id.to_owned()))
        } else {
            Err(refused(format!("\"{id}\" is not a container's full id")))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Its first twelve digits, as Docker shows a container's id.
    pub fn short(&self) -> &str {
        &self.0[..12]
    }
}

/// A runner's container as it was made: what every check and every link holds it to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub container: ContainerId,
    pub runner: Runner,
}

/// How a runner's sign-in is run: in a terminal the person drives, or driven by purlis with no
/// terminal (#4042).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    InATerminal,
    Driven,
    /// Driven by the person, in a terminal the runner's `purlis` makes of this size (#4043).
    InOwnTerminal(crate::engine::Size),
    /// In a terminal the person drives, by the harness's device-code flow: what is left where
    /// the browser's answer cannot reach the runner (#4044).
    DeviceInATerminal,
    /// [`Typed::InOwnTerminal`], by the harness's device-code flow: a login that waits for the
    /// browser's answer on the runner's loopback, which nothing carries from a terminal (#4044).
    DeviceInOwnTerminal(crate::engine::Size),
}

/// **How a sign-in the desktop asks for over its link to the runner is run there** (session
/// protocol 1.79): with pipes, driven by the desktop or in a terminal the runner makes.
impl From<purlis_session_protocol::session::SignInBy> for Typed {
    fn from(by: purlis_session_protocol::session::SignInBy) -> Typed {
        use purlis_session_protocol::session::SignInBy;
        let size = |columns, rows| crate::engine::Size { columns, rows };
        match by {
            SignInBy::Driven => Typed::Driven,
            SignInBy::InOwnTerminal { cols, rows } => Typed::InOwnTerminal(size(cols, rows)),
            SignInBy::DeviceInOwnTerminal { cols, rows } => {
                Typed::DeviceInOwnTerminal(size(cols, rows))
            }
        }
    }
}

impl Typed {
    /// The flag `docker exec` and `kubectl exec` run it with: `-it` in a terminal the person
    /// drives, `-i` with pipes purlis drives.
    pub fn exec_flag(self) -> &'static str {
        match self {
            Typed::InATerminal | Typed::DeviceInATerminal => "-it",
            Typed::Driven | Typed::InOwnTerminal(_) | Typed::DeviceInOwnTerminal(_) => "-i",
        }
    }
}

/// **The runner's own words that sign its profile `name` in**, to `provider`'s plan where one is
/// named, by `typed`: what `docker exec` runs in a Docker runner's container and `kubectl exec`
/// in a cluster runner's pod (#3819), so both run the same sign-in, and a login over pipes ends
/// with its input on either (#4043).
pub fn sign_in_words(typed: Typed, name: &str, provider: Option<&str>) -> Vec<String> {
    let mut words: Vec<String> = [PURLIS, "profile", "sign-in", name]
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
    if let Some(provider) = provider {
        words.extend(["--provider".to_owned(), provider.to_owned()]);
    }
    // A plan's login asks from a list in a terminal, which nothing answers when driven: a plan
    // whose login waits for the browser is told so, and only it, as a runner before #4044 knows
    // no `--way` (Copilot's device code is its login's default). Where the browser's answer
    // cannot reach the runner, the device-code flow is named (#4044).
    match typed {
        Typed::Driven
            if provider
                .is_some_and(crate::profilestore::sign_in::driven::plan_waits_for_the_browser) =>
        {
            words.extend(["--way".to_owned(), "browser".to_owned()]);
        }
        Typed::DeviceInATerminal | Typed::DeviceInOwnTerminal(_) => {
            words.extend(["--way".to_owned(), "device".to_owned()]);
        }
        Typed::InATerminal | Typed::Driven | Typed::InOwnTerminal(_) => {}
    }
    // Over pipes the login ends with its input (#4043), on a cluster runner too (#3819).
    match typed {
        Typed::InATerminal | Typed::DeviceInATerminal => {}
        Typed::Driven => words.push("--until-input-ends".to_owned()),
        Typed::InOwnTerminal(size) | Typed::DeviceInOwnTerminal(size) => words.extend([
            "--in-own-terminal".to_owned(),
            format!("{}x{}", size.columns, size.rows),
        ]),
    }
    words
}

impl Made {
    /// `docker`'s arguments for the connector (ADR 0078 §2's container preset): the bridge to
    /// the runner's host, run in the container pinned by id, as the runner's user and group
    /// by number, so no name in the image's own files decides who it runs as.
    pub fn connect_args(&self) -> Vec<String> {
        self.exec(&["bridge"])
    }

    /// `docker`'s arguments that pair the runner: the bridge's pairing, which takes the
    /// desktop's device id and key on its standard input and answers the runner's.
    pub fn pair_args(&self) -> Vec<String> {
        self.exec(&["bridge", "--pair"])
    }

    /// `docker`'s arguments that ask the runner's `purlis` its version (#2749).
    pub fn version_args(&self) -> Vec<String> {
        self.exec(&["--version"])
    }

    /// **`docker`'s arguments that ask this runner's image its `purlis` version** (ruled
    /// 2026-11-08): a container of the image pinned by digest, removed once it ends, with no
    /// network, no capability and nothing writable, so what a chat changed in the runner's own
    /// container never answers for it, and it answers where that container is gone.
    pub fn image_version_args(&self) -> Vec<String> {
        [
            "run",
            "--rm",
            "--network",
            "none",
            "--user",
            &self.runner.user.spelled(),
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--entrypoint",
            PURLIS,
            self.runner.image.as_str(),
            "--version",
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect()
    }

    /// **The name of the container that carries sign-ins to this runner** (#4011): its own
    /// container's, with `-copy`, so what a carry that stopped short left is found with this
    /// runner's ([`Docker::remove_leftovers_of`], [`Docker::copy_profiles`]).
    pub fn copy_container(&self) -> String {
        format!("{}-copy", self.runner.container())
    }

    /// **The name of the container that seeds this runner's home with code** (#9359): its own,
    /// so it is found with this runner's leftovers ([`Docker::remove_leftovers_of`]).
    pub fn seed_container(&self) -> String {
        format!("{}-seed", self.runner.container())
    }

    /// **`docker`'s arguments that seed this runner's home with code from the home volume `from`**
    /// (#9359, D13): the carry's container shape ([`Made::copy_profiles_args`]) with the runner's
    /// own confinement and the pool's memory, running the image's `purlis seed-code` over the two
    /// homes.
    pub fn seed_code_args(
        &self,
        from: &str,
        desktop: &str,
        seccomp: &std::path::Path,
        wants: &[crate::codelink::Want],
    ) -> Vec<String> {
        let limits = &self.runner.limits;
        let mut args: Vec<String> = ["run", "--rm", "--network", "none", "--read-only"]
            .map(str::to_owned)
            .into();
        let mut pair = |flag: &str, value: String| {
            args.push(flag.to_owned());
            args.push(value);
        };
        pair("--name", self.seed_container());
        pair("--label", format!("{LABEL}={}", self.runner.name()));
        pair("--label", format!("{DESKTOP_LABEL}={desktop}"));
        if let Some(tag) = &self.runner.tag {
            pair("--label", format!("{DEVICE_LABEL}={tag}"));
        }
        pair("--user", self.runner.user.spelled());
        pair("--cap-drop", "ALL".into());
        pair("--security-opt", "no-new-privileges".into());
        pair("--security-opt", format!("seccomp={}", seccomp.display()));
        pair("--tmpfs", format!("/tmp:{}", limits.tmp_options()));
        pair("--env", "HOME=/tmp".into());
        pair("--env", "GIT_NO_LAZY_FETCH=1".into());
        pair("--cpus", limits.cpus());
        pair("--memory", format!("{}m", limits.memory_mib));
        pair("--memory-swap", format!("{}m", limits.memory_mib));
        pair("--pids-limit", limits.pids.to_string());
        pair(
            "--mount",
            format!("type=volume,source={from},target=/from,readonly"),
        );
        pair(
            "--mount",
            format!("type=volume,source={},target=/to", self.runner.volume()),
        );
        pair("--entrypoint", PURLIS.into());
        args.extend([self.runner.image.as_str(), "seed-code", "/from", "/to"].map(str::to_owned));
        for want in wants {
            args.push(want.project.clone());
            args.push(want.repo.clone());
        }
        args
    }

    /// **The name of the container that reads this runner's home for its chats' conversations**
    /// (#4861): its own, and not [`Made::copy_container`], which carries sign-ins and brings
    /// conversations back under the runners lock. The read runs outside that lock, so a carry or a
    /// bring back that starts meanwhile never takes the read's container for a leftover of its own.
    pub fn read_container(&self) -> String {
        format!("{}-read", self.runner.container())
    }

    /// **The name of the container a look copies this runner's chats' conversations out in**
    /// (#10753): its own, as [`Made::read_container`] is and for the same reason. It runs outside
    /// the runners lock, so it is never the `-copy` a sign-in carry clears.
    pub fn carry_container(&self) -> String {
        format!("{}-carry", self.runner.container())
    }

    /// **`docker`'s arguments that carry `from`'s sign-ins into this runner's home** (#4011,
    /// ruled 2026-10-30): a container of this runner's image, named for it, labelled as made by
    /// `desktop` and removed once it ends, that mounts `from`'s home volume read-only and this
    /// runner's home volume, and runs [`COPY_PROFILES`] as this runner's user. It reaches no
    /// network, holds no capability and writes nothing but the new home, so nothing of the homes
    /// leaves the Docker host.
    ///
    /// The profiles in `skip`, signed out of the pool (#4145), are left where they are.
    pub fn copy_profiles_args(&self, from: &Made, desktop: &str, skip: &[String]) -> Vec<String> {
        let mut args: Vec<String> = [
            "run",
            "--rm",
            "--network",
            "none",
            "--name",
            &self.copy_container(),
            "--label",
            &format!("{LABEL}={}", self.runner.name()),
            "--label",
            &format!("{DESKTOP_LABEL}={desktop}"),
            "--user",
            &self.runner.user.spelled(),
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--pids-limit",
            "64",
            "--memory",
            "256m",
            "--cpus",
            "1",
            "--mount",
            &format!(
                "type=volume,source={},target=/from,readonly",
                from.runner.volume()
            ),
            "--mount",
            &format!("type=volume,source={},target=/to", self.runner.volume()),
            "--entrypoint",
            "/bin/sh",
            self.runner.image.as_str(),
            "-c",
            COPY_PROFILES,
            "sh",
            "/from",
            "/to",
            &crate::profilestore::carried_under_a_runner_home(),
            &crate::profilestore::carried_under_an_old_runner_home(),
            &skip.join(":"),
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
        args.extend(crate::profilestore::carried_in_a_runner_home());
        args
    }

    /// **`docker`'s arguments that read, or bring back, the conversations in `home`'s home**
    /// (#4633): as [`Made::copy_profiles_args`] carries sign-ins, a container of this runner's
    /// image, named and labelled as that carry's is, that mounts `home`'s volume read-only, and
    /// this runner's home only where `bring_back` says, and runs [`CONVERSATIONS`]. It reads as
    /// `home`'s user, whose files they are, and brings back as this runner's, the same user
    /// ([`crate::pools::bring_back`]). It reaches no network, holds no capability and writes
    /// nothing but this runner's home.
    pub fn conversations_args(&self, home: &Made, desktop: &str, bring_back: bool) -> Vec<String> {
        // A read is named and labelled for the home it reads, so a sweep of that runner's leftovers
        // takes it; a bring back for the runner it writes, as a carry of sign-ins is.
        let (container, label) = if bring_back {
            (self.copy_container(), self.runner.name())
        } else {
            (home.read_container(), home.runner.name())
        };
        self.conversations_args_in(home, desktop, bring_back, &container, label)
    }

    /// **[`Made::conversations_args`] that bring back, for a look** (#10753): in a container named
    /// and labelled for `home`, since a look's copy runs outside the runners lock.
    pub fn carry_conversations_args(&self, home: &Made, desktop: &str) -> Vec<String> {
        self.conversations_args_in(
            home,
            desktop,
            true,
            &home.carry_container(),
            home.runner.name(),
        )
    }

    fn conversations_args_in(
        &self,
        home: &Made,
        desktop: &str,
        bring_back: bool,
        container: &str,
        label: &str,
    ) -> Vec<String> {
        let user = if bring_back {
            &self.runner
        } else {
            &home.runner
        }
        .user
        .spelled();
        let mut args: Vec<String> = [
            "run",
            "--rm",
            "--network",
            "none",
            "--name",
            container,
            "--label",
            &format!("{LABEL}={label}"),
            "--label",
            &format!("{DESKTOP_LABEL}={desktop}"),
            "--user",
            &user,
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--pids-limit",
            "64",
            "--memory",
            "256m",
            "--cpus",
            "1",
            "--mount",
            &format!(
                "type=volume,source={},target=/from,readonly",
                home.runner.volume()
            ),
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
        if bring_back {
            args.push("--mount".into());
            args.push(format!(
                "type=volume,source={},target=/to",
                self.runner.volume()
            ));
        }
        args.extend(
            [
                "--entrypoint",
                "/bin/sh",
                self.runner.image.as_str(),
                "-c",
                CONVERSATIONS,
                "sh",
                CONVERSATION_FILES,
                if bring_back { "bring" } else { "seen" },
                "/from",
                if bring_back { "/to" } else { "-" },
            ]
            .iter()
            .map(|word| (*word).to_owned()),
        );
        args.extend(
            CONVERSATIONS_IN_A_RUNNER_HOME
                .iter()
                .map(|at| (*at).to_owned()),
        );
        args
    }

    /// `docker`'s arguments that run the runner's own `purlis profile sign-in` of its profile
    /// `name` (#2049), to `provider`'s plan where one is named, with a terminal the person drives:
    /// the harness's own sign-in, run on the runner in the runner's folder for that profile.
    pub fn sign_in_args(&self, name: &str, provider: Option<&str>) -> Vec<String> {
        self.sign_in_args_by(Typed::InATerminal, name, provider)
    }

    /// [`Made::sign_in_args`], by `typed`: in a terminal the person drives (`-it`), or with its
    /// input and output pipes (`-i`, #4042), for purlis to drive or to carry a terminal the
    /// runner's `purlis` makes. Over pipes the login ends with its input (#4043), since ending
    /// `docker exec` ends nothing in the container.
    pub fn sign_in_args_by(&self, typed: Typed, name: &str, provider: Option<&str>) -> Vec<String> {
        let mut args: Vec<String> = [
            "exec",
            typed.exec_flag(),
            "--user",
            &self.runner.user.spelled(),
            self.container.as_str(),
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
        args.extend(sign_in_words(typed, name, provider));
        args
    }

    /// `docker`'s arguments that run the runner's own sign-out of its profile `name` (#4043).
    pub fn sign_out_args(&self, name: &str) -> Vec<String> {
        self.exec(&["profile", "sign-out", name])
    }

    /// [`Made::sign_out_args`], with a terminal the person answers in (#4124): for a harness whose
    /// sign-out asks which sign-in goes.
    pub fn sign_out_in_a_terminal_args(&self, name: &str) -> Vec<String> {
        let mut args = self.sign_out_args(name);
        args[1] = "-it".to_owned();
        args
    }

    fn exec(&self, words: &[&str]) -> Vec<String> {
        let mut args: Vec<String> = [
            "exec",
            "-i",
            "--user",
            &self.runner.user.spelled(),
            self.container.as_str(),
            PURLIS,
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
        args.extend(words.iter().map(|word| (*word).to_owned()));
        args
    }
}

/// What the daemon's check says of the engine a container runs on (#2680).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Engine {
    /// A rootless Podman, which loads no AppArmor profile for a container.
    pub rootless: bool,
}

/// **Which seccomp profile a runner's container runs** (#3410), as the check found it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seccomp {
    /// The runner's own, [`SECCOMP_PROFILE`]: a server a chat starts there listens where it
    /// was bound, and the browser engine makes its sandbox there.
    Runners,
    /// The runner's profile as a purlis made it from #3410 until #3298
    /// ([`EARLIER_SECCOMP_PROFILE`]): a server a chat starts there listens, and the browser
    /// engine cannot make its sandbox, so no browser starts there until the runner is removed
    /// and added again. It is stricter than the runner's own, so the runner is still linked.
    RunnersEarlier,
    /// The runtime's own default, which a runner made before #3410 runs. It is stricter than
    /// the runner's (it refuses `pidfd_getfd`), so the runner is still linked, and no server a
    /// chat starts there listens until the runner is removed and added again.
    RuntimeDefault,
}

/// Whether `inspected`, what `docker inspect <container>` printed, is `made`'s container,
/// running and confined exactly as [`Runner::create_args`] made it, on a rootful engine.
/// Anything else is refused, with what differs: a field missing, or of another shape, included.
pub fn check(inspected: &serde_json::Value, made: &Made) -> Result<(), Refused> {
    check_on(inspected, made, Engine::default()).map(drop)
}

/// [`check`], on the `engine` the daemon's check found ([`check_podman`]): the seccomp profile
/// the container runs, where it passes.
pub fn check_on(
    inspected: &serde_json::Value,
    made: &Made,
    engine: Engine,
) -> Result<Seccomp, Refused> {
    checked_on(inspected, made, engine, true)
}

/// The most kept of what a runner's sign-in check prints, on each of its outputs.
const STANDING_MOST: u64 = 64 * 1024;

/// How long a runner's sign-in check is waited for.
const STANDING_WITHIN: std::time::Duration = std::time::Duration::from_secs(180);

/// **What a runner's `purlis profile sign-in <name> --check` answered** (#4113), by how it exited
/// ([`check_exit`]): `None` where it keeps no profile of that name. The words are read only where
/// the status alone does not settle it: a purlis before these statuses exits 0 for an answer it
/// cannot be sure of, and 1 for signed out and for a refusal alike ([`standing_said`]). Exiting 0
/// having said nothing at all is no answer. `Err`, in the runner's own words cut short, for
/// anything else.
///
/// [`check_exit`]: crate::profilestore::sign_in::check_exit
pub fn standing_answered(
    name: &str,
    status: Option<i32>,
    printed: &str,
) -> Result<Option<crate::profilestore::sign_in::Standing>, String> {
    use crate::profilestore::sign_in::{Standing, check_exit};
    let is = |code: u8| status == Some(i32::from(code));
    if is(check_exit::NOT_KEPT) {
        return Ok(None);
    }
    if is(check_exit::SIGNED_OUT) {
        return Ok(Some(Standing::SignedOut));
    }
    if is(check_exit::CANNOT_TELL) {
        return Ok(Some(Standing::CannotTell));
    }
    if is(check_exit::FETCHING) {
        return Ok(Some(Standing::Fetching));
    }
    match standing_said(name, printed) {
        Err(_) if status == Some(0) && !printed.trim().is_empty() => Ok(Some(Standing::SignedIn)),
        said => said.map(Some),
    }
}

/// **What a purlis before the statuses [`standing_answered`] reads said of `name`, in `printed`**:
/// signed in, not signed in, fetching, or that its harness cannot tell, each by the words that
/// command writes. `Err`, in the runner's own words cut short, for anything else, such as a
/// profile it does not keep.
pub fn standing_said(
    name: &str,
    printed: &str,
) -> Result<crate::profilestore::sign_in::Standing, String> {
    use crate::profilestore::sign_in::Standing;
    let (signed_in, signed_out) = (
        format!("'{name}' is signed in "),
        format!("'{name}' is not "),
    );
    for line in printed.lines() {
        if line.starts_with(&signed_in) {
            return Ok(Standing::SignedIn);
        }
        if line.starts_with(&signed_out) {
            return Ok(Standing::SignedOut);
        }
        if line.contains(&format!("cannot tell whether '{name}'")) {
            return Ok(Standing::CannotTell);
        }
        if line.contains(&format!("cannot yet say whether '{name}'")) {
            return Ok(Standing::Fetching);
        }
    }
    let last = printed.lines().rfind(|line| !line.trim().is_empty());
    Err(format!(
        "the runner says: {}",
        crate::shown::short(last.unwrap_or("nothing"))
    ))
}

/// **A runner removed outside purlis** (#4149, [`Docker::gone`]): Docker lists no container
/// of its id. Whether its home volume is still there, whose sign-ins a runner made again takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone {
    pub home_kept: bool,
}

/// **Why Docker lists no container of a runner's id** ([`Docker::missing`], #4166): it was
/// removed, or Docker now reaches another engine than the one that made the runner, whose
/// container may well be there still.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Removed(Gone),
    OnAnotherEngine,
}

/// What [`Docker::resumed`] did: what it read of the container first, and whether it started it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resumed {
    pub before: Ran,
    pub started: bool,
}

/// Whether `inspected`, what `docker inspect <container>` printed, says the container runs.
pub fn is_running(inspected: &serde_json::Value) -> bool {
    inspected.pointer("/0/State/Running") == Some(&serde_json::Value::Bool(true))
}

/// **What Docker says of a container's latest run** (#3492): whether it runs, when it started,
/// and when its last run ended, each in seconds since the epoch and `None` where Docker gives
/// no time (a container never started says `0001-01-01T00:00:00Z`). The runner hours record
/// is written from these ([`crate::runnerhours::seen`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ran {
    pub running: bool,
    pub started: Option<u64>,
    pub finished: Option<u64>,
}

/// [`Ran`], from what `docker inspect <container>` printed.
pub fn ran(inspected: &serde_json::Value) -> Ran {
    let at = |key: &str| {
        inspected
            .pointer(&format!("/0/State/{key}"))
            .and_then(serde_json::Value::as_str)
            .and_then(|text| str::parse::<jiff::Timestamp>(text).ok())
            .and_then(|time| u64::try_from(time.as_second()).ok())
            .filter(|secs| *secs > 0)
    };
    Ran {
        running: is_running(inspected),
        started: at("StartedAt"),
        finished: at("FinishedAt"),
    }
}

/// What a check that refuses a linked runner's container tells the person to do: the runner is
/// still there, and only a new one is made as purlis checks it.
const ADD_AGAIN: &str = "remove the runner and add it again";

/// What the same refusal says as the runner is added instead, where purlis has already
/// removed what the add made (#6181): there is no runner left to remove.
const ADDED_AND_REMOVED: &str = "so the pool wasn't made, and purlis removed what it made. Try \
     again, or choose another image for the pool";

/// **`why` a runner being added was refused, said for the add** (#6181): a check's
/// [`ADD_AGAIN`] is for a runner that is still there, and an add removes its own.
fn said_for_the_add(why: Refused) -> Refused {
    match why
        .0
        .strip_suffix(&format!(", so purlis does not link to it; {ADD_AGAIN}"))
    {
        Some(what) => refused(format!("{what}, {ADDED_AND_REMOVED}")),
        None => why,
    }
}

/// **How a container that stopped ended** (#6181): what Docker says of its end, read from
/// `docker inspect`'s `State`, so an add that removes it can say why it stopped first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopped {
    /// Its program's exit code, where Docker gives one.
    pub exit_code: Option<i64>,
    /// Whether the kernel ended it for going past its memory limit.
    pub oom_killed: bool,
    /// What Docker said where it could not start the program; empty where it did.
    pub error: String,
}

/// [`Stopped`], from what `docker inspect <container>` printed: `None` where the container
/// runs, or where Docker does not say it is stopped.
pub fn stopped(inspected: &serde_json::Value) -> Option<Stopped> {
    let state = inspected.pointer("/0/State")?;
    if state.get("Running")? != &serde_json::Value::Bool(false) {
        return None;
    }
    Some(Stopped {
        exit_code: state.get("ExitCode").and_then(serde_json::Value::as_i64),
        oom_killed: state.get("OOMKilled") == Some(&serde_json::Value::Bool(true)),
        error: state
            .get("Error")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned(),
    })
}

/// The most of one line of a container's output said in the window (#6181): its whole log is
/// in the app's log.
const MOST_OF_A_LINE: usize = 300;

/// **`text`'s last line with something on it**, without what a terminal reads as a control or an
/// address's user and password, and then cut to [`MOST_OF_A_LINE`] characters.
fn last_line(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).rfind(|line| !line.is_empty())?;
    let plain: String = line.chars().filter(|c| !c.is_control()).collect();
    let plain = crate::shown::without_userinfo(&plain);
    Some(match plain.char_indices().nth(MOST_OF_A_LINE) {
        Some((at, _)) => format!("{}…", &plain[..at]),
        None => plain,
    })
}

/// **Why runner `name`'s container stopped as it was added, in plain words** (#6181): what
/// Docker said of its end (`stopped`), the last line its program wrote (`last`), and what the
/// person can do. purlis has already removed what the add made.
pub fn stopped_said(name: &str, stopped: &Stopped, last: Option<&str>) -> String {
    if last.is_some_and(names_a_full_disk) {
        return disk_full_said(FullAt::Stopped, last);
    }
    let wrote = last
        .map(|line| format!(" Its last words were: \"{line}\"."))
        .unwrap_or_default();
    if stopped.oom_killed {
        return format!(
            "runner {name}'s container ran out of memory as it started, so the pool wasn't made, \
             and purlis removed what it made.{wrote} Give the pool more memory, then try again"
        );
    }
    if !stopped.error.is_empty() {
        return format!(
            "Docker could not start runner {name}'s container: it said \"{}\". So the pool \
             wasn't made, and purlis removed what it made. Try again, or choose another image \
             for the pool",
            stopped.error
        );
    }
    let code = stopped
        .exit_code
        .map(|code| format!(" (exit code {code})"))
        .unwrap_or_default();
    format!(
        "runner {name}'s container stopped as soon as it started{code}, so the pool wasn't \
         made, and purlis removed what it made.{wrote} Try again; if it stops again, change \
         the pool's image or limits. Everything it wrote is in the app's log"
    )
}

/// **Whether `text` says a disk was full** (#6205): the kernel's `ENOSPC`, as Rust (`os error
/// 28`), Go and C spell it. Only a runner's own last words, or what Docker said of a run, are
/// read so: never a harness's output (ADR 0076).
pub fn names_a_full_disk(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    text.contains("no space left on device")
        || text.contains("os error 28")
        || text.contains("enospc")
}

/// **What makes room on Docker's disk**, said to a person who is not a Docker expert (#6205).
/// `docker system prune` keeps volumes, so a runner it removes keeps its home and sign-ins,
/// and its pool offers Make the runner again.
const MAKE_ROOM: &str = "Docker keeps its images, containers and volumes on a disk of its own, \
     apart from this computer's. To make room, run docker system df to see what takes it, then \
     docker system prune to remove what nothing uses (a suspended pool's runner it removes can be \
     made again from its pool, with its sign-ins), or give Docker a bigger disk: in Docker \
     Desktop, under Settings, then Resources";

/// **The least free disk a runner is made on** (#6205): one byte in a decimal gigabyte, as
/// `docker system df` counts. A runner's `serve` starts in a few megabytes, but its first clone
/// and build take hundreds; below this a pool that starts fills its disk as it is first used.
const LEAST_FREE: u64 = 1_000_000_000;

/// `bytes`, as `docker system df` writes a size: decimal, `MB` below a gigabyte.
pub(crate) fn size_said(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        // One decimal place, rounded down: never more than there is.
        let tenths = bytes / 100_000_000;
        format!("{}.{} GB", tenths / 10, tenths % 10)
    } else {
        format!("{} MB", bytes / 1_000_000)
    }
}

/// **The bytes free on the disk under `/`**, from what `df -Pk /` printed (`printed`): POSIX's
/// format, a header and then one line whose fourth field is what is available, in kibibytes.
/// `None` where it does not read so: nothing is guessed.
pub fn free_from_df(printed: &str) -> Option<u64> {
    let line = printed
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())?;
    let available: u64 = line.split_whitespace().nth(3)?.parse().ok()?;
    available.checked_mul(1024)
}

/// **How Docker's disk stands for a runner** (#6205), as a container of the runner's image sees
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Room {
    Enough,
    /// Less free than a runner needs: what is free, where `df` said.
    Short(Option<u64>),
    /// The image's `df` couldn't even start for a full disk: its last line.
    FullSaid(String),
    /// The image has no `df`, or the engine didn't answer: nothing is held up.
    Unknown,
}

/// **When an add found Docker's disk full** (#6205).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullAt {
    /// Before anything was made, with what was free, where that was read.
    Before(Option<u64>),
    /// As Docker made the runner, which purlis then removed: what Docker said is said.
    Made,
    /// As the runner started, which purlis then removed: its last words are said.
    Stopped,
}

/// **Why an add was refused on a Docker whose disk is full** (#6205), `at` when it was found,
/// with its runner's or Docker's own words (`last`) said after.
pub fn disk_full_said(at: FullAt, last: Option<&str>) -> String {
    let head = match at {
        FullAt::Before(Some(free)) => format!(
            "Docker's disk is full: it has {} free, and a runner needs at least {}, so the pool \
             wasn't made.",
            size_said(free),
            size_said(LEAST_FREE)
        ),
        FullAt::Before(None) => "Docker's disk is full, so the pool wasn't made.".to_owned(),
        FullAt::Made | FullAt::Stopped => {
            "Docker's disk is full, so the pool wasn't made, and purlis removed what it made."
                .to_owned()
        }
    };
    let by = if at == FullAt::Stopped {
        "The runner's last words were"
    } else {
        "Docker said"
    };
    let wrote = last
        .map(|line| format!(" {by}: \"{line}\"."))
        .unwrap_or_default();
    format!("{head} {MAKE_ROOM}. Then try again.{wrote}")
}

/// **Docker's disk on another machine, `host`, found full** (#6272, ADR 0123 §7): #6205's words,
/// naming the machine, with what was `free` where `df` said. The way to make room there is the
/// finding's to say.
#[must_use]
pub fn disk_full_there(host: &str, free: Option<u64>) -> String {
    match free {
        Some(free) => format!(
            "Docker's disk on {host} is full: it has {} free, and a runner needs at least {}",
            size_said(free),
            size_said(LEAST_FREE)
        ),
        None => format!("Docker's disk on {host} is full"),
    }
}

/// **Whether `free` bytes are too few to make a runner on** (#6205).
#[must_use]
pub fn too_little_free(free: u64) -> bool {
    free < LEAST_FREE
}

/// **Why runner `name` stopped later on a full disk**, said on its pool's row (#6205).
pub fn stopped_on_a_full_disk_said(name: &str, last: &str) -> String {
    format!(
        "Docker's disk is full, so runner {name} stopped. {MAKE_ROOM}. Then start a chat on the \
         pool, and purlis starts its runner again. The runner's last words were: \"{last}\""
    )
}

/// `why`, said as a full disk where its words name one (#6205).
fn full_disk_or(why: Refused) -> Refused {
    if names_a_full_disk(&why.0) {
        let last = last_line(&why.0);
        refused(disk_full_said(FullAt::Made, last.as_deref()))
    } else {
        why
    }
}

/// **The disk each volume holds, by its name** (#3493), from what `docker system df -v` printed
/// (`printed`): its `Local Volumes space usage` table, as Docker and Podman both write it, a
/// volume's name first on its line and its size last. A size is read as both write one (Go's
/// `units.HumanSize`, decimal: `0B`, `512kB`, `1.234GB`), in bytes; a volume whose size is not
/// written so (`N/A`, where Docker did not work it out) is listed with none, so nothing is guessed.
/// Podman will not print this verbose table in another format, so the table is read rather than
/// `--format`. **Refused where there is no such table**, or its header is not the one purlis knows
/// (#3856): that says nothing of any volume, and an empty answer would say none is there. Why is
/// worded to follow "Docker said:", as Devices shows it.
pub fn homes_held(
    printed: &str,
) -> Result<std::collections::BTreeMap<String, Option<u64>>, Refused> {
    let mut lines = printed
        .lines()
        .skip_while(|line| !line.trim_start().starts_with("Local Volumes space usage"));
    if lines.next().is_none() {
        return Err(refused("no list of its volumes and what each holds"));
    }
    let header = lines.find(|line| !line.trim().is_empty());
    if !header.is_some_and(|line| {
        line.split_whitespace()
            .eq(["VOLUME", "NAME", "LINKS", "SIZE"])
    }) {
        return Err(refused("a list of its volumes that purlis can't read"));
    }
    Ok(lines
        .take_while(|line| !line.trim().is_empty())
        .filter_map(|line| {
            // Its name, its links, its size.
            let words: Vec<&str> = line.split_whitespace().collect();
            let (name, rest) = words.split_first()?;
            let size = match rest {
                [_, .., size] => bytes_of(size),
                _ => None,
            };
            Some(((*name).to_owned(), size))
        })
        .collect())
}

/// `size` as Go's `units.HumanSize` writes it (`1.234GB`), in bytes; `None` where it is not.
fn bytes_of(size: &str) -> Option<u64> {
    const UNITS: [&str; 9] = ["B", "kB", "MB", "GB", "TB", "PB", "EB", "ZB", "YB"];
    let at = size.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
    let (number, unit) = size.split_at(at);
    let power = UNITS
        .iter()
        .position(|one| one.eq_ignore_ascii_case(unit))?;
    let (whole, part) = number.split_once('.').unwrap_or((number, ""));
    if whole.is_empty() || part.len() > 9 || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let digits: u128 = format!("{whole}{part}").parse().ok()?;
    let scale = 1000u128.checked_pow(u32::try_from(power).ok()?)?;
    let bytes = digits.checked_mul(scale)? / 10u128.pow(u32::try_from(part.len()).ok()?);
    Some(u64::try_from(bytes).unwrap_or(u64::MAX))
}

/// **How a runner's container was made to suspend itself** (#3717), which its pool's
/// `suspendAfter` does not say for a runner made before it: a runner made before purlis
/// suspended runners (#2051) never does, and one made before a pool had its own time (#3471)
/// keeps the time it was made with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MadeSuspending {
    /// It was made with `serve` alone, and never suspends itself.
    Never,
    /// It suspends itself after this long without a link from its desktop.
    After(std::time::Duration),
}

/// [`MadeSuspending`], from the command `docker inspect <container>` says it was made with
/// (`Config.Cmd`, as [`Runner::create_args`] gives it); `None` where that is not a runner's
/// `serve` as purlis makes one, a time outside [`suspend_after`]'s bounds included.
pub fn made_suspending(inspected: &serde_json::Value) -> Option<MadeSuspending> {
    let words: Vec<&str> = inspected
        .pointer("/0/Config/Cmd")?
        .as_array()?
        .iter()
        .map(serde_json::Value::as_str)
        .collect::<Option<_>>()?;
    match words.as_slice() {
        ["serve"] => Some(MadeSuspending::Never),
        ["serve", "--suspends-unlinked"] => Some(MadeSuspending::After(SUSPEND_AFTER)),
        ["serve", flag] => {
            let after = flag.strip_prefix("--suspends-unlinked=")?;
            // Held to the bounds `purlis serve` holds it to: a time it refuses is none it
            // suspends after.
            crate::spelledtime::read(after, crate::spelledtime::UP_TO_HOURS)
                .filter(|after| suspend_after(*after).is_ok())
                .map(MadeSuspending::After)
        }
        _ => None,
    }
}

/// [`check_on`], the container's running held to it only where `running` says so: a suspended
/// runner is checked as it was made before it is started again (#2051).
fn checked_on(
    inspected: &serde_json::Value,
    made: &Made,
    engine: Engine,
    running: bool,
) -> Result<Seccomp, Refused> {
    let not = |what: &str| {
        refused(format!(
            "runner {}'s container {what}, so purlis does not link to it; {ADD_AGAIN}",
            made.runner.name
        ))
    };
    let unreadable = |field: &str| {
        not(&format!(
            "could not be checked ({field} is not as Docker writes it)"
        ))
    };
    let one = match inspected.as_array().map(Vec::as_slice) {
        Some([one]) => one,
        _ => return Err(not("is not one container")),
    };
    let text = |pointer: &str| -> Result<&str, Refused> {
        one.pointer(pointer)
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| unreadable(pointer))
    };
    let truth = |pointer: &str| -> Result<bool, Refused> {
        one.pointer(pointer)
            .and_then(serde_json::Value::as_bool)
            .ok_or_else(|| unreadable(pointer))
    };
    // A list Docker writes as `null` when it is empty.
    let list = |pointer: &str| -> Result<Vec<serde_json::Value>, Refused> {
        match one.pointer(pointer) {
            Some(serde_json::Value::Null) => Ok(Vec::new()),
            Some(serde_json::Value::Array(items)) => Ok(items.clone()),
            _ => Err(unreadable(pointer)),
        }
    };
    let words = |pointer: &str| -> Result<Vec<String>, Refused> {
        list(pointer)?
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| unreadable(pointer))
            })
            .collect()
    };

    // Podman writes its own shape of what Docker writes (#2680): told by the field Docker
    // never writes, its OCI runtime's name. Each field below is held to the words of the one
    // that wrote it, as `hosts/` recorded them.
    let podman = one.get("OCIRuntime").is_some();
    if text("/Id")? != made.container.as_str() {
        return Err(not("is not the one pinned when it was made"));
    }
    if one
        .pointer(&format!("/Config/Labels/{}", LABEL.replace('/', "~1")))
        .and_then(serde_json::Value::as_str)
        != Some(made.runner.name.as_str())
    {
        return Err(not("does not carry the runner's label"));
    }
    if text("/Config/Image")? != made.runner.image.as_str() {
        return Err(not("does not run the image pinned when it was made"));
    }
    if text("/Config/User")? != made.runner.user.spelled() {
        return Err(not("does not run as the user it was made with"));
    }
    if truth("/HostConfig/Privileged")? {
        return Err(not("is privileged"));
    }
    let options = words("/HostConfig/SecurityOpt")?;
    if !options.iter().any(|option| is_no_new_privileges(option)) {
        return Err(not("may gain new privileges"));
    }
    // The runner's seccomp profile, or, on a runner made before it, its earlier one or the
    // runtime's own default (no seccomp option at all), each stricter.
    let seccomp = if let Some(seccomp) = options
        .iter()
        .find_map(|option| the_runners_seccomp(option, podman))
    {
        seccomp
    } else if options.iter().any(|option| option.starts_with("seccomp")) {
        return Err(not("does not have the runner's seccomp profile"));
    } else {
        Seccomp::RuntimeDefault
    };
    if let Some(option) = options.iter().find(|option| {
        !is_no_new_privileges(option) && the_runners_seccomp(option, podman).is_none()
    }) {
        let named = option.split(['=', ':']).next().unwrap_or_default();
        return Err(not(&format!(
            "has a security option of its own ({named}), where purlis keeps the runtime's defaults"
        )));
    }
    let apparmor = text("/AppArmorProfile")?;
    let default_apparmor = if podman {
        // `containers-default-<version>`, which rootful Podman loads on an AppArmor host; none
        // only on rootless Podman, which cannot load one, and whose user namespace is the wall
        // there (ADR 0089 §10).
        (engine.rootless && apparmor.is_empty()) || is_containers_default(apparmor)
    } else {
        matches!(apparmor, "" | "docker-default")
    };
    if !default_apparmor {
        return Err(not("does not have the runtime's default AppArmor profile"));
    }
    // No SELinux host has been measured (#2680): a container one labels is refused until one is.
    if !text("/ProcessLabel")?.is_empty() || !text("/MountLabel")?.is_empty() {
        return Err(not(
            "carries an SELinux label, and purlis has not been measured on an SELinux host yet",
        ));
    }
    if !words("/HostConfig/CapAdd")?.is_empty() {
        return Err(not("has a capability added"));
    }
    // Podman writes `--cap-drop ALL` as each capability it would have given, and says what the
    // container holds: none, effective or bounding.
    let none_held = |pointer: &str| -> Result<bool, Refused> { Ok(list(pointer)?.is_empty()) };
    let all_dropped = if podman {
        none_held("/EffectiveCaps")? && none_held("/BoundingCaps")?
    } else {
        words("/HostConfig/CapDrop")?
            .iter()
            .any(|cap| cap.eq_ignore_ascii_case("ALL"))
    };
    if !all_dropped {
        return Err(not("keeps capabilities"));
    }
    if text("/HostConfig/NetworkMode")? != "bridge" {
        return Err(not("does not have a network of its own on Docker's bridge"));
    }
    for (pointer, what) in [
        ("/HostConfig/PidMode", "processes"),
        ("/HostConfig/UTSMode", "host name"),
        ("/HostConfig/UsernsMode", "users"),
    ] {
        let mode = text(pointer)?;
        // Podman writes a namespace of the container's own as `private`.
        let own = mode.is_empty() || (podman && mode == "private" && what != "users");
        if !own {
            return Err(not(&format!(
                "shares its {what} with the machine or another container"
            )));
        }
    }
    if text("/HostConfig/IpcMode")? != "private" {
        return Err(not(
            "may share its memory with other containers (its IPC namespace is not private); \
             purlis makes runners with `--ipc private`, and a daemon that changes that is \
             refused",
        ));
    }
    let cgroupns = if podman {
        text("/HostConfig/CgroupMode")?
    } else {
        text("/HostConfig/CgroupnsMode")?
    };
    if cgroupns != "private" {
        return Err(not(
            "shares the machine's cgroup namespace; purlis needs a Docker on cgroup v2 that \
             gives each container a cgroup namespace of its own (`--cgroupns private`)",
        ));
    }
    // Podman writes no device requests at all.
    let requests = if podman && one.pointer("/HostConfig/DeviceRequests").is_none() {
        Vec::new()
    } else {
        list("/HostConfig/DeviceRequests")?
    };
    if !list("/HostConfig/Devices")?.is_empty() || !requests.is_empty() {
        return Err(not("is given a device of this machine"));
    }
    // Podman writes the home's volume among the binds, with the options it mounts it with.
    let binds = words("/HostConfig/Binds")?;
    let binds_its_home_alone = if podman {
        binds
            == [format!(
                "{}:{}:rw,rprivate,nosuid,nodev,rbind",
                made.runner.volume(),
                made.runner.home
            )]
    } else {
        binds.is_empty()
    };
    if !list("/HostConfig/VolumesFrom")?.is_empty() || !binds_its_home_alone {
        return Err(not(
            "is given another container's or this machine's folders",
        ));
    }
    let ports_given = match one.pointer("/HostConfig/PortBindings") {
        Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::Object(bound)) => !bound.is_empty(),
        _ => return Err(unreadable("/HostConfig/PortBindings")),
    };
    if ports_given || truth("/HostConfig/PublishAllPorts")? {
        return Err(not("publishes a port on this machine"));
    }
    let networks = one
        .pointer("/NetworkSettings/Networks")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| unreadable("/NetworkSettings/Networks"))?;
    // Podman's default bridge is the network it names `podman`.
    let bridge = if podman { "podman" } else { "bridge" };
    if networks.len() != 1 || !networks.contains_key(bridge) {
        return Err(not("is on a network other than Docker's default bridge"));
    }
    // Absent, `null` or empty: Docker writes none for a container made without one.
    match one.pointer("/HostConfig/Sysctls") {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Object(set)) if set.is_empty() => {}
        Some(serde_json::Value::Object(_)) => {
            return Err(not("is given a kernel setting of its own"));
        }
        Some(_) => return Err(unreadable("/HostConfig/Sysctls")),
    }
    if !truth("/HostConfig/ReadonlyRootfs")? {
        return Err(not("may write to its root file system"));
    }
    let limits = made.runner.limits;
    // Podman writes the options it mounts it with after those it was given.
    let tmp_options = if podman {
        format!("{},rprivate,tmpcopyup", limits.tmp_options())
    } else {
        limits.tmp_options()
    };
    let tmp_only = match one.pointer("/HostConfig/Tmpfs") {
        Some(serde_json::Value::Object(set)) => {
            set.len() == 1
                && set.get("/tmp").and_then(serde_json::Value::as_str) == Some(tmp_options.as_str())
        }
        None | Some(serde_json::Value::Null) => false,
        Some(_) => return Err(unreadable("/HostConfig/Tmpfs")),
    };
    if !tmp_only {
        return Err(not(
            "does not have its /tmp, and no other memory-backed folder, as it was made",
        ));
    }
    let number = |pointer: &str| -> Result<i64, Refused> {
        one.pointer(pointer)
            .and_then(serde_json::Value::as_i64)
            .ok_or_else(|| unreadable(pointer))
    };
    let held = |pointer: &str, value: u64| -> Result<bool, Refused> {
        Ok(u64::try_from(number(pointer)?).ok() == Some(value))
    };
    if !held(
        "/HostConfig/NanoCpus",
        u64::from(limits.millicpus) * 1_000_000,
    )? {
        return Err(not("is not held to its pool's CPU limit"));
    }
    if !held("/HostConfig/Memory", limits.memory_bytes())?
        || !held("/HostConfig/MemorySwap", limits.memory_bytes())?
    {
        return Err(not(
            "is not held to its pool's memory limit, with no swap beyond it",
        ));
    }
    if !held("/HostConfig/PidsLimit", u64::from(limits.pids))? {
        return Err(not("is not held to its pool's process limit"));
    }
    match one.pointer("/HostConfig/OomKillDisable") {
        // Docker writes it for every container, `null` when it was never asked for.
        Some(serde_json::Value::Null) | Some(serde_json::Value::Bool(false)) => {}
        Some(serde_json::Value::Bool(true)) => {
            return Err(not("is never ended when it runs out of memory"));
        }
        None | Some(_) => return Err(unreadable("/HostConfig/OomKillDisable")),
    }
    held_to_defaults(one, made, podman).map_err(|held| match held {
        Held::Not(what) => not(what),
        Held::Unreadable(field) => unreadable(&field),
    })?;
    // Podman writes `oci` here and its runtime's own name beside it.
    let standard_runtime = if podman {
        text("/HostConfig/Runtime")? == "oci" && matches!(text("/OCIRuntime")?, "runc" | "crun")
    } else {
        matches!(
            text("/HostConfig/Runtime")?,
            "runc" | "crun" | "io.containerd.runc.v2"
        )
    };
    if !standard_runtime {
        return Err(not("does not run on a standard container runtime"));
    }
    let mounts = list("/Mounts")?;
    let only_its_home = match mounts.as_slice() {
        [home] => {
            home.get("Type").and_then(serde_json::Value::as_str) == Some("volume")
                && home.get("Name").and_then(serde_json::Value::as_str)
                    == Some(made.runner.volume().as_str())
                && home.get("Destination").and_then(serde_json::Value::as_str)
                    == Some(made.runner.home.as_str())
                && home.get("Driver").and_then(serde_json::Value::as_str) == Some("local")
        }
        _ => false,
    };
    if !only_its_home {
        return Err(not("holds a folder that is not its own home's volume"));
    }
    if running && !truth("/State/Running")? {
        return Err(not("is not running"));
    }
    Ok(seccomp)
}

/// **The HostConfig fields Docker and Podman write**: every one the check reads, holds to its
/// default in [`held_to_defaults`], or knows to widen nothing a runner may do. A field not on
/// it could not be checked, so a container that carries one is refused.
const HOST_CONFIG_FIELDS: &[&str] = &[
    "Annotations",
    "AutoRemove",
    "AutoRemoveImage",
    "Binds",
    "BlkioDeviceReadBps",
    "BlkioDeviceReadIOps",
    "BlkioDeviceWriteBps",
    "BlkioDeviceWriteIOps",
    "BlkioWeight",
    "BlkioWeightDevice",
    "CapAdd",
    "CapDrop",
    "Cgroup",
    "CgroupConf",
    "CgroupManager",
    "CgroupMode",
    "CgroupParent",
    "Cgroups",
    "CgroupnsMode",
    "ConsoleSize",
    "ContainerIDFile",
    "CpuCount",
    "CpuPercent",
    "CpuPeriod",
    "CpuQuota",
    "CpuRealtimePeriod",
    "CpuRealtimeRuntime",
    "CpuShares",
    "CpusetCpus",
    "CpusetMems",
    "DeviceCgroupRules",
    "DeviceRequests",
    "Devices",
    "DiskQuota",
    "Dns",
    "DnsOptions",
    "DnsSearch",
    "ExtraHosts",
    "GroupAdd",
    "HostsFile",
    "IDMappings",
    "IOMaximumBandwidth",
    "IOMaximumIOps",
    "Init",
    "IntelRdtClosID",
    "IpcMode",
    "Isolation",
    "KernelMemory",
    "KernelMemoryTCP",
    "Links",
    "LogConfig",
    "MaskedPaths",
    "Memory",
    "MemoryReservation",
    "MemorySwap",
    "MemorySwappiness",
    "Mounts",
    "NanoCpus",
    "NetworkMode",
    "OomKillDisable",
    "OomScoreAdj",
    "PidMode",
    "PidsLimit",
    "PortBindings",
    "Privileged",
    "PublishAllPorts",
    "ReadonlyPaths",
    "ReadonlyRootfs",
    "RestartPolicy",
    "Runtime",
    "SecurityOpt",
    "ShmSize",
    "StorageOpt",
    "Sysctls",
    "Tmpfs",
    "UTSMode",
    "Ulimits",
    "UsernsMode",
    "VolumeDriver",
    "VolumesFrom",
];

/// Why a container's HostConfig is not as the pool made it ([`held_to_defaults`]).
enum Held {
    /// What it does that the pool did not make it do.
    Not(&'static str),
    /// A field that is not as Docker or Podman writes it.
    Unreadable(String),
}

/// **The HostConfig fields a pool never sets, held to their defaults**, and the one it sets
/// beside them (`/dev/shm`'s size), each absent or as Docker (or, where `podman`, Podman)
/// writes it; and no field the check does not know ([`HOST_CONFIG_FIELDS`]).
fn held_to_defaults(one: &serde_json::Value, made: &Made, podman: bool) -> Result<(), Held> {
    use serde_json::Value;
    let Some(config) = one.get("HostConfig").and_then(Value::as_object) else {
        return Err(Held::Unreadable("/HostConfig".into()));
    };
    if let Some(unknown) = config
        .keys()
        .find(|key| !HOST_CONFIG_FIELDS.contains(&key.as_str()))
    {
        return Err(Held::Unreadable(format!("/HostConfig/{unknown}")));
    }
    let field = |name: &str| config.get(name).filter(|value| !value.is_null());
    let unreadable = |name: &str| Held::Unreadable(format!("/HostConfig/{name}"));
    // Each of these is a list a pool never asks for.
    for (name, what) in [
        ("GroupAdd", "is in groups its user is not"),
        ("DeviceCgroupRules", "may reach a device by a cgroup rule"),
    ] {
        match field(name) {
            None => {}
            Some(Value::Array(list)) if list.is_empty() => {}
            Some(Value::Array(_)) => return Err(Held::Not(what)),
            Some(_) => return Err(unreadable(name)),
        }
    }
    match field("OomScoreAdj").map(Value::as_i64) {
        None => {}
        Some(Some(score)) if score >= 0 => {}
        Some(Some(_)) => return Err(Held::Not("is kept from the out-of-memory killer")),
        Some(None) => return Err(unreadable("OomScoreAdj")),
    }
    match field("CgroupParent").map(Value::as_str) {
        None => {}
        Some(Some("")) => {}
        // Podman places a container under its cgroup manager's slice, or its own parent.
        Some(Some(parent))
            if podman && (parent.ends_with(".slice") || parent == "/libpod_parent") => {}
        Some(Some(_)) => return Err(Held::Not("is in a cgroup of its own choosing")),
        Some(None) => return Err(unreadable("CgroupParent")),
    }
    let shm = made.runner.limits.shm_mib() * 1024 * 1024;
    match field("ShmSize").map(Value::as_u64) {
        None => {}
        Some(Some(size)) if size == shm => {}
        Some(Some(_)) => return Err(Held::Not("has a /dev/shm its pool did not give it")),
        Some(None) => return Err(unreadable("ShmSize")),
    }
    for (name, what) in [
        (
            "MaskedPaths",
            "sees the machine's kernel files it should not",
        ),
        ("ReadonlyPaths", "may write the machine's kernel files"),
    ] {
        match field(name) {
            None => {}
            Some(Value::Array(list)) if !list.is_empty() => {}
            Some(Value::Array(_)) => return Err(Held::Not(what)),
            Some(_) => return Err(unreadable(name)),
        }
    }
    // Podman's own: whether the container has a cgroup at all, and settings written into it.
    match field("Cgroups").map(Value::as_str) {
        None | Some(Some("default" | "enabled")) => {}
        Some(Some(_)) => return Err(Held::Not("is held to no cgroup")),
        Some(None) => return Err(unreadable("Cgroups")),
    }
    match field("CgroupConf") {
        None => {}
        Some(Value::Object(conf)) if conf.is_empty() => {}
        Some(Value::Object(_)) => return Err(Held::Not("sets its own cgroup limits")),
        Some(_) => return Err(unreadable("CgroupConf")),
    }
    Ok(())
}

/// Whether the Docker daemon, by what `docker info --format '{{json .SecurityOptions}}'`
/// printed (`options`), gives containers its built-in seccomp profile: a daemon-wide profile
/// of another name, or none, applies to every container without a word in what
/// `docker inspect` says of it, so anything but `name=seccomp,profile=builtin` (or
/// `profile=default`, as older daemons write it) is refused, the entry missing included.
pub fn check_daemon(options: &serde_json::Value) -> Result<(), Refused> {
    let options = options
        .as_array()
        .ok_or_else(|| refused("docker info did not say which security options its daemon has"))?;
    let seccomp: Vec<&str> = options
        .iter()
        .filter_map(serde_json::Value::as_str)
        .filter(|option| option.split(',').any(|part| part == "name=seccomp"))
        .collect();
    match seccomp.as_slice() {
        [one]
            if one
                .split(',')
                .any(|part| matches!(part, "profile=builtin" | "profile=default")) =>
        {
            Ok(())
        }
        _ => Err(refused(
            "this Docker does not give containers its built-in seccomp profile (its daemon is \
             set to another profile, or to none), so purlis makes no runner on it; set the \
             daemon's seccomp profile back to its default",
        )),
    }
}

/// Whether a Podman, by what `podman info --format '{{json .Host.Security}}'` printed
/// (`security`), gives containers its default seccomp profile (#2680): seccomp on, and the
/// profile Podman ships. Rootful and rootless alike; rootless is the isolation ADR 0089 §10
/// prefers for a local runner. Anything else, a field missing included, is refused.
pub fn check_podman(security: &serde_json::Value) -> Result<Engine, Refused> {
    let rootless = security
        .get("rootless")
        .and_then(serde_json::Value::as_bool);
    let seccomp = security
        .get("seccompEnabled")
        .and_then(serde_json::Value::as_bool);
    let profile = security
        .get("seccompProfilePath")
        .and_then(serde_json::Value::as_str);
    match (rootless, seccomp, profile) {
        (Some(rootless), Some(true), Some(SECCOMP_DEFAULT_PODMAN)) => Ok(Engine { rootless }),
        _ => Err(refused(
            "this Podman does not give containers its default seccomp profile, so purlis makes \
             no runner on it; set its seccomp profile back to its default",
        )),
    }
}

/// The runtime's own file systems in a container, each where Podman mounts it, as measured.
const RUNTIME_MOUNTS: [(&str, &str); 9] = [
    ("/proc", "proc"),
    ("/sys", "sysfs"),
    ("/sys/fs/cgroup", "cgroup"),
    ("/dev", "tmpfs"),
    ("/dev/pts", "devpts"),
    ("/dev/mqueue", "mqueue"),
    ("/tmp", "tmpfs"),
    ("/run", "tmpfs"),
    ("/var/tmp", "tmpfs"),
];

/// The files Podman binds into a container, each where it binds it and by the name it keeps it
/// under in the container's own folder of its storage, or of its run state.
const CONTAINER_FILES: [(&str, &str); 7] = [
    ("/etc/hostname", "hostname"),
    ("/etc/hosts", "hosts"),
    ("/etc/resolv.conf", "resolv.conf"),
    ("/etc/passwd", "passwd"),
    ("/etc/group", "group"),
    ("/run/.containerenv", ".containerenv"),
    ("/dev/shm", "shm"),
];

/// Where Podman keeps its containers, its run state and its volumes, as `podman info` says
/// (`{{json .Store}}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PodmanStore {
    pub graph_root: std::path::PathBuf,
    pub run_root: std::path::PathBuf,
    pub volume_path: std::path::PathBuf,
}

/// The [`PodmanStore`] `store`, what `podman info --format '{{json .Store}}'` printed, names:
/// each an absolute path, or refused.
pub fn podman_store(store: &serde_json::Value) -> Result<PodmanStore, Refused> {
    let path = |key: &str| {
        store
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or_else(|| refused(format!("podman did not say its store's {key}")))
    };
    Ok(PodmanStore {
        graph_root: path("graphRoot")?,
        run_root: path("runRoot")?,
        volume_path: path("volumePath")?,
    })
}

/// **Whether `oci`, what rootless Podman asked its runtime to make `made`'s container with, read
/// from `config`, is the pool's own** (#2895). Rootless Podman writes a device it was given
/// nowhere `inspect` reads, only as a mount here (measured 2026-10-21). So: `config` is that
/// container's own (`<graph root>/overlay-containers/<container>/userdata/config.json`); no
/// device for the runtime; and every mount one of the runtime's own file systems where Podman
/// puts it, one of the container's own files from exactly its own folder of Podman's storage or
/// run state, the home's volume from exactly Podman's own volumes, or Podman's init, a file on
/// the engine's machine as `is_file_there` judges it there ([`is_file_here`] for this one).
/// Anything else, a field missing included, is refused.
pub fn check_oci(
    oci: &serde_json::Value,
    made: &Made,
    config: &std::path::Path,
    store: &PodmanStore,
    seccomp: Seccomp,
    is_file_there: &dyn Fn(&std::path::Path) -> bool,
) -> Result<(), Refused> {
    let not = |what: &str| {
        refused(format!(
            "runner {}'s container {what}, so purlis does not link to it; {ADD_AGAIN}",
            made.runner.name
        ))
    };
    let own_folder = |root: &std::path::Path| {
        root.join("overlay-containers")
            .join(made.container.as_str())
            .join("userdata")
    };
    let userdata = own_folder(&store.graph_root);
    let run_userdata = own_folder(&store.run_root);
    if config != userdata.join("config.json") {
        return Err(not("has a runtime config that is not its own"));
    }
    // The runner's profile, exactly as Podman compiles it; on a runner made before it, a
    // profile that refuses what it does not name, which `podman info`'s check holds to Podman's
    // own default ([`check_podman`]).
    let compiled = oci.pointer("/linux/seccomp");
    let held = match seccomp {
        Seccomp::Runners => compiled.is_some_and(|it| is_compiled_from(SECCOMP_PROFILE, it)),
        Seccomp::RunnersEarlier => {
            compiled.is_some_and(|it| is_compiled_from(EARLIER_SECCOMP_PROFILE, it))
        }
        Seccomp::RuntimeDefault => {
            compiled.is_some_and(|it| it.is_object() && it["defaultAction"] == "SCMP_ACT_ERRNO")
        }
    };
    if !held {
        return Err(not("does not run with the runner's seccomp profile"));
    }
    match oci.pointer("/linux/devices") {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Array(devices)) if devices.is_empty() => {}
        Some(_) => return Err(not("is given a device of this machine")),
    }
    let mounts = oci
        .get("mounts")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| {
            not("could not be checked (its runtime's mounts are not as Podman writes them)")
        })?;
    let home_volume = store.volume_path.join(made.runner.volume()).join("_data");
    for mount in mounts {
        let field = |name: &str| {
            mount
                .get(name)
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
        };
        let (to, kind, from) = (field("destination"), field("type"), field("source"));
        let from_path = std::path::Path::new(from);
        let own_file = CONTAINER_FILES.iter().any(|(at, name)| {
            *at == to && (from_path == userdata.join(name) || from_path == run_userdata.join(name))
        });
        let own = RUNTIME_MOUNTS.contains(&(to, kind)) && from == kind
            || (to == "/dev/shm" && kind == "tmpfs")
            || (kind == "bind" && own_file)
            || (kind == "bind" && to == made.runner.home && from_path == home_volume)
            || is_podmans_init(mount, is_file_there);
        if !own {
            return Err(not(&format!(
                "has {to} mounted from {from}, which is not the pool's own"
            )));
        }
    }
    Ok(())
}

/// **Whether `mount` is Podman's own init, as `--init` binds it** (#3702): its `catatonit`, from
/// where the engine's machine keeps it (a regular file there, as `is_file_there` judges on that
/// machine, #6269), bound read-only at `/run/podman-init`, the runner's PID 1 that reaps what a
/// chat's programs leave behind. Measured on rootless Podman 2026-10-29.
fn is_podmans_init(
    mount: &serde_json::Value,
    is_file_there: &dyn Fn(&std::path::Path) -> bool,
) -> bool {
    let field = |name: &str| mount.get(name).and_then(serde_json::Value::as_str);
    let from = std::path::Path::new(field("source").unwrap_or_default());
    field("destination") == Some("/run/podman-init")
        && field("type") == Some("bind")
        && from.is_absolute()
        && from.file_name().is_some_and(|name| name == "catatonit")
        && mount.get("options") == Some(&serde_json::json!(["bind", "ro", "rprivate"]))
        && is_file_there(from)
}

/// **Whether `path` is a regular file on this machine**: where a local engine's runtime binds
/// from.
pub fn is_file_here(path: &std::path::Path) -> bool {
    std::fs::metadata(path).is_ok_and(|found| found.is_file())
}

/// Where Podman keeps its default seccomp profile, as `podman info` names it.
const SECCOMP_DEFAULT_PODMAN: &str = "/usr/share/containers/seccomp.json";

/// Whether `inspected`, what `docker volume inspect <volume>` printed, is `made`'s home
/// volume as Docker made it for the container: the `local` driver with no options, so its
/// data is the volume's own and no folder of this machine.
pub fn check_volume(inspected: &serde_json::Value, made: &Made) -> Result<(), Refused> {
    let not = || {
        refused(format!(
            "runner {}'s home volume is not one of Docker's own, made with no options, so purlis \
             does not link to it; {ADD_AGAIN}",
            made.runner.name
        ))
    };
    let one = match inspected.as_array().map(Vec::as_slice) {
        Some([one]) => one,
        _ => return Err(not()),
    };
    let named = one.get("Name").and_then(serde_json::Value::as_str) == Some(&made.runner.volume());
    let local = one.get("Driver").and_then(serde_json::Value::as_str) == Some("local");
    let no_options = match one.get("Options") {
        Some(serde_json::Value::Null) => true,
        Some(serde_json::Value::Object(options)) => options.is_empty(),
        _ => false,
    };
    if named && local && no_options {
        Ok(())
    } else {
        Err(not())
    }
}

/// Whether `profile` is the AppArmor profile Podman loads for its containers, as it names it:
/// `containers-default-<version>`, a version of digits and dots, and `-apparmor<digits>` after
/// it where the distribution adds one (`containers-default-0.57.4-apparmor1`).
fn is_containers_default(profile: &str) -> bool {
    let Some(rest) = profile.strip_prefix("containers-default-") else {
        return false;
    };
    let (version, suffix) = match rest.split_once("-apparmor") {
        Some((version, number)) => (version, Some(number)),
        None => (rest, None),
    };
    let a_version = version.starts_with(|c: char| c.is_ascii_digit())
        && version.chars().all(|c| c.is_ascii_digit() || c == '.');
    let a_suffix = suffix
        .is_none_or(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()));
    a_version && a_suffix
}

/// **The runner container's seccomp profile** (#3410, #3298): Docker's default, the Moby
/// project's `seccomp/v0.2.4` (Apache-2.0), kept beside it as published
/// (`seccomp-moby-v0.2.4.json`), with four rules added after its first. Every capability is
/// dropped from a runner, and Docker's default allows each of these calls only with one:
///
/// - `pidfd_getfd`: the Linux sandbox's supervisor takes a chat's own socket with it to make the
///   chat's `listen` (`purlis_linux_sandbox`), so without it no server a chat starts listens;
/// - `clone` and `unshare` making no namespace but a user, a process and a network one
///   (`CLONE_NEWNS`, `CLONE_NEWCGROUP`, `CLONE_NEWUTS` and `CLONE_NEWIPC` refused, and
///   `CLONE_NEWTIME` to `unshare`, which alone takes it), and `chroot`:
///   the browser engine's own sandbox makes them as it starts, and ends without them (measured
///   2026-10-28; ruled that day, ADR 0089). `chroot` reaches nothing outside a user namespace a
///   process made itself, since the kernel still asks for `CAP_SYS_CHROOT`. Only the browser engine
///   may make namespaces on a runner: its host starts everything else unable to
///   (`purlis_linux_sandbox::NO_NAMESPACES`).
///
/// Nothing else differs from Docker's default.
pub const SECCOMP_PROFILE: &str = include_str!("dockerpool/seccomp.json");

/// **The runner's profile as a purlis made it from #3410 until #3298**: Docker's default and
/// `pidfd_getfd` alone, kept as it was so a runner made then is still known and linked
/// ([`Seccomp::RunnersEarlier`]).
pub const EARLIER_SECCOMP_PROFILE: &str = include_str!("dockerpool/seccomp-runner-2026-10-27.json");

/// The file name [`SECCOMP_PROFILE`] is kept under in a run's folder, for `docker` to read: a
/// name of its own, so Podman, which keeps only the path, says which profile a runner runs.
pub const SECCOMP_FILE: &str = "runner-seccomp-engine.json";

/// The file name [`EARLIER_SECCOMP_PROFILE`] is kept under, as a purlis from #3410 to #3298
/// kept the runner's profile.
pub const EARLIER_SECCOMP_FILE: &str = "runner-seccomp.json";

/// **What a runner image's `purlis` is asked, to tell whether it holds what it starts from
/// namespaces** (#3298, D-2050-26): `_no-namespaces` starting a shell that ends at once. A
/// `purlis` from before it does not know the command, and answers otherwise.
const HOLDS_FROM_NAMESPACES: [&str; 5] = ["_no-namespaces", "--", "/bin/sh", "-c", "exit 0"];

/// A profile kept here, read.
fn profile_of(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or(serde_json::Value::Null)
}

/// Which of the runner's seccomp profiles `option`, one of a container's security options as
/// `inspect` writes it, is, if either. Docker's client reads the file and sends its contents,
/// and the engine keeps them as they came: held to the runner's profile, or its earlier one, rule
/// for rule. Podman reads the file as it makes the container and keeps only its path: held to an
/// absolute path naming either profile's file, each a name of its own, and, where its runtime's
/// config can be read (rootless), to what it compiled from it ([`check_oci`]). Rootful Podman's
/// runtime config is root's: there the path is all that is read (ADR 0078, amended 2026-10-27
/// and 2026-10-28).
fn the_runners_seccomp(option: &str, podman: bool) -> Option<Seccomp> {
    let profile = option.strip_prefix("seccomp=")?;
    if podman {
        let path = std::path::Path::new(profile);
        if !path.is_absolute() {
            return None;
        }
        match path.file_name().and_then(std::ffi::OsStr::to_str) {
            Some(SECCOMP_FILE) => Some(Seccomp::Runners),
            Some(EARLIER_SECCOMP_FILE) => Some(Seccomp::RunnersEarlier),
            _ => None,
        }
    } else {
        let given = serde_json::from_str::<serde_json::Value>(profile).ok()?;
        if given == profile_of(SECCOMP_PROFILE) {
            Some(Seccomp::Runners)
        } else if given == profile_of(EARLIER_SECCOMP_PROFILE) {
            Some(Seccomp::RunnersEarlier)
        } else {
            None
        }
    }
}

/// Whether `compiled`, the profile Podman's runtime config holds for a container, is exactly what
/// Podman makes of `profile` for a runner, which holds no capability, on the architecture the
/// profile names first ([`compiled_for`]).
fn is_compiled_from(profile: &str, compiled: &serde_json::Value) -> bool {
    compiled
        .pointer("/architectures/0")
        .and_then(serde_json::Value::as_str)
        .and_then(|native| compiled_for(profile, native))
        .is_some_and(|ours| &ours == compiled)
}

/// **What Podman (`containers/common`'s seccomp) makes of `text`**, a runner's profile, for a container
/// with no capability on the architecture `native` (`SCMP_ARCH_X86_64` or `SCMP_ARCH_AARCH64`),
/// as its runtime config holds it: the default action and errno; `native` and the
/// architectures its map puts beside it; and each rule its conditions keep, by its names,
/// action, errno and arguments (an argument's second value left out where it is zero). A rule
/// is kept unless it is for other architectures, excluded on this one, or for a capability. Each
/// rule's lowest kernel is below the 6.12 the Linux sandbox needs, so none is dropped for it.
/// None for any other architecture, or a condition this does not know.
fn compiled_for(text: &str, native: &str) -> Option<serde_json::Value> {
    use serde_json::{Map, Value, json};
    let arch = match native {
        "SCMP_ARCH_X86_64" => "amd64",
        "SCMP_ARCH_AARCH64" => "arm64",
        _ => return None,
    };
    let profile = profile_of(text);
    let mut architectures = vec![Value::from(native)];
    for map in profile["archMap"].as_array()? {
        if map["architecture"] == native {
            architectures.extend(map["subArchitectures"].as_array()?.iter().cloned());
        }
    }
    let names = |list: &Value| -> Option<Vec<String>> {
        match list {
            Value::Null => Some(Vec::new()),
            Value::Array(items) => items
                .iter()
                .map(|it| it.as_str().map(str::to_owned))
                .collect(),
            _ => None,
        }
    };
    let mut rules = Vec::new();
    for rule in profile["syscalls"].as_array()? {
        let (includes, excludes) = (&rule["includes"], &rule["excludes"]);
        for condition in [includes, excludes] {
            let known = condition.as_object().is_none_or(|it| {
                it.keys()
                    .all(|key| matches!(key.as_str(), "arches" | "caps" | "minKernel"))
            });
            if !known {
                return None;
            }
        }
        let arches = names(&includes["arches"])?;
        if (!arches.is_empty() && !arches.iter().any(|it| it == arch))
            || !names(&includes["caps"])?.is_empty()
            || names(&excludes["arches"])?.iter().any(|it| it == arch)
        {
            continue;
        }
        let mut compiled = Map::new();
        compiled.insert("names".into(), rule["names"].clone());
        compiled.insert("action".into(), rule["action"].clone());
        if !rule["errnoRet"].is_null() {
            compiled.insert("errnoRet".into(), rule["errnoRet"].clone());
        }
        if let Some(args) = rule["args"].as_array().filter(|args| !args.is_empty()) {
            let args = args
                .iter()
                .map(|arg| {
                    let mut arg = arg.as_object()?.clone();
                    if arg.get("valueTwo").is_some_and(|it| it == 0) {
                        arg.remove("valueTwo");
                    }
                    Some(Value::Object(arg))
                })
                .collect::<Option<Vec<_>>>()?;
            compiled.insert("args".into(), args.into());
        }
        rules.push(Value::Object(compiled));
    }
    Some(json!({
        "defaultAction": profile["defaultAction"],
        "defaultErrnoRet": profile["defaultErrnoRet"],
        "architectures": architectures,
        "syscalls": rules,
    }))
}

/// Whether a security option is `no-new-privileges`, as Docker takes and writes it.
fn is_no_new_privileges(option: &str) -> bool {
    matches!(
        option,
        "no-new-privileges" | "no-new-privileges:true" | "no-new-privileges=true"
    )
}

/// **What [`Docker::engine_pin_said`] found.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineSaid {
    /// The engine's pin.
    Pin(crate::sshroute::EnginePin),
    /// A Podman, answering Docker's client: it is reached with Podman's own.
    PodmanOverDocker,
}

/// **Whether `components`, what `docker version --format '{{json .Server.Components}}'`
/// printed, names Podman's engine**: Podman's Docker API says `Podman Engine` there.
#[must_use]
pub fn is_podman_engine(components: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(components.trim())
        .ok()
        .as_ref()
        .and_then(serde_json::Value::as_array)
        .is_some_and(|all| {
            all.iter().any(|one| {
                one.get("Name").and_then(serde_json::Value::as_str) == Some("Podman Engine")
            })
        })
}

/// **The engine's id in what `docker info --format '{{json .}}'` printed** (#6266), or why there
/// is none: the server's own errors where it printed some, shown escaped.
pub fn engine_id_in(printed: &str) -> Result<String, Refused> {
    let info: serde_json::Value = serde_json::from_str(printed.trim())
        .map_err(|_| refused("docker info did not answer JSON"))?;
    let errors: Vec<String> = info
        .get("ServerErrors")
        .and_then(serde_json::Value::as_array)
        .map(|errors| {
            errors
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(|said| crate::shown::short(&crate::shown::without_userinfo(said)))
                .collect()
        })
        .unwrap_or_default();
    if !errors.is_empty() {
        return Err(refused(errors.join("; ")));
    }
    info.get("ID")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|id| crate::runners::usable_noted(id))
        .map(str::to_owned)
        .ok_or_else(|| refused("the engine there prints no id"))
}

/// The `docker` command this machine runs (or a command that answers as it does, such as
/// Podman's), by its path. purlis runs it directly, never through a shell, and never with the
/// person's own Docker settings: each run is given a checked copy of them and the engine pinned
/// ([`settings`], #2752).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Docker {
    program: std::path::PathBuf,
    /// Where each run's copy of Docker's settings is made: `<data>/docker-settings`, unless
    /// another folder is named (a test's).
    settings_in: Option<std::path::PathBuf>,
    /// How long each run that only reads may take (an inspect, a version, a list): [`READS_WITHIN`]
    /// unless a caller holds it to another time ([`Docker::within`]). A run that changes
    /// something (a make, a start, a removal) takes as long as it takes; a pull is held to
    /// `pulls_within`.
    reads_within: crate::boundedrun::Within,
    /// How long a download of a runner image may take: [`PULL_WITHIN`] unless a caller holds it
    /// to another time ([`Docker::pulls_within`]).
    pulls_within: crate::boundedrun::Within,
    /// The socket of a pool's forward to an engine on another machine (#6266), where this
    /// `docker` is that pool's: each run's engine.
    forwarded: Option<std::path::PathBuf>,
    /// How a file of that machine's is read, pinned, where the check must read one (a rootless
    /// Podman's runtime config, #6269).
    reach: Option<crate::sshroute::Reach>,
    /// **The engine of a pool on another machine reached over Docker's TLS API** (#6267), where
    /// this `docker` is that pool's: each run's engine, with the files it is handed checked first.
    tls: Option<Box<crate::tlsroute::Through>>,
    /// **What the pin's own `docker info` said of the engine**, kept for the container check
    /// that comes after it on the same link (#7862, T6 Q2).
    pin_said: PinSaid,
    /// The config home whose record each download is written in ([`Docker::recording_pulls_in`],
    /// #10755), where there is one.
    pulls_recorded_in: Option<std::path::PathBuf>,
}

/// **What a pool's pin check read of its engine, handed on once** (#7862, T6 Q2): the engine's
/// check before a link reads all of `docker info` (ADR 0123 §3), the daemon's security options
/// with it, and the daemon's check that follows on the same link takes those from it rather
/// than asking the engine again. It is kept only once the engine is found to be the pinned one
/// ([`Docker::keep_for_the_daemon_check`], #7922).
///
/// It is not a cache: only the first daemon check after the pin check takes it, only within
/// [`PIN_SAID_FOR`], and every check after that reads the daemon again. Whichever check of the
/// `docker` that [`crate::sshroute::pool::docker_of`] gave comes first takes it: the container
/// check of a link ([`Docker::check`], [`Docker::resumed`]), the daemon check before a runner is
/// made ([`Docker::make_for`]), or one of the drain's checks of several runners on one docker,
/// made at once (`draining_to_ask_on` in the app's `runnerlinks.rs`), where the others read the
/// daemon themselves.
///
/// Held only by a `docker` pointed at a pool's SSH forward ([`Docker::keeping_what_its_pin_said`]),
/// each made so with a slot of its own: two `docker_of` results never share it. Clones of one
/// share it, so one check takes it whichever of them makes it.
///
/// It is not part of what a `docker` is: two that differ only in it are equal.
#[derive(Clone, Default)]
struct PinSaid {
    slot: Option<std::sync::Arc<std::sync::Mutex<Option<Said>>>>,
    /// A test's stopped clock, read by keeping and taking in place of the machine's
    /// ([`Docker::with_pin_clock_stopped_at`]), so no test of the hand-off waits on the
    /// machine's speed. Not in a build that ships.
    #[cfg(test)]
    stopped_at: Option<std::time::Instant>,
}

/// What a pin check read, and when.
type Said = (std::time::Instant, serde_json::Value);

/// **An engine as a pin check read it** ([`Docker::engine_id_read`], [`Docker::engine_pin_read`]),
/// with what its `docker info` said to hand on: only [`Docker::keep_for_the_daemon_check`] keeps
/// that, once the engine is found to be the pinned one (#7922).
pub(crate) struct PinRead<T> {
    pub(crate) engine: T,
    info: Option<serde_json::Value>,
}

impl<T> PinRead<T> {
    /// What was read, said another way, with the same `docker info` to hand on.
    pub(crate) fn map<U>(self, f: impl FnOnce(T) -> U) -> PinRead<U> {
        PinRead {
            engine: f(self.engine),
            info: self.info,
        }
    }

    /// [`PinRead::map`], where saying it another way can fail.
    pub(crate) fn try_map<U, E>(self, f: impl FnOnce(T) -> Result<U, E>) -> Result<PinRead<U>, E> {
        Ok(PinRead {
            engine: f(self.engine)?,
            info: self.info,
        })
    }
}

/// **How long what a pin check read is handed on for** (#7922): a few seconds. On a link the
/// daemon's check follows the pin's `docker info` within milliseconds; a check later than this
/// reads the daemon itself, so a `docker_of` result held a while never checks against old
/// options.
const PIN_SAID_FOR: std::time::Duration = std::time::Duration::from_secs(3);

impl PinSaid {
    #[cfg(test)]
    fn now(&self) -> std::time::Instant {
        self.stopped_at.unwrap_or_else(std::time::Instant::now)
    }

    #[cfg(not(test))]
    fn now(&self) -> std::time::Instant {
        std::time::Instant::now()
    }

    fn slot(&self) -> Option<std::sync::MutexGuard<'_, Option<Said>>> {
        self.slot.as_ref().map(|slot| {
            slot.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        })
    }

    /// Keeps `info`, what `docker info --format '{{json .}}'` printed, where this is kept at all.
    fn keep(&self, info: serde_json::Value) {
        if let Some(mut slot) = self.slot() {
            *slot = Some((self.now(), info));
        }
    }

    /// **The daemon's security options the pin's `docker info` printed**, taken: `None` where
    /// none was kept, it is older than [`PIN_SAID_FOR`], or it prints no list of them (a
    /// Podman's), and the check reads the daemon as it always did.
    fn take_security_options(&self) -> Option<serde_json::Value> {
        self.take_security_options_at(self.now())
    }

    /// [`PinSaid::take_security_options`], taken at `now`: a test's clock, or the machine's.
    fn take_security_options_at(&self, now: std::time::Instant) -> Option<serde_json::Value> {
        let (at, info) = self.slot()?.take()?;
        if now.saturating_duration_since(at) > PIN_SAID_FOR {
            return None;
        }
        info.get("SecurityOptions")
            .filter(|options| options.is_array())
            .cloned()
    }
}

impl PartialEq for PinSaid {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for PinSaid {}

impl std::fmt::Debug for PinSaid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PinSaid")
    }
}

/// Where the verb of a `docker` run's arguments is, past the global flags that come before it: `-H`,
/// `--host`, `-c`, `--context`, `-l`, `--log-level`, `--config`, and the `--tls*` family, each
/// as `--flag value` or `--flag=value`.
fn docker_verb_at(args: &[String]) -> Option<usize> {
    const TAKES_A_VALUE: [&str; 10] = [
        "-H",
        "--host",
        "-c",
        "--context",
        "-l",
        "--log-level",
        "--config",
        "--tlscacert",
        "--tlscert",
        "--tlskey",
    ];
    let mut words = args.iter().map(String::as_str).enumerate();
    while let Some((at, word)) = words.next() {
        if TAKES_A_VALUE.contains(&word) {
            words.next();
        } else if word.starts_with('-') {
            // `--flag=value`, or a flag with no value (`--tls`, `-D`).
        } else {
            return Some(at);
        }
    }
    None
}

/// The step a `docker` run is timed as (#7182): its verb, and for `container` and `image` its
/// subcommand, never its arguments, which name a container and a volume. What this does not name
/// is `docker_other`, `docker_container_other` or `docker_image_other`.
fn docker_step(args: &[String]) -> &'static str {
    let at = docker_verb_at(args);
    let verb = at.map(|at| args[at].as_str());
    // The word right after the verb, if it is not a flag: `container inspect`, `image pull`.
    let sub = at.and_then(|at| {
        args.get(at + 1)
            .map(String::as_str)
            .filter(|word| !word.starts_with('-'))
    });
    match (verb, sub) {
        (Some("info"), _) => "docker_info",
        (Some("container"), Some("create")) => "docker_container_create",
        (Some("container"), Some("inspect")) => "docker_container_inspect",
        (Some("container"), Some("ls")) => "docker_container_ls",
        (Some("container"), Some("rm")) => "docker_container_rm",
        (Some("container"), Some("run")) => "docker_container_run",
        (Some("container"), Some("start")) => "docker_container_start",
        (Some("container"), Some("stop")) => "docker_container_stop",
        (Some("container"), Some("exec")) => "docker_container_exec",
        (Some("container"), Some("cp")) => "docker_container_cp",
        (Some("container"), Some("logs")) => "docker_container_logs",
        (Some("container"), _) => "docker_container_other",
        (Some("image"), Some("pull")) | (Some("pull"), _) => "docker_image_pull",
        (Some("image"), Some("load")) | (Some("load"), _) => "docker_image_load",
        (Some("image"), Some("inspect")) => "docker_image_inspect",
        (Some("image"), Some("ls")) => "docker_image_ls",
        (Some("image"), Some("rm")) => "docker_image_rm",
        (Some("image"), _) => "docker_image_other",
        (Some("volume"), _) => "docker_volume",
        (Some("network"), _) => "docker_network",
        (Some("system"), _) => "docker_system",
        (Some("exec"), _) => "docker_exec",
        (Some("start"), _) => "docker_start",
        (Some("stop"), _) => "docker_stop",
        (Some("run"), _) => "docker_run",
        (Some("create"), _) => "docker_create",
        (Some("rm"), _) => "docker_rm",
        (Some("cp"), _) => "docker_cp",
        (Some("ps"), _) => "docker_ps",
        (Some("inspect"), _) => "docker_inspect",
        _ => "docker_other",
    }
}

/// **How long a download of a runner image may take** (#8489): it is hundreds of megabytes, and
/// the registry is reached from the engine's machine. One still going then is ended and refused,
/// so a registry that stalls holds up no Add pool, Make it again, follow or doctor's fix for ever.
///
/// **An hour, to end a hang, not to judge a link.** purlis's own image is about 530 MB: at the
/// half a MiB a second measured through CI's Docker, about 18 minutes. Its right value depends on
/// the person's link and the image's size, so it is a candidate for a pool's limit (#4288).
///
/// A fixed time, not a stall bound like a code send's (`STALLS_AFTER`, #3070): `docker pull`
/// says nothing of the bytes it has moved where its output is not a terminal, and they are read
/// only from the engine's own API, which purlis does not speak (ADR 0123, amended 2026-11-14).
/// #8489 keeps that open.
pub const PULL_WITHIN: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// **How long each `docker` run that only reads may take** (#3546): an inspect, an `info`, a
/// list, a runner's version. One still running then is ended and refused, saying it did not
/// answer, so a wedged engine holds up no pool surface that asks it.
///
/// The time stops this machine's `docker`, not what it started: a runner's `purlis --version`
/// that hangs inside its container keeps running there until the container stops. It is
/// purlis's own, which prints and ends, and a version once read is not asked again.
pub const READS_WITHIN: std::time::Duration = std::time::Duration::from_secs(20);

mod asked;
pub mod clearing;
pub mod kernel;
pub use asked::Confinement;
pub mod contract;
mod images;
pub use images::ImageRemoval;
pub mod settings;

/// Why a `docker` run gave no answer: it did not answer in its time ([`READS_WITHIN`]), or it
/// was refused otherwise. Only the first says the engine may be stuck, so nothing that would
/// follow a refusal (a pull after an inspect, a Podman's `info` after Docker's) is run then.
enum Failed {
    Late(Refused),
    Refused(Refused),
}

/// **Why this `docker` doesn't answer** ([`Docker::answers_or_why`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unanswering {
    /// purlis ran no `docker`: what a run is given couldn't be made, as where the engine's socket
    /// isn't one purlis uses ([`settings::trusted`]).
    NotRun(Refused),
    /// It ran, and failed or did not answer in its time.
    Ran(Refused),
}

/// **Why a runner image's download gave no image** (#8489): it did not finish in its time, the
/// time it had, or it was refused otherwise.
#[derive(Debug)]
pub enum Pulled {
    Late(std::time::Duration),
    Refused(Refused),
}

impl From<Failed> for Refused {
    fn from(failed: Failed) -> Refused {
        match failed {
            Failed::Late(why) | Failed::Refused(why) => why,
        }
    }
}

/// Where a `docker` command is looked for first: where Docker's installers put it, Docker
/// Desktop's own, `/usr/local`'s, Homebrew's and the system's.
const DOCKER_INSTALLED: &[&str] = &[
    "/Applications/Docker.app/Contents/Resources/bin/docker",
    "/usr/local/bin/docker",
    "/opt/homebrew/bin/docker",
    "/usr/bin/docker",
];

/// The folders of the home where Docker Desktop, OrbStack and Rancher Desktop link `docker`
/// and its credential helpers: never a chat's to write (#2752, [`crate::sandbox`]).
pub const DOCKER_HOME_FOLDERS: [&str; 3] = [".docker/bin", ".orbstack/bin", ".rd/bin"];

/// **Whether `at`, a path in `home`, is in the installer's own folder** (#2752): the folder that
/// holds it (`.docker`, `.orbstack`, `.rd`) is there under exactly that name, itself, and not
/// a link to somewhere else or another spelling of its name, which a chat could have made or
/// moved into its place before the sandbox held it. Anything else is passed over.
pub fn its_own_in(home: &std::path::Path, at: &str) -> bool {
    let Some(holder) = std::path::Path::new(at).components().next() else {
        return false;
    };
    let (Ok(real_home), Ok(found)) = (home.canonicalize(), home.join(holder).canonicalize()) else {
        return false;
    };
    found.as_os_str() == real_home.join(holder).as_os_str()
}

/// Where Docker Desktop, OrbStack and Rancher Desktop link it in the home folder.
const DOCKER_IN_HOME: &[&str] = &[
    ".docker/bin/docker",
    ".orbstack/bin/docker",
    ".rd/bin/docker",
];

/// **Whether the runner `login` reaches says `name` is signed in** (#4046, #4164): that login's
/// own words, with `--check`. Bounded, in time and in what is kept of it: the runner's answer is
/// its own. A runner that fetches the harness first (#4007) is given the time a fetch takes.
/// `None` where it keeps no such profile, `Err` where it could not say. A check is no login, so it
/// is not held to its input: the runner refuses the two together.
pub fn standing_by_login(
    login: &crate::profilestore::sign_in::Login,
    name: &str,
) -> Result<Option<crate::profilestore::sign_in::Standing>, String> {
    let (code, said) = check_by_login(login, &[])?;
    standing_answered(name, code, &said)
}

/// `clap`'s exit for a flag it doesn't know: an older runner's answer to [`NO_FETCH`].
const FLAG_NOT_KNOWN: i32 = 2;

/// The flag that holds `--check` to what is installed (#4507).
const NO_FETCH: &str = "--no-fetch";

/// **[`standing_by_login`], fetching nothing** (#4507, Q31): for a read that changes nothing on the
/// runner. A runner of an older purlis doesn't know the flag; asked the old way it would fetch,
/// so its answer is that it can't tell, which a chat on it starts with.
pub fn standing_as_installed_by_login(
    login: &crate::profilestore::sign_in::Login,
    name: &str,
) -> Result<Option<crate::profilestore::sign_in::Standing>, String> {
    match check_by_login(login, &[NO_FETCH])? {
        // Asked the old way it would fetch, so it can't say: a read changes nothing (Q31).
        (Some(FLAG_NOT_KNOWN), _) => Ok(Some(crate::profilestore::sign_in::Standing::CannotTell)),
        (code, said) => standing_answered(name, code, &said),
    }
}

/// Runs `login`'s `--check`, with `more`: how it exited, and what it said; refused where its
/// pin does not hold once it answered.
fn check_by_login(
    login: &crate::profilestore::sign_in::Login,
    more: &[&str],
) -> Result<(Option<i32>, String), String> {
    let mut command = std::process::Command::new(&login.program);
    command
        .args(login.args.iter().filter(|arg| *arg != "--until-input-ends"))
        .arg("--check")
        .args(more)
        .envs(login.env.iter().map(|(n, v)| (n, v)));
    for name in &login.cleared {
        command.env_remove(name);
    }
    let ran = crate::boundedrun::run_within(
        &mut command,
        None,
        STANDING_MOST,
        STANDING_MOST,
        Some(STANDING_WITHIN),
    )
    .map_err(|why| match why {
        crate::boundedrun::Unanswered::NotStarted(e) => {
            format!("{} could not be run: {e}", login.program)
        }
        crate::boundedrun::Unanswered::PrintedTooMuch => {
            format!(
                "it printed more than a status check does. {}",
                purlis_session_protocol::fixedlimits::RUNNER_OUTPUT.said()
            )
        }
        crate::boundedrun::Unanswered::NotFinished(_) => "it did not answer in time".to_owned(),
    })?;
    // A cluster runner's, reached by its pod's name, counts only from the pod judged:
    // read once it answered, so after the exec reached it.
    if let Some(pin) = &login.pin {
        pin.holds()?;
    }
    Ok((
        ran.status.code(),
        String::from_utf8_lossy(&ran.said).into_owned(),
    ))
}

/// A runner container: its whole id, its name, and its desktop and device tag labels.
type RunnerContainer = (String, String, Option<String>, Option<String>);

/// **What a container's check read of the engine** ([`Docker::read_for_check`]), each answer
/// as it came.
struct ReadForCheck {
    /// The daemon, held to [`check_daemon`] or [`check_podman`].
    engine: Result<Engine, Refused>,
    /// What `docker container inspect` printed of the container.
    container: Result<serde_json::Value, Refused>,
    /// What `docker volume inspect` printed of its home volume.
    volume: Result<serde_json::Value, Refused>,
}

/// **`read`, on a thread of its own in `scope`**, inside the steps and the log of the thread that
/// asks: each `docker` run it makes is a line where that thread's would be, and counts where
/// that thread's does ([`crate::forklock::counting`]).
fn alongside<'scope, T: Send + 'scope>(
    scope: &'scope std::thread::Scope<'scope, '_>,
    read: impl FnOnce() -> T + Send + 'scope,
) -> std::thread::ScopedJoinHandle<'scope, T> {
    let steps = purlis_session_protocol::steps::current();
    let log = tracing::dispatcher::get_default(Clone::clone);
    // And what it starts counts where that thread's does (#7892).
    let counting = crate::forklock::counting::carried();
    scope.spawn(move || {
        tracing::dispatcher::with_default(&log, || counting.within(|| steps.run(read)))
    })
}

/// What a read on a thread of its own answered; a read that panicked panics here too.
fn joined<T>(read: std::thread::ScopedJoinHandle<'_, T>) -> T {
    read.join()
        .unwrap_or_else(|panicked| std::panic::resume_unwind(panicked))
}

impl Docker {
    /// The `docker` command at `program`.
    pub fn at(program: impl Into<std::path::PathBuf>) -> Docker {
        Docker {
            program: program.into(),
            settings_in: None,
            reads_within: READS_WITHIN.into(),
            pulls_within: PULL_WITHIN.into(),
            forwarded: None,
            reach: None,
            tls: None,
            pin_said: PinSaid::default(),
            pulls_recorded_in: None,
        }
    }

    /// **This `docker`, run as `program`** (a Podman pool's `podman`, #6269), with the settings
    /// folder, time and forward it had.
    #[must_use]
    pub fn as_program(mut self, program: impl Into<std::path::PathBuf>) -> Docker {
        self.program = program.into();
        self
    }

    /// **This `docker`, reading a file of the other machine's through `reach`** where its check
    /// must (#6269).
    #[must_use]
    pub fn reaching(mut self, reach: crate::sshroute::Reach) -> Docker {
        self.reach = Some(reach);
        self
    }

    /// **This `docker`, each of its runs that only reads held to `within`** rather than
    /// [`READS_WITHIN`] (#2052, #3546): a read still going when it is up is ended and refused.
    /// A pull or a make takes as long as it takes.
    #[must_use]
    pub fn within(mut self, within: impl Into<crate::boundedrun::Within>) -> Docker {
        self.reads_within = within.into();
        self
    }

    /// **This `docker`, each download of a runner image held to `within`** rather than
    /// [`PULL_WITHIN`] (#8489): one still going when it is up is ended and refused.
    #[must_use]
    pub fn pulls_within(mut self, within: impl Into<crate::boundedrun::Within>) -> Docker {
        self.pulls_within = within.into();
        self
    }

    /// This `docker`, with each run's copy of Docker's settings made in `folder`.
    #[must_use]
    pub fn with_settings_in(mut self, folder: impl Into<std::path::PathBuf>) -> Docker {
        self.settings_in = Some(folder.into());
        self
    }

    /// **This `docker`, keeping what its pin check reads of the engine for the container check
    /// after it** (#7862, [`PinSaid`]): a pool's on another machine, pointed at its forward, whose
    /// link checks the pin and then the container.
    #[must_use]
    pub(crate) fn keeping_what_its_pin_said(mut self) -> Docker {
        self.pin_said = PinSaid {
            slot: Some(std::sync::Arc::default()),
            #[cfg(test)]
            stopped_at: self.pin_said.stopped_at,
        };
        self
    }

    /// This `docker`, its hand-off's clock stopped at `now` ([`PinSaid`]), so a test's check
    /// after its pin check takes what the pin read however slowly the machine runs.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_pin_clock_stopped_at(mut self, now: std::time::Instant) -> Docker {
        self.pin_said.stopped_at = Some(now);
        self
    }

    /// The command, by its path.
    pub fn program(&self) -> &std::path::Path {
        &self.program
    }

    /// **What one run of this `docker` is given** ([`settings::prepare`]): a checked copy of
    /// Docker's settings, held until the returned value is dropped, the engine pinned and the
    /// `PATH` its helpers are found on, with [`settings::CLEARED`] not handed on.
    pub fn prepared(&self) -> Result<settings::Prepared, Refused> {
        let settings_in = match &self.settings_in {
            Some(folder) => folder.clone(),
            None => crate::datahome::root()
                .ok_or_else(|| refused("purlis has no data folder to keep docker's settings in"))?
                .join(settings::DIR),
        };
        let home = crate::envvar::var_os("HOME").map(std::path::PathBuf::from);
        // Docker's own folders, where every helper it is handed was found, and the system's.
        let path = std::env::join_paths(settings::run_path()).unwrap_or_default();
        let docker_config = crate::envvar::var_os("DOCKER_CONFIG").map(std::path::PathBuf::from);
        let docker_host = crate::envvar::var("DOCKER_HOST");
        let tmp = crate::envvar::var_os("TMPDIR").map(std::path::PathBuf::from);
        let runtime = crate::envvar::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
        settings::prepare(&settings::Source {
            settings_in: &settings_in,
            path,
            home: home.as_deref(),
            docker_config: docker_config.as_deref(),
            docker_host: docker_host.as_deref(),
            tmp: tmp.as_deref(),
            runtime: runtime.as_deref(),
            system: std::path::Path::new(settings::SYSTEM_SOCKET),
            forwarded: self.forwarded.as_deref(),
            tls: self.tls.as_deref(),
        })
    }

    /// **This `docker`, pointed at the forward of a pool on another machine** (#6266): each of
    /// its runs reaches the engine at `socket` alone ([`crate::sshroute`]), never the window's
    /// `DOCKER_HOST` or a context.
    #[must_use]
    pub fn through(mut self, socket: impl Into<std::path::PathBuf>) -> Docker {
        self.forwarded = Some(socket.into());
        self.tls = None;
        self
    }

    /// **This `docker`, pointed at the engine of a pool reached over Docker's TLS API** (#6267):
    /// each of its runs reaches `tls`'s route alone, with the pool's files checked against its
    /// pinned CA and written into the run's own folder ([`settings::prepare`]).
    #[must_use]
    pub fn over_tls(mut self, tls: crate::tlsroute::Through) -> Docker {
        self.tls = Some(Box::new(tls));
        self.forwarded = None;
        self.reach = None;
        self
    }

    /// The TLS engine this `docker` is pointed at, where it is a pool's reached over TLS.
    pub fn over_tls_to(&self) -> Option<&crate::tlsroute::Through> {
        self.tls.as_deref()
    }

    /// The folder each run's copy of Docker's settings is made in, where one was named
    /// ([`Docker::with_settings_in`]): a test's. `None` is `<data>/docker-settings`.
    pub fn settings_folder(&self) -> Option<&std::path::Path> {
        self.settings_in.as_deref()
    }

    /// The forward's socket this `docker` is pointed at, where it is a pool's on another machine.
    pub fn forwarded(&self) -> Option<&std::path::Path> {
        self.forwarded.as_deref()
    }

    /// **A bare command of this `docker`**, for a test or a tool that runs it by hand: the
    /// program, pointed at the forward's socket where this is a pool's on another machine, and
    /// otherwise inheriting what its caller has. Never what a pool's own runs are given, which is
    /// [`Docker::prepared`].
    ///
    /// **Refused over Docker's TLS API** (#6267): a bare command holds no run's folder, so it
    /// could only name the pool's files where they are, a CA never checked against the pin and a
    /// key outside its vault. Such a pool's runs are prepared, each with its own checked copy.
    pub fn command(&self) -> Result<std::process::Command, Refused> {
        if self.tls.is_some() {
            return Err(refused(
                "purlis makes no bare docker command for a pool reached over TLS: each of its \
                 runs is prepared with the pool's files checked against its pinned CA",
            ));
        }
        let mut command = std::process::Command::new(&self.program);
        if let Some(socket) = &self.forwarded {
            command.env("DOCKER_HOST", format!("unix://{}", socket.display()));
            command.env("CONTAINER_HOST", format!("unix://{}", socket.display()));
            command.env_remove("DOCKER_CONTEXT");
            command.env_remove("CONTAINER_CONNECTION");
        }
        Ok(command)
    }

    /// **The socket of the Docker engine this machine's pools run on, where it is on this
    /// machine** (#2050, [`settings::engine_on_this_machine`]): read as a run reads it, from
    /// this process's `DOCKER_HOST`, else the system's or an installer's socket.
    pub fn engine_on_this_machine() -> Result<std::path::PathBuf, String> {
        Docker::looking_here(settings::engine_on_this_machine)
    }

    /// **The Docker socket of this machine passed over for the one at `used`**
    /// ([`settings::passed_over`]), where one was.
    pub fn passed_over_for(used: &std::path::Path) -> Option<std::path::PathBuf> {
        Docker::looking_here(|window, places| settings::passed_over(window, places, used))
    }

    /// What `look` finds with this process's `DOCKER_HOST` and the places its sockets are.
    fn looking_here<T>(look: impl FnOnce(Option<&str>, &settings::Places<'_>) -> T) -> T {
        let home = crate::envvar::var_os("HOME").map(std::path::PathBuf::from);
        let docker_host = crate::envvar::var("DOCKER_HOST");
        let tmp = crate::envvar::var_os("TMPDIR").map(std::path::PathBuf::from);
        let runtime = crate::envvar::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
        look(
            docker_host.as_deref(),
            &settings::Places {
                home: home.as_deref(),
                tmp: tmp.as_deref(),
                runtime: runtime.as_deref(),
                system: std::path::Path::new(settings::SYSTEM_SOCKET),
            },
        )
    }

    /// **The `docker` command on this machine** (#2679): the first of the places Docker's
    /// installers put it (`DOCKER_INSTALLED`, then under `home`), else the first on `path`, of
    /// its absolute folders alone. A window started from the Finder has a `PATH` that names
    /// none. Refused, saying how to get one, where there is none.
    pub fn on_this_machine(
        path: Option<&str>,
        home: Option<&std::path::Path>,
    ) -> Result<Docker, Refused> {
        Docker::found_in(DOCKER_INSTALLED, path, home)
    }

    /// [`Docker::on_this_machine`], with `installed` the places installers put it.
    fn found_in(
        installed: &[&str],
        path: Option<&str>,
        home: Option<&std::path::Path>,
    ) -> Result<Docker, Refused> {
        let installed = installed.iter().map(std::path::PathBuf::from);
        let in_home = home.into_iter().flat_map(|home| {
            DOCKER_IN_HOME
                .iter()
                .filter(move |at| its_own_in(home, at))
                .map(move |at| home.join(at))
        });
        let on_path = path
            .into_iter()
            .flat_map(|path| path.split(':'))
            .filter(|dir| dir.starts_with('/'))
            .map(|dir| std::path::Path::new(dir).join("docker"));
        installed
            .chain(in_home)
            .chain(on_path)
            .find(|candidate| {
                crate::secrets::run::which(&candidate.display().to_string(), None).is_some()
            })
            .map(Docker::at)
            .ok_or_else(|| {
                refused(
                    "purlis found no docker command on this machine; install Docker Desktop, or \
                     another Docker, and try again",
                )
            })
    }

    /// **The folders `docker` looks for a registry's credential helper in** (#2752), in order:
    /// Docker runs one (`docker-credential-desktop`, `-osxkeychain`) by its name on its own
    /// `PATH`, and a window started from the Finder has a `PATH` that names none of the places
    /// Docker's installers put one. So it is looked for where `docker` itself is found
    /// ([`Docker::on_this_machine`]): the folder this `docker` is in and the one its link leads
    /// to, where each installer puts its helpers beside it; then each place Docker's installers
    /// put `docker` (`DOCKER_INSTALLED`, then under `home`); then `path`, of its absolute folders
    /// alone. Each folder once, where it first comes.
    pub fn helpers_searched(
        &self,
        path: Option<&str>,
        home: Option<&std::path::Path>,
    ) -> Vec<std::path::PathBuf> {
        use std::path::{Path, PathBuf};
        // A folder named by a relative path is no folder Docker's installers put it in.
        let folder_of = |file: &Path| {
            file.parent()
                .filter(|folder| folder.is_absolute())
                .map(Path::to_path_buf)
        };
        let own = folder_of(&self.program);
        let linked = self
            .program
            .canonicalize()
            .ok()
            .as_deref()
            .and_then(folder_of);
        let installed = DOCKER_INSTALLED
            .iter()
            .filter_map(|at| folder_of(Path::new(at)));
        let in_home = home.into_iter().flat_map(|home| {
            DOCKER_IN_HOME
                .iter()
                .filter(move |at| its_own_in(home, at))
                .filter_map(move |at| folder_of(&home.join(at)))
        });
        let on_path = path
            .into_iter()
            .flat_map(|path| path.split(':'))
            .filter(|dir| dir.starts_with('/'))
            .map(PathBuf::from);
        let mut searched: Vec<PathBuf> = Vec::new();
        for folder in own
            .into_iter()
            .chain(linked)
            .chain(installed)
            .chain(in_home)
            .chain(on_path)
        {
            if !searched.contains(&folder) {
                searched.push(folder);
            }
        }
        searched
    }

    /// Runs `docker` with `args`, handing it `input`, and answers what it printed, read up to
    /// `most` bytes: one that prints more is ended and refused. What it says on standard error
    /// is kept only to be shown, up to [`MOST_SAID`], and never read to decide anything.
    fn run(&self, args: &[String], input: Option<&str>, most: u64) -> Result<String, Refused> {
        // A checked copy of Docker's settings, the engine pinned, and its helpers found where it
        // is (#2752), whatever the window's environment and Docker's own settings say.
        self.run_prepared(&self.prepared()?, args, input, most, None)
    }

    /// [`Docker::run`], for a run that **only reads**: held to its time ([`READS_WITHIN`]).
    fn read(&self, args: &[String], most: u64) -> Result<String, Refused> {
        self.read_or_late(args, most).map_err(Refused::from)
    }

    /// [`Docker::read`], saying apart a read that did not answer in its time ([`Failed::Late`]).
    fn read_or_late(&self, args: &[String], most: u64) -> Result<String, Failed> {
        self.ran_prepared(
            &self.prepared().map_err(Failed::Refused)?,
            args,
            None,
            most,
            Some(&self.reads_within),
        )
    }

    /// [`Docker::run`], given its run's folder already prepared, which is kept until the run
    /// ends.
    fn run_prepared(
        &self,
        prepared: &settings::Prepared,
        args: &[String],
        input: Option<&str>,
        most: u64,
        within: Option<&crate::boundedrun::Within>,
    ) -> Result<String, Refused> {
        self.ran_prepared(prepared, args, input, most, within)
            .map_err(Refused::from)
    }

    /// [`Docker::run_prepared`], saying apart a run that did not answer in its time.
    fn ran_prepared(
        &self,
        prepared: &settings::Prepared,
        args: &[String],
        input: Option<&str>,
        most: u64,
        within: Option<&crate::boundedrun::Within>,
    ) -> Result<String, Failed> {
        let ran = self.spawned(prepared, args, input, most, within)?;
        let first = || args.first().map(String::as_str).unwrap_or_default();
        if !ran.status.success() {
            // Docker's own words say why (ADR 0078 §2: a connector's stderr is shown in full).
            return Err(Failed::Refused(refused(format!(
                "docker {} failed: {}",
                first(),
                String::from_utf8_lossy(&ran.said).trim()
            ))));
        }
        String::from_utf8(ran.printed).map_err(|_| {
            Failed::Refused(refused("docker answered with something that is not text"))
        })
    }

    /// **`docker` run with `args`**, whatever its exit: what it printed, up to `most` bytes, and
    /// what it said on standard error, up to [`MOST_SAID`].
    fn spawned(
        &self,
        prepared: &settings::Prepared,
        args: &[String],
        input: Option<&str>,
        most: u64,
        within: Option<&crate::boundedrun::Within>,
    ) -> Result<crate::boundedrun::Ran, Failed> {
        // A start makes many of these: at `debug`, so the log's `info` is the start's own steps.
        let step = purlis_session_protocol::steps::begin_debug(docker_step(args));
        step.ended(self.spawned_inner(prepared, args, input, most, within))
    }

    fn spawned_inner(
        &self,
        prepared: &settings::Prepared,
        args: &[String],
        input: Option<&str>,
        most: u64,
        within: Option<&crate::boundedrun::Within>,
    ) -> Result<crate::boundedrun::Ran, Failed> {
        let mut command = std::process::Command::new(&self.program);
        command.envs(prepared.env.iter().map(|(name, value)| (name, value)));
        for name in settings::CLEARED {
            command.env_remove(name);
        }
        command.args(args);
        let first = || args.first().map(String::as_str).unwrap_or_default();
        let ran = crate::boundedrun::run_until(&mut command, input, most, MOST_SAID, within)
            .map_err(|why| {
            use crate::boundedrun::Unanswered;
            if let Unanswered::NotFinished(why) = &why
                && why.kind() == std::io::ErrorKind::TimedOut
            {
                let secs = within
                    .map(crate::boundedrun::Within::said)
                    .unwrap_or_default()
                    .as_secs()
                    .max(1);
                return Failed::Late(refused(format!(
                    "docker {} did not answer within {}, so purlis ended it: the Docker engine \
                     may be stuck",
                    first(),
                    crate::counts::counted(secs, "second", "seconds")
                )));
            }
            Failed::Refused(refused(match why {
                Unanswered::NotStarted(why) => {
                    format!("{} could not be run: {why}", self.program.display())
                }
                Unanswered::PrintedTooMuch => format!(
                    "docker {} printed more than the {most} bytes purlis reads of it, so it was \
                     ended. {}",
                    first(),
                    purlis_session_protocol::fixedlimits::RUNNER_OUTPUT.said()
                ),
                Unanswered::NotFinished(why) => {
                    format!("{} did not finish: {why}", self.program.display())
                }
            }))
        })?;
        Ok(ran)
    }

    /// **Downloads `image` by its digest, held to its time** ([`PULL_WITHIN`], #8489), as the
    /// contract's `image_pull` step: what a Start or Pool setup's Create reads while it waits.
    fn pulled(&self, image: &Image) -> Result<(), Refused> {
        self.pulled_or_late(image).map_err(|failed| match failed {
            Pulled::Late(within) => refused(format!(
                "the runner image's download did not finish within {}, so purlis ended it: it \
                 may be slow or stuck. Create it again to carry on: the parts already downloaded \
                 are kept",
                crate::askwait::how_long(within)
            )),
            Pulled::Refused(why) => why,
        })
    }

    /// [`Docker::pulled`], saying apart a download that did not finish in its time.
    fn pulled_or_late(&self, image: &Image) -> Result<(), Pulled> {
        let mut step =
            purlis_session_protocol::steps::begin(purlis_session_protocol::steps::Name::ImagePull);
        let ran = self.ran_prepared(
            &self.prepared().map_err(Pulled::Refused)?,
            &["pull".into(), "--quiet".into(), image.as_str().into()],
            None,
            MOST_INSPECTED,
            Some(&self.pulls_within),
        );
        match ran {
            Ok(_) => {
                step.done();
                if let Some(config_root) = &self.pulls_recorded_in {
                    crate::pulledimages::note_pulled(config_root, self, image);
                }
                Ok(())
            }
            Err(Failed::Late(_)) => {
                step.found(purlis_session_protocol::steps::Cause::TimedOut);
                Err(Pulled::Late(self.pulls_within.said()))
            }
            Err(Failed::Refused(why)) => Err(Pulled::Refused(why)),
        }
    }

    fn json(&self, args: &[&str], what: &str) -> Result<serde_json::Value, Refused> {
        self.json_or_late(args, what).map_err(Refused::from)
    }

    /// [`Docker::json`], saying apart a read that did not answer in its time ([`Failed::Late`]).
    fn json_or_late(&self, args: &[&str], what: &str) -> Result<serde_json::Value, Failed> {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        let out = self.read_or_late(&args, MOST_INSPECTED)?;
        serde_json::from_str(&out)
            .map_err(|_| Failed::Refused(refused(format!("{what} did not answer JSON"))))
    }

    /// **The runner contract `image` says it keeps** (#10066): its
    /// [`crate::runnerimage::CONTRACT_LABEL`], `None` where it carries none, as an image built
    /// before the label does. An image this machine does not hold yet is pulled first.
    pub fn runner_contract(&self, image: &Image) -> Result<Option<String>, Refused> {
        let inspected = self.inspected_image(image)?;
        Ok(inspected
            .pointer("/0/Config/Labels")
            .and_then(|labels| labels.get(crate::runnerimage::CONTRACT_LABEL))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned))
    }

    /// The user and home `image` declares, for the runner made from it: its `USER` must be a
    /// user and a group by number, neither root, and its `HOME` an absolute plain path. An image
    /// this machine does not hold yet is pulled first, by its digest.
    pub fn declared(&self, image: &Image) -> Result<(User, String), Refused> {
        let inspected = self.inspected_image(image)?;
        let config = inspected
            .pointer("/0/Config")
            .ok_or_else(|| refused(format!("the runner image {} has no config", image.as_str())))?;
        let spelled = config
            .get("User")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let user = spelled
            .split_once(':')
            .and_then(|(uid, gid)| Some((uid.parse().ok()?, gid.parse().ok()?)))
            .ok_or_else(|| {
                refused(format!(
                    "the runner image's USER is \"{spelled}\"; a runner image names a user and \
                     a group by number, neither root (docs/runner-image.md)"
                ))
            })
            .and_then(|(uid, gid)| User::new(uid, gid))?;
        let home = config
            .get("Env")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .find_map(|entry| entry.strip_prefix("HOME="))
            .ok_or_else(|| refused("the runner image sets no HOME (docs/runner-image.md)"))?;
        Ok((user, home.to_owned()))
    }

    /// The daemon's security options, held to [`check_daemon`]; or, for a Podman, which has no
    /// such field, its host's security, held to [`check_podman`] (#2680).
    ///
    /// **On a cold link, the options are the pin's own `docker info`'s** (#7862, [`PinSaid`]),
    /// held to the same [`check_daemon`].
    fn check_daemon(&self) -> Result<Engine, Refused> {
        if let Some(options) = self.pin_said.take_security_options() {
            return check_daemon(&options).map(|()| Engine::default());
        }
        let docker = self.json_or_late(
            &["info", "--format", "{{json .SecurityOptions}}"],
            "docker info",
        );
        match docker {
            Ok(options) => check_daemon(&options).map(|()| Engine::default()),
            // An engine that did not answer is not asked again as a Podman.
            Err(Failed::Late(why)) => Err(why),
            Err(Failed::Refused(why)) => match self.json(
                &["info", "--format", "{{json .Host.Security}}"],
                "podman info",
            ) {
                Ok(security) if security.is_object() => check_podman(&security),
                _ => Err(why),
            },
        }
    }

    /// Make and start `runner`'s container on a home volume made for it, and check it is
    /// confined as it was made. A daemon that does not give containers its built-in seccomp
    /// profile makes none, and neither does a volume of the home's name, or a container of the
    /// runner's, that is already there. A run that fails, a container that fails the check, or
    /// one whose id cannot be read, is removed with its volume, and a removal that fails is said
    /// with the refusal.
    pub fn make(&self, runner: &Runner) -> Result<Made, Refused> {
        self.make_for(runner, None)
    }

    /// **Why no runner can be made under `runner`'s name**: a volume of its home's name, or a
    /// container of its own, is there. `None` where neither is.
    pub fn name_taken(&self, runner: &Runner) -> Result<Option<String>, Refused> {
        let volume = runner.volume();
        let listed = self.read(
            &[
                "volume".into(),
                "ls".into(),
                "--quiet".into(),
                "--filter".into(),
                format!("name={volume}"),
            ],
            MOST_INSPECTED,
        )?;
        if listed.lines().any(|line| line.trim() == volume) {
            return Ok(Some(format!(
                "a volume named {volume} is already there, and a runner's home is a volume made \
                 for it alone; remove that volume, or name the runner otherwise"
            )));
        }
        let container = runner.container();
        let named = self.read(
            &[
                "container".into(),
                "ls".into(),
                "--all".into(),
                "--format".into(),
                "{{.Names}}".into(),
                "--filter".into(),
                format!("name={container}"),
            ],
            MOST_INSPECTED,
        )?;
        if named.lines().any(|line| line.trim() == container) {
            return Ok(Some(format!(
                "a container named {container} is already there; remove it, or name the runner \
                 otherwise"
            )));
        }
        Ok(None)
    }

    /// [`Docker::make`], the container labelled as made by `desktop` where one is named (#2869).
    pub fn make_for(&self, runner: &Runner, desktop: Option<&str>) -> Result<Made, Refused> {
        self.check_daemon()?;
        // What a run that fails leaves under this name is then this runner's alone, and is
        // removed with the refusal.
        if let Some(why) = self.name_taken(runner)? {
            return Err(refused(why));
        }
        let (volume, container) = (runner.volume(), runner.container());
        // Docker makes the container and its volume before it starts it, so a run that fails
        // can leave both: they are removed with the refusal.
        // The runner's seccomp profile, in the run's own folder, read by `docker` as it runs.
        // The profile that lets the browser engine make its sandbox only for an image whose
        // `purlis` holds everything else it starts from namespaces (D-2050-26); the earlier one,
        // where its browsers are refused, for any other.
        // Before anything of the runner's is made, nor its image's probe run (#6205).
        self.has_room(runner)?;
        let holds = self.holds_from_namespaces(runner);
        let (file, profile) = if holds {
            (SECCOMP_FILE, SECCOMP_PROFILE)
        } else {
            (EARLIER_SECCOMP_FILE, EARLIER_SECCOMP_PROFILE)
        };
        let prepared = self.prepared()?;
        let seccomp = prepared.keep(file, profile).map_err(|why| {
            refused(format!(
                "purlis could not keep the runner's seccomp profile for docker: {why}"
            ))
        })?;
        // Podman's client sends the profile's path, which its engine reads on its own machine:
        // on another machine, the profile is kept there for the run, and let go once it is read
        // (#6269). Docker's client sends the profile itself.
        let there = match &self.reach {
            Some(reach) => Some(reach.keep(file, profile).map_err(|why| {
                refused(format!(
                    "purlis could not keep the runner's seccomp profile on {}: {why}",
                    reach.route.host()
                ))
            })?),
            None => None,
        };
        let made = self.run_prepared(
            &prepared,
            &runner.create_args_for(desktop, there.as_deref().unwrap_or(&seccomp)),
            None,
            MOST_INSPECTED,
            None,
        );
        drop(prepared);
        if let (Some(reach), Some(there)) = (&self.reach, &there) {
            // Read as the container was made; what is left there is only a copy of it.
            let _ = reach.let_go(there);
        }
        let out = match made {
            Ok(out) => out,
            Err(why) => return Err(self.and_removed(full_disk_or(why), &container, &volume)),
        };
        let made = match ContainerId::new(out.trim()) {
            Ok(container) => Made {
                container,
                runner: runner.clone(),
            },
            Err(why) => {
                return Err(self.and_removed(why, &runner.container(), &volume));
            }
        };
        // A runner made now runs the profile chosen for it: the runtime's own default is taken
        // only for one made before #3410.
        let wanted = if holds {
            Seccomp::Runners
        } else {
            Seccomp::RunnersEarlier
        };
        match self.checked(&made) {
            Ok(seccomp) if seccomp == wanted => Ok(made),
            Ok(_) => {
                let why = refused(format!(
                    "runner {}'s container was made without the runner's seccomp profile, so \
                     purlis does not link to it",
                    made.runner.name
                ));
                Err(self.and_removed(why, made.container.as_str(), &volume))
            }
            Err(why) => {
                // One that stopped is said by why it stopped, read before it is removed: its
                // removal takes that with it (#6181).
                let why = self
                    .why_stopped(&made)
                    .map_or_else(|| said_for_the_add(why), refused);
                Err(self.and_removed(why, made.container.as_str(), &volume))
            }
        }
    }

    /// **Why `made`'s container stopped, said for the add that made it** (#6181): `None` where
    /// it runs, or Docker did not say. Its last lines go to the app's log as they are read, so
    /// they are kept once the container is removed.
    fn why_stopped(&self, made: &Made) -> Option<String> {
        let id = made.container.as_str();
        let inspected = self
            .json(&["container", "inspect", id], "docker container inspect")
            .ok()?;
        let stopped = stopped(&inspected)?;
        let (printed, said) = self.logs(id).unwrap_or_default();
        tracing::warn!(
            "purlis: runner {}'s container {} stopped as it was added ({stopped:?}); the last \
             of what it wrote:\n{printed}{said}",
            made.runner.name,
            made.container.short()
        );
        let last = last_line(&said).or_else(|| last_line(&printed));
        Some(stopped_said(&made.runner.name, &stopped, last.as_deref()))
    }

    /// **The last [`LOG_LINES`] lines `id`'s container wrote**, to its standard output and its
    /// standard error, as `docker container logs` hands each back on its own.
    fn logs(&self, id: &str) -> Result<(String, String), Refused> {
        let args: Vec<String> = vec![
            "container".into(),
            "logs".into(),
            "--tail".into(),
            LOG_LINES.to_string(),
            id.into(),
        ];
        let ran = self
            .spawned(
                &self.prepared()?,
                &args,
                None,
                MOST_SAID,
                Some(&self.reads_within),
            )
            .map_err(Refused::from)?;
        if !ran.status.success() {
            return Err(refused("docker container logs failed"));
        }
        Ok((
            String::from_utf8_lossy(&ran.printed).into_owned(),
            String::from_utf8_lossy(&ran.said).into_owned(),
        ))
    }

    /// **Refused where Docker's disk has less free than [`LEAST_FREE`]** (#6205), or where
    /// running `runner`'s image could not be written for a full disk. Docker, Docker Desktop,
    /// OrbStack, Colima and Podman have no one answer to how much is free on the disk they keep
    /// containers on (most keep it inside a machine of their own, apart from this one's), so it
    /// is read as a container sees it: `df` in the runner's image, confined as the namespace
    /// probe is, whose root is on that disk. An image with no `df`, or an engine that does not
    /// answer, says nothing, and nothing is held up.
    fn has_room(&self, runner: &Runner) -> Result<(), Refused> {
        match self.room_as(&runner.image, Some(runner.user)) {
            Room::Short(free) => Err(refused(disk_full_said(FullAt::Before(free), None))),
            Room::FullSaid(last) => Err(refused(disk_full_said(FullAt::Before(None), Some(&last)))),
            Room::Enough | Room::Unknown => Ok(()),
        }
    }

    /// **Whether Docker's disk has room for a runner of `image`** (#6205, #6272): [`Docker::has_room`]'s
    /// reading, run as the image's own user, for doctor to ask of a pool on another machine.
    #[must_use]
    pub fn room_for(&self, image: &Image) -> Room {
        self.room_as(image, None)
    }

    /// [`Docker::room_for`], run as `user` where one is named.
    fn room_as(&self, image: &Image, user: Option<User>) -> Room {
        let mut args: Vec<String> = vec!["run".into(), "--rm".into()];
        if let Some(user) = user {
            args.extend(["--user".into(), user.spelled()]);
        }
        args.extend(
            [
                "--cap-drop",
                "ALL",
                "--security-opt",
                "no-new-privileges",
                "--network",
                "none",
                "--read-only",
                "--entrypoint",
                "df",
                image.as_str(),
                "-Pk",
                "/",
            ]
            .iter()
            .map(|word| (*word).to_owned()),
        );
        let Ok(prepared) = self.prepared() else {
            return Room::Unknown;
        };
        let Ok(ran) = self.spawned(
            &prepared,
            &args,
            None,
            MOST_SAID,
            Some(&PROBE_WITHIN.into()),
        ) else {
            return Room::Unknown;
        };
        let said = String::from_utf8_lossy(&ran.said);
        if !ran.status.success() {
            if names_a_full_disk(&said) {
                return Room::FullSaid(last_line(&said).unwrap_or_default());
            }
            return Room::Unknown;
        }
        match free_from_df(&String::from_utf8_lossy(&ran.printed)) {
            Some(free) if free < LEAST_FREE => Room::Short(Some(free)),
            Some(_) => Room::Enough,
            None => Room::Unknown,
        }
    }

    /// **Why `made`'s container stopped, where it stopped on a full disk** (#6205): said on its
    /// pool's row. `None` where it runs, ended cleanly as a runner that suspends itself does, or
    /// its last words do not name a full disk.
    pub fn stopped_on_a_full_disk(&self, made: &Made) -> Option<String> {
        let id = made.container.as_str();
        let inspected = self
            .json(&["container", "inspect", id], "docker container inspect")
            .ok()?;
        let stopped = stopped(&inspected)?;
        if stopped.exit_code == Some(0) {
            return None;
        }
        let (printed, said) = self.logs(id).ok()?;
        let last = [said, printed].iter().find_map(|text| {
            text.lines()
                .rfind(|line| names_a_full_disk(line))
                .map(str::to_owned)
        })?;
        let last = last_line(&last)?;
        Some(stopped_on_a_full_disk_said(&made.runner.name, &last))
    }

    /// **Whether `runner`'s image's `purlis` holds what it starts from namespaces** (D-2050-26),
    /// asked of a container of the image made for that alone and removed as it ends: no network,
    /// every capability dropped, no new privileges, its root read-only. Anything but a clean
    /// answer within [`PROBE_WITHIN`] is a no, and its container is removed: an image whose
    /// `purlis` does not answer holds up no pool.
    fn holds_from_namespaces(&self, runner: &Runner) -> bool {
        self.probed(
            &runner.image,
            Some(runner.user),
            None,
            &HOLDS_FROM_NAMESPACES,
        )
        .is_ok()
    }

    /// **What `image`'s own `purlis`, run with `words`, printed**, in a container made for that
    /// alone and removed as it ends (D-2050-26, #7084): as `user` where one is named, else the
    /// image's own; no network, every capability dropped, no new privileges, its root read-only,
    /// and the seccomp profile at `seccomp` where one is named, else the engine's default.
    /// Anything but a clean exit within [`PROBE_WITHIN`] is refused, and its container removed.
    fn probed(
        &self,
        image: &Image,
        user: Option<User>,
        seccomp: Option<&std::path::Path>,
        words: &[&str],
    ) -> Result<String, Refused> {
        // No name of its own, which a runner's could be: the engine's id for it, written to a
        // file of this run's, is what removes it, and nothing else (#3702).
        let folder = tempfile::tempdir()
            .map_err(|why| refused(format!("purlis could not make a folder for a probe: {why}")))?;
        let cidfile = folder.path().join("probe.cid");
        let mut args: Vec<String> = vec![
            "run".into(),
            "--rm".into(),
            "--cidfile".into(),
            cidfile.display().to_string(),
        ];
        if let Some(user) = user {
            args.extend(["--user".into(), user.spelled()]);
        }
        args.extend(
            ["--cap-drop", "ALL", "--security-opt", "no-new-privileges"]
                .iter()
                .map(|word| (*word).to_owned()),
        );
        if let Some(seccomp) = seccomp {
            args.extend([
                "--security-opt".into(),
                format!("seccomp={}", seccomp.display()),
            ]);
        }
        args.extend(
            [
                "--network",
                "none",
                "--read-only",
                "--entrypoint",
                PURLIS,
                image.as_str(),
            ]
            .iter()
            .chain(words)
            .map(|word| (*word).to_owned()),
        );
        let ran = self
            .clone()
            .within(PROBE_WITHIN)
            .run(&args, None, MOST_INSPECTED);
        if ran.is_err() {
            let id = std::fs::read_to_string(&cidfile).unwrap_or_default();
            if let Ok(id) = ContainerId::new(id.trim()) {
                let rm = [
                    "rm".to_owned(),
                    "--force".to_owned(),
                    id.as_str().to_owned(),
                ];
                let _ = self.run(&rm, None, MOST_SAID);
            }
        }
        ran
    }

    /// `why`, after removing the container `container` names and the volume `volume`; a
    /// removal that fails is said with it.
    fn and_removed(&self, why: Refused, container: &str, volume: &str) -> Refused {
        match self.remove_named(container, volume) {
            Ok(()) => why,
            Err(left) => refused(format!(
                "{why}; and what was made could not all be removed ({left}): remove the \
                 container {container} and the volume {volume} with docker"
            )),
        }
    }

    /// **The line a person's shell runs to sign the profile `name` in on `made`'s runner**
    /// (#2049), on the engine whose local socket is `engine`, to `provider`'s plan where one is
    /// named: the container checked as it was made first, as the connector checks it before
    /// every link, then [`Docker::sign_in_login`] with settings of purlis's own
    /// ([`settings::for_a_sign_in`]). Refused, with nothing to type, where either fails.
    pub fn sign_in_line(
        &self,
        made: &Made,
        engine: &std::path::Path,
        name: &str,
        provider: Option<&str>,
    ) -> Result<String, String> {
        self.checked_sign_in(made, engine, name, provider, Typed::InATerminal)?
            .line()
    }

    /// [`Docker::sign_in_line`], by the harness's device-code flow (#4044): what a person is left
    /// with where this machine's port for the browser's answer is taken.
    pub fn device_sign_in_line(
        &self,
        made: &Made,
        engine: &std::path::Path,
        name: &str,
        provider: Option<&str>,
    ) -> Result<String, String> {
        self.checked_sign_in(made, engine, name, provider, Typed::DeviceInATerminal)?
            .line()
    }

    /// **The runner's own sign-in of the profile `name`, for purlis to drive with no terminal**
    /// (#4042): [`Docker::sign_in_line`]'s, checked the same way, its input and output pipes.
    pub fn driven_sign_in(
        &self,
        made: &Made,
        engine: &std::path::Path,
        name: &str,
        provider: Option<&str>,
    ) -> Result<crate::profilestore::sign_in::Login, String> {
        self.checked_sign_in(made, engine, name, provider, Typed::Driven)
    }

    /// **Whether the runner says `name` is signed in**, by its own `purlis profile sign-in
    /// --check` ([`standing_answered`]), through the same `docker` as [`Docker::driven_sign_in`]:
    /// for a sign-in with no link to the runner to ask over (#4046). `None` where it keeps no
    /// profile of that name; `Err` where it could not say.
    pub fn standing_on_runner(
        &self,
        made: &Made,
        engine: &std::path::Path,
        name: &str,
    ) -> Result<Option<crate::profilestore::sign_in::Standing>, String> {
        let login = self.driven_sign_in(made, engine, name, None)?;
        standing_by_login(&login, name)
    }

    /// [`Docker::standing_on_runner`], fetching nothing there (#4507).
    pub fn standing_as_installed(
        &self,
        made: &Made,
        engine: &std::path::Path,
        name: &str,
    ) -> Result<Option<crate::profilestore::sign_in::Standing>, String> {
        let login = self.driven_sign_in(made, engine, name, None)?;
        standing_as_installed_by_login(&login, name)
    }

    /// **The runner's own sign-in of the profile `name`, in a terminal of `size` carried over
    /// pipes** (#4043): [`Docker::driven_sign_in`]'s, for the person to drive in the window. With
    /// `device`, by the harness's device-code flow, for a login that waits for the browser's
    /// answer on the runner's loopback, which nothing carries from a terminal (#4044).
    pub fn terminal_sign_in(
        &self,
        made: &Made,
        engine: &std::path::Path,
        name: &str,
        provider: Option<&str>,
        size: crate::engine::Size,
        device: bool,
    ) -> Result<crate::profilestore::sign_in::Login, String> {
        let typed = if device {
            Typed::DeviceInOwnTerminal(size)
        } else {
            Typed::InOwnTerminal(size)
        };
        self.checked_sign_in(made, engine, name, provider, typed)
    }

    /// **Runs the runner's own sign-out of the profile `name`** (#4043), the container checked
    /// as it was made first. Its harness may be fetched for it, so it has [`SIGN_OUT_WITHIN`].
    pub fn sign_out(&self, made: &Made, name: &str) -> Result<(), String> {
        self.check(made).map_err(|why| why.0)?;
        self.clone()
            .within(SIGN_OUT_WITHIN)
            .run(&made.sign_out_args(name), None, MOST_SAID)
            .map(drop)
            .map_err(|why| why.0)
    }

    /// **The runner's own sign-in of the profile `name`, by `typed`**, the container checked as it
    /// was made first ([`Docker::sign_in_line`], [`Docker::driven_sign_in`]).
    pub fn checked_sign_in(
        &self,
        made: &Made,
        engine: &std::path::Path,
        name: &str,
        provider: Option<&str>,
        typed: Typed,
    ) -> Result<crate::profilestore::sign_in::Login, String> {
        self.check(made).map_err(|why| why.0)?;
        let settings_in = match &self.settings_in {
            Some(folder) => folder.clone(),
            None => crate::datahome::root()
                .ok_or_else(|| "purlis has no data folder to keep docker's settings in".to_owned())?
                .join(settings::DIR),
        };
        let settings = settings::for_a_sign_in(&settings_in).map_err(|why| why.0)?;
        self.sign_in_login_by(typed, made, engine, &settings, name, provider)
    }

    /// **What the line [`Docker::sign_in_line`] types runs**: this `docker`, named by its path,
    /// with Docker's settings the folder `settings` (`--config` and `DOCKER_CONFIG`), its plugin
    /// hooks off (`DOCKER_CLI_HOOKS=false`), no context (`DOCKER_CONTEXT` cleared), the engine
    /// named on the line (`--host unix://<engine>`), and the container by its id: no setting of
    /// the shell's, or of the person's Docker, decides what runs.
    pub fn sign_in_login(
        &self,
        made: &Made,
        engine: &std::path::Path,
        settings: &std::path::Path,
        name: &str,
        provider: Option<&str>,
    ) -> Result<crate::profilestore::sign_in::Login, String> {
        self.sign_in_login_by(Typed::InATerminal, made, engine, settings, name, provider)
    }

    /// [`Docker::sign_in_login`], by `by` ([`Made::sign_in_args_by`]).
    pub fn sign_in_login_by(
        &self,
        by: Typed,
        made: &Made,
        engine: &std::path::Path,
        settings: &std::path::Path,
        name: &str,
        provider: Option<&str>,
    ) -> Result<crate::profilestore::sign_in::Login, String> {
        self.login_running(made.sign_in_args_by(by, name, provider), engine, settings)
    }

    /// **The line a shell runs for the runner's own sign-out of the profile `name`** (#4124): as
    /// [`Docker::sign_in_line`]'s, with a terminal, for a harness whose sign-out asks there. The
    /// container is checked as it was made first.
    pub fn sign_out_line(
        &self,
        made: &Made,
        engine: &std::path::Path,
        name: &str,
    ) -> Result<String, String> {
        self.check(made).map_err(|why| why.0)?;
        let settings_in = match &self.settings_in {
            Some(folder) => folder.clone(),
            None => crate::datahome::root()
                .ok_or_else(|| "purlis has no data folder to keep docker's settings in".to_owned())?
                .join(settings::DIR),
        };
        let settings = settings::for_a_sign_in(&settings_in).map_err(|why| why.0)?;
        self.login_running(made.sign_out_in_a_terminal_args(name), engine, &settings)?
            .line()
    }

    /// What this `docker` runs for `words` on a runner, with Docker's settings the folder
    /// `settings`, on `engine`.
    fn login_running(
        &self,
        words: Vec<String>,
        engine: &std::path::Path,
        settings: &std::path::Path,
    ) -> Result<crate::profilestore::sign_in::Login, String> {
        let typed = |path: &std::path::Path, what: &str| {
            path.to_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{what} is not at a path purlis can type"))
        };
        let settings = typed(settings, "docker's settings for the sign-in")?;
        // Over Docker's TLS API (#6267), the pool's files, checked against its pinned CA, are
        // written into a run folder this login holds for as long as it lives, and named on its
        // line. A login holding one is pinned, so it is never typed into a shell, where the
        // folder, key and all, would outlive what purlis can see of it.
        if let Some(tls) = &self.tls {
            // The engine is held to its pin before the login is made and once more each time
            // it is heard, as a pool over SSH holds the host key: another engine behind the same
            // CA signs nothing in.
            let pin = crate::tlsroute::Pin {
                ca: tls.ca,
                engine: tls.engine.clone().ok_or_else(|| {
                    "purlis signs in on no runner of a machine you haven't trusted yet".to_owned()
                })?,
            };
            let holds = {
                let docker = self.clone();
                let route = tls.route.clone();
                move || {
                    crate::tlsroute::engine_holds(&docker, &route, &pin)
                        .map_err(|finding| crate::poolsetup::connect_said(&finding))
                }
            };
            holds()?;
            let prepared = self.prepared().map_err(|why| why.0)?;
            let folder = prepared
                .env
                .iter()
                .find(|(name, _)| *name == "DOCKER_CERT_PATH")
                .map(|(_, value)| std::path::PathBuf::from(value))
                .ok_or_else(|| "docker's TLS files were not written for the sign-in".to_owned())?;
            let file = |name: &str| typed(&folder.join(name), "docker's TLS files");
            let mut args = vec![
                "--config".to_owned(),
                settings.clone(),
                "--host".to_owned(),
                tls.route.spelled(),
                "--tlsverify".to_owned(),
                "--tlscacert".to_owned(),
                file(crate::tlsroute::CA_PEM)?,
                "--tlscert".to_owned(),
                file(crate::tlsroute::CERT_PEM)?,
                "--tlskey".to_owned(),
                file(crate::tlsroute::KEY_PEM)?,
            ];
            args.extend(words);
            let held = std::sync::Mutex::new(Some(prepared));
            return Ok(crate::profilestore::sign_in::Login {
                program: typed(&self.program, "this machine's docker")?,
                args,
                env: vec![
                    ("DOCKER_CONFIG".to_owned(), settings),
                    ("DOCKER_CLI_HOOKS".to_owned(), "false".to_owned()),
                ],
                cleared: [
                    settings::CLEARED,
                    &["DOCKER_HOST", "DOCKER_CERT_PATH", "DOCKER_TLS_VERIFY"],
                ]
                .concat()
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
                pin: Some(crate::profilestore::sign_in::Pin::new(move || {
                    // The folder is the login's: it goes with the last copy of the login.
                    let _held = &held;
                    holds()
                })),
            });
        }
        let mut args = vec![
            "--config".to_owned(),
            settings.clone(),
            "--host".to_owned(),
            format!("unix://{}", typed(engine, "the Docker engine's socket")?),
        ];
        args.extend(words);
        Ok(crate::profilestore::sign_in::Login {
            program: typed(&self.program, "this machine's docker")?,
            args,
            env: vec![
                ("DOCKER_CONFIG".to_owned(), settings),
                ("DOCKER_CLI_HOOKS".to_owned(), "false".to_owned()),
            ],
            cleared: settings::CLEARED
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            pin: None,
        })
    }

    /// What Docker says of `made`'s container, its home volume and the daemon, held to
    /// [`check`], [`check_volume`] and [`check_daemon`].
    pub fn check(&self, made: &Made) -> Result<(), Refused> {
        self.checked(made).map(drop)
    }

    /// [`Docker::check`]: the seccomp profile the container runs, where it passes.
    fn checked(&self, made: &Made) -> Result<Seccomp, Refused> {
        let read = self.read_for_check(made, None, None);
        self.checked_from(made, read)
    }

    /// **What a container's check reads of the engine, read at once** (#7862, T6 Q2): the
    /// daemon's options, the container and its home volume, each one `docker` run on a thread of
    /// its own. A daemon already checked (`engine`) or a volume already read (`volume`) on the
    /// same link is not read again. Each answer is held to the check in the order it always was
    /// ([`Docker::checked_from`]), so a refusal is the one it always was.
    fn read_for_check(
        &self,
        made: &Made,
        engine: Option<Engine>,
        volume: Option<Result<serde_json::Value, Refused>>,
    ) -> ReadForCheck {
        let name = made.runner.volume();
        std::thread::scope(|scope| {
            let daemon = engine
                .is_none()
                .then(|| alongside(scope, || self.check_daemon()));
            let home = volume.is_none().then(|| {
                alongside(scope, || {
                    self.json(&["volume", "inspect", &name], "docker volume inspect")
                })
            });
            let container = self.json(
                &["container", "inspect", made.container.as_str()],
                "docker container inspect",
            );
            ReadForCheck {
                engine: match (engine, daemon) {
                    (Some(engine), _) => Ok(engine),
                    (None, Some(daemon)) => joined(daemon),
                    (None, None) => unreachable!("the daemon is read where it was not given"),
                },
                container,
                volume: match (volume, home) {
                    (Some(volume), _) => volume,
                    (None, Some(home)) => joined(home),
                    (None, None) => unreachable!("the volume is read where it was not given"),
                },
            }
        })
    }

    /// [`Docker::checked`], from what [`Docker::read_for_check`] read, each answer held to the
    /// check in the order it always was: the daemon, the container, a rootless Podman's runtime
    /// config, the volume, and the runner's own `purlis`.
    fn checked_from(&self, made: &Made, read: ReadForCheck) -> Result<Seccomp, Refused> {
        let engine = read.engine?;
        let inspected = read.container?;
        let seccomp = check_on(&inspected, made, engine)?;
        // Rootless Podman writes some of what it was asked for only in what it asked its
        // runtime for (#2895), which this user can read.
        if engine.rootless {
            let path = inspected
                .pointer("/0/OCIConfigPath")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| refused("podman did not say where its runtime's config is"))?;
            let store = self.json(&["info", "--format", "{{json .Store}}"], "podman info")?;
            let config = std::path::Path::new(path);
            let store = podman_store(&store)?;
            match &self.reach {
                // On another machine, its files are that machine's: its runtime config read
                // there, over the pool's pinned SSH, and only the container's own, and Podman's
                // init judged a file there too (#6269).
                Some(reach) => {
                    let oci = read_oci_there(reach, config, made, &store)?;
                    let is_file_there = |path: &std::path::Path| {
                        reach.is_file(path, MOST_INSPECTED).unwrap_or(false)
                    };
                    check_oci(&oci, made, config, &store, seccomp, &is_file_there)?;
                }
                None => check_oci(
                    &read_oci(config)?,
                    made,
                    config,
                    &store,
                    seccomp,
                    &is_file_here,
                )?,
            }
        }
        check_volume(&read.volume?, made)?;
        // A runner whose profile lets the browser engine make namespaces runs a `purlis` that
        // holds everything else it starts from them (D-2050-26), or it is not linked.
        if seccomp == Seccomp::Runners
            && self
                .run(&made.exec(&HOLDS_FROM_NAMESPACES), None, MOST_INSPECTED)
                .is_err()
        {
            return Err(refused(format!(
                "runner {}'s container lets its browser engine make namespaces, and its purlis \
                 does not hold its programs from them, so purlis does not link to it; \
                 {ADD_AGAIN}",
                made.runner.name
            )));
        }
        Ok(seccomp)
    }

    /// **Whether `made`'s container runs** (#2051): one a runner suspended stopped itself.
    pub fn running(&self, made: &Made) -> Result<bool, Refused> {
        self.ran(made).map(|ran| ran.running)
    }

    /// **[`Ran`] of `made`'s container** (#3492): [`Docker::running`], with when it started and
    /// last stopped. Read once, as [`Docker::running`] is.
    pub fn ran(&self, made: &Made) -> Result<Ran, Refused> {
        let inspected = self.json(
            &["container", "inspect", made.container.as_str()],
            "docker container inspect",
        )?;
        Ok(ran(&inspected))
    }

    /// **The disk each volume on this engine holds, by its name** (#3493, [`homes_held`]): read
    /// by `docker system df -v`, which only reads, so no container is started by it, a
    /// suspended runner's included; held to its time as every read is ([`READS_WITHIN`]).
    pub fn homes_held(&self) -> Result<std::collections::BTreeMap<String, Option<u64>>, Refused> {
        let printed = self.read(
            &["system".into(), "df".into(), "--verbose".into()],
            MOST_INSPECTED,
        )?;
        homes_held(&printed)
    }

    /// **Whether `made`'s container was removed outside purlis** (#4149): Docker lists no
    /// container of its id, stopped or running, so no link to it can come back. `None` where
    /// Docker still lists it (a runner only stopped or suspended); refused where Docker did not
    /// answer, which says nothing of the runner. A gone runner says whether its home volume, and
    /// with it the sign-ins kept there, is still there.
    pub fn gone(&self, made: &Made) -> Result<Option<Gone>, Refused> {
        let id = made.container.as_str();
        let listed = self.read(
            &[
                "container".into(),
                "ls".into(),
                "--all".into(),
                "--quiet".into(),
                "--no-trunc".into(),
                "--filter".into(),
                format!("id={id}"),
            ],
            MOST_INSPECTED,
        )?;
        if listed.lines().any(|line| line.trim() == id) {
            return Ok(None);
        }
        let volume = made.runner.volume();
        let volumes = self.read(
            &[
                "volume".into(),
                "ls".into(),
                "--quiet".into(),
                "--filter".into(),
                format!("name={volume}"),
            ],
            MOST_INSPECTED,
        )?;
        Ok(Some(Gone {
            home_kept: volumes.lines().any(|line| line.trim() == volume),
        }))
    }

    /// **[`Docker::gone`], held to the engine that made the runner** (#4166): `made_on` is what
    /// [`Docker::engine_id`] answered as it was made, `None` for a runner made before that was
    /// kept, which is taken at Docker's word as it was. Where another engine answers, the runner
    /// is not said to be removed. An engine that does not say which it is says nothing of the
    /// runner, like a Docker that does not answer.
    pub fn missing(&self, made: &Made, made_on: Option<&str>) -> Result<Option<Missing>, Refused> {
        let Some(gone) = self.gone(made)? else {
            return Ok(None);
        };
        let Some(made_on) = made_on else {
            return Ok(Some(Missing::Removed(gone)));
        };
        match self.engine_id()? {
            Some(now) if now == made_on => Ok(Some(Missing::Removed(gone))),
            Some(_) => Ok(Some(Missing::OnAnotherEngine)),
            None => Err(refused(
                "this Docker does not say which engine it is, so purlis cannot tell whether the \
                 runner was removed",
            )),
        }
    }

    /// **Every runner container on this engine**, whoever made it (#7192): the whole id, the
    /// name, and the desktop label ([`DESKTOP_LABEL`]) and device tag label ([`DEVICE_LABEL`])
    /// where it has them, read and never changed. A container that carries a runner's label only
    /// to carry sign-ins or read a home ([`Made::copy_container`], [`Made::read_container`]) is
    /// not a runner: it is told by its runner label, which names the runner it serves, so a pool
    /// whose own name ends in `-copy` is still a runner.
    fn runner_containers(&self) -> Result<Vec<RunnerContainer>, Refused> {
        let listed = self.read(
            &[
                "container".into(),
                "ls".into(),
                "--all".into(),
                "--no-trunc".into(),
                "--format".into(),
                // Each label in brackets: one a container does not carry prints as nothing, which
                // would shift the fields after it.
                format!(
                    "{{{{.ID}}}} {{{{.Names}}}} [{{{{.Label \"{DESKTOP_LABEL}\"}}}}] \
                     [{{{{.Label \"{DEVICE_LABEL}\"}}}}] [{{{{.Label \"{LABEL}\"}}}}]"
                ),
                "--filter".into(),
                format!("label={LABEL}"),
            ],
            MOST_INSPECTED,
        )?;
        // `[]` (or `-`) is a label the container does not carry.
        let label = |field: Option<&str>| {
            let value = field?.trim_start_matches('[').trim_end_matches(']');
            (!value.is_empty() && value != "-").then(|| value.to_owned())
        };
        Ok(listed
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                let (id, name) = (fields.next()?, fields.next()?);
                let desktop = label(fields.next());
                let device = label(fields.next());
                let runner = label(fields.next());
                (fields.next().is_none()
                    && name.starts_with(PREFIX)
                    && !serves_a_runner(name, runner.as_deref()))
                .then(|| (id.to_owned(), name.to_owned(), desktop, device))
            })
            .collect())
    }

    /// **The runners on this engine that another desktop made** (#7192): the ones that carry the
    /// device tag label ([`DEVICE_LABEL`]) of a desktop that is not `device`'s. Said by what the
    /// container itself carries, never by what its name looks like (a name
    /// `purlis-runner-<pool>-<tag>` and a successor's can be the same text) nor by the desktop
    /// label ([`DESKTOP_LABEL`]), which hashes a config path two desktops can share. A runner
    /// without a device label was made before it: it cannot be said to be anyone's, so it is not
    /// counted. Each is named and only named: nothing here stops, removes, renames or links one.
    pub fn runners_of_other_desktops(&self, device: &str) -> Result<Vec<String>, Refused> {
        let mine = device_tag(device);
        Ok(self
            .runner_containers()?
            .into_iter()
            .filter(|(_, _, _, tag)| tag.as_deref().is_some_and(|tag| tag != mine))
            .map(|(_, name, _, _)| name)
            .collect())
    }

    /// **The names of the containers that mount the volume `volume`**, whoever made them and
    /// whatever they are called: Docker's own answer, read and never changed.
    fn mounting(&self, volume: &str) -> Result<Vec<String>, Refused> {
        let listed = self.read(
            &[
                "container".into(),
                "ls".into(),
                "--all".into(),
                "--format".into(),
                "{{.Names}}".into(),
                "--filter".into(),
                format!("volume={volume}"),
            ],
            MOST_INSPECTED,
        )?;
        Ok(listed
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// **Adopts `made`, a runner made before names carried a desktop's tag, for the desktop
    /// whose device id is `device`** (#7192): its container, by the id kept, is renamed to
    /// carry the tag, which also says to another desktop that the name is taken. Its home
    /// volume keeps the name it has ([`Runner::adopted_by`]): Docker cannot rename a volume.
    ///
    /// Only the container this desktop made is adopted: one whose name is no longer the old
    /// one, or that carries another desktop's label (`desktop`, [`DESKTOP_LABEL`]), is refused
    /// and left as it is. A runner that carries a tag already is returned as it is.
    pub fn adopt(&self, made: &Made, device: &str, desktop: &str) -> Result<Made, Refused> {
        if made.runner.tag().is_some() {
            return Ok(made.clone());
        }
        let old = made.runner.container();
        let found = self
            .runner_containers()?
            .into_iter()
            .find(|(id, _, _, _)| id == made.container.as_str())
            .ok_or_else(|| {
                refused(format!(
                    "Docker lists no container {old}, so it was not adopted"
                ))
            })?;
        let new = adopted_container(made, device);
        // Renamed already, by an adoption whose row was not kept: the row catches up.
        if found.1 == new {
            return Ok(Made {
                container: made.container.clone(),
                runner: made.runner.clone().adopted_by(device),
            });
        }
        if found.1 != old {
            return Err(refused(format!(
                "the container {old} is now called {}, so another desktop took it and it was \
                 not adopted",
                found.1
            )));
        }
        if found.2.as_deref().is_some_and(|label| label != desktop) {
            return Err(refused(format!(
                "the container {old} was made by another desktop, so it was not adopted"
            )));
        }
        let adopted = Made {
            container: made.container.clone(),
            runner: made.runner.clone().adopted_by(device),
        };
        self.run(
            &[
                "container".into(),
                "rename".into(),
                made.container.as_str().to_owned(),
                adopted.runner.container(),
            ],
            None,
            MOST_INSPECTED,
        )?;
        Ok(adopted)
    }

    /// **Whether an engine answers this `docker` at all** (#4478): a listing Docker and Podman
    /// both answer, and fail where nothing is behind them. It changes nothing.
    pub fn answers(&self) -> Result<(), Refused> {
        self.answers_or_why().map_err(|why| match why {
            Unanswering::NotRun(why) | Unanswering::Ran(why) => why,
        })
    }

    /// [`Docker::answers`], saying apart a `docker` purlis did not run.
    pub fn answers_or_why(&self) -> Result<(), Unanswering> {
        let prepared = self.prepared().map_err(Unanswering::NotRun)?;
        self.ran_prepared(
            &prepared,
            &[
                "container".into(),
                "ls".into(),
                "--quiet".into(),
                "--no-trunc".into(),
                "--filter".into(),
                "id=0".into(),
            ],
            None,
            MOST_INSPECTED,
            Some(&self.reads_within),
        )
        .map(|_| ())
        .map_err(|why| Unanswering::Ran(why.into()))
    }

    /// **Which engine this `docker` reaches** (#4166), by the id `docker info` prints for it.
    /// `None` where it prints none that reads as an id. A Podman has no such field and is
    /// refused.
    pub fn engine_id(&self) -> Result<Option<String>, Refused> {
        let printed = self.read(
            &["info".into(), "--format".into(), "{{.ID}}".into()],
            MOST_INSPECTED,
        )?;
        Ok(Some(printed.trim().to_owned()).filter(|id| crate::runners::usable_noted(id)))
    }

    /// **Which engine this `docker` reaches, or why it can't say** (#6266): the id `docker info`
    /// prints, refused with what Docker said where the engine did not answer. `docker info`
    /// prints its client's half and exits 0 when the server half fails, so an empty id is read
    /// with the server's own errors, never taken as an engine.
    pub fn engine_id_said(&self) -> Result<String, Refused> {
        self.engine_id_read().map(|read| read.engine)
    }

    /// [`Docker::engine_id_said`], with what its `docker info` said, for
    /// [`Docker::keep_for_the_daemon_check`].
    pub(crate) fn engine_id_read(&self) -> Result<PinRead<String>, Refused> {
        let printed = self.read(
            &["info".into(), "--format".into(), "{{json .}}".into()],
            MOST_INSPECTED,
        )?;
        let id = engine_id_in(&printed)?;
        Ok(PinRead {
            engine: id,
            info: serde_json::from_str(printed.trim()).ok(),
        })
    }

    /// **Which engine this `docker` reaches, for a pin** (#6269, ADR 0123 §3): a Podman (this
    /// `docker` is Podman's own client) by its socket and graph root; a Docker by its id; and a
    /// Podman reached by Docker's client said as such, since its id is drawn anew at every ask
    /// and its containers are not written as the check measured Podman's.
    pub fn engine_pin_said(&self) -> Result<EngineSaid, Refused> {
        self.engine_pin_read().map(|read| read.engine)
    }

    /// **`read`'s engine, found to be the pinned one, handing on what its `docker info` said**
    /// (#7862, #7922, [`PinSaid`]): called only once the pin is found to hold, so what an engine
    /// that is not the pinned one said is never kept. It keeps nothing where this `docker` keeps
    /// nothing ([`Docker::keeping_what_its_pin_said`]).
    pub(crate) fn keep_for_the_daemon_check<T>(&self, read: PinRead<T>) -> T {
        if let Some(info) = read.info {
            self.pin_said.keep(info);
        }
        read.engine
    }

    /// [`Docker::engine_pin_said`], with what its `docker info` said of a Docker, for
    /// [`Docker::keep_for_the_daemon_check`]. A Podman's says nothing to hand on.
    pub(crate) fn engine_pin_read(&self) -> Result<PinRead<EngineSaid>, Refused> {
        let printed = self.read(
            &["info".into(), "--format".into(), "{{json .}}".into()],
            MOST_INSPECTED,
        )?;
        let info: serde_json::Value = serde_json::from_str(printed.trim())
            .map_err(|_| refused("docker info did not answer JSON"))?;
        let nothing_kept = |said| PinRead {
            engine: said,
            info: None,
        };
        if let Some(podman) = crate::sshroute::EnginePin::podman_in(&info) {
            return podman
                .map(EngineSaid::Pin)
                .map(nothing_kept)
                .map_err(refused);
        }
        let id = engine_id_in(&printed)?;
        // Asked, not guessed: a Docker pin taken from a Podman would hold for no ask after.
        let components = self.read(
            &[
                "version".into(),
                "--format".into(),
                "{{json .Server.Components}}".into(),
            ],
            MOST_INSPECTED,
        )?;
        if is_podman_engine(&components) {
            return Ok(nothing_kept(EngineSaid::PodmanOverDocker));
        }
        Ok(PinRead {
            engine: EngineSaid::Pin(crate::sshroute::EnginePin::Docker(id)),
            info: Some(info),
        })
    }

    /// **`made`'s home volume's `CreatedAt`, exactly as Docker printed it** (#4167): the same
    /// volume prints the same words whatever any clock says. `None` where it prints none.
    pub fn home_created(&self, made: &Made) -> Result<Option<String>, Refused> {
        let inspected = self.json(
            &["volume", "inspect", &made.runner.volume()],
            "docker volume inspect",
        )?;
        Ok(inspected
            .pointer("/0/CreatedAt")
            .and_then(serde_json::Value::as_str)
            .filter(|text| crate::runners::usable_noted(text))
            .map(str::to_owned))
    }

    /// **When `made`'s home volume was made**, in seconds since the epoch, as Docker says it
    /// (#4149): a home made after its runner was paired is not the one purlis made for it, and
    /// nothing of it is carried. `None` where Docker gives no time it reads.
    pub fn home_made_at(&self, made: &Made) -> Result<Option<u64>, Refused> {
        let inspected = self.json(
            &["volume", "inspect", &made.runner.volume()],
            "docker volume inspect",
        )?;
        Ok(inspected
            .pointer("/0/CreatedAt")
            .and_then(serde_json::Value::as_str)
            .and_then(|text| str::parse::<jiff::Timestamp>(text).ok())
            .and_then(|time| u64::try_from(time.as_second()).ok()))
    }

    /// **[`MadeSuspending`] of `made`'s container** (#3717): `None` where its command is not a
    /// runner's `serve` as purlis makes one.
    pub fn made_suspending(&self, made: &Made) -> Result<Option<MadeSuspending>, Refused> {
        let inspected = self.json(
            &["container", "inspect", made.container.as_str()],
            "docker container inspect",
        )?;
        Ok(made_suspending(&inspected))
    }

    /// **[`Docker::check`], a suspended runner started again first** (#2051): a runner left a
    /// day without a link stops its own container, keeping its home volume; the next link to it
    /// starts that container again, once it is checked as it was made, and checks it whole once
    /// it runs. A container that runs is only checked.
    ///
    /// It answers what it read of the container before anything was started ([`Ran`]), and
    /// whether it started it, so the runner hours record has both (#3492).
    ///
    /// **Each fact is read once** (#7862, T6 Q2): what this reads before anything is started is
    /// the check's own, the daemon, the container and its home volume read at once. A container
    /// started here is inspected again once it runs; the daemon and the volume are not read again.
    /// Nothing is checked differently, and the check runs whole on every link.
    pub fn resumed(&self, made: &Made) -> Result<Resumed, Refused> {
        let step = purlis_session_protocol::steps::begin(
            purlis_session_protocol::steps::Name::ContainerCheck,
        );
        let read = self.read_for_check(made, None, None);
        let inspected = match &read.container {
            Ok(inspected) => inspected,
            // The daemon's refusal comes first, as it always did.
            Err(why) => return Err(read.engine.err().unwrap_or_else(|| why.clone())),
        };
        let before = ran(inspected);
        if before.running {
            return step.ended(self.checked_from(made, read).map(|_| Resumed {
                before,
                started: false,
            }));
        }
        let engine = read.engine?;
        checked_on(inspected, made, engine, false)?;
        let image = inspected.pointer("/0/Image");
        // No clearing of its home runs from here until the runner does (#10754).
        let held = self.held_for_a_start(made, image.and_then(serde_json::Value::as_str))?;
        let volume = read.volume;
        let id = made.container.as_str().to_owned();
        {
            let started = purlis_session_protocol::steps::begin(
                purlis_session_protocol::steps::Name::RunnerStart,
            )
            .under(purlis_session_protocol::steps::Name::ContainerCheck);
            let ran = self.run(&["start".to_owned(), id.clone()], None, MOST_INSPECTED);
            self.runs_now(made, held, ran.is_ok());
            started.ended(ran)?;
        }
        // Started here and not as it was made once it runs: it is stopped again, and not linked.
        let after = self.read_for_check(made, Some(engine), Some(volume));
        step.ended(self.checked_from(made, after).map(|_| Resumed {
            before,
            started: true,
        }))
        .inspect_err(|_| {
            if let Err(why) = self.run(&["stop".to_owned(), id], None, MOST_INSPECTED) {
                tracing::warn!(
                    "purlis: a runner's container started again and refused its check was not \
                     stopped: {why}"
                );
            }
        })
    }

    /// Pair `made`'s runner with `desktop`, once its container passes the check: the runner's
    /// device id and public key, for the desktop to keep. What the runner prints is read up to
    /// the length of one such line.
    pub fn pair(
        &self,
        made: &Made,
        desktop: &purlis_session_protocol::hostlink::Pinned,
    ) -> Result<purlis_session_protocol::hostlink::Pinned, Refused> {
        self.check(made)?;
        let line = format!("{}\n", crate::runnerlink::to_line(desktop));
        let out = self.run(&made.pair_args(), Some(&line), crate::runnerlink::MOST_LINE)?;
        crate::runnerlink::from_line(&out).map_err(refused)
    }

    /// **Removes each container of exactly a name in `names` that carries the runner label of
    /// `name` and `desktop`'s label** ([`DESKTOP_LABEL`]), by the id the listing gave: one another
    /// desktop made, or one made before the label, is left as it is. Each removed, named.
    fn remove_labelled(
        &self,
        name: &str,
        desktop: &str,
        names: &[String],
    ) -> Result<Vec<String>, Refused> {
        Ok(self.remove_labelled_owned(name, desktop, names, None)?.0)
    }

    /// [`Docker::remove_labelled`], held to `owned` where one is given (#7192): only a container
    /// whose id is one of those is removed, and one that is not is left as it is and named in
    /// the second answer. What the label says (a config path's hash, which two desktops can
    /// share) is not proof that the container is this desktop's.
    fn remove_labelled_owned(
        &self,
        name: &str,
        desktop: &str,
        names: &[String],
        owned: Option<&[String]>,
    ) -> Result<(Vec<String>, Vec<String>), Refused> {
        let words = |words: &[&str]| -> Vec<String> {
            words.iter().map(|word| (*word).to_owned()).collect()
        };
        let container = format!("{PREFIX}{name}");
        let mut removed = Vec::new();
        let mut left = Vec::new();
        let listed = self.read(
            &words(&[
                "container",
                "ls",
                "--all",
                // The whole id: Docker cuts it to 12 digits otherwise.
                "--no-trunc",
                "--format",
                &format!("{{{{.ID}}}} {{{{.Names}}}} {{{{.Label \"{DESKTOP_LABEL}\"}}}}"),
                "--filter",
                &format!("name={container}"),
                "--filter",
                &format!("label={LABEL}={name}"),
            ]),
            MOST_INSPECTED,
        )?;
        for line in listed.lines() {
            let mut fields = line.split_whitespace();
            let (Some(id), Some(named), Some(made_by), None) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            if !names.iter().any(|one| one == named) || made_by != desktop {
                continue;
            }
            if owned.is_some_and(|owned| !owned.iter().any(|one| one == id)) {
                left.push(named.to_owned());
                continue;
            }
            let id = ContainerId::new(id)?;
            self.run(
                &words(&["container", "rm", "--force", "--volumes", id.as_str()]),
                None,
                MOST_INSPECTED,
            )?;
            removed.push(format!("container {named}"));
        }
        Ok((removed, left))
    }

    /// **Removes what a make of the runner `name` by `desktop` left behind** (#2869): its
    /// container, only where one of exactly its name carries the runner label of that name and
    /// `desktop`'s label ([`DESKTOP_LABEL`]), removed by the id the listing gave; then its home
    /// volume of exactly its name, only once no container of that name is left, whatever its
    /// labels. One another desktop made, or one made before the label, is left as it is. What it
    /// removed, each named. Only for a name no kept runner holds: the caller says so.
    pub fn remove_leftovers_of(
        &self,
        name: &str,
        desktop: &str,
        tag: Option<&str>,
        home_volume: Option<&str>,
    ) -> Result<Vec<String>, Refused> {
        // Named as its runner is, with the tag of the desktop that owns it (#7192).
        let container = container_named(name, tag);
        // An adopted runner keeps the home volume it was made with (#7192).
        let volume = home_volume.map_or_else(|| format!("{container}-home"), str::to_owned);
        // The containers that carried sign-ins to it (#4011) and read its home (#4861) are its
        // leftovers too.
        let mut removed = self.remove_labelled(
            name,
            desktop,
            &[
                container.clone(),
                format!("{container}-copy"),
                format!("{container}-read"),
                format!("{container}-seed"),
                format!("{container}-carry"),
                clearing::clear_container_of(&volume),
            ],
        )?;
        self.remove_home_volume_if_free(&container, &volume, &mut removed)?;
        Ok(removed)
    }

    /// **Removes the container names `name`'s runner had before names carried a desktop's tag,
    /// of the ones this desktop recorded** (#7192): only a container whose id is one of `owned`
    /// (the ids of the runners this desktop keeps), by the desktop label too. Another desktop's
    /// container of the same name and label (a config path two desktops share) is left as it
    /// is, and named in the second answer, the first being what was removed. The home volume
    /// goes only after a container of this desktop did.
    pub fn remove_untagged_leftovers_of(
        &self,
        name: &str,
        desktop: &str,
        owned: &[String],
    ) -> Result<(Vec<String>, Vec<String>), Refused> {
        let container = container_named(name, None);
        let (mut removed, left) = self.remove_labelled_owned(
            name,
            desktop,
            &[
                container.clone(),
                format!("{container}-copy"),
                format!("{container}-read"),
                format!("{container}-seed"),
                format!("{container}-carry"),
            ],
            Some(owned),
        )?;
        if !removed.is_empty() {
            self.remove_home_volume_if_free(
                &container,
                &format!("{container}-home"),
                &mut removed,
            )?;
        }
        Ok((removed, left))
    }

    /// Removes the home volume `volume` once no container of the name `container` is left,
    /// whoever made it, and none mounts it.
    fn remove_home_volume_if_free(
        &self,
        container: &str,
        volume: &str,
        removed: &mut Vec<String>,
    ) -> Result<(), Refused> {
        let words = |words: &[&str]| -> Vec<String> {
            words.iter().map(|word| (*word).to_owned()).collect()
        };
        // A home volume goes only once no container of its name is left, whoever made it.
        let still = self.read(
            &words(&[
                "container",
                "ls",
                "--all",
                "--format",
                "{{.Names}}",
                "--filter",
                &format!("name={container}"),
            ]),
            MOST_INSPECTED,
        )?;
        if still.lines().any(|line| line.trim() == container) {
            return Ok(());
        }
        let volumes = self.read(
            &words(&[
                "volume",
                "ls",
                "--quiet",
                "--filter",
                &format!("name={volume}"),
            ]),
            MOST_INSPECTED,
        )?;
        // A tagged name and a successor's can spell the same volume (#7192): one a container
        // still mounts is that container's, whatever its runner is called, and stays.
        if volumes.lines().any(|line| line.trim() == volume) && self.mounting(volume)?.is_empty() {
            self.run(
                &words(&["volume", "rm", "--force", volume]),
                None,
                MOST_INSPECTED,
            )?;
            removed.push(format!("volume {volume}"));
        }
        Ok(())
    }

    /// **The version `made`'s runner runs** (#2749), as its `purlis --version` says it, once
    /// its container passes the check.
    pub fn version_of(&self, made: &Made) -> Result<String, Refused> {
        self.check(made)?;
        let out = self.read(&made.version_args(), crate::runnerlink::MOST_LINE)?;
        version_in(&out).map(str::to_owned).ok_or_else(|| {
            refused(format!(
                "runner {}'s purlis did not say its version as purlis does: {:?}",
                made.runner.name(),
                out.trim()
            ))
        })
    }

    /// **The `purlis` version `made`'s image holds** ([`Made::image_version_args`]), as its
    /// `purlis --version` says it.
    pub fn image_version_of(&self, made: &Made) -> Result<String, Refused> {
        let out = self.read(&made.image_version_args(), crate::runnerlink::MOST_LINE)?;
        version_in(&out).map(str::to_owned).ok_or_else(|| {
            refused(format!(
                "runner {}'s image did not say its purlis version as purlis does: {:?}",
                made.runner.name(),
                out.trim()
            ))
        })
    }

    /// **Carries `from`'s sign-ins into `to`'s home** (#4011), on the Docker host
    /// ([`Made::copy_profiles_args`]), for at most [`CARRIED_WITHIN`]: nothing of either home
    /// passes through this machine. What did not answer in its time is removed, and one a
    /// carry before left, of `desktop`'s, goes first so it holds no later carry back (#4055).
    pub fn copy_profiles(
        &self,
        from: &Made,
        to: &Made,
        desktop: &str,
        skip: &[String],
    ) -> Result<(), Refused> {
        let prepared = self.prepared()?;
        let _ = self.remove_labelled(to.runner.name(), desktop, &[to.copy_container()]);
        let ran = self
            .ran_prepared(
                &prepared,
                &to.copy_profiles_args(from, desktop, skip),
                None,
                MOST_INSPECTED,
                Some(&CARRIED_WITHIN.into()),
            )
            .map(|_| ());
        if let Err(Failed::Late(_)) = &ran {
            let _ = self.run(
                &[
                    "container".into(),
                    "rm".into(),
                    "--force".into(),
                    to.copy_container(),
                ],
                None,
                MOST_INSPECTED,
            );
        }
        ran.map_err(Refused::from)
    }

    /// **Seeds `to`'s home with `wants` from `from`'s** (#9359), on the Docker host, for at most
    /// `within`. The home read is the volume `from`'s container mounts at its home
    /// ([`home_it_mounts`]), never one found by name. **`from`'s container is paused while its
    /// code is read** and unpaused however the seed ends, as the drain still has to ask it to
    /// forget this desktop. What the seed said, or `None` where nothing was read: the container
    /// is not this desktop's own, or it could not be paused.
    pub fn seed_code(
        &self,
        from: &Made,
        to: &Made,
        desktop: &str,
        within: std::time::Duration,
        wants: &[crate::codelink::Want],
    ) -> Result<Option<String>, Refused> {
        let inspected = self.json(
            &["container", "inspect", from.container.as_str()],
            "docker container inspect",
        )?;
        let Some(home) = home_it_mounts(&inspected, from) else {
            return Ok(None);
        };
        let prepared = self.prepared()?;
        let seccomp = prepared
            .keep(SECCOMP_FILE, SECCOMP_PROFILE)
            .map_err(|why| {
                refused(format!(
                    "purlis could not keep the runner's seccomp profile for docker: {why}"
                ))
            })?;
        let _ = self.remove_labelled(to.runner.name(), desktop, &[to.seed_container()]);
        // Held until the seed's container has ended, or been removed where it ran too long.
        let _paused = match Paused::of(self, &prepared, from.container.as_str()) {
            Ok(paused) => paused,
            Err(why) => {
                tracing::warn!(
                    step = "code_seed",
                    "purlis: runner {} could not be paused, so nothing was seeded from it: {why}",
                    from.runner.name()
                );
                return Ok(None);
            }
        };
        let ran = self.ran_prepared(
            &prepared,
            &to.seed_code_args(&home, desktop, &seccomp, wants),
            None,
            MOST_INSPECTED,
            Some(&within.into()),
        );
        if let Err(Failed::Late(_)) = &ran {
            let _ = self.run(
                &[
                    "container".into(),
                    "rm".into(),
                    "--force".into(),
                    to.seed_container(),
                ],
                None,
                MOST_INSPECTED,
            );
        }
        ran.map(Some).map_err(Refused::from)
    }

    /// **The conversations `home`'s home holds** (#4633), read by a container of `with`'s image,
    /// `with` the pool's runner now ([`Made::conversations_args`]): nothing of the home passes
    /// through this machine, and the runner `home` is not started. Refused where it did not end
    /// as it does, which says nothing of the home.
    pub fn conversations(
        &self,
        home: &Made,
        with: &Made,
        desktop: &str,
    ) -> Result<Conversations, Refused> {
        self.ran_conversations(
            &with.conversations_args(home, desktop, false),
            home.runner.name(),
            &home.read_container(),
            desktop,
        )
    }

    /// **Brings back `from`'s conversations into `to`'s home** (#4633), on the Docker host: each
    /// at the same place there, so a chat that ended with `from` resumes on `to`. What it found
    /// and what it left.
    pub fn bring_back(
        &self,
        from: &Made,
        to: &Made,
        desktop: &str,
    ) -> Result<Conversations, Refused> {
        self.ran_conversations(
            &to.conversations_args(from, desktop, true),
            to.runner.name(),
            &to.copy_container(),
            desktop,
        )
    }

    /// **[`Docker::bring_back`], for a look** (#10753), which runs it outside the runners lock.
    pub fn carry_conversations(
        &self,
        from: &Made,
        to: &Made,
        desktop: &str,
    ) -> Result<Conversations, Refused> {
        self.ran_conversations(
            &to.carry_conversations_args(from, desktop),
            from.runner.name(),
            &from.carry_container(),
            desktop,
        )
    }

    /// Runs `args`, the container `container` labelled for runner `name`
    /// ([`Made::conversations_args`]), for at most [`CONVERSATIONS_WITHIN`], one a run before left
    /// going first, as [`Docker::copy_profiles`] does.
    fn ran_conversations(
        &self,
        args: &[String],
        name: &str,
        container: &str,
        desktop: &str,
    ) -> Result<Conversations, Refused> {
        let prepared = self.prepared()?;
        let _ = self.remove_labelled(name, desktop, &[container.to_owned()]);
        let ran = self.ran_prepared(
            &prepared,
            args,
            None,
            MOST_INSPECTED,
            Some(&CONVERSATIONS_WITHIN.into()),
        );
        if let Err(Failed::Late(_)) = &ran {
            let _ = self.run(
                &[
                    "container".into(),
                    "rm".into(),
                    "--force".into(),
                    container.to_owned(),
                ],
                None,
                MOST_INSPECTED,
            );
        }
        let printed = ran.map_err(Refused::from)?;
        conversations_said(&printed).ok_or_else(|| {
            refused(format!(
                "the home of runner {name} was not read as purlis reads it"
            ))
        })
    }

    /// **Stops `made`'s container** (#4633), as a suspend does, keeping its home: one already
    /// stopped stays so.
    pub fn stop(&self, made: &Made) -> Result<(), Refused> {
        self.run(
            &[
                "container".into(),
                "stop".into(),
                made.container.as_str().to_owned(),
            ],
            None,
            MOST_INSPECTED,
        )
        .map(drop)
    }

    /// Remove `made`'s container and its home's volume, whatever state they are in.
    pub fn remove(&self, made: &Made) -> Result<(), Refused> {
        let (container, volume) = self.remove_each(made);
        container.and(volume)
    }

    /// [`Docker::remove`], part by part: the container, then the home volume, each tried
    /// whatever the other did. One that is already gone is removed; one that is still there
    /// after its removal failed is said with Docker's words and the command that removes it.
    pub fn remove_each(&self, made: &Made) -> (Result<(), Refused>, Result<(), Refused>) {
        let id = made.container.as_str();
        let container = self.removed_or_gone(
            &["container", "rm", "--force", "--volumes", id],
            &[
                "container",
                "ls",
                "--all",
                "--quiet",
                "--no-trunc",
                "--filter",
                &format!("id={id}"),
            ],
            id,
            &format!("runner {}'s container {id}", made.runner.name()),
            &format!("docker container rm --force {id}"),
        );
        // A clearing of its home still mounts it (#10754).
        self.clearing_stopped(made);
        let volume = made.runner.volume();
        let volume_gone = self.removed_or_gone(
            &["volume", "rm", "--force", &volume],
            &[
                "volume",
                "ls",
                "--quiet",
                "--filter",
                &format!("name={volume}"),
            ],
            &volume,
            &format!("runner {}'s home volume {volume}", made.runner.name()),
            &format!("docker volume rm --force {volume}"),
        );
        (container, volume_gone)
    }

    /// Runs `removing`; when it fails, asks `listing` whether a line of exactly `listed` is
    /// still there, and only then refuses, saying `what` is left and `how` to remove it.
    fn removed_or_gone(
        &self,
        removing: &[&str],
        listing: &[&str],
        listed: &str,
        what: &str,
        how: &str,
    ) -> Result<(), Refused> {
        let words = |words: &[&str]| {
            words
                .iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>()
        };
        let Err(why) = self.run(&words(removing), None, MOST_INSPECTED) else {
            return Ok(());
        };
        match self.read(&words(listing), MOST_INSPECTED) {
            Ok(list) if !list.lines().any(|line| line.trim() == listed) => Ok(()),
            _ => Err(refused(format!(
                "{what} could not be removed ({why}); remove it with `{how}`"
            ))),
        }
    }

    fn remove_named(&self, container: &str, volume: &str) -> Result<(), Refused> {
        let container = self.run(
            &[
                "container".into(),
                "rm".into(),
                "--force".into(),
                "--volumes".into(),
                container.into(),
            ],
            None,
            MOST_INSPECTED,
        );
        let volume = self.run(
            &[
                "volume".into(),
                "rm".into(),
                "--force".into(),
                volume.into(),
            ],
            None,
            MOST_INSPECTED,
        );
        container.and(volume).map(drop)
    }
}

/// **A rootless Podman's runtime config for `made`, read on the other machine** (#6269): only
/// the container's own (`<graph root>/overlay-containers/<container>/userdata/config.json`, as
/// [`check_oci`] holds it), checked before anything is read there.
fn read_oci_there(
    reach: &crate::sshroute::Reach,
    path: &std::path::Path,
    made: &Made,
    store: &PodmanStore,
) -> Result<serde_json::Value, Refused> {
    let own = store
        .graph_root
        .join("overlay-containers")
        .join(made.container.as_str())
        .join("userdata")
        .join("config.json");
    if path != own {
        return Err(refused(format!(
            "runner {}'s container has a runtime config that is not its own, so purlis does not \
             link to it; {ADD_AGAIN}",
            made.runner.name
        )));
    }
    let text = reach.read(path, MOST_INSPECTED).map_err(|why| {
        refused(format!(
            "podman's runtime config {} could not be read there: {why}",
            path.display()
        ))
    })?;
    serde_json::from_str(&text).map_err(|_| {
        refused(format!(
            "podman's runtime config {} is not JSON",
            path.display()
        ))
    })
}

/// What rootless Podman asked its runtime for, read up to [`MOST_INSPECTED`].
fn read_oci(path: &std::path::Path) -> Result<serde_json::Value, Refused> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    // Opened without waiting, and read only once the open file is seen to be a plain file: a
    // FIFO in its place is refused at once rather than waited on.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
        .open(path)
        .map_err(|why| {
            if why.kind() == std::io::ErrorKind::NotFound {
                refused(format!(
                    "podman's runtime config {} is not on this machine, as a Podman machine \
                     keeps it in its VM, so purlis cannot check the runner's container; run the \
                     pool on a Podman or Docker whose containers run on this machine",
                    path.display()
                ))
            } else {
                refused(format!(
                    "podman's runtime config {} could not be read: {why}",
                    path.display()
                ))
            }
        })?;
    if !file.metadata().is_ok_and(|meta| meta.is_file()) {
        return Err(refused(format!(
            "podman's runtime config {} is not a file, so purlis does not read it",
            path.display()
        )));
    }
    let mut text = String::new();
    file.take(MOST_INSPECTED)
        .read_to_string(&mut text)
        .map_err(|why| {
            refused(format!(
                "podman's runtime config {} could not be read: {why}",
                path.display()
            ))
        })?;
    serde_json::from_str(&text).map_err(|_| {
        refused(format!(
            "podman's runtime config {} is not JSON",
            path.display()
        ))
    })
}

/// The most of what `docker` prints that purlis reads, for an answer that is not a pairing's.
const MOST_INSPECTED: u64 = 4 * 1024 * 1024;

/// How long an image's `purlis` is given to answer whether it holds what it starts from
/// namespaces (D-2050-26): its image is already here, and the answer is a start and an exit.
const PROBE_WITHIN: std::time::Duration = std::time::Duration::from_secs(60);

/// How long a runner's own sign-out has: long enough to fetch the version its profile pins.
pub(crate) const SIGN_OUT_WITHIN: std::time::Duration = std::time::Duration::from_secs(180);

/// How many of a stopped runner's last lines are read before it is removed (#6181).
const LOG_LINES: u32 = 200;

/// The most of what `docker` says on standard error that purlis keeps to show.
const MOST_SAID: u64 = 64 * 1024;

#[cfg(test)]
pub(crate) mod tests;
