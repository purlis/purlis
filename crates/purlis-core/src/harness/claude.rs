// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's adapter (ADR 0073, FD-13): the bundled plugin, loaded for one chat alone, with
//! the session's own `--settings`.

use super::adapter::{
    HarnessAdapter, RuleFile, Sandbox, SkillStart, SkillToStart, input_text, slash_with_words,
};
use super::{Harness, Kit, StateHooks, words};
use crate::sandbox::Form;

pub mod ownwork;
pub mod project;

/// The opening of the notification Claude Code writes when a background task ends.
pub(crate) const TASK_NOTIFICATION: &str = "<task-notification>";

/// **Whether `prompt`, the whole of it, is Claude Code's notifications of background tasks'
/// ends and nothing else**: a prompt nobody typed (ADR 0139's note of 2026-12-29).
///
/// **In doubt the words are the person's**: anything before, between or after the blocks, or a
/// block that does not close, says no. So it is asked of a prompt before it is cut.
///
/// **For what is shown alone** (ADR 0076).
pub fn is_only_task_notifications(prompt: &str) -> bool {
    let mut rest = prompt.trim();
    let mut any = false;
    while let Some(opened) = rest.strip_prefix(TASK_NOTIFICATION) {
        let Some((within, after)) = opened.split_once("</task-notification>") else {
            return false;
        };
        if !within.trim_start().starts_with("<task-id>") || within.contains(TASK_NOTIFICATION) {
            return false;
        }
        (rest, any) = (after.trim_start(), true);
    }
    any && rest.is_empty()
}

/// Claude Code's adapter.
pub struct ClaudeCode;

/// The one Claude Code adapter.
pub static ADAPTER: ClaudeCode = ClaudeCode;

impl HarnessAdapter for ClaudeCode {
    fn harness(&self) -> Harness {
        Harness::ClaudeCode
    }

    /// **The bundled plugin, loaded for this session alone** (`crate::plugin` has the
    /// measurements). Its `hooks.json` holds every hook that reports, and names the binary by
    /// `$PURLIS_HOOK_BINARY`, so that is handed over in the environment; the guards ride on
    /// `--settings` ([`guards`], #7067). Without the plugin there is nothing to arm: a chat reads
    /// `unknown`, rather than being half-armed from a second place.
    ///
    /// Its skills take [`crate::skills::Route::Plugin`]: the built-in skills of its set
    /// ([`crate::skills::for_chat`]) are the plugin's own `skills/`, which `--plugin-dir`
    /// already loads; the plane's are a second `--plugin-dir`, the folder of links the host laid
    /// out for them ([`crate::skills::linked`]), where the set holds any.
    ///
    /// `--settings` MERGES with the settings already in force rather than replacing them
    /// (measured on claude 2.1.276), and a key it names wins over the project's (measured on
    /// 2.1.280). It carries the plugin pins, the project's plugin choice, the status line where
    /// charter may fill it, Smart close's allow and the allows for charter's five read-only
    /// tools, and the sandbox where the plane turned it on.
    ///
    /// **A sandboxed chat loads its project's own Claude Code settings only where they hold
    /// nothing but what [`project::KEPT`] names** (ADR 0067 as amended 2026-10-15). Otherwise it
    /// is started on the person's settings and purlis's alone (`--setting-sources user`), and
    /// the project's deny and ask rules ride on `--settings` instead ([`project`]).
    fn arm_under(
        &self,
        kit: Kit<'_>,
        cwd: Option<&std::path::Path>,
        plugins: &crate::harness_plugin::Chosen,
        sandbox: Sandbox<'_>,
    ) -> StateHooks {
        let Some(plugin) = kit.plugin else {
            return StateHooks::None;
        };
        let skills = crate::skills::for_chat(kit, Harness::ClaudeCode);
        let budget = crate::skills::budget_at(kit.skills, Harness::ClaudeCode);
        debug_assert!(
            skills
                .built_in_dir()
                .is_none_or(|dir| dir == plugin.join(crate::skills::DIR_IN_BUNDLE)),
            "a Claude Code chat's built-in skills are its plugin's own: {:?}",
            skills.built_in_dir()
        );
        // Claude Code carries its sandbox in the same `--settings`, as compiled for the folder
        // the chat runs in (its manifests, #1336). A form of another kind is not one, and the
        // chat is armed with nothing rather than started without it.
        let form = sandbox.applied().map(|applied| applied.form_in(cwd));
        // A chat on a repo that claims the forge lock (#7205), before `sandbox` names its form.
        let forge_locked = sandbox
            .applied()
            .is_some_and(crate::sandbox::Applied::forge_locked);
        let wrapped;
        let sandbox = match &form {
            None => None,
            Some(crate::sandbox::Form::ClaudeCode(settings)) => Some(settings),
            // Wrapped whole on a runner (#4083): its own sandbox off, its tools' rules as compiled.
            Some(crate::sandbox::Form::ClaudeWrapped(wrap)) => {
                wrapped = wrap.settings();
                Some(&wrapped)
            }
            Some(_) => return StateHooks::None,
        };
        // Read for a sandboxed chat alone: one that is not keeps loading what it always did.
        let screened = sandbox.map(|_| project::screen(cwd));
        // The skills it can be handed as turned off: never a built-in skill's, nor a plugin's
        // ([`crate::skills::skills_off_for`]).
        let handed = crate::harness_plugin::Chosen {
            plugins: plugins.plugins.clone(),
            skills_off: crate::skills::skills_off_for(kit, Harness::ClaudeCode, plugins)
                .into_iter()
                .collect(),
        };
        let mut args = words(["--plugin-dir", &plugin.display().to_string()]);
        // The plane's skills, as a plugin of their own (ADR 0063 as amended 2026-10-20).
        let linked = crate::skills::linked(&skills, kit);
        if let Some(linked) = linked {
            args.extend(words(["--plugin-dir", &linked.display().to_string()]));
        }
        // An outcome eval's chat loads no settings file at all: what it may do is its `--settings`.
        if kit.writes_its_piece || kit.judging {
            args.extend(words(["--setting-sources", ""]));
        } else {
            args.extend(
                screened
                    .as_ref()
                    .map(project::Screened::setting_sources)
                    .unwrap_or_default(),
            );
        }
        StateHooks::ThisSessionOnly {
            args: [
                args,
                // A grade's chat loads no MCP server but purlis's (SK-16): none of the person's
                // own, nor a project's, nor a connector. (A chat on a repo that claims the forge
                // lock keeps them all but a forge's, which [`denied_tools`] denies, #7205.)
                if kit.graded {
                    words(["--strict-mcp-config"])
                } else {
                    Vec::new()
                },
                // A judge's chat has these tools and no other, whatever a release adds (SK-55).
                if kit.judging {
                    words(["--tools", JUDGE_TOOLS])
                } else if kit.writes_its_piece {
                    words(["--tools", OUTCOME_TOOLS])
                } else {
                    Vec::new()
                },
                words([
                    // charter's MCP server (HP-7), before `--settings`: `--mcp-config` takes every
                    // word up to the next flag, and the chat's own words end the line.
                    "--mcp-config",
                    &mcp_config(kit),
                    "--settings",
                    &settings(
                        kit.binary,
                        cwd,
                        crate::footerclaim::status_line(cwd).free(),
                        &handed,
                        listing_limit(
                            budget.chars.max(skills.spends(budget)),
                            own_listing(kit.own),
                        ),
                        sandbox,
                        &denied_tools(kit, forge_locked),
                        screened.as_ref(),
                        kit.graded,
                        // An outcome eval's chat has no shell unless its skill asked for one (#4476).
                        kit.writes_its_piece && !kit.runs_a_shell,
                        &own_of(kit, cwd),
                    ),
                ]),
            ]
            .concat(),
            env: std::iter::once((
                crate::plugin::BINARY_ENV.to_owned(),
                kit.binary.display().to_string(),
            ))
            // A judge's reads are held to its folder by the read guard (SK-55).
            .chain(cwd.filter(|_| kit.judging).map(|cwd| {
                (
                    crate::toolhooks::JUDGE_FOLDER_ENV.to_owned(),
                    cwd.display().to_string(),
                )
            }))
            .chain(cwd.filter(|_| kit.writes_its_piece).map(|cwd| {
                (
                    crate::toolhooks::OUTCOME_FOLDER_ENV.to_owned(),
                    cwd.display().to_string(),
                )
            }))
            // What `skill_load` may send it to `skills:<name>` for (#4510): that folder alone.
            .chain(linked.map(|linked| {
                (
                    crate::skills::HANDED_ENV.to_owned(),
                    linked.display().to_string(),
                )
            }))
            .collect(),
            cannot_report: Vec::new(),
        }
    }

    // `disarmed_by`: none. Claude Code loads `--plugin-dir` whatever else it is told.

    /// **Measured on Claude Code 2.1.288**, by reading the parser in its own bundle (FM-9): a
    /// mention is `@` at the start of the input or after white space, then either `"…"` or a run
    /// of non-space characters that ends on a word character; `#L<first>` or `#L<first>-<last>`
    /// after the name names lines; a folder's mention hands the model its listing. So a name with
    /// white space, or one ending on another character, is quoted, and a folder ends in `/` as
    /// its own completion writes it. A `#` in the path would be read as the start of a line
    /// range, and a `"` cannot be quoted, so such a path is handed over in plain words, which the
    /// agent reads with its own tools.
    fn reference(&self, reference: &crate::reference::Reference) -> String {
        if reference.path().contains('#') {
            return reference.plain();
        }
        let body = format!(
            "{}{}",
            reference.path_with_slash(),
            reference.lines_after("#L", "")
        );
        let ends_on_a_word = body
            .trim_end_matches('/')
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        if ends_on_a_word && !body.chars().any(char::is_whitespace) {
            format!("@{body}")
        } else if !body.contains('"') {
            format!("@\"{body}\"")
        } else {
            reference.plain()
        }
    }

    fn armed_with(&self) -> String {
        format!(
            "the app arms each chat with its own plugin, {}",
            crate::plugin::LOADED_AS
        )
    }

    fn plugins(&self) -> &'static dyn crate::harness_plugin::Adapter {
        &crate::harness_plugin::CLAUDE_CODE
    }

    fn guard_label(&self) -> &'static str {
        "claude-code"
    }

    /// Claude Code's `Skill` tool, which names the skill in `skill` (a plugin's own as
    /// `plugin:name`).
    fn skill_start(&self, tool: &str, input: &serde_json::Value) -> Option<SkillStart> {
        (tool == "Skill")
            .then(|| input_text(input, "skill"))
            .flatten()
            .map(|skill| SkillStart::Named(skill.to_owned()))
    }

    /// Every skill of a chat's set reaches Claude Code as a plugin's (ADR 0063 as amended
    /// 2026-10-20): a built-in one as purlis's plugin's, `purlis:<name>`, and one of the plane's
    /// as the folder of links' plugin's, `skills:<name>` ([`crate::skills::LINKED_PLUGIN`]). The
    /// namespaced name is the one that cannot be taken by a person's own skill of that name.
    /// A harness or repo skill is loaded by Claude Code itself, by its own name.
    fn skill_name(&self, name: &str, origin: crate::skills::Origin) -> String {
        use crate::skills::Origin;
        match origin {
            Origin::BuiltIn => format!("{}{name}", crate::names::SKILL_NAMESPACE.write),
            Origin::Project | Origin::Workspace | Origin::Persona => {
                format!("{}:{name}", crate::skills::LINKED_PLUGIN)
            }
            Origin::Harness | Origin::Repo => name.to_owned(),
        }
    }

    /// **Claude Code 2.1.304** (research of 2026-10-20, `skills.md` "Invoke a skill" and a
    /// measured `-p` run): `/<plugin>:<name>` at the start of the message runs the skill, and
    /// what follows is its arguments, `$ARGUMENTS` raw and `$N` (and each `arguments:` name) split
    /// as shell words, quotes kept. So each value is one shell word, in the declared order.
    fn skill_start_text(&self, skill: &SkillToStart<'_>) -> String {
        let head = format!("/{}", self.skill_name(skill.name, skill.origin));
        slash_with_words(&head, skill.given)
    }

    /// Every skill of a chat's set is handed to it as a plugin's, or is one it found itself.
    fn own_start_reaches(&self, _origin: crate::skills::Origin) -> bool {
        true
    }

    /// **60 skills and 15,000 characters of whole lines** (ADR 0102 as amended 2026-11-02).
    /// Claude Code's own limit is 1% of the window, which purlis does not know at a chat's start,
    /// so it hands one instead ([`listing_limit`]). Past a limit Claude Code keeps
    /// every name and drops descriptions. Each description, with its `when_to_use`, is cut at
    /// 1,536 characters. It leaves a manual-only skill out itself
    /// ([`Self::skill_frontmatter`]).
    fn skill_budget(&self) -> crate::skills::Budget {
        crate::skills::Budget {
            skills: 60,
            chars: 15_000,
            per_description: Some(1_536),
            lists_paths: false,
            per_line: Some(LISTING_LINE),
        }
    }

    /// **Past [`LISTING_CEILING`], Claude Code drops descriptions** (#5736): its listing then
    /// needs more than the limit purlis hands ([`listing_limit`]), which the person's own
    /// skills never lift past it. Measured as a chat's start measures it.
    fn listing_drops(
        &self,
        room: usize,
        listed: usize,
        own: &[crate::skills::Share],
    ) -> Option<crate::skills::Drops> {
        let mine: usize = own.iter().map(|share| share.chars).sum();
        let holds = listing_limit(room.max(listed), mine);
        let needs = listed.saturating_add(mine).saturating_add(OWN_LISTING);
        (needs > holds).then(|| {
            crate::skills::Drops::of(
                "Claude Code",
                needs,
                holds,
                std::iter::once(crate::skills::Share {
                    who: crate::skills::Brings::Purlis,
                    chars: listed,
                })
                .chain(own.iter().cloned())
                .collect(),
            )
        })
    }

    /// **Claude Code 2.1.304** (`skills.md` "Frontmatter reference", research of 2026-10-20):
    /// every key a skill may set, a plugin's skills included, and `disable-model-invocation`
    /// keeps the skill out of the model's choice and its description out of the listing.
    /// `allowed-tools` and `hooks` are among them, which is why purlis never hands either over
    /// ([`crate::skills::handed_text`]); `license`, `compatibility` and `metadata` are accepted and
    /// ignored.
    fn skill_frontmatter(&self) -> crate::skills::Honours {
        use crate::skills::Field;
        crate::skills::Honours {
            reads: &[
                Field::WhenToUse,
                Field::ManualOnly,
                Field::UserInvocable,
                Field::AllowedTools,
                Field::DisallowedTools,
                Field::Model,
                Field::Effort,
                Field::Context,
                Field::Agent,
                Field::Hooks,
                Field::Paths,
                Field::Shell,
                Field::Background,
            ],
            manual: crate::skills::ManualOnly::Read,
            // Its own agents (`sub-agents.md`, 2.1.304), which carry no settings of a project's.
            agents: &["general-purpose", "Explore", "Plan"],
        }
    }

    /// Claude Code fires `UserPromptExpansion` as a `/<name>` the person sent expands into its
    /// skill, naming it ([`Self::prompt_started`]).
    fn typed_start_named(&self) -> bool {
        true
    }

    /// **Claude Code 2.1.304** (`hooks.md` "UserPromptExpansion", and a measured payload of
    /// 2026-10-20): `{"hook_event_name": "UserPromptExpansion", "expansion_type":
    /// "slash_command", "command_name": "<plugin>:<name>", ...}`. A skill's command is its name
    /// as [`Self::skill_name`] says it.
    fn prompt_started(&self, payload: &serde_json::Value) -> Option<String> {
        let said = |key: &str| payload.get(key).and_then(serde_json::Value::as_str);
        (said("hook_event_name") == Some("UserPromptExpansion")
            && said("expansion_type") == Some("slash_command"))
        .then(|| said("command_name"))
        .flatten()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
    }

    /// Claude Code's `Skill` tool, by the plugin the skill came in ([`Self::skill_name`]):
    /// `purlis:<name>` for a built-in skill, `skills:<name>` for the plane's. Claude Code applies
    /// a skill's `disallowed-tools` and its fork when it starts the skill itself.
    fn narrowed_start(&self, name: &str, origin: crate::skills::Origin) -> Option<String> {
        Some(self.skill_name(name, origin))
    }

    /// `permissions.<bucket>` of `.claude/settings.json`, or with `local` of
    /// `.claude/settings.local.json`, which git does not carry. Every rule
    /// [`crate::guardcmd::as_rule`] writes is one Claude Code reads.
    fn command_rule(
        &self,
        root: &std::path::Path,
        rule: &str,
        local: bool,
    ) -> Result<RuleFile, String> {
        use crate::scaffold::settings;
        let path = root.join(if local {
            ".claude/settings.local.json"
        } else {
            settings::SETTINGS
        });
        let at = path.clone();
        let rule = rule.to_owned();
        Ok(RuleFile::new(path, move |bucket, dry_run| {
            settings::ensure_rule(&at, bucket, &rule, dry_run)
        }))
    }

    /// A `sandbox` object and `permissions.deny` rules ([`crate::sandbox::claude`]).
    fn sandbox_compiler(&self) -> Option<crate::sandbox::Compiler> {
        Some(|compiled| crate::sandbox::claude::settings(compiled).map(Form::ClaudeCode))
    }

    /// No: Claude Code's sandbox confines the commands its Bash tool runs, and its hooks and
    /// MCP servers run in its own process's reach, outside it ([`crate::sandbox::claude`]).
    fn sandbox_holds_what_it_starts(&self) -> bool {
        false
    }

    /// Yes: its `PermissionDenied` hook reports each call its own check blocks (R-094, T1-08).
    fn reports_its_checks_blocks(&self) -> bool {
        true
    }

    /// Yes: its `Stop` hook says what the turn left running of its own (ADR 0068, amended
    /// 2026-11-08), read into [`crate::ownwork::Said`].
    fn reports_its_own_work(&self) -> bool {
        true
    }

    /// Yes: its mode is read from the hook purlis armed (R-095, T1-17).
    fn reports_a_mode_purlis_can_check(&self) -> bool {
        true
    }

    /// Yes (SK-16): a grade's chat is armed with purlis's MCP server alone and its read tools
    /// (`--strict-mcp-config`), is denied the tools that start a sub-agent, and says what it
    /// spent, so purlis holds it to the grade's limits. Its plugins are turned off for that chat
    /// alone in its `--settings` (`enabledPlugins`), purlis's own pinned on (#3468).
    fn can_grade(&self) -> Result<(), String> {
        Ok(())
    }

    /// Claude Code's own `permission_mode` ([`crate::dispatchmode::Reported::of_claude_code`]).
    ///
    /// **Believed from its armed hook alone** (#3822): Claude Code runs its hooks outside the
    /// sandbox it gives its tools ([`Self::sandbox_holds_what_it_starts`]), so its hook reads the
    /// chat's armed key from the spool a sandboxed chat's tools are denied, by its Bash sandbox
    /// (`denyRead`) and by a `Read(...)` deny rule for its Read tool alike
    /// ([`crate::sandbox::claude`]). In a chat with no sandbox the tools reach the key too.
    fn reported_mode(
        &self,
        permission_mode: Option<&str>,
    ) -> Option<crate::dispatchmode::Reported> {
        crate::dispatchmode::Reported::of_claude_code(permission_mode)
    }

    /// Claude Code's `cwd`, on every hook's payload: the folder its session works in now, which a
    /// `cd` in its Bash tool moves (#6367). Only a plain absolute folder
    /// ([`crate::panelinks::folder::reported`]).
    fn reported_folder(&self, cwd: Option<&str>) -> Option<std::path::PathBuf> {
        crate::panelinks::folder::reported(cwd)
    }

    /// Claude Code's own `permission_mode`, by the strings T1-16 measured
    /// ([`crate::attendance::ClaudeCodeMode::of`]): any other string is unknown. Believed from
    /// its armed hook alone, as [`Self::reported_mode`] is.
    fn attendance_mode(
        &self,
        permission_mode: Option<&str>,
    ) -> Option<crate::attendance::ClaudeCodeMode> {
        permission_mode.map(crate::attendance::ClaudeCodeMode::of)
    }

    /// `--permission-mode auto` at the classifier's level (#3787): one of 2.1.312's choices for
    /// the flag. A flag rather than the session's `defaultMode`, which Claude Code does not let
    /// every settings source grant as `auto`. Nothing where the profile's command names a
    /// mode of its own: that is the person's declaration, and it stands.
    fn task_mode_words(
        &self,
        level: crate::dispatchmode::Level,
        command: &[String],
    ) -> Vec<String> {
        use crate::sandbox::codex::{is_flag, split};
        let names_its_own = command
            .iter()
            .any(|word| is_flag(word) && split(word).0 == PERMISSION_MODE_FLAG);
        match level {
            crate::dispatchmode::Level::Classifier if !names_its_own => {
                words([PERMISSION_MODE_FLAG, crate::dispatchmode::CLAUDE_CODE_AUTO])
            }
            _ => Vec::new(),
        }
    }

    /// Auto mode deny rules in the person's Claude Code settings ([`settings_keep_auto_from_a_task`]),
    /// the machine's managed policy files among them, which an environment that does not look
    /// past the chat's own variables ([`crate::harness_plugin::Env::process`]) does not read.
    fn auto_kept_from_a_task(&self, env: &crate::harness_plugin::Env<'_>) -> Option<String> {
        let managed = if env.process {
            crate::footerclaim::managed()
        } else {
            Vec::new()
        };
        settings_keep_auto_from_a_task(env, &managed)
    }

    fn outcome_refused(&self, env: &crate::harness_plugin::Env<'_>) -> Option<String> {
        let dir = env.dir("CLAUDE_CONFIG_DIR", ".claude")?;
        let text = std::fs::read_to_string(dir.join("settings.json")).ok()?;
        settings_sign_in(&text).then(|| {
            "Outcome evals cannot run on this profile: it signs in through your Claude Code \
             settings, which their chats do not load. Untick them, or pick a profile that signs \
             in another way."
                .to_owned()
        })
    }

    /// The person's own settings that start every chat with its prompts off, or that purlis
    /// cannot read; a command that turns them off ([`crate::dispatchunattended::bypass_in`]);
    /// and a command that starts the chat in any mode but the two that ask (#3352), as the
    /// command's `--permission-mode` outranks the one a grade's session settings pin.
    fn grade_refused(
        &self,
        command: &[String],
        env: &crate::harness_plugin::Env<'_>,
    ) -> Option<String> {
        if let Some(why) = settings_keep_a_grade_from_running(env) {
            return Some(why);
        }
        if let Some(found) = crate::dispatchunattended::bypass_found(command) {
            return Some(prompts_off_by(&found));
        }
        if let Some(flag) = mode_that_does_not_ask(command) {
            return Some(prompts_off_by(&crate::dispatchunattended::Found {
                flag,
                what: crate::dispatchunattended::What::PromptsOff,
            }));
        }
        // A plugin the command loads itself is not in the install record, so a grade could not
        // turn it off for its chat (P8, #3468).
        plugin_dir_in(command).map(|flag| {
            format!(
                "This profile's command loads a plugin of its own ({}), which a grade cannot turn \
                 off for its chat, and a grade runs with only purlis's plugin on: pick another \
                 profile.",
                crate::shown::one_line(&flag, 60)
            )
        })
    }

    /// Claude Code's own order: the last `--model` in the command, then `ANTHROPIC_MODEL`; a
    /// family alias read through the variable that remaps it ([`remapped`]). `None` where
    /// neither says, and Claude Code picks: a `model` in its settings is not read, as the
    /// project's outranks the person's and both reach the chat, so the limit is priced at the
    /// dearest rather than at a model that may not run.
    fn grade_model(
        &self,
        command: &[String],
        env: &crate::harness_plugin::Env<'_>,
    ) -> Option<String> {
        let model = model_flag_in(command)
            .or_else(|| env.var(MODEL_VARIABLE))
            .filter(|model| !model.trim().is_empty())?;
        remapped(&model, env)
    }

    /// Claude Code's three family aliases, as `claude --help` names them for `--model` (2.1.x):
    /// each the family's newest model, so the list never goes stale with a release. A full
    /// model id stays the profile's to name in its command.
    fn grade_models(&self) -> &'static [&'static str] {
        &["opus", "sonnet", "haiku"]
    }

    /// `--model <model>`: Claude Code takes the last one its line names.
    fn model_words(&self, model: &str) -> Vec<String> {
        vec![MODEL_FLAG.to_owned(), model.to_owned()]
    }

    /// The line as it is: Claude Code's sandbox rides in the `--settings` charter hands it (in
    /// `armed`), beside the project settings its arming decided to load ([`project`], ADR 0067
    /// as amended 2026-10-15), and there it is allowed the chat's hook socket, which only the
    /// place the chat opens knows (`at`).
    /// Its own flags are not asked about yet. On a runner the whole line runs in purlis's wrap
    /// instead ([`wrapped_line`]).
    fn sandboxed_line(
        &self,
        form: &Form,
        words: crate::sandbox::Words,
        at: &crate::sandbox::At<'_>,
    ) -> Result<crate::sandbox::Line, String> {
        match form {
            Form::ClaudeWrapped(wrap) => wrapped_line(wrap, words, at),
            Form::ClaudeCode(compiled) => Ok(crate::sandbox::Line {
                program: words.program,
                args: [
                    words.command,
                    reporting_on(
                        words.armed,
                        compiled,
                        at.hook_socket,
                        at.confinement.map(crate::sandbox::Confinement::proxy_ports),
                        crate::sandbox::compile_cache_socket(form, at).as_deref(),
                        at.read_here,
                    )?,
                    words.charters,
                ]
                .concat(),
                // Its own temporary folder (#5675): Claude Code roots its temporary files
                // and its sandbox's `$TMPDIR` there, not in the `/tmp/claude-<uid>` every chat
                // on the machine would share.
                env: at
                    .confinement
                    .and_then(crate::sandbox::Confinement::tmp)
                    .map(|tmp| {
                        (
                            crate::sandbox::claude_wrap::TMP_ENV.to_owned(),
                            tmp.display().to_string(),
                        )
                    })
                    .into_iter()
                    .collect(),
            }),
            _ => Err(super::adapter::not_compiled_for(Harness::ClaudeCode)),
        }
    }
}

/// **A Claude Code chat's line inside purlis's wrap** (#4083): the wrap's program first, with the
/// profile written for where the chat opens, then the chat's whole line, its traffic pointed at
/// the chat's proxy, the only place the profile lets it connect, and its temp directory its own.
///
/// **Fail closed.** No directory, no proxy, no config folder, or a path a profile cannot state
/// refuses the chat.
fn wrapped_line(
    wrap: &crate::sandbox::claude_wrap::Wrap,
    words: crate::sandbox::Words,
    at: &crate::sandbox::At<'_>,
) -> Result<crate::sandbox::Line, String> {
    use crate::sandbox::claude_wrap;
    let lead = "this project runs every chat sandboxed, and";
    let Some(cwd) = at.cwd else {
        return Err(format!(
            "{lead} a Claude Code chat with no directory of its own has nowhere the sandbox lets \
             it write, so nothing was started."
        ));
    };
    let Some((confinement, tmp)) = at
        .confinement
        .and_then(|confinement| Some((confinement, confinement.tmp()?)))
    else {
        return Err(format!(
            "{lead} purlis's egress proxy was not started for this Claude Code chat, so nothing \
             was started."
        ));
    };
    if wrap.home.is_none() {
        return Err(format!(
            "{lead} this Claude Code chat's config folder is not one purlis can hold, so nothing \
             was started."
        ));
    }
    let profile = claude_wrap::profile(
        wrap,
        cwd,
        tmp,
        &confinement.proxy_ports(),
        at.hook_socket,
        at.read_here,
    )
    .map_err(|why| crate::sandbox::seatbelt::not_started(lead, why, !at.no_opt_out))?;
    let (program, args) = crate::sandbox::wrapper::line(
        wrap.os,
        at.purlis,
        profile,
        words.program,
        [words.command, words.armed, words.charters].concat(),
    )
    .map_err(|why| crate::sandbox::seatbelt::not_started(lead, why, !at.no_opt_out))?;
    // Its config folder is readied by the start, once nothing more can refuse it
    // ([`crate::sandbox::Applied::ready_to_start`]): a refused chat readies nothing.
    let mut env = crate::sandbox::seatbelt::env(&confinement.proxy_url(), tmp);
    env.extend([
        (claude_wrap::TMP_ENV.to_owned(), tmp.display().to_string()),
        (claude_wrap::QUIET_ENV.to_owned(), "1".to_owned()),
        (crate::hookwire::WRAPPED_ENV.to_owned(), "1".to_owned()),
    ]);
    Ok(crate::sandbox::Line { program, args, env })
}

/// `armed` with the sandbox and deny rules in its `--settings` allowed to reach `socket`
/// ([`crate::sandbox::claude::Settings::reporting_on`]), and its network sent through
/// purlis's proxy on `ports` where the chat has them (#1665,
/// [`crate::sandbox::claude::Settings::through`]); or as it is with neither.
///
/// Where `compiled` puts the chat's builds through the project's compile cache, its sccache
/// server's socket at `served` is allowed besides
/// ([`crate::sandbox::claude::Settings::serving_compile_cache`]).
///
/// **Fail closed.** A `--settings` that is missing, is not JSON, or does not carry `compiled`
/// as [`ClaudeCode::arm_under`] wrote it refuses the chat: neither the socket nor the ports are
/// ever added to a sandbox this adapter did not compile.
pub(crate) fn reporting_on(
    mut armed: Vec<String>,
    compiled: &crate::sandbox::claude::Settings,
    socket: Option<&std::path::Path>,
    ports: Option<[u16; 2]>,
    served: Option<&std::path::Path>,
    read_here: Option<&std::path::Path>,
) -> Result<Vec<String>, String> {
    if socket.is_none() && ports.is_none() && served.is_none() && read_here.is_none() {
        return Ok(armed);
    }
    let not_carried = || {
        "this Claude Code chat's settings do not carry the sandbox compiled for it, so nothing \
         was started"
            .to_owned()
    };
    let at = armed
        .iter()
        .position(|word| word == "--settings")
        .map(|flag| flag + 1)
        .filter(|&at| at < armed.len())
        .ok_or_else(not_carried)?;
    let mut settings: serde_json::Value =
        serde_json::from_str(&armed[at]).map_err(|_| not_carried())?;
    if settings.get("sandbox") != Some(&compiled.sandbox) {
        return Err(not_carried());
    }
    // The compiled deny rules lead the list; the operator's rule twins may follow them.
    let deny = settings
        .pointer_mut("/permissions/deny")
        .and_then(serde_json::Value::as_array_mut)
        .filter(|deny| {
            deny.len() >= compiled.deny.len()
                && deny
                    .iter()
                    .zip(&compiled.deny)
                    .all(|(had, rule)| had == rule)
        })
        .ok_or_else(not_carried)?;
    // Its own read-here folder alone of the read-here spool (#9961).
    let mut reporting = compiled.reporting_on(socket).spooling_reads_here(read_here);
    if let Some(ports) = ports {
        reporting = reporting.through(ports);
    }
    if let Some(served) = served {
        reporting = reporting.serving_compile_cache(served);
    }
    // The compiled rules it kept go in place of all of them, since a read-here folder takes some
    // out; the ones it added follow the operator's.
    let led: std::collections::HashSet<&String> = compiled.deny.iter().collect();
    let (kept, added): (Vec<_>, Vec<_>) =
        reporting.deny.iter().partition(|rule| led.contains(rule));
    let words = |rule: &String| serde_json::json!(rule);
    drop(deny.splice(..compiled.deny.len(), kept.into_iter().map(words)));
    deny.extend(added.into_iter().map(words));
    settings["sandbox"] = reporting.sandbox;
    armed[at] = settings.to_string();
    Ok(armed)
}

/// The settings a Claude Code chat is started with, as JSON on the argument.
///
/// On the argument and not in a file: a file would have to be written somewhere, cleaned up
/// when the chat ends, and cleaned up again after an app that crashed. What is in it is a
/// plugin id and a path — nothing secret, so `ps` showing it costs nothing.
///
/// **The permission hook and the guards, and no other.** Every hook that reports is the bundled
/// plugin's (`hooks/hooks.json`), so none is armed twice. The permission hook
/// ([`permission_hook`]) can allow, so it is never put in a file a chat can write; it rides on
/// this argument instead. The guards ([`guards`]) ride here because what one that dies does is
/// the project's policy (#7067), and the plugin's file is one for every project.
#[allow(clippy::too_many_arguments)]
fn settings(
    binary: &std::path::Path,
    cwd: Option<&std::path::Path>,
    may_fill_the_footer: bool,
    plugins: &crate::harness_plugin::Chosen,
    listing_limit: usize,
    sandbox: Option<&crate::sandbox::claude::Settings>,
    denied_tools: &[String],
    screened: Option<&project::Screened>,
    graded: bool,
    no_shell: bool,
    own: &(Option<String>, Option<String>),
) -> String {
    let mut settings = serde_json::Map::new();
    // What purlis hands this chat first: a Try it's scratch chat's every plugin off. A session
    // `enabledPlugins` wins over the project's and the user's for the keys it names, and leaves
    // every other plugin to them, which is every plugin purlis does not pin (#3467).
    let mut enabled: serde_json::Map<String, serde_json::Value> = plugins
        .plugins
        .iter()
        .map(|(id, on)| (id.clone(), (*on).into()))
        .collect();
    // Then the pins, written last so nothing above can move them
    // ([`crate::harness_plugin::CLAUDE_CODE`] holds them and says why). The operator's ruling of
    // 2026-09-23: a chat the app starts turns the Python charter's plugin off for itself, so the
    // project files that enable it for the operator's own terminal sessions do not give an app
    // chat two sets of hooks and two `purlis-handoff` skills. And the bundled plugin pinned on: a
    // project file can turn a `--plugin-dir` plugin off by its id, a chat can write that file,
    // and the plugin carries the Bash guard. Measured on 2.1.280: this `true` wins over a
    // project's `false`.
    for pin in ADAPTER.plugins().pinned() {
        enabled.insert(pin.id.to_owned(), pin.on.into());
    }
    settings.insert(
        "enabledPlugins".to_owned(),
        serde_json::Value::Object(enabled),
    );
    // **The person's own skills the project turned off** (SK-6, #2769): `skillOverrides`, one
    // name to `"off"` each, for this session alone. Measured on 2.1.304: `--settings
    // '{"skillOverrides":{"langfuse":"off"}}'` took `langfuse` out of the init event's skills.
    // It does not reach a plugin's skill (`<plugin>:<skill>`), which goes only with its plugin,
    // so none is written, and nor is a built-in skill's name ([`crate::skills::skills_off_for`]).
    // Not written at all where none is off.
    //
    // **The operator's own overrides stand beside it** (#3320): Claude Code merges a session's
    // `skillOverrides` with theirs name by name, so only purlis's names are written. Measured on
    // 2.1.311 in a throwaway `CLAUDE_CONFIG_DIR` holding skills `alpha` and `beta` and a
    // `settings.json` of `{"skillOverrides":{"alpha":"off"}}`: `--settings
    // '{"skillOverrides":{"beta":"off"}}'` took both out of the init event's skills, and
    // `{"alpha":"on"}` put `alpha` back. A session's name wins over theirs for that name alone,
    // and purlis only ever writes `"off"`.
    let overrides: serde_json::Map<String, serde_json::Value> = plugins
        .skills_off
        .iter()
        .map(|name| (name.clone(), "off".into()))
        .collect();
    if !overrides.is_empty() {
        settings.insert(
            "skillOverrides".to_owned(),
            serde_json::Value::Object(overrides),
        );
    }
    // **The limit on its skill listing, for this session alone** (#4610). Measured on 2.1.316: in
    // `env` here it set the limit (23,456), ignored the window, and beat
    // `skillListingBudgetFraction`. Documented in `env-vars.md`; the variable has no settings key.
    settings.insert(
        "env".to_owned(),
        serde_json::json!({ LISTING_LIMIT_ENV: listing_limit.to_string() }),
    );
    // **Only where nothing else fills it.** The key is one value and the flag is the last
    // writer, so arming it where the operator has their own would stop theirs running
    // ([`crate::footerclaim`], measured on 2.1.280). Where charter does not arm it, the chat
    // records no turns and its `ctx`/`cache` gauge stays dark — which `doctor` reports.
    if may_fill_the_footer {
        settings.insert("statusLine".to_owned(), status_line(binary));
    }
    // **The one command that ends a Smart close, pre-allowed** (SI-8e, the
    // operator's ruling of 2026-09-28): a chat asked to write its record must not stop on a
    // permission prompt for `purlis session record`. Only `allow`, and no `ask`, `deny` or
    // mode, because Claude Code merges a session's permission rules with the user's and the
    // project's rather than replacing them, and its `deny` and `ask` outrank an `allow` — so
    // the operator's own rules all still stand (measured on 2.1.283 in ADR 0064: a project
    // `deny` still refused, a user `allow` still allowed, and a compound command that holds the
    // record command beside another was still asked about).
    //
    // **Its twin on charter's MCP server, `session_record`, the same way** (#1332): the one
    // operation, through the other entrance (ADR 0067 §2), so the skill that calls the tool
    // stops on no prompt either.
    //
    // **And the five read-only tools of charter's own MCP server** (V79, #1050, amending
    // SI-8e): a chat reading its own todos, memory, records or change status does not stop on
    // a prompt. `persona_where` is allowed with them (V98a, #1450): it reads the app's own
    // record of the open chats and answers what the chat is told at its start. Each by its
    // full name, never the server as a whole, so a tool added later still asks until it is
    // ruled in, and an operator's `ask` or `deny` for any of them still wins.
    //
    // **And a dispatch, by its command and by its two tools** (operator's ruling V98b,
    // D-T59-prealllow, amending ADR 0064): the harness's prompt is not what consents to a
    // dispatch. purlis's own dispatch grant is, asked of the person by the app, the same on
    // every harness (spec #1434, decision 4), so the harness asking as well would ask twice
    // for one thing and, for a chat's own persona, ask where nothing is at stake. **A handoff
    // is a dispatch in handoff mode** (#1444), so its command is allowed on the same terms.
    let mut allow = vec![
        SMART_CLOSE_ALLOW.to_owned(),
        format!(
            "mcp__{}__{}",
            crate::chattools::SERVER,
            crate::chattools::SESSION_RECORD
        ),
    ];
    allow.extend(DISPATCH_ALLOW.iter().map(|rule| (*rule).to_owned()));
    // And what a chat asks after a task it dispatched, each by its own name (D-T59-j8).
    allow.extend(DISPATCH_TASK_ALLOW.iter().map(|rule| (*rule).to_owned()));
    allow.extend(HANDOFF_ALLOW.iter().map(|rule| (*rule).to_owned()));
    // And purlis's read-only commands, by name (reported 2026-10-09, #3829).
    allow.extend(READ_ALLOW.iter().map(|rule| (*rule).to_owned()));
    // And a commit the app makes for a sandboxed chat in its branch folder (#1476).
    allow.extend(WORKTREE_COMMIT_ALLOW.iter().map(|rule| (*rule).to_owned()));
    // And what only the chat's own work touches, by name, and what it writes in its own
    // persona's and workspace's name (#3829, ruled 2026-10-29), except in a grade's chat, which
    // keeps its prompts (SK-16).
    if !graded {
        allow.extend(OWN_SCOPE_ALLOW.iter().map(|rule| (*rule).to_owned()));
        allow.extend(own_scope_rules(own.0.as_deref(), own.1.as_deref()));
    }
    // The dispatch tools from the one list every harness's adapter reads (#3794), then the
    // other reads, each once.
    allow.extend(
        crate::chattools::run_on_the_dispatch_grant()
            .map(|tool| format!("mcp__{}__{tool}", crate::chattools::SERVER)),
    );
    allow.extend(
        crate::chattools::PRE_ALLOWED
            .iter()
            .filter(|tool| !crate::chattools::run_on_the_dispatch_grant().any(|one| one == **tool))
            .map(|tool| format!("mcp__{}__{tool}", crate::chattools::SERVER)),
    );
    // And their twins among the tools, and the chat's question to the person, whose answer is
    // the consent (#3829); a grade's chat's server answers none of them (SK-16).
    if !graded {
        allow.extend(
            crate::chattools::OWN_SCOPE_TOOLS
                .iter()
                .map(|tool| format!("mcp__{}__{tool}", crate::chattools::SERVER)),
        );
    }
    // **And a chat's browser tools, each by name** (#2245, ruled 2026-10-16, amending ADR
    // 0064): the person's answer to the chat's browser Ask is the consent, which the app asks
    // at the first call and holds in front of every one, as the dispatch grant is for a
    // dispatch. On the same arguments as the `--mcp-config` that hands the chat the server
    // that serves them, so only a chat that may have a browser carries them.
    allow.extend(
        crate::browsertools::run_on_the_browser_ask()
            .map(|tool| format!("mcp__{}__{tool}", crate::chattools::SERVER)),
    );
    // **And its commands, where purlis's wrap holds them instead of its own sandbox** (#4083):
    // with that sandbox on, Claude Code runs a command unasked (`autoAllowBashIfSandboxed`, on by
    // default), and with it off every command would stop on a prompt in a tab on a runner. The
    // wrap holds what the sandbox held, and a deny or an ask still outranks this.
    if sandbox.is_some_and(crate::sandbox::claude::Settings::is_off) {
        allow.push("Bash".to_owned());
    }
    // **An outcome eval's chat has no shell unless its skill asks for one** (SK-55, #4476): no
    // rule allows one, and below every call asks, which ends the run. One that has a shell runs
    // its commands as any sandboxed chat does, under a sandbox its start held to its piece.
    if no_shell {
        allow.retain(|rule| !rule.starts_with("Bash"));
    }
    let mut permissions = serde_json::json!({ "allow": allow });
    // **The sandbox, where the plane turned it on** (ADR 0067), and the deny rules that keep
    // Claude Code's own Read and Edit tools out of what its sandbox denies a command
    // ([`crate::sandbox::claude`]). A deny outranks the allow above, and they name different
    // things. Absent otherwise, never `enabled: false`: an unsandboxed chat is left to the
    // operator's own settings, as it was.
    if let Some(sandbox) = sandbox {
        let mut object = sandbox.sandbox.clone();
        if no_shell {
            object["autoAllowBashIfSandboxed"] = false.into();
        }
        settings.insert("sandbox".to_owned(), object);
        permissions["deny"] = serde_json::json!(sandbox.deny);
    }
    // **The tools the chat's persona denies it** (#1451, D-1451-18): its `disallowed-tools:`,
    // which the generated sub-agent carried as `disallowedTools:`. A deny outranks every
    // allow, here and in the project's own settings, so the chat cannot be given them back by
    // a file it can write. Sandboxed or not: the rule is the persona's, not the sandbox's.
    if !denied_tools.is_empty() {
        let mut rules: Vec<serde_json::Value> = permissions
            .get("deny")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        rules.extend(denied_tools.iter().cloned().map(serde_json::Value::String));
        permissions["deny"] = serde_json::Value::Array(rules);
    }
    // **The project's own deny and ask rules, where its files are not loaded** (ADR 0067 as
    // amended 2026-10-15): they can only make the chat refuse or ask more, so they still apply,
    // after the compiled rules, which lead the list.
    if let Some(screened) = screened.filter(|screened| !screened.loads_the_project()) {
        for (bucket, rules) in [("deny", &screened.deny), ("ask", &screened.ask)] {
            if rules.is_empty() {
                continue;
            }
            let mut had: Vec<serde_json::Value> = permissions
                .get(bucket)
                .and_then(serde_json::Value::as_array)
                .cloned()
                .unwrap_or_default();
            had.extend(rules.iter().cloned().map(serde_json::Value::String));
            permissions[bucket] = serde_json::Value::Array(had);
        }
    }
    // **The operator's ask and deny on charter's tools, under the server's new name**
    // (D-RN8-12). The server is `purlis` now (#1266), so a project's or a layer's rule on
    // `mcp__charter__<tool>` matches nothing; its `mcp__purlis__<tool>` twin rides here, beside
    // the rule, so the operator's ask or deny still wins (ADR 0064). Only asks and denies, which
    // can only make a chat ask more; an allow gets no twin.
    let (ask, deny) = crate::scaffold::settings::mcp_rule_twins_in(&project_settings_files(cwd));
    for (bucket, twins) in [("ask", ask), ("deny", deny)] {
        if twins.is_empty() {
            continue;
        }
        let mut rules: Vec<serde_json::Value> = permissions
            .get(bucket)
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        rules.extend(twins.into_iter().map(serde_json::Value::String));
        permissions[bucket] = serde_json::Value::Array(rules);
    }
    if no_shell {
        let mut had: Vec<serde_json::Value> = permissions
            .get("ask")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        had.push("Bash".into());
        permissions["ask"] = serde_json::Value::Array(had);
    }
    // **A grade's chat keeps its permission prompts** (SK-16): its mode is the default one
    // whatever the person's own settings set, as a session's settings outrank theirs.
    if graded {
        permissions["defaultMode"] = serde_json::json!(DEFAULT_MODE);
    }
    settings.insert("permissions".to_owned(), permissions);
    let mut hooks = permission_hook(binary);
    hooks["PreToolUse"] = guards(binary);
    settings.insert("hooks".to_owned(), hooks);
    serde_json::Value::Object(settings).to_string()
}

/// **The guards, each failing closed** (#7067): every hook of the registry that may refuse a
/// tool call ([`crate::hookreg::Handler::guards_a_call`]), with `"onFailure": "block"`, so a
/// guard that cannot start, times out, dies or prints what Claude Code cannot read refuses the
/// call. Claude Code 2.1.300 has the field; without it, the call runs.
///
/// Armed as strict as `strict` and loosened only at the start, to the chat's own policy
/// ([`under_policy`]): a start that does not ask keeps every guard failing closed, as purlis
/// runs where the app does not answer. On the argument and not in the bundled plugin, whose
/// hooks file is one for every project.
fn guards(binary: &std::path::Path) -> serde_json::Value {
    crate::hookreg::HANDLERS
        .iter()
        .filter(|h| h.guards_a_call())
        .map(|h| {
            serde_json::json!({
                "matcher": h.matcher,
                "hooks": [{
                    "type": "command",
                    "command": crate::plugin::command_at(binary, h.name),
                    "timeout": h.timeout,
                    "onFailure": "block",
                }]
            })
        })
        .collect()
}

/// **`armed` with each guard's failure as `policy` runs it** (#7067,
/// [`crate::hookreg::Handler::on_failure`]): `"block"` where a family the guard judges is
/// enforced, Claude Code's own `"continue"` under `off` or `log`. `policy` is what the chat's
/// start resolved ([`crate::enforcement::at_start`]), the same its hooks are handed;
/// `rules_name_a_program`, whether the person's ask and deny rules in force at the start name a
/// program, so A7c holds a dead Bash guard closed (the re-review of #7104).
///
/// Only ever looser where `policy` is: a `--settings` this adapter did not write, or a guard it
/// cannot name, is left as it is.
pub fn under_policy(
    mut armed: Vec<String>,
    policy: &crate::enforcement::Resolved,
    rules_name_a_program: bool,
) -> Vec<String> {
    let Some(at) = armed
        .iter()
        .position(|word| word == "--settings")
        .map(|flag| flag + 1)
        .filter(|&at| at < armed.len())
    else {
        return armed;
    };
    let Ok(mut settings) = serde_json::from_str::<serde_json::Value>(&armed[at]) else {
        return armed;
    };
    let Some(groups) = settings
        .pointer_mut("/hooks/PreToolUse")
        .and_then(serde_json::Value::as_array_mut)
    else {
        return armed;
    };
    for hook in groups
        .iter_mut()
        .filter_map(|group| {
            group
                .get_mut("hooks")
                .and_then(serde_json::Value::as_array_mut)
        })
        .flatten()
    {
        let failure = hook
            .get("command")
            .and_then(serde_json::Value::as_str)
            .and_then(|command| command.rsplit_once(" hook "))
            .and_then(|(_, word)| crate::hookreg::find(word))
            .and_then(|handler| handler.on_failure(policy, rules_name_a_program));
        if let Some(failure) = failure {
            hook["onFailure"] = failure.into();
        }
    }
    armed[at] = settings.to_string();
    armed
}

/// [`settings`] for a chat holding `sandbox`, with nothing else asked of it.
#[cfg(test)]
pub(super) fn armed_settings_for_tests(sandbox: &crate::sandbox::claude::Settings) -> String {
    settings(
        std::path::Path::new("/bin/purlis"),
        None,
        false,
        &crate::harness_plugin::Chosen::new(),
        TEST_LISTING_LIMIT,
        Some(sandbox),
        &[],
        None,
        false,
        false,
        &(None, None),
    )
}

/// The servers a chat is started with, as `--mcp-config` takes them: purlis's own
/// ([`crate::chattools::claude_code_config`]) and, for a chat that runs as a persona, that
/// persona's ([`crate::personaverbs::chatstart::servers`], #1451 D-1451-17). A credentialed
/// server is there only once this machine approved it, wrapped in `secret exec`; purlis's own
/// is written last, so no entry of a persona's file can take its name.
fn mcp_config(kit: Kit<'_>) -> String {
    let mut config: serde_json::Value = serde_json::from_str(
        &crate::chattools::claude_code_config_as(kit.binary, kit.graded),
    )
    .unwrap_or_else(|_| serde_json::json!({ "mcpServers": {} }));
    let Some(of) = kit.persona else {
        return config.to_string();
    };
    let state = crate::personaverbs::state_dir(of.root);
    let theirs =
        crate::personaverbs::chatstart::servers(of.root, &state, of.persona, kit.binary).started;
    if let Some(servers) = config["mcpServers"].as_object_mut() {
        let own = std::mem::take(servers);
        servers.extend(theirs);
        servers.extend(own);
    }
    config.to_string()
}

/// The tools the chat's persona denies it ([`crate::personaverbs::chatstart::denied_tools`]).
fn denied_tools(kit: Kit<'_>, forge_locked: bool) -> Vec<String> {
    let mut denied = kit.persona.map_or_else(Vec::new, |of| {
        crate::personaverbs::chatstart::denied_tools(of.root, of.persona)
    });
    // A grade's chat starts no sub-agent (SK-16, the review of #3229): what a sub-agent spends
    // is not in the tokens its chat reports, so a grade could pass its cap unseen.
    if kit.graded {
        denied.extend(SUB_AGENT_TOOLS.map(str::to_owned));
    }
    // A judge's chat reads what the chat it judges left, and changes nothing (SK-55): no tool
    // that writes a file, runs a command or reaches past its folder.
    if kit.judging {
        denied.extend(JUDGE_DENIED.map(str::to_owned));
    }
    if kit.writes_its_piece {
        denied.push(format!("mcp__{}", crate::chattools::SERVER));
    }
    // A chat on a repo that claims the forge lock has no forge connector's tool (#7205); every
    // other server, purlis's own and the person's, is as it was.
    if forge_locked {
        denied.extend(crate::forgelock::claude_denied());
    }
    denied
}

/// The variable that sets Claude Code's limit on its skill listing, in characters.
const LISTING_LIMIT_ENV: &str = "SLASH_COMMAND_TOOL_CHAR_BUDGET";

/// What Claude Code's own 14 entries take of its listing's limit (measured on 2.1.316).
const OWN_LISTING: usize = 6_848;

/// The largest limit any model has of its own: 1M Opus or Sonnet 4.6, read from 2.1.316's code. So
/// a handed one takes no room from a chat on any window.
const LEAST_LISTING_LIMIT: usize = 40_000;

/// What a listing line takes around a skill's name and description: about 16 measured on 2.1.316,
/// and 7 for the `skills:` or `purlis:` it is known by.
const LISTING_LINE: usize = 23;

/// **The most a person's own skills lift a handed limit to** (#5736): Claude Code's own ceiling
/// on a listing limit it sets itself (2.1.319's code). Claude Code takes a larger limit when it
/// is handed one, so this is purlis's bound on what the person's catalogue costs a chat, taken
/// from the largest Claude Code ever chooses.
const LISTING_CEILING: usize = 100_000;

/// **An absolute limit, so nothing depends on the window** (#4610): `listed`, what a chat's list
/// may spend, Claude Code's own entries, and a tenth over both for what purlis can't count.
/// 2.1.316 counts its own entries against the limit it is given, so on 200k, where 1% is 6,000,
/// every plane skill's description used to go. `listed` is past the budget where pins or what no
/// router hides are, so those keep their descriptions too.
///
/// **The person's own skills and plugins share it, so they are in it** (#5736): `own`, what
/// they take as purlis measures them at the chat's start, up to [`LISTING_CEILING`]. purlis's
/// own list is never cut for them: where it needs more than the ceiling by itself, it gets it,
/// as a raised budget always raised the limit.
///
/// **Never below [`LEAST_LISTING_LIMIT`].** A limit is a ceiling, so a chat pays only for what it
/// lists.
fn listing_limit(listed: usize, own: usize) -> usize {
    let purlis = with_margin(listed);
    let whole = with_margin(listed.saturating_add(own));
    purlis.max(whole.min(LISTING_CEILING))
}

/// `listed` with Claude Code's own entries, a tenth over both, and never below
/// [`LEAST_LISTING_LIMIT`].
fn with_margin(listed: usize) -> usize {
    let held = listed.saturating_add(OWN_LISTING);
    held.saturating_add(held / 10).max(LEAST_LISTING_LIMIT)
}

/// What the person's own skills and plugins take of a chat's listing, as its start read them
/// ([`Kit::own`]), whether or not the plane's skills reach it (#5842): none where they were not
/// read.
fn own_listing(own: &[crate::skills::OutsideSkill]) -> usize {
    crate::skills::own_shares(Harness::ClaudeCode, own)
        .iter()
        .map(|share| share.chars)
        .sum()
}

/// The limit a test's [`settings`] is called with.
#[cfg(test)]
pub(super) const TEST_LISTING_LIMIT: usize = 23_456;

/// **The only tools a judge's chat has** (SK-55): the two the read guard holds to its folder.
const JUDGE_TOOLS: &str = "Read,Grep";

/// **The only built-in tools an outcome eval's chat has** (SK-55): what a task reads and writes
/// with, and the skill under test. This names no server's tools, so [`denied_tools`] answers for
/// those. The shell is on the list either way: where the chat has none a call asks, and so ends
/// the run; where its skill asked for one, it runs under its sandbox (#4476).
const OUTCOME_TOOLS: &str = "Read,Grep,Glob,Write,Edit,MultiEdit,Skill,Bash";

/// **Claude Code's tools a judge's chat is denied**, beside [`JUDGE_TOOLS`] (SK-55, #3235): every one that writes a file,
/// runs a command or reaches the network, every way to read past the read guard that holds `Read`
/// and `Grep` to its folder (`toolhooks::JUDGE_FOLDER_ENV`), and purlis's own read tools, which
/// answer from the plane. It keeps `Read` and `Grep`.
const JUDGE_DENIED: [&str; 12] = [
    "Glob",
    "LS",
    "Skill",
    "mcp__purlis",
    "Bash",
    "Edit",
    "MultiEdit",
    "Write",
    "NotebookEdit",
    "WebFetch",
    "WebSearch",
    "BashOutput",
];

/// Claude Code's permission mode that asks before each tool its rules do not allow.
const DEFAULT_MODE: &str = "default";

/// The permission mode that asks for nothing.
const BYPASS_MODE: &str = "bypassPermissions";

/// The most of a person's own Claude Code settings read.
const MOST_SETTINGS_BYTES: usize = 1024 * 1024;

/// **Whether a person's own Claude Code settings, `text`, start every chat with its permission
/// prompts off** (`permissions.defaultMode: bypassPermissions`), read with a JSON parser. `None`
/// for a text that does not read as Claude Code's settings, which a caller refuses on: what it
/// says cannot be known (the review of #3229).
fn bypass_by_default(text: &str) -> Option<bool> {
    if text.len() > MOST_SETTINGS_BYTES {
        return None;
    }
    if text.trim().is_empty() {
        return Some(false);
    }
    let doc: serde_json::Value = serde_json::from_str(text).ok()?;
    let top = doc.as_object()?;
    let Some(permissions) = top.get("permissions") else {
        return Some(false);
    };
    match permissions.as_object()?.get("defaultMode") {
        None => Some(false),
        Some(serde_json::Value::String(mode)) => Some(mode == BYPASS_MODE),
        Some(_) => None,
    }
}

/// **Why a grade's chat may not start on a profile whose command holds `flag`**: one that keeps
/// the chat from ever asking. The one sentence each such flag is refused with.
fn prompts_off_by(found: &crate::dispatchunattended::Found) -> String {
    format!(
        "This profile's command starts the program with {} ({}), and a grade never runs on \
         one: pick another profile.",
        found.what.clause(),
        crate::shown::one_line(&found.flag, 60)
    )
}

/// **The `--plugin-dir` in `command`**, as it is written, or `None` (#3468): in either spelling,
/// `--plugin-dir <dir>` or `--plugin-dir=<dir>`.
fn plugin_dir_in(command: &[String]) -> Option<String> {
    use crate::sandbox::codex::{is_flag, split};
    command
        .iter()
        .find(|word| is_flag(word) && split(word).0 == PLUGIN_DIR_FLAG)
        .cloned()
}

/// The flag Claude Code loads a plugin from a folder by, for one session.
const PLUGIN_DIR_FLAG: &str = "--plugin-dir";

/// **Claude Code's permission modes a grade's chat may start in** (#3352): each asks before a
/// tool its rules do not allow, so a grade's "end at the first ask" fires. Every other mode
/// (`acceptEdits`, `auto`, `dontAsk`, `bypassPermissions`, and any a later version adds) is
/// refused.
const GRADED_MODES: [&str; 2] = [DEFAULT_MODE, PLAN_MODE];

/// Claude Code's permission mode that plans and asks before it acts.
const PLAN_MODE: &str = "plan";

/// **The `--permission-mode` in `command` that names a mode a grade's chat may not start in**,
/// as it is written, or `None`: read in each spelling [`crate::dispatchunattended::bypass_in`]
/// reads (`--permission-mode <mode>`, `--permission-mode=<mode>`, the mode quoted or spaced),
/// every one of them, and one with no mode after it, which takes the next word purlis adds.
fn mode_that_does_not_ask(command: &[String]) -> Option<String> {
    use crate::sandbox::codex::{is_flag, split};
    command.iter().enumerate().find_map(|(at, word)| {
        if !is_flag(word) {
            return None;
        }
        let (flag, attached) = split(word);
        if flag != PERMISSION_MODE_FLAG {
            return None;
        }
        let value = attached.or_else(|| command.get(at + 1).map(String::as_str));
        let plain = value.map(|value| value.replace(['"', '\'', ' '], ""));
        if plain.is_some_and(|mode| GRADED_MODES.contains(&mode.as_str())) {
            return None;
        }
        Some(match (attached, value) {
            (None, Some(value)) => format!("{flag} {value}"),
            _ => word.clone(),
        })
    })
}

/// **The model the last `--model` in `command` names**, where one names a model.
fn model_flag_in(command: &[String]) -> Option<String> {
    use crate::sandbox::codex::{is_flag, split};
    command
        .iter()
        .enumerate()
        .filter(|(_, word)| is_flag(word))
        .filter_map(|(at, word)| {
            let (flag, attached) = split(word);
            (flag == MODEL_FLAG).then(|| {
                attached
                    .map(str::to_owned)
                    .or_else(|| command.get(at + 1).filter(|next| !is_flag(next)).cloned())
            })
        })
        .next_back()
        .flatten()
}

/// **`model` as Claude Code runs it**: a family alias it remaps through
/// `ANTHROPIC_DEFAULT_<FAMILY>_MODEL` is the model that variable names, and `opusplan`, which
/// runs both Opus and Sonnet, is none where either is remapped (the limit then prices at the
/// dearest). Any other model is itself.
fn remapped(model: &str, env: &crate::harness_plugin::Env<'_>) -> Option<String> {
    let family = |name: &str| env.var(&format!("ANTHROPIC_DEFAULT_{name}_MODEL"));
    let alias = model.trim().to_ascii_lowercase();
    let alias = alias.split('[').next().unwrap_or_default();
    match alias {
        "opus" | "sonnet" | "haiku" => {
            Some(family(&alias.to_ascii_uppercase()).unwrap_or_else(|| model.to_owned()))
        }
        "opusplan" if family("OPUS").is_some() || family("SONNET").is_some() => None,
        _ => Some(model.to_owned()),
    }
}

/// The flag Claude Code starts a chat on a model by, and the variable it reads after it.
const MODEL_FLAG: &str = "--model";
const MODEL_VARIABLE: &str = "ANTHROPIC_MODEL";

/// The flag Claude Code starts a chat in a permission mode by.
const PERMISSION_MODE_FLAG: &str = "--permission-mode";

/// Why a grade cannot know whether a chat keeps its permission prompts: the person's Claude Code
/// settings are not where purlis can read them.
const SETTINGS_UNREAD: &str = "purlis could not read this profile's Claude Code settings, so it \
     cannot tell whether its chats keep their permission prompts, and a grade never runs on one \
     that does not.";

/// **Why the person's own Claude Code settings, as the chat's environment `env` finds them, keep
/// a grade from running**, or `None`: settings that start every chat with its permission prompts
/// off, or settings purlis cannot find or read, as what they say cannot be known (the review of
/// #3229). No settings file is none of either.
fn settings_keep_a_grade_from_running(env: &crate::harness_plugin::Env<'_>) -> Option<String> {
    let unreadable = || Some(SETTINGS_UNREAD.to_owned());
    let Some(dir) = env.dir("CLAUDE_CONFIG_DIR", ".claude") else {
        return unreadable();
    };
    let file = dir.join("settings.json");
    let text = match std::fs::metadata(&file) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return None,
        Err(_) => return unreadable(),
        Ok(meta) if !meta.is_file() || meta.len() > MOST_SETTINGS_BYTES as u64 => {
            return unreadable();
        }
        Ok(_) => match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(_) => return unreadable(),
        },
    };
    match bypass_by_default(&text) {
        Some(false) => None,
        Some(true) => Some(
            "Your Claude Code settings start every chat with its permission prompts off, and a \
             grade never runs on one: turn that off in Claude Code's settings first."
                .to_owned(),
        ),
        None => unreadable(),
    }
}

/// What a task's pane says where it starts asking for [`settings_keep_auto_from_a_task`].
const AUTO_KEPT: &str = "This task asks before it acts, not in auto mode: your Claude Code \
     settings hold auto mode deny rules, and with them Claude Code refuses every call it cannot \
     check, without asking you. Remove the rules from autoMode in those settings to let tasks \
     run in auto mode.";

/// **Why a task may not start in auto mode under the person's Claude Code settings** (#6315), or
/// `None`: settings that hold auto mode deny rules (`autoMode.soft_deny` or `autoMode.hard_deny`
/// naming any rule but Claude Code's own `$defaults`). With them, Claude Code asks nobody in
/// place of auto mode's check when the check gives no answer, and refuses the call, so a task
/// in a tab nobody watches loses every tool that needs the check for the rest of its session
/// (2.1.322's own reading). Claude Code reads them from the person's settings, the managed
/// ones the config directory holds from the server (`remote-settings.json`), and the
/// `managed` policy files; never from a project's, which a repo controls. A file that is not
/// there or does not read holds no rule.
fn settings_keep_auto_from_a_task(
    env: &crate::harness_plugin::Env<'_>,
    managed: &[std::path::PathBuf],
) -> Option<String> {
    let config = env.dir("CLAUDE_CONFIG_DIR", ".claude");
    let mine = config
        .iter()
        .flat_map(|dir| [dir.join("settings.json"), dir.join("remote-settings.json")]);
    managed
        .iter()
        .cloned()
        .chain(mine)
        .filter(|file| {
            std::fs::metadata(file)
                .is_ok_and(|meta| meta.is_file() && meta.len() <= MOST_SETTINGS_BYTES as u64)
        })
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .any(|text| holds_auto_mode_deny_rules(&text))
        .then(|| AUTO_KEPT.to_owned())
}

/// **Whether settings `text` hold an auto mode deny rule of their own**: an entry of
/// `autoMode.soft_deny` or `autoMode.hard_deny` other than `$defaults`, which stands for Claude
/// Code's own rules.
fn holds_auto_mode_deny_rules(text: &str) -> bool {
    let Ok(settings) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    ["soft_deny", "hard_deny"].iter().any(|list| {
        settings
            .pointer(&format!("/autoMode/{list}"))
            .and_then(serde_json::Value::as_array)
            .is_some_and(|rules| rules.iter().any(|rule| rule.as_str() != Some("$defaults")))
    })
}

/// **Whether a person's own Claude Code settings, `text`, are how Claude Code signs in**: a helper
/// that hands it a key or refreshes a cloud's, or a variable that names a key or a provider. Text
/// that does not read says nothing of it: [`settings_keep_a_grade_from_running`] answers for that.
fn settings_sign_in(text: &str) -> bool {
    let Ok(settings) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    let helper = [
        "apiKeyHelper",
        "awsAuthRefresh",
        "awsCredentialExport",
        "gcpAuthRefresh",
    ]
    .iter()
    .any(|key| settings.get(key).is_some());
    let variable = settings
        .get("env")
        .and_then(serde_json::Value::as_object)
        .is_some_and(|env| {
            env.keys().any(|name| {
                name.starts_with("ANTHROPIC_")
                    || name.starts_with("CLAUDE_CODE_USE_")
                    || name == "CLAUDE_CODE_OAUTH_TOKEN"
            })
        });
    helper || variable
}

/// **Claude Code's tools that start a sub-agent**: `Task`, by the name it has had, and `Agent`,
/// the name newer versions give it. A grade's chat is denied both.
const SUB_AGENT_TOOLS: [&str; 2] = ["Task", "Agent"];

/// The Claude Code settings files a chat at `cwd` reads from its project: `.claude/settings.json`
/// and `.claude/settings.local.json` in `cwd` and in each folder above it, up to the nearer of
/// the project's root (a project manifest) and the first `.git`. A `cwd` in no project and no
/// repository is read alone: the walk never climbs to `/` or into the home directory.
fn project_settings_files(cwd: Option<&std::path::Path>) -> Vec<std::path::PathBuf> {
    let Some(cwd) = cwd else {
        return Vec::new();
    };
    let files = |dir: &std::path::Path| {
        [".claude/settings.json", ".claude/settings.local.json"].map(|file| dir.join(file))
    };
    let mut out = Vec::new();
    for dir in cwd.ancestors() {
        out.extend(files(dir));
        if crate::names::has_manifest(dir) || dir.join(".git").exists() {
            return out;
        }
    }
    files(cwd).to_vec()
}

/// Claude Code's `PermissionRequest` hook, pointed at `charter hook permissionrequest` for THIS
/// session only (HP-6): the harness's permission prompt is also an ask in charter's window, and
/// the operator's answer there goes back on the hook ([`crate::harness::hooked`]). No matcher,
/// so every tool's prompt is asked; the timeout is the one the ask's deadline sits below.
///
/// **Armed on the argument, never in the plugin.** A hook that can allow a permission must not
/// be taken from a file a chat can write (`plugin::tests`). Nothing it does allows by itself:
/// with no answer from the window it prints nothing, and the pane asks as it always did.
///
/// **It fails open, whatever the policy** (#7067): no `onFailure`, so Claude Code's own
/// `continue`. A permission request is already a question to the person, and a hook that dies
/// allows nothing: the pane asks, as it does with no answer. `block` would refuse the call
/// instead of asking, which no family's enforcement asks for.
fn permission_hook(binary: &std::path::Path) -> serde_json::Value {
    serde_json::json!({
        "PermissionRequest": [{
            "hooks": [{
                "type": "command",
                "command": format!(
                    "{} hook {}",
                    crate::plugin::shell_quoted(&binary.display().to_string()),
                    super::hooked::WORD
                ),
                "timeout": super::hooked::HOOK_TIMEOUT.as_secs(),
            }]
        }]
    })
}

/// The permission rule a Claude Code chat the app starts carries for Smart close: `purlis
/// session record`, with any arguments, runs without asking (SI-8e, ADR 0064). Beside it, the
/// read-only charter tools of [`crate::chattools::PRE_ALLOWED`] (V79).
pub const SMART_CLOSE_ALLOW: &str = "Bash(purlis session record *)";

/// The permission rules a Claude Code chat the app starts carries for **purlis's read-only
/// commands** (reported 2026-10-09, on the terms of V98a and ADR 0064; widened by #3829, the
/// operator's ruling of 2026-10-29): a task whose brief ran `purlis persona where` stopped on
/// the harness's prompt in a tab nobody was at, and waited there on the person.
///
/// Each reads and writes nothing: the chat's own memory (`recall`), purlis's own pages and
/// news, the themes, and the plane's personas and workspaces. **Each by name, and no bare
/// wildcard**: a word with no argument a chat would pass is the whole line (`persona where`,
/// `persona list`, `workspace list`, `workspace current`), and anything more after it is asked
/// about; a word that takes one ends ` *`. Every other `persona`, `workspace`, `docs` or
/// `theme` word still asks, and an operator's own `ask` or `deny` still wins.
pub const READ_ALLOW: [&str; 14] = [
    "Bash(purlis persona where)",
    "Bash(purlis persona show *)",
    "Bash(purlis persona list)",
    "Bash(purlis persona recall *)",
    "Bash(purlis recall *)",
    "Bash(purlis workspace recall *)",
    "Bash(purlis workspace list)",
    "Bash(purlis workspace current)",
    "Bash(purlis docs show *)",
    "Bash(purlis news)",
    "Bash(purlis news *)",
    "Bash(purlis theme check *)",
    "Bash(purlis theme list)",
    "Bash(purlis theme list *)",
];

/// The permission rules a Claude Code chat the app starts carries for **what only the chat's own
/// work touches** and that names no persona or workspace (#3829, the operator's ruling of
/// 2026-10-29, amending ADR 0064): its own workspace's todos, listed, and the branch folder it
/// stands in. A looping chat stopped on the harness's prompt for each, in a tab nobody was at.
/// **The person is asked only when something new reaches someone new**, and none of these does.
/// What names its persona or its workspace is written per chat ([`own_scope_rules`]).
///
/// - `ws todo` and `workspace todo`, bare and `--done`, which list: **the whole line**. A todo
///   is added and closed by the `todo_add` and `todo_done` tools, never by a rule over the
///   command's arguments: the harness matches the line as written and the shell strips its
///   quotes, so `ws todo "forget" <slug>` would run `forget` under a rule meant for text (the
///   dispatcher's decision on #3841).
/// - `worktree update` (with `--merge`, `--continue` or `--abort`), `push` (the folder's own branch, never
///   its base; ruled by name), `done`, `abandon` and `list`: each acts on the folder the chat
///   stands in. `add` names a workspace and is written per chat.
/// - `worktree remove` (#3879, ruled 2026-10-29): the app removes a branch folder of the
///   chat's own workspace only where nothing would be lost, and `--force`, which the rule
///   matches too, is refused by the command in every chat, naming the window.
/// - `worktree prune` (ADR 0110): the app removes the chat's workspace's finished branch
///   folders by the same route, never forced; a folder that is not finished is kept and said.
///
/// **Each by name, and no bare wildcard**, for [`DISPATCH_ALLOW`]'s reason. A grade's chat is
/// handed none of these (SK-16: it keeps its prompts). An operator's own `ask` or `deny` still
/// wins, and `forget`, `archive`, `move-memory`, `edit-memory`, `edit`, `reinit`, `save`,
/// `clone` and `secret exec` are still asked about, as every word with no rule is.
pub const OWN_SCOPE_ALLOW: [&str; 15] = [
    "Bash(purlis ws todo)",
    "Bash(purlis ws todo --done)",
    "Bash(purlis workspace todo)",
    "Bash(purlis workspace todo --done)",
    "Bash(purlis worktree update)",
    "Bash(purlis worktree update *)",
    "Bash(purlis worktree push)",
    "Bash(purlis worktree push *)",
    "Bash(purlis worktree done)",
    "Bash(purlis worktree abandon *)",
    "Bash(purlis worktree list)",
    "Bash(purlis worktree list *)",
    "Bash(purlis worktree remove *)",
    "Bash(purlis worktree prune)",
    "Bash(purlis worktree prune *)",
];

/// The permission rules for **what a chat writes in its own persona's and its own workspace's
/// name** (#3829, narrowed on review of #3841 by the dispatcher's decision): each names the
/// persona or the workspace the app started the chat in, so a line that names another is asked
/// about, as every line with no rule is.
///
/// - `persona remember <persona> *`, `--shared` included (ruled by name): a memory written by
///   the chat's own persona. `remember` takes two words at most, so no other persona can follow.
/// - `workspace remember -w <workspace> *`, `workspace note -w <workspace> *` and `worktree add
///   -w <workspace> *`: the workspace named first, by its flag. A second `-w` on the line is
///   refused by the command itself, which takes the flag once.
///
/// **Only a plain name is written into a rule** ([`plain_name`]): one with any other character,
/// a glob's `*`, `?` or `[` among them, could widen the rule, and gets none. A chat on no
/// persona, or at the plane root, gets none of that kind.
pub fn own_scope_rules(persona: Option<&str>, workspace: Option<&str>) -> Vec<String> {
    let mut rules = Vec::new();
    if let Some(persona) = persona.filter(|name| plain_name(name)) {
        rules.push(format!("Bash(purlis persona remember {persona} *)"));
    }
    if let Some(workspace) = workspace.filter(|name| plain_name(name)) {
        for words in ["workspace remember", "workspace note", "worktree add"] {
            rules.push(format!("Bash(purlis {words} -w {workspace} *)"));
        }
    }
    rules
}

/// Whether `name` can stand in a permission rule as itself: ASCII letters, digits, `-`, `_` and
/// `.`, starting with a letter or a digit. Nothing a glob or a shell reads is in it.
fn plain_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The persona and the workspace a chat the app starts works as and in: the persona it runs as,
/// and the workspace its folder is in (or the one its skills were laid out for). `None` where
/// it has none, or the plane cannot be found.
fn own_of(kit: Kit<'_>, cwd: Option<&std::path::Path>) -> (Option<String>, Option<String>) {
    let persona = kit.persona.map(|of| of.persona.to_owned());
    let workspace = kit
        .skills
        .and_then(|skills| skills.workspace.map(str::to_owned))
        .or_else(|| {
            let cwd = cwd?;
            let root = kit
                .persona
                .map(|of| of.root.to_path_buf())
                .or_else(|| crate::plane::find_root(cwd).ok())?;
            crate::active::workspace_of_tree(&root, cwd)
        });
    (persona, workspace)
}

/// The permission rule a Claude Code chat the app starts carries for **a commit the app makes
/// for it in the branch folder it stands in** (#1476, ADR 0067 as amended for #1055, on the
/// terms of ADR 0064 and V98b): `purlis worktree commit`, by its two words.
///
/// The commit asks no approval (ADR 0067's decision 6): it is the chat's own work in its own
/// folder on its own branch, as `git commit` in a clone is, which no rule asks about either. A
/// chat that is not sandboxed, or in a clone, is told to use git, and nothing is committed.
/// **Alone only**: a call that runs anything beside it, or writes a file beside it, is refused
/// with the shape to retry ([`crate::dispatchguard::rider_refusal`], #3785), and an operator's
/// own `ask` or `deny` still wins. Every other `worktree` word still asks.
pub const WORKTREE_COMMIT_ALLOW: [&str; 1] = ["Bash(purlis worktree commit *)"];

/// The permission rules a Claude Code chat the app starts carries for a dispatch (V98b,
/// amending ADR 0064): the task, by each flag its line can start with, and its report.
/// **Consent is the dispatch grant**, which purlis asks the person for itself; this only stops
/// the harness asking beside it.
///
/// **Each spelling by name, and no bare trailing wildcard.** `purlis dispatch *` would also
/// allow every subcommand `dispatch` grows later, which nobody has ruled on: a new one is added
/// here by name when it lands. A flag-first line cannot reach a subcommand (the command's
/// arguments and its subcommands exclude each other), so these are the task and the report
/// and nothing else. `--long` (#3905) is a task too, one that reports progress with notes. An
/// operator's own `ask` or `deny` still wins, as for [`SMART_CLOSE_ALLOW`].
///
/// **A line may open with where the task works** (#3903): `--in worktree:<repo>` is the
/// spelling a chat whose workspace holds several clones is told to use, and a line that opens
/// with it is the same task, so it is pre-allowed by that flag too.
pub const DISPATCH_ALLOW: [&str; 6] = [
    "Bash(purlis dispatch --name *)",
    "Bash(purlis dispatch --to *)",
    "Bash(purlis dispatch --profile *)",
    "Bash(purlis dispatch --long *)",
    "Bash(purlis dispatch --in *)",
    "Bash(purlis dispatch report *)",
];

/// The permission rules a Claude Code chat the app starts carries for **what it asks after a
/// task it dispatched, and what a task sends the chat that asked** (#1441, #1442, D-T59-j8,
/// amending ADR 0064 under V98b): each subcommand by its own name, pinned, so a word added to
/// `purlis dispatch` later still asks until it is ruled in.
///
/// **Each reaches only what the app's own record lets its caller reach**
/// (`crate::dispatched::owned`, `crate::dispatchtalk::up`): `wait`, `cancel`, `tell` and
/// `answer` name a task the chat itself dispatched, and are refused for any other chat;
/// `list` lists those tasks, with or without its arguments (#3829); `read` reads what one of them said and ran (#1981, #2084);
/// `close` clears one that has finished, and is refused one the person typed in (#3785, ruled
/// 2026-10-29: tidying its own tasks is the chat's own); `note` and `ask` name nobody, and go
/// to the one chat that dispatched the caller. None starts a chat. `--wait` is the dispatch
/// itself, waited on: it is matched only where the flag comes first, and asked about
/// otherwise.
pub const DISPATCH_TASK_ALLOW: [&str; 12] = [
    "Bash(purlis dispatch --wait *)",
    "Bash(purlis dispatch wait *)",
    "Bash(purlis dispatch list)",
    "Bash(purlis dispatch list *)",
    "Bash(purlis dispatch read *)",
    "Bash(purlis dispatch cancel *)",
    "Bash(purlis dispatch tell *)",
    "Bash(purlis dispatch note *)",
    "Bash(purlis dispatch ask *)",
    "Bash(purlis dispatch answer *)",
    "Bash(purlis dispatch pass-on *)",
    "Bash(purlis dispatch close *)",
];

/// The permission rules a Claude Code chat the app starts carries for a handoff (#1444, on
/// V98b's terms): the handoff, by each flag its line can start with, and its report back
/// (`purlis handoff report …`). A handoff is a dispatch in handoff mode, and **consent is the
/// dispatch grant**: none for the chat's own persona, and for another the app asks the person
/// once, with the brief in front of them, and starts nothing until they allow it. This only
/// stops the harness asking beside that.
///
/// **Each spelling by name, and no bare trailing wildcard**, for [`DISPATCH_ALLOW`]'s reason
/// (D-T59-18): `purlis handoff *` would also allow whatever the command grows later. So the
/// spelling the purlis-handoff skill writes puts a flag first,
/// `purlis handoff --name "<task>" <workspace>`, and a line that starts with the workspace is
/// the harness's own to ask about, as any command it has no rule for is. A project that still
/// carries the `ask` rule an older `init` wrote keeps being asked until the `handoff-rule` fix
/// removes it, and an operator's own `ask` or `deny` still wins.
pub const HANDOFF_ALLOW: [&str; 6] = [
    "Bash(purlis handoff --name *)",
    "Bash(purlis handoff --report *)",
    "Bash(purlis handoff --persona *)",
    "Bash(purlis handoff --create *)",
    "Bash(purlis handoff --vision *)",
    "Bash(purlis handoff report *)",
];

/// Claude Code's `statusLine`, pointed at `charter statusline` — for THIS session only.
///
/// **This is how a chat's `ctx`/`cache` history gets written at all, and without it the app's
/// gauge is a renderer with nothing to render.** Claude Code hands `context_window` — the
/// context percentage and the cache numbers — to its `statusLine` command and to nothing
/// else: no hook payload carries them (charter ADR 0019, measured). `charter statusline`
/// is the command that writes them down (`usage::record`), on every render, whether or not
/// it draws anything. And since charter 0.57.0 (#895) nothing puts that command in a
/// session's settings any more, while the app arms only hooks — so, measured on 2026-09-22,
/// the operator's own plane had not had a turn recorded since 2026-09-04, and every chat the
/// app started ran with no gauge on any surface.
///
/// **What the chat SEES does not change by default.** Inside the app `charter statusline`
/// prints an empty line (ADR 0019 transposed, `purlis-cli/src/statusline.rs`), which is
/// the footer the app's chats were already meant to have — and ADR 0029's per-chat checkbox,
/// which sets `CHARTER_FOOTER=show`, draws charter's footer instead. That checkbox was a
/// switch on a command nothing invoked; this is what makes it one.
///
/// **It is armed only where the operator fills the line with nothing**, and that is the
/// operator's own ruling of 2026-09-22. `--settings` merges key by key and `statusLine` is one
/// key, so arming it over somebody's own command would stop theirs from running, silently, for
/// every chat the app starts — measured on 2.1.280, four cells, one launch each
/// ([`crate::footerclaim`], which holds the measurement and the rule). Where something else
/// fills it, charter arms nothing, leaves their configuration alone, and lets `doctor` say why
/// the gauge is dark. Nothing here wraps or chains their command: charter would then own its
/// failures and its latency, every turn.
///
/// **What it costs otherwise, said:** nothing is written to any file, their own `claude` in a
/// terminal is untouched, and a command costs one process per footer render — which Claude
/// Code runs at startup and once per submitted turn, not on a timer (measured: zero
/// invocations over thirty idle seconds).
fn status_line(binary: &std::path::Path) -> serde_json::Value {
    serde_json::json!({
        "type": "command",
        "command": format!(
            "{} statusline",
            crate::plugin::shell_quoted(&binary.display().to_string())
        ),
    })
}

#[cfg(test)]
mod tests;
