// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis pool`** (#4284, spec #4275): a pool's limits, for a script or an advanced person,
//! with the names and the checks the window and the file have, all read from
//! [`purlis_core::poollimits`].
//!
//! **In a chat it changes nothing** (Q6, the person's ruling of 2026-11-01 on PC-1): the value is
//! handed to the app as a proposal, which only the person applies. A chat that can't reach the
//! app is refused, and nothing here falls back to writing the file.

use clap::Subcommand;
use purlis_core::poolcode;
use purlis_core::poollimits::{self, Limit};
use purlis_core::poolsetup::{
    self,
    asked::{Asked, Created},
};
use purlis_core::runners;

#[derive(Subcommand)]
pub enum PoolCommand {
    /// List a pool's limits: each one's key, its value, and whether the value is yours.
    Limits {
        /// The pool's name.
        pool: String,
        /// One JSON object for a script.
        #[arg(long)]
        json: bool,
    },
    /// Add a Docker pool: its runner is made from the image and paired here.
    ///
    /// This is what Pool setup's Create button runs, and Pool setup picks it up. A team's own
    /// image is checked against the runner image contract first. With `--on ssh://…`, the pool's
    /// Docker is on that machine, reached over SSH with your own SSH settings and agent: purlis
    /// shows the key the machine presents, and makes the pool only once you give its fingerprint
    /// with `--trust`. With `--on tcp://…`, it is reached over Docker's TLS API with the CA,
    /// client certificate and key you name: purlis shows the CA's fingerprint, and makes the pool
    /// only once you give it with `--trust`. Plain tcp:// without them is refused. With
    /// `--context NAME`, the machine is the one your Docker context names, read once into one of
    /// those two.
    ///
    /// With `--native` beside `--on ssh://…`, chats run on that machine with no Docker: purlis is
    /// installed there for your account, and its service keeps running after you sign out.
    #[command(group(clap::ArgGroup::new("machine").args(["on", "context"])))]
    Add {
        /// The pool's name: lower-case letters, digits and dashes.
        name: String,
        /// The runner image, by its digest. See what this does in Pool setup names purlis's own.
        #[arg(long, required_unless_present = "native")]
        image: Option<String>,
        /// Run chats on the machine itself, without Docker. It needs Linux 6.12 with systemd, and an
        /// ssh:// address in --on.
        #[arg(
            long,
            requires = "on",
            conflicts_with_all = [
                "image", "cpus", "memory_mib", "processes", "tmp_mib", "suspend_after", "frames",
                "width", "builds_code", "tls_ca", "tls_cert", "tls_key", "tls_key_in",
            ]
        )]
        native: bool,
        /// How many CPUs its runner may use, to the thousandth.
        #[arg(long)]
        cpus: Option<String>,
        /// The memory its runner may use, in MiB.
        #[arg(long)]
        memory_mib: Option<u32>,
        /// How many processes its runner may run at once.
        #[arg(long)]
        processes: Option<u32>,
        /// The size of its runner's /tmp, in MiB.
        #[arg(long)]
        tmp_mib: Option<u32>,
        /// How long its runner waits without a link before it suspends: 12h, 90m.
        #[arg(long)]
        suspend_after: Option<String>,
        /// The most frames a second its runner's browsers are watched at.
        #[arg(long)]
        frames: Option<u32>,
        /// The widest frame its runner's browsers are watched at, in pixels.
        #[arg(long)]
        width: Option<u32>,
        /// The machine its Docker is on: ssh://[user@]host[:port][/socket], or
        /// tcp://host[:port] with --tls-ca, --tls-cert and a key. Plain tcp:// is refused.
        #[arg(long, value_name = "ROUTE", conflicts_with = "context")]
        on: Option<String>,
        /// The machine its Docker is on, as your Docker context NAME names it (`docker context
        /// ls`): read once, into its ssh:// or tcp:// address and its TLS files. The pool keeps
        /// those, and never follows the context.
        #[arg(long, value_name = "NAME", conflicts_with_all = ["identity", "tls_ca"])]
        context: Option<String>,
        /// The fingerprint of that machine's host key, as you checked it there
        /// (SHA256:…, from `ssh-keygen -lf`), or over TLS of its CA (sha256:…, or as
        /// `openssl x509 -noout -fingerprint -sha256` prints it).
        #[arg(long, value_name = "FINGERPRINT", requires = "machine")]
        trust: Option<String>,
        /// The key file ssh signs in to that machine with, as a Podman connection names it
        /// (`podman system connection list`). Without it, your SSH agent and settings.
        #[arg(long, value_name = "FILE", requires = "on")]
        identity: Option<String>,
        /// Make it of purlis's image that builds code: the runner image with Rust, Node and a C
        /// compiler, about 2 GB. An update moves it to the same kind of image. Give --image the
        /// digest Pool setup names for it.
        #[arg(long)]
        builds_code: bool,
        /// The files Docker's TLS API is reached with (#6267).
        #[command(flatten)]
        tls: Box<TlsArgs>,
    },
    /// Record profiles of this machine's on a pool, for its chats to use. Its runner keeps them
    /// the next time their sign-ins are asked, and `purlis profile sign-in <profile> --pool
    /// <pool>` signs one in there.
    ///
    /// This is what Pool setup's Sign-ins button records, with the same checks of the profiles,
    /// and Pool setup picks it up. It sends nothing. A pool that names no profiles keeps your project's default beside them, so run
    /// it in your project's folder.
    AddProfile {
        /// The pool's name.
        pool: String,
        /// The profiles, by name, as `purlis profile list` shows them.
        #[arg(required = true)]
        profiles: Vec<String>,
    },
    /// Take a profile off a pool: its runner forgets it first, and its sign-in there with it, and
    /// then the pool leaves it out.
    ///
    /// This is what Remove does to a profile on the pool's Profiles tab, in Settings. Only the running
    /// purlis window can reach the runner, so you confirm it there, against the code this prints,
    /// and with no window it refuses. A pool that names no profiles yet keeps your project's
    /// default: take that off there.
    RemoveProfile {
        /// The pool's name.
        pool: String,
        /// The profile, by name, as `purlis pool setup` shows it.
        profile: String,
    },
    /// Pool setup: each step's state and what to do next, for a pool or a new one. It only reads,
    /// but for --run-program.
    Setup {
        /// The pool. Without it, a new Docker pool.
        name: Option<String>,
        /// One JSON object for a script.
        #[arg(long)]
        json: bool,
        /// Let purlis run the program your kubeconfig's context signs in with, named by its whole
        /// path. Setup shows the program first; if any of it changes, purlis asks again.
        #[arg(long, value_name = "PATH")]
        run_program: Option<std::path::PathBuf>,
        /// The code Setup showed with the program, so your yes is to exactly what you read.
        #[arg(long, value_name = "CODE", requires = "run_program")]
        as_shown: Option<String>,
    },
    /// Where a pool's link stands: its state, why its last try failed, which try it is on and
    /// when the next is, the last link's step times and the measured round trip.
    ///
    /// Only the purlis window keeps a pool's link, so this asks it, and reaches no machine. It
    /// shows no host, user, path or key, and a chat may run it.
    Status {
        /// The pool's name.
        name: String,
        /// One JSON object for a script.
        #[arg(long)]
        json: bool,
    },
    /// Check a pool: whether its runner may be signed in to, and, for a pool on another machine,
    /// that its machine and engine are the ones you trusted. It exits 1 when one of them fails,
    /// or when the machine can't be reached, saying why. It opens the pool's connection, and
    /// changes nothing.
    Doctor {
        /// The pool's name.
        name: String,
    },
    /// List the runners left on another Docker engine: a removal that found Docker answering as
    /// another engine than the one that made a runner forgot it here, and left its container
    /// and home volume there.
    ///
    /// With `--remove`, removes each one whose engine Docker answers as now, and forgets it.
    LeftBehind {
        /// Remove each one whose engine Docker answers as now.
        #[arg(long)]
        remove: bool,
    },
    /// List a pool's code settings and its two code limits: each one's value in force, and where
    /// it comes from.
    ///
    /// `purlis pool code <POOL> <KEY> <VALUE>` sets one code setting, such as
    /// `purlis pool code builds codeTries 5`; `purlis pool code <POOL> <KEY> --reset` returns it to
    /// its default. `--reset` with no key returns all of the pool's code settings to their
    /// defaults, or, where this machine's file of code settings cannot be read, writes it anew
    /// with every pool on its defaults.
    ///
    /// In a chat it shows purlis's defaults, never the pool's values, and changes nothing: a chat
    /// sets no code setting. The Code group on the Pool page sets them, or this command run
    /// outside purlis.
    Code {
        /// The pool's name.
        #[arg(value_name = "POOL")]
        pool: String,
        /// Return the key named after the pool's name to its default, or, with no key, every one
        /// of the pool's code settings. Where this machine's file of code settings cannot be read,
        /// `--reset` with no key writes it anew, every pool on its defaults.
        #[arg(long)]
        reset: bool,
        /// A code setting's key and the value to set it to. A chat is refused them before a word
        /// of them is read.
        #[arg(hide = true, trailing_var_arg = true, allow_hyphen_values = true)]
        rest: Vec<String>,
    },
    /// Set one of a pool's limits, or return it to the default with `--reset`.
    ///
    /// In a chat the app started, this writes nothing: the person is asked in the window, and
    /// only they apply it.
    Limit {
        /// The pool's name.
        pool: String,
        /// The limit's key, as `purlis pool limits` lists it.
        key: String,
        /// The new value, a whole number in the limit's unit.
        #[arg(allow_hyphen_values = true, required_unless_present = "reset")]
        value: Option<String>,
        /// Return it to following the default.
        #[arg(long, conflicts_with = "value")]
        reset: bool,
    },
}

/// Runs `command`, and says why not where it can't.
pub fn run(command: &PoolCommand) -> std::process::ExitCode {
    match answered(command) {
        Ok(code) => std::process::ExitCode::from(code),
        Err(why) => {
            crate::voice::err(why);
            std::process::ExitCode::FAILURE
        }
    }
}

fn answered(command: &PoolCommand) -> Result<u8, String> {
    let config = || {
        purlis_core::machine::config_root()
            .ok_or_else(|| "There is no config home on this machine to keep a pool in.".to_owned())
    };
    let in_a_chat = crate::gradelink::in_a_chat(&purlis_core::envvar::var);
    let in_a_chat = if writes_a_pool(command) {
        in_a_chat || below_a_chat()?
    } else {
        in_a_chat
    };
    match command {
        PoolCommand::Setup {
            run_program: Some(_),
            ..
        } if in_a_chat => Err(format!(
            "Whether purlis may run your kubeconfig's sign-in program is the person's choice, \
             which a chat doesn't make. {} Or answer it in Pool setup in the window.",
            outside_purlis()
        )),
        // A chat doesn't reach this machine's Docker or a runner, so it asks nothing of them.
        PoolCommand::Setup { .. } if in_a_chat => Err(format!(
            "Pool setup reads this machine's Docker and pools, which a chat doesn't reach. {}",
            outside_purlis()
        )),
        PoolCommand::Doctor { .. } if in_a_chat => Err(format!(
            "purlis pool doctor reaches the pool's machine, which a chat doesn't reach. {}",
            outside_purlis()
        )),
        // A chat never chooses which of the person's accounts a pool's runner holds.
        PoolCommand::AddProfile { .. } if in_a_chat => Err(format!(
            "Recording a profile on a pool is the person's choice, which a chat doesn't make. {} \
             Or use Pool setup in the window.",
            outside_purlis()
        )),
        PoolCommand::RemoveProfile { .. } if in_a_chat => Err(format!(
            "Taking a profile off a pool deletes its sign-in there, which is the person's choice \
             and not a chat's. {} Or use Pool setup in the window.",
            outside_purlis()
        )),
        PoolCommand::LeftBehind { .. } if in_a_chat => Err(format!(
            "The runners left on another engine are read from this machine's pools, and removed \
             with its Docker, which a chat doesn't reach. {}",
            outside_purlis()
        )),
        PoolCommand::Add { .. } if in_a_chat => Err(format!(
            "Adding a pool uses this machine's Docker, which a chat doesn't reach. {} Or use Pool \
             setup in the window.",
            outside_purlis()
        )),
        PoolCommand::Add {
            name,
            image,
            native,
            cpus,
            memory_mib,
            processes,
            tmp_mib,
            suspend_after,
            frames,
            width,
            on,
            context,
            trust,
            identity,
            tls,
            builds_code,
        } => {
            if *native {
                return added_native(
                    &config()?,
                    &poolsetup::native::Native {
                        name: name.clone(),
                        on: on.clone().unwrap_or_default(),
                        identity: identity.clone(),
                        trust: trust.clone(),
                    },
                );
            }
            let tls = tls_files(&tls.tls_ca, &tls.tls_cert, &tls.tls_key, &tls.tls_key_in)?;
            let asked = Asked {
                name: name.clone(),
                image: image
                    .clone()
                    .ok_or("a pool on Docker needs --image, the runner image by its digest")?,
                cpus: cpus.clone(),
                memory_mib: *memory_mib,
                processes: *processes,
                tmp_mib: *tmp_mib,
                suspend_after: suspend_after.clone(),
                frames: *frames,
                width: *width,
                on: on.clone(),
                trust: trust.clone(),
                identity: identity.clone(),
                tls,
                docker_context: None,
                kind: if *builds_code {
                    purlis_core::runnerimage::Kind::DevLane
                } else {
                    purlis_core::runnerimage::Kind::Runner
                },
            };
            let asked = match context {
                None => asked,
                Some(name) => with_docker_context(asked, name)?,
            };
            added(&config()?, &asked)
        }
        PoolCommand::AddProfile { pool, profiles } => {
            let project = project_here();
            let config = config()?;
            poolsetup::signins::record(&config, project.as_deref(), pool, profiles)?;
            // Every profile it keeps now, a project's default added beside them included.
            let keeps = runners::profiles_of(&config, pool)
                .map_err(|why| why.to_string())?
                .unwrap_or_default();
            crate::voice::info(format!(
                "Pool {pool} keeps {} now. Its runner keeps them the next time their sign-ins are \
                 asked, and Pool setup's Sign-ins step picks this up.",
                keeps.join(", ")
            ));
            Ok(0)
        }
        PoolCommand::RemoveProfile { pool, profile } => {
            let config = config()?;
            poolsetup::signins::may_take_off(&config, pool, profile)?;
            let note = taken_off(&config, pool, profile)?;
            crate::voice::ok(format!(
                "Pool {pool} no longer keeps '{profile}', and Pool setup's Sign-ins step picks \
                 this up."
            ));
            if let Some(note) = note {
                crate::voice::info(note);
            }
            Ok(0)
        }
        PoolCommand::LeftBehind { remove } => {
            left_behind(&config()?, *remove)?;
            Ok(0)
        }
        PoolCommand::Setup {
            name,
            json,
            run_program,
            as_shown,
        } => {
            if let Some(program) = run_program {
                let code = as_shown.as_deref();
                crate::poolsetup::run_program(&config()?, name.as_deref(), program, code)?;
            }
            crate::poolsetup::answered(name.as_deref(), *json)?;
            Ok(0)
        }
        PoolCommand::Doctor { name } => crate::poolsetup::doctor(name),
        PoolCommand::Status { name, json } => {
            let standing = if in_a_chat {
                status_in_a_chat(name)?
            } else {
                status_from_the_window(name)?
            };
            if *json {
                println!(
                    "{}",
                    serde_json::to_string(&standing).map_err(|why| why.to_string())?
                );
            } else {
                for line in standing.lines() {
                    println!("{line}");
                }
            }
            Ok(0)
        }
        // Once a key is read clap hands `--help` on with the rest, so it is answered here.
        PoolCommand::Code { rest, .. } if asks_help(rest) => code_help(),
        // Refused before a word of it is read: a chat sets no code setting, and proposes none
        // (D3 of code to runners, #9343).
        PoolCommand::Code { reset, rest, .. } if in_a_chat && (*reset || !rest.is_empty()) => {
            Err(format!(
                "A pool's code settings are the person's to change, and a chat changes none, so \
                 nothing was changed or proposed. They are set in the Code group on the Pool page \
                 in the window. {}",
                outside_purlis()
            ))
        }
        // The file of code settings is denied to a chat, and so is the pool's file of limits.
        PoolCommand::Code { .. } if in_a_chat => {
            for line in code_lines(&poolcode::defaults()) {
                println!("{line}");
            }
            crate::voice::info(
                "In a chat these are purlis's defaults, not this pool's values: a chat cannot read \
                 them. The Pool page in the window shows them.",
            );
            Ok(0)
        }
        PoolCommand::Code { pool, reset, rest } => code(&config()?, pool, *reset, rest),
        // A chat can't read the pool's file, so it is told what can be asked for, and no value.
        PoolCommand::Limits { json, .. } if in_a_chat => {
            let held = runners::PoolLimitsHeld {
                chosen: poollimits::Chosen::default(),
                refused: Vec::new(),
                // Which kind the pool is isn't said to a chat, so every limit there is is listed.
                kind: poollimits::PoolKind::Cluster,
            };
            if *json {
                let mut said = limits_json(&held);
                said["defaultsOnly"] = true.into();
                if let Some(rows) = said["limits"].as_array_mut() {
                    for row in rows {
                        row["inForce"] = serde_json::Value::Null;
                    }
                }
                println!("{said}");
            } else {
                for line in limits_lines(&held) {
                    println!("{line}");
                }
                crate::voice::info(
                    "In a chat these are purlis's defaults, not this pool's values: only the \
                     person sees those, in the window.",
                );
            }
            Ok(0)
        }
        PoolCommand::Limits { pool, json } => {
            let held = runners::limits_held_of(&config()?, pool).map_err(|why| why.to_string())?;
            if *json {
                println!("{}", limits_json(&held));
            } else {
                for line in limits_lines(&held) {
                    println!("{line}");
                }
            }
            Ok(0)
        }
        PoolCommand::Limit {
            pool,
            key,
            value,
            reset: _,
        } => {
            // A limit that can't change says so, why, and what to do instead (#4281).
            if let Some(fixed) = poollimits::fixed().iter().find(|one| one.key == *key) {
                return Err(format!("{}: {}", fixed.plain, fixed.said()));
            }
            let limit = poollimits::of_key(key).ok_or_else(|| {
                format!(
                    "a pool has no limit named {}: `purlis pool limits <pool>` lists them",
                    purlis_core::shown::short(key)
                )
            })?;
            let value = value
                .as_deref()
                .map(|typed| limit.check_typed(typed, None))
                .transpose()?;
            if in_a_chat {
                return crate::brokered::propose_limit(pool, limit, value);
            }
            runners::set_pool_limit(&config()?, pool, limit.id, value)
                .map_err(|why| why.to_string())?;
            let chosen = runners::chosen_limits_of(&config()?, pool).unwrap_or_default();
            crate::voice::ok(saved_said(pool, limit, value, &chosen));
            Ok(0)
        }
    }
}

/// The project whose folder this runs in, if it runs in one.
pub(crate) fn project_here() -> Option<std::path::PathBuf> {
    std::env::current_dir()
        .ok()
        .and_then(|cwd| purlis_core::plane::find_root(&cwd).ok())
}

/// **Where a pool command refused in a chat is run instead, whole, to copy** (finding of
/// 2026-11-17): purlis's own shell tabs are chats too, so "your own terminal" sent the person to
/// one that refused again; and a plain terminal may have no `purlis` on its `PATH`, so the command
/// is this very binary, by its path, with the words it was given, each quoted for a shell.
fn outside_purlis() -> String {
    let binary = std::env::current_exe()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "purlis".to_owned());
    let terminals = if cfg!(target_os = "macos") {
        " (Terminal, iTerm)"
    } else {
        ""
    };
    let command = std::iter::once(binary)
        .chain(std::env::args().skip(1))
        .map(|word| purlis_core::shellseg::shell_quote(&word))
        .collect::<Vec<_>>()
        .join(" ");
    format!("Run it in a terminal outside purlis{terminals}: {command}")
}

/// Whether `command` writes this machine's pools.
fn writes_a_pool(command: &PoolCommand) -> bool {
    match command {
        PoolCommand::Add { .. }
        | PoolCommand::AddProfile { .. }
        | PoolCommand::RemoveProfile { .. }
        | PoolCommand::Limit { .. } => true,
        PoolCommand::LeftBehind { remove } => *remove,
        PoolCommand::Setup { run_program, .. } => run_program.is_some(),
        // Whatever follows the pool's name changes its code settings.
        PoolCommand::Code { reset, rest, .. } => !asks_help(rest) && (*reset || !rest.is_empty()),
        PoolCommand::Limits { .. } | PoolCommand::Doctor { .. } | PoolCommand::Status { .. } => {
            false
        }
    }
}

/// How long the app may take to say where a pool's link stands: it reads what it holds.
const A_STATUS_IS_SAID_WITHIN: std::time::Duration = std::time::Duration::from_secs(5);

/// **Where pool `name`'s link stands, as the app that started this chat says** (#7865): over the
/// chat's hook socket, which is all a chat reaches. What comes back is shown only checked.
fn status_in_a_chat(name: &str) -> Result<purlis_core::poolstatus::Standing, String> {
    use purlis_core::hookwire::{Answer, Ask, PoolStatusAsk};
    runners::usable_pool_name(name)?;
    let asked = crate::brokered::asked(
        |chat| {
            Ask::PoolStatus(PoolStatusAsk {
                chat,
                pool: name.to_owned(),
            })
        },
        A_STATUS_IS_SAID_WITHIN,
    );
    let no_answer = "the app that started this chat did not say where the pool stands, so \
                     nothing is shown. Settings › Pools in the window shows it.";
    match asked {
        Ok(Ok(Answer::PoolStatus(standing))) => (*standing).checked().ok_or_else(|| {
            "the app answered for no pool, so nothing is shown: update purlis.".to_owned()
        }),
        Ok(Ok(Answer::No { why })) if why != purlis_core::hookwire::NOTHING_ANSWERS => Err(
            // The app's own words: a terminal shows them on one line.
            purlis_core::shown::one_line(&why, 1000),
        ),
        Ok(Ok(_)) => Err(format!(
            "{no_answer} An app older than this command does not answer it: update purlis."
        )),
        Ok(Err(_)) | Err(_) => Err(no_answer.to_owned()),
    }
}

/// **Where pool `name`'s link stands, as the running window says** (#7865), over the window line
/// from the person's own terminal. With no window, no link is kept, and it says so.
#[cfg(unix)]
fn status_from_the_window(name: &str) -> Result<purlis_core::poolstatus::Standing, String> {
    use purlis_core::windowline::{self, Answered, Said};
    runners::usable_pool_name(name)?;
    let asked = windowline::Asked::PoolStatus {
        pool: name.to_owned(),
    };
    match windowline::ask(&asked, &mut |line| crate::voice::info(line.to_owned())) {
        Answered::Said(Said::PoolStatus(standing)) => (*standing)
            .checked()
            .ok_or_else(|| windowline::OTHER_ANSWER.to_owned()),
        Answered::Said(Said::Refused { why }) => Err(purlis_core::shown::one_line(&why, 1000)),
        Answered::Said(_) => Err(windowline::OTHER_ANSWER.to_owned()),
        Answered::NoWindow => {
            crate::voice::info(
                "No purlis window is running here, and only the window keeps a pool's link.",
            );
            purlis_core::poolstatus::Standing::of(name, None)
                .ok_or_else(|| purlis_core::poolstatus::NOT_A_POOL_NAME.to_owned())
        }
        Answered::NoAnswer => Err(
            "the purlis window did not say in time where the pool stands. Settings › Pools in \
             the window shows it."
                .to_owned(),
        ),
    }
}

/// No window line reaches the window on this system.
#[cfg(not(unix))]
fn status_from_the_window(name: &str) -> Result<purlis_core::poolstatus::Standing, String> {
    runners::usable_pool_name(name)?;
    Err(
        "only the purlis window keeps a pool's link, and this command cannot reach it on this \
         system. Settings › Pools in the window shows it."
            .to_owned(),
    )
}

/// **Where every one of this machine's pools stands** (#7865), for `purlis report diagnostics`:
/// from the app that started this chat in a chat, else from the running window, each checked.
/// With no window, each pool is not linked, by its name alone.
pub(crate) fn every_standing(
    in_a_chat: bool,
) -> Result<Vec<purlis_core::poolstatus::Standing>, String> {
    let every = if in_a_chat {
        every_standing_in_a_chat()?
    } else {
        every_standing_from_the_window()?
    };
    Ok(every
        .into_iter()
        .filter_map(purlis_core::poolstatus::Standing::checked)
        .collect())
}

fn every_standing_in_a_chat() -> Result<Vec<purlis_core::poolstatus::Standing>, String> {
    use purlis_core::hookwire::{Answer, Ask, PoolStandingsAsk};
    let asked = crate::brokered::asked(
        |chat| Ask::PoolStandings(PoolStandingsAsk { chat }),
        A_STATUS_IS_SAID_WITHIN,
    );
    let no_answer = "the app that started this chat did not say where its pools stand";
    match asked {
        Ok(Ok(Answer::PoolStandings(every))) => Ok(every),
        Ok(Ok(Answer::No { why })) if why != purlis_core::hookwire::NOTHING_ANSWERS => {
            Err(purlis_core::shown::one_line(&why, 1000))
        }
        Ok(Ok(_)) => Err(format!(
            "{no_answer}: an app older than this command does not answer it. Update purlis."
        )),
        Ok(Err(_)) | Err(_) => Err(no_answer.to_owned()),
    }
}

#[cfg(unix)]
fn every_standing_from_the_window() -> Result<Vec<purlis_core::poolstatus::Standing>, String> {
    use purlis_core::windowline::{self, Answered, Said};
    match windowline::ask(&windowline::Asked::PoolStandings, &mut |line| {
        crate::voice::info(line.to_owned());
    }) {
        Answered::Said(Said::PoolStandings(every)) => Ok(every),
        Answered::Said(Said::Refused { why }) => Err(purlis_core::shown::one_line(&why, 1000)),
        Answered::Said(_) => Err(windowline::OTHER_ANSWER.to_owned()),
        Answered::NoWindow => not_linked_by_name(),
        Answered::NoAnswer => {
            Err("the purlis window did not say in time where its pools stand".to_owned())
        }
    }
}

/// No window line reaches the window on this system: each pool is not linked, by its name.
#[cfg(not(unix))]
fn every_standing_from_the_window() -> Result<Vec<purlis_core::poolstatus::Standing>, String> {
    not_linked_by_name()
}

/// Each of this machine's pools, not linked: what is said with no window, which alone keeps a
/// pool's link.
fn not_linked_by_name() -> Result<Vec<purlis_core::poolstatus::Standing>, String> {
    let Some(config) = purlis_core::machine::config_root() else {
        return Ok(Vec::new());
    };
    let names = runners::pool_names(&config).map_err(|why| why.to_string())?;
    Ok(names
        .iter()
        .filter_map(|name| purlis_core::poolstatus::Standing::of(name, None))
        .collect())
}

/// **Says each runner left on another engine** (#2587), and with `remove`, removes each one
/// whose engine this machine's Docker answers as now.
fn left_behind(config: &std::path::Path, remove: bool) -> Result<(), String> {
    use runners::left;
    if !remove {
        let kept = left::read(config).map_err(|why| why.to_string())?;
        if kept.is_empty() {
            crate::voice::info("No runner is left on another Docker engine.");
            return Ok(());
        }
        for one in &kept {
            crate::voice::info(format!(
                "Runner {} of pool {} is on Docker engine {}: {}. Its home volume {} holds the \
                 conversations of the chats that ran on it.",
                one.name(),
                one.pool,
                one.engine,
                one.how(),
                one.volume()
            ));
        }
        // What --remove and the volume's rm delete (#8473): a conversation can be wanted back.
        crate::voice::info(
            "Run purlis pool left-behind --remove once Docker answers as that engine again, or \
             run those commands where it does. --remove, or removing a home volume, deletes those \
             conversations: keep the volume while you want any of them.",
        );
        return Ok(());
    }
    let docker = purlis_core::poolsetup::docker_here()
        .ok_or_else(|| "Docker isn't on this machine, so nothing was removed.".to_owned())?;
    let outcomes = left::remove(config, &docker).map_err(|why| why.to_string())?;
    if outcomes.is_empty() {
        crate::voice::info("No runner is left on another Docker engine.");
    }
    let mut all = true;
    for (one, done) in outcomes {
        match done {
            Ok(()) => crate::voice::ok(format!(
                "Runner {} of pool {} is removed from Docker engine {}.",
                one.name(),
                one.pool,
                one.engine
            )),
            Err(why) => {
                all = false;
                crate::voice::err(why);
            }
        }
    }
    if all {
        Ok(())
    } else {
        Err("Some runners are still left on another engine; purlis keeps them.".to_owned())
    }
}

/// Whether this runs in a chat, by the same check as secret setup. Where that can't tell, nothing
/// is written.
fn below_a_chat() -> Result<bool, String> {
    use purlis_core::secrets::{Ctx, Env, setup};
    let root = project_here()
        .or_else(|| std::env::current_dir().ok())
        .ok_or_else(|| "this command's folder could not be read, so nothing changed.".to_owned())?;
    match setup::in_a_chat(&Ctx::new(&root, Env::from_process())) {
        setup::Where::Outside => Ok(false),
        setup::Where::Inside => Ok(true),
        setup::Where::Unsure(why) => Err(format!(
            "purlis could not tell whether this runs in a chat, so nothing changed: {}. Use Pool \
             setup in the window.",
            // Whole: it ends with what clears the doubt.
            purlis_core::shown::one_line(&why, 1000)
        )),
    }
}

/// **Has the running window take `name` off pool `pool`**, on the person's yes there, which alone
/// can reach its runner.
#[cfg(unix)]
fn taken_off(config: &std::path::Path, pool: &str, name: &str) -> Result<Option<String>, String> {
    use purlis_core::windowline;
    let code = windowline::a_new_code();
    let project = project_here();
    windowline::taken_off(config, project.as_deref(), pool, name, &code, |asked| {
        crate::voice::info(format!(
            "Confirm taking '{name}' off pool {pool} in the purlis window, if it shows the code \
             {code}…"
        ));
        windowline::ask(asked, &mut |line| crate::voice::info(line.to_owned()))
    })
}

/// A runner is never Windows, and no window line reaches one from there.
#[cfg(not(unix))]
fn taken_off(_config: &std::path::Path, pool: &str, name: &str) -> Result<Option<String>, String> {
    Err(format!(
        "taking '{name}' off pool {pool} is confirmed in the purlis window, which this command \
         cannot reach on this system, so nothing changed. Use Pool setup in the window."
    ))
}

/// **Adds the pool `asked` asks for**, as Pool setup's button does.
/// **`asked`, on the machine your Docker context `name` names** (#6268): read once, as this
/// machine's `docker` lists and describes it.
fn with_docker_context(asked: Asked, name: &str) -> Result<Asked, String> {
    let docker = poolsetup::docker_here()
        .ok_or_else(|| "purlis found no docker on this machine.".to_owned())?;
    let contexts = purlis_core::dockercontext::contexts_here(docker.program());
    let Some(context) = contexts.iter().find(|one| one.name == name) else {
        return Err(format!(
            "Your Docker has no context named {}. docker context ls lists the ones it has.",
            purlis_core::shown::short(name)
        ));
    };
    asked
        .reading_docker_context(context)
        .map_err(|why| why.to_string())
}

/// **Adds the native SSH host `asked` names** (#10266), as Pool setup's button does.
fn added_native(config: &std::path::Path, asked: &poolsetup::native::Native) -> Result<u8, String> {
    let keyring = purlis_core::linkkey::this_builds_keyring(config);
    let desktop = purlis_core::linkkey::desktop(config, &*keyring)?.pinned();
    poolsetup::native::create(
        config,
        asked,
        &desktop,
        poolsetup::native::this_versions_asset(),
    )
    .map_err(|why| why.to_string())?;
    crate::voice::ok(format!(
        "Pool {} is added: purlis is installed on that machine, and chats run there.",
        asked.name
    ));
    let kept = purlis_core::runners::host_runner_for(config, asked.name.trim())
        .map_err(|why| why.to_string())?;
    if let Some(off) = kept.and_then(|(_, kept)| kept.rules_off()) {
        println!("{off}");
    }
    Ok(0)
}

fn added(config: &std::path::Path, asked: &Asked) -> Result<u8, String> {
    let docker = poolsetup::docker_here()
        .ok_or_else(|| "purlis found no docker on this machine.".to_owned())?;
    // A pool on another machine needs only Docker's command here: its engine is there.
    if asked.on.is_none() {
        docker.answers().map_err(|why| why.0)?;
    }
    let keyring = purlis_core::linkkey::this_builds_keyring(config);
    let desktop = purlis_core::linkkey::desktop(config, &*keyring)?.pinned();
    match poolsetup::asked::create(config, &docker, asked, &desktop)
        .map_err(|why| why.to_string())?
    {
        Created::Added => {
            crate::voice::ok(format!(
                "Pool {} is added, and its runner is made.",
                asked.name
            ));
            Ok(0)
        }
        Created::Breaks(problems) => Err(format!(
            "This image can't be a runner, and nothing was made:\n{}",
            problems.join("\n")
        )),
    }
}

/// What a save says.
fn saved_said(
    pool: &str,
    limit: &Limit,
    value: Option<u64>,
    chosen: &poollimits::Chosen,
) -> String {
    let now = value.map_or_else(
        || {
            format!(
                "back to the default, {}",
                limit.unit.said(chosen.default_of(limit.id))
            )
        },
        |value| limit.unit.said(value),
    );
    format!(
        "Pool {pool}: {} is {now}. {}",
        limit.plain,
        limit.takes_effect.said()
    )
}

/// Whether `rest`, what follows a pool's name, asks for `purlis pool code`'s help.
fn asks_help(rest: &[String]) -> bool {
    rest.iter().any(|word| word == "--help" || word == "-h")
}

/// **`purlis pool code`'s help**, as clap says it for `purlis pool code --help`.
fn code_help() -> Result<u8, String> {
    use clap::CommandFactory;
    if let Err(help) =
        crate::Cli::command().try_get_matches_from(["purlis", "pool", "code", "--help"])
    {
        help.print().map_err(|why| why.to_string())?;
    }
    Ok(0)
}

/// **`purlis pool code <pool>`, `<pool> <key> <value>`, `<pool> <key> --reset` and `<pool>
/// --reset`**, outside a chat (#9343, #9346).
fn code(config: &std::path::Path, pool: &str, reset: bool, rest: &[String]) -> Result<u8, String> {
    // Once a key is read, clap hands everything after it on as it is, `--reset` included.
    let reset = reset || rest.iter().any(|word| word == "--reset");
    let rest: Vec<String> = rest
        .iter()
        .filter(|word| *word != "--reset")
        .cloned()
        .collect();
    match (&rest[..], reset) {
        ([], true) => return code_reset(config, pool),
        ([], false) => {}
        ([key], true) => return code_key_reset(config, pool, key),
        ([key, value], false) => return code_set(config, pool, key, value),
        ([key], false) => {
            return Err(format!(
                "`purlis pool code {pool} {key}` needs a value to set it to, or `--reset` to \
                 return it to its default."
            ));
        }
        ([key, _], true) => {
            return Err(format!(
                "`--reset` returns {key} to its default and takes no value: `purlis pool code \
                 {pool} {key} --reset`."
            ));
        }
        _ => {
            return Err(format!(
                "`purlis pool code` takes a pool's name, then a code setting and its value, not \
                 {}. Its code settings are: {}.",
                purlis_core::shown::short(&rest.join(" ")),
                code_keys()
            ));
        }
    }
    let view = poolcode::view(config, pool)?;
    for line in code_lines(&view) {
        println!("{line}");
    }
    match &view.file {
        poolcode::File::Unreadable(why) => crate::voice::info(format!(
            "purlis could not read {}: {why}, so every pool's code settings are on their safe \
             values. `purlis pool code {pool} --reset` writes it anew, every pool on its defaults, \
             as Reset on the Pool page does.",
            purlis_core::machine::dir(config)
                .join(poolcode::FILE)
                .display()
        )),
        poolcode::File::Newer { version } => crate::voice::info(format!(
            "A newer purlis wrote this machine's code settings (version {version}), so this one \
             reads those it knows and leaves the rest as they are. It never resets them: update \
             purlis to use them all."
        )),
        poolcode::File::Absent | poolcode::File::Read => {}
    }
    Ok(0)
}

/// `purlis pool code <pool> --reset`: the file written anew where it cannot be read, else pool
/// `pool`'s code settings returned to their defaults. A newer purlis's file is never reset.
fn code_reset(config: &std::path::Path, pool: &str) -> Result<u8, String> {
    // The pool is named as `purlis pool code <pool>` names it, so a typo resets nothing.
    poolcode::view(config, pool)?;
    match poolcode::reset_pool(config, pool)? {
        poolcode::Reset::Fresh => crate::voice::ok(
            "This machine's code settings could not be read, and are written anew: every pool is \
             on its defaults.",
        ),
        poolcode::Reset::Readable => {
            crate::voice::ok(format!(
                "Pool {pool}'s code settings are on their defaults."
            ));
        }
    }
    Ok(0)
}

/// The code settings' keys, as `purlis pool code <pool> <key> <value>` takes them.
fn code_keys() -> String {
    poolcode::KEYS
        .iter()
        .map(|key| key.name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Refused for a code limit: `purlis pool limit` sets those.
fn not_a_limit(pool: &str, key: &str) -> Result<(), String> {
    match poollimits::of_key(key) {
        Some(limit) => Err(format!(
            "{} is a limit, not a code setting: `purlis pool limit {pool} {key} <value>` sets it.",
            limit.plain
        )),
        None => Ok(()),
    }
}

/// `purlis pool code <pool> <key> <value>` (#9346): the person's own write.
fn code_set(config: &std::path::Path, pool: &str, key: &str, value: &str) -> Result<u8, String> {
    not_a_limit(pool, key)?;
    poolcode::set(config, pool, key, value)?;
    code_said_now(config, pool, key, "is");
    Ok(0)
}

/// `purlis pool code <pool> <key> --reset` (#9346): that key alone back on its default.
fn code_key_reset(config: &std::path::Path, pool: &str, key: &str) -> Result<u8, String> {
    not_a_limit(pool, key)?;
    poolcode::reset_key(config, pool, key)?;
    code_said_now(config, pool, key, "is on its default,");
    Ok(0)
}

/// Says what pool `pool`'s code setting `key` is now, as read back.
fn code_said_now(config: &std::path::Path, pool: &str, key: &str, is: &str) {
    let now = poolcode::read(config).in_force(pool, key);
    let plain = poolcode::KEYS
        .iter()
        .find(|known| known.name == key)
        .map_or(key, |known| known.plain);
    if let Some(now) = now {
        crate::voice::ok(format!(
            "Pool {pool}: {plain} {is} {}. It applies from the next code send.",
            poolcode::said(&now.value)
        ));
    }
}

/// The lines of `purlis pool code`: key, value in force, where it comes from, name, and for a
/// limit the command that sets it.
fn code_lines(view: &poolcode::InForceView) -> Vec<String> {
    view.values
        .iter()
        .map(|shown| {
            let set_with = if shown.limit {
                "set with `purlis pool limit`"
            } else {
                "set with `purlis pool code`"
            };
            format!(
                "{}\t{}\t{}\t{}\t{set_with}",
                shown.key, shown.value, shown.from, shown.plain
            )
        })
        .collect()
}

/// The limits this kind of pool has, under `held`.
fn listed(held: &runners::PoolLimitsHeld) -> impl Iterator<Item = &'static Limit> + use<> {
    use poollimits::PoolKind;
    let kind = held.kind;
    let refused: Vec<_> = held.refused.iter().map(|one| one.limit).collect();
    let has = move |limit: &Limit| match kind {
        PoolKind::Docker | PoolKind::Host => limit.is_on(kind),
        // Its team's shape of the runner is listed too, on purlis's defaults.
        PoolKind::Cluster => true,
    };
    // A value a pool should never have held is still listed, so it can be reset.
    poollimits::all()
        .iter()
        .filter(move |limit| has(limit) || refused.contains(&limit.id))
}

fn limits_lines(held: &runners::PoolLimitsHeld) -> Vec<String> {
    let mut lines = Vec::new();
    for limit in listed(held) {
        let value = held.chosen.in_force(limit.id);
        let whose = if held.chosen.get(limit.id).is_some() {
            "yours"
        } else {
            "default"
        };
        let refused = held
            .refused
            .iter()
            .find(|one| one.limit == limit.id)
            .map(poollimits::RefusedValue::said)
            .or_else(|| held.chosen.over_highest_said(limit.id))
            .unwrap_or_default();
        lines.push(format!(
            "{}\t{}\t{whose}\t{}\t{refused}",
            limit.key,
            limit.unit.said(value),
            limit.plain
        ));
    }
    lines
}

fn limits_json(held: &runners::PoolLimitsHeld) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = listed(held)
        .map(|limit| {
            serde_json::json!({
                "key": limit.key,
                "plain": limit.plain,
                "unit": limit.unit.word(),
                "default": held.chosen.default_of(limit.id),
                "defaultByTeam": held.chosen.default_by_team(limit.id),
                "highest": held.chosen.highest(limit.id),
                "set": held.chosen.get(limit.id),
                "inForce": held.chosen.in_force(limit.id),
                "applies": limit.takes_effect.said(),
                "refused": held.refused.iter().find(|one| one.limit == limit.id)
                    .map(purlis_core::poollimits::RefusedValue::said)
                    .or_else(|| held.chosen.over_highest_said(limit.id)),
            })
        })
        .collect();
    serde_json::json!({ "limits": rows })
}

/// **`purlis pool add`'s flags for a machine reached over Docker's TLS API** (#6267).
#[derive(Debug, clap::Args)]
pub struct TlsArgs {
    /// Over TLS: the CA Docker's certificates there are signed with.
    #[arg(long, value_name = "FILE", requires = "on")]
    tls_ca: Option<std::path::PathBuf>,
    /// Over TLS: your client certificate.
    #[arg(long, value_name = "FILE", requires = "tls_ca")]
    tls_cert: Option<std::path::PathBuf>,
    /// Over TLS: your client certificate's key, where it is.
    #[arg(
        long,
        value_name = "FILE",
        requires = "tls_cert",
        conflicts_with = "tls_key_in"
    )]
    tls_key: Option<std::path::PathBuf>,
    /// Over TLS: your client certificate's key, kept in a vault entry of this project's
    /// (VAULT/KEY). It is written to disk only for each run of docker, and removed after.
    #[arg(long, value_name = "VAULT/KEY", requires = "tls_cert")]
    tls_key_in: Option<String>,
}

/// **The TLS files `purlis pool add` was given** (#6267), each made absolute against the folder it
/// runs in; a key in a vault is this project's (`VAULT/KEY`). `None` where none was given; refused
/// where some but not all were.
fn tls_files(
    ca: &Option<std::path::PathBuf>,
    cert: &Option<std::path::PathBuf>,
    key: &Option<std::path::PathBuf>,
    key_in: &Option<String>,
) -> Result<Option<purlis_core::tlsroute::Files>, String> {
    if ca.is_none() && cert.is_none() && key.is_none() && key_in.is_none() {
        return Ok(None);
    }
    let here =
        std::env::current_dir().map_err(|why| format!("this folder can't be read: {why}"))?;
    let absolute = |path: &std::path::Path| here.join(path);
    let (Some(ca), Some(cert)) = (ca, cert) else {
        return Err(purlis_core::tlsroute::NO_VERIFY.to_owned());
    };
    let key = match (key, key_in) {
        (Some(key), None) => purlis_core::tlsroute::KeyFrom::File(absolute(key)),
        (None, Some(key_in)) => {
            let (vault, key) = key_in.split_once('/').ok_or_else(|| {
                format!("--tls-key-in is VAULT/KEY, as in docker-box/TLS_KEY, not {key_in}")
            })?;
            let plane = project_here().ok_or_else(|| {
                "run this in the project whose vault holds the key, or name the key's file with \
                 --tls-key"
                    .to_owned()
            })?;
            purlis_core::tlsroute::KeyFrom::Vault {
                plane,
                vault: vault.to_owned(),
                key: key.to_owned(),
            }
        }
        _ => {
            return Err(
                "name your client certificate's key with --tls-key FILE or --tls-key-in VAULT/KEY"
                    .to_owned(),
            );
        }
    };
    purlis_core::tlsroute::Files::new(absolute(ca), absolute(cert), key).map(Some)
}
