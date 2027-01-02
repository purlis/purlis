// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `charter mcp`: charter's MCP server over stdio (HP-7, Q15), the one action channel every
//! harness reaches the same way. Each harness adapter starts it for one chat
//! ([`purlis_core::chattools`] has how, and what each tool may do); nobody types it.
//!
//! **stdout is the protocol.** Nothing here prints: a tool's answer is the text it returns,
//! and a line on stdout that is not JSON-RPC would end the connection.
//!
//! **The chat's place is read at every call**, by the same ladder a `charter` command run in the
//! chat reads ([`crate::Here`]), so a tool reaches exactly what `charter … ` with no `-w`
//! reaches, and a `charter workspace use` in the chat moves both together.
//!
//! **A question waiting on the person is said to the app** (#1089), so the chat shows in needs
//! you while `ask_operator` waits, and leaves it once answered ([`Waiting`]). Claude Code says
//! it itself; for a harness with no notice of its own, this server says it.

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ElicitRequestParams,
    ElicitResult, ElicitationAction, ElicitationSchema, Implementation, InputRequest,
    InputRequests, InputRequiredResult, ListToolsResult, PaginatedRequestParams, ProtocolVersion,
    ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData, ServerHandler, ServiceExt};

use purlis_core::chattools;

/// The key an `ask_operator` answer comes back under, at protocol versions that ask by
/// returning `input_required` (SEP-2322).
const ANSWER: &str = "answer";

/// Serves the tools on stdin and stdout until the harness closes them.
pub fn serve(graded: bool) -> Result<u8, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("could not start the MCP server: {e}"))?;
    let waiting = std::sync::Arc::new(Waiting::of_this_chat());
    let server = Server {
        waiting: std::sync::Arc::clone(&waiting),
        graded,
    };
    let served = runtime.block_on(async {
        let running = server
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|e| format!("the MCP client did not start a session: {e}"))?;
        running
            .waiting()
            .await
            .map_err(|e| format!("the MCP session ended badly: {e}"))?;
        Ok(0)
    });
    // A question still open when the harness lets go is waited on by nobody.
    waiting.over();
    served
}

/// The server. It holds nothing of the chat's place: every call reads it afresh. It holds only
/// whether a question of its waits on the person ([`Waiting`]).
struct Server {
    waiting: std::sync::Arc<Waiting>,
    /// A grade's chat (SK-16): only the tools that only read are listed and answered
    /// ([`chattools::PRE_ALLOWED`]); none writes, dispatches, asks the person or drives a
    /// browser.
    graded: bool,
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                chattools::SERVER,
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(instructions())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        // The skill tools (SK-13), only where the project's skills reach this chat: the
        // `skill-studio` flag, or a project that requires them (#2784).
        let skills = skills_reach_here();
        let graded = self.graded;
        Ok(ListToolsResult::with_all_items(
            every_tool()
                .filter(|one| skills || !purlis_core::skilltools::is_one(one.name))
                .filter(|one| !graded || chattools::PRE_ALLOWED.contains(&one.name))
                .map(tool)
                .collect(),
        ))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        // Any call after a question asked by returning `input_required` is the harness back from
        // showing it: the retry that carries the answer, or a turn that went on without one.
        self.waiting.heard_again();
        let name = request.name.as_ref();
        // A grade's chat is answered the tools that only read, and nothing else (SK-16).
        if self.graded && !chattools::PRE_ALLOWED.contains(&name) {
            return Err(ErrorData::invalid_params(
                format!("purlis has no tool {name:?} for a grade's chat"),
                None,
            ));
        }
        // A browser tool (#2013): handed to the app, which decides and answers it, a
        // screenshot attached as an image.
        if purlis_core::browsertools::is_one(name) {
            let name = name.to_owned();
            let args = request.arguments.clone().unwrap_or_default();
            let (said, attached) =
                tokio::task::spawn_blocking(move || crate::browsing::tool(&name, &args))
                    .await
                    .unwrap_or_else(|e| {
                        (Err(purlis_core::caught::tool_failed_inside(e)), Vec::new())
                    });
            return Ok(done_with(said, attached));
        }
        // The theme specimen (#2330): handed to the app, which draws it in a hidden window of
        // its own, each picture attached as an image.
        if purlis_core::themepreview::is_one(name) {
            let args = request.arguments.clone().unwrap_or_default();
            let (said, attached) =
                tokio::task::spawn_blocking(move || crate::themepreview::tool(&args))
                    .await
                    .unwrap_or_else(|e| {
                        (Err(purlis_core::caught::tool_failed_inside(e)), Vec::new())
                    });
            return Ok(done_with(said, attached));
        }
        // The chat's own skills (SK-13): read, found or loaded, over its own skill set.
        if purlis_core::skilltools::is_one(name) && skills_reach_here() {
            let name = name.to_owned();
            let args = request.arguments.clone().unwrap_or_default();
            return Ok(done(blocking(move || skill_tool(&name, &args)).await));
        }
        // A proposed pin (#5963): the line `purlis artifact pin` sends in a chat, by the same
        // function. Nothing is pinned here; only the person pins it, in the window.
        if name == purlis_core::artifact::proposal::TOOL {
            let args = request.arguments.clone().unwrap_or_default();
            if let Some(why) = blocking(read_only_here).await.err() {
                return Ok(done(Err(format!("nothing was proposed: {why}"))));
            }
            return Ok(done(
                blocking(move || crate::brokered::propose_pin_tool(&args)).await,
            ));
        }
        // The read-only `purlis artifact` verbs' twins (#5978's review): the chat's own workspace,
        // read by the same functions the verbs print.
        if purlis_core::artifact::tools::is_one(name) {
            let name = name.to_owned();
            let args = request.arguments.clone().unwrap_or_default();
            return Ok(done(
                blocking(move || {
                    let here = crate::Here::read()?;
                    let ws = here.workspace(None)?;
                    purlis_core::artifact::tools::call(
                        ws.name(),
                        ws.dir(),
                        purlis_core::machine::config_root().as_deref(),
                        &name,
                        &args,
                    )
                })
                .await,
            ));
        }
        if !chattools::TOOLS.iter().any(|t| t.name == name) {
            return Err(ErrorData::invalid_params(
                format!("purlis has no tool {name:?}"),
                None,
            ));
        }
        let args = request.arguments.clone().unwrap_or_default();
        // Pointed at one of the chat's browsers (#2015): the app asks the person to take it
        // over, under Needs you, and answers at once; the harness's prompt asks nothing.
        if name == chattools::ASK_OPERATOR && purlis_core::browsertools::points_at_a_browser(&args)
        {
            return Ok(done(
                blocking(move || crate::browsing::needs_you(&args)).await,
            ));
        }
        if name == chattools::ASK_OPERATOR {
            return ask_operator(&request, &args, &context, &self.waiting).await;
        }
        // FR-24 (#1051): on a project this purlis cannot write, every tool that writes is
        // refused here, before it is run, whatever road it would write by; the read tools
        // answer. Read at every call: the project can be moved to a newer format mid-chat.
        if chattools::TOOLS
            .iter()
            .any(|t| t.name == name && !t.read_only)
            && let Some(why) = blocking(read_only_here).await.err()
        {
            return Ok(done(Err(format!("nothing was written: {why}"))));
        }
        if name == chattools::SESSION_RECORD {
            return Ok(done(blocking(move || session_record(&args)).await));
        }
        if name == chattools::PERSONA_REMEMBER {
            return Ok(done(blocking(move || persona_remember(&args)).await));
        }
        if name == chattools::WORKSPACE_VISION || name == chattools::WORKSPACE_SECTION {
            let name = name.to_owned();
            return Ok(done(blocking(move || workspace_write(&name, &args)).await));
        }
        if name == chattools::CHATS {
            return Ok(done(
                blocking(move || crate::whereworking::chats(&args)).await,
            ));
        }
        if name == chattools::PERSONA_WHERE {
            let (said, attached) = tokio::task::spawn_blocking(crate::whereworking::tool)
                .await
                .unwrap_or_else(|e| (Err(purlis_core::caught::tool_failed_inside(e)), Vec::new()));
            return Ok(done_with(said, attached));
        }
        if name == chattools::DISPATCH {
            return Ok(done(blocking(move || dispatch(&args)).await));
        }
        if name == chattools::WORKTREE_UPDATE {
            return Ok(done(
                blocking(move || {
                    let step = chattools::worktree_update_args(&args)?;
                    let folder = chattools::worktree_update_folder(&args)?;
                    crate::piece::update_by_the_app(&crate::Here::read()?, folder, &step)
                })
                .await,
            ));
        }
        if name == chattools::WORKTREE_REMOVE {
            return Ok(done(
                blocking(move || {
                    let (repo, piece, delete_branch) = chattools::worktree_remove_args(&args)?;
                    crate::piece::remove_by_the_app(
                        &crate::Here::read()?,
                        &repo,
                        &piece,
                        delete_branch,
                    )
                })
                .await,
            ));
        }
        // A Secret ask (#5072): the line `purlis secret ask` sends, by the same function.
        if name == chattools::SECRET_ASK {
            return Ok(done(blocking(move || crate::secret::ask_tool(&args)).await));
        }
        // What this chat says of a request's head (#10645): the app's to judge and record.
        if name == chattools::VOUCH {
            return Ok(done(blocking(move || crate::vouching::vouch(&args)).await));
        }
        // An ended task's branch, given to another task (#10674): the app's to judge and record.
        if name == chattools::WORKTREE_GIVE {
            return Ok(done(blocking(move || crate::giving::by_tool(&args)).await));
        }
        // The one tool that reads the forge (#6233): as this chat, on its own CLI login.
        if name == chattools::FORGE_MILESTONES {
            return Ok(done(blocking(move || forge_milestones(&args)).await));
        }
        if name == chattools::DISPATCH_LIST {
            return Ok(done(
                blocking(|| crate::dispatch::list().map_err(|why| in_the_chat(&why.for_a_tool())))
                    .await,
            ));
        }
        if name == chattools::DISPATCH_READ {
            return Ok(done(blocking(move || dispatch_read(&args)).await));
        }
        if name == chattools::DISPATCH_REPORT {
            return Ok(done(blocking(move || dispatch_report(&args)).await));
        }
        // Every other `purlis dispatch` subcommand, as a tool (#3786): the command's own
        // function, so the tool and the command cannot answer one ask two ways.
        if let Some(run) = task_tool(name) {
            return Ok(done(
                blocking(move || run(&args).map_err(|why| in_the_chat(&why.for_a_tool()))).await,
            ));
        }
        let name = name.to_owned();
        Ok(done(
            blocking(move || {
                let here = crate::Here::read()?;
                let place = here.place(None);
                chattools::call(
                    here.plane.root(),
                    &place,
                    &name,
                    &args,
                    jiff::Zoned::now().datetime(),
                )
            })
            .await,
        ))
    }
}

/// **[`chattools::FORGE_MILESTONES`] for the chat this server serves**, asked as
/// `Caller::mcp(<chat>)`: ADR 0070's route sends it on the chat's own `gh` login, and refuses it
/// where that login was imported as the person's. Never the person's sign-in.
fn forge_milestones(args: &serde_json::Map<String, serde_json::Value>) -> Result<String, String> {
    let here = crate::Here::read()?;
    let place = here.place(None);
    let chat = std::env::var(purlis_core::hookwire::CHAT_ENV).unwrap_or_default();
    chattools::forge_milestones(here.plane.root(), &place, args, &chat, &|repo| {
        repo.backend()
    })
}

/// Whether the project's skills reach this chat ([`purlis_core::skills::reach_chats_here`]): the
/// skill tools are listed and answered only then. Outside a plane, as the flag says.
fn skills_reach_here() -> bool {
    match crate::Here::read() {
        Ok(here) => purlis_core::skills::reach_chats_here(here.plane.root()),
        Err(_) => purlis_core::skills::studio_on_here(),
    }
}

/// **Every tool this server can list**, before a chat's place narrows it: the skill tools reach
/// only where skills do, and a grade's chat lists only the ones that read. The shipped skills
/// are held to it, so a skill never names a tool no chat is handed (#5721). It is the one tool
/// catalogue's ([`purlis_core::catalogue`]), whose read-only entries are also page queries.
pub(crate) fn every_tool() -> impl Iterator<Item = &'static chattools::Tool> {
    purlis_core::catalogue::every_tool()
}

/// The first line of [`instructions`], the same for every chat.
pub(crate) const INSTRUCTIONS: &str = "purlis's tools for this chat: the todos, memory, session \
     records and changes of the workspace it works in, a question for the person, a real \
     browser the person watches (the browser_ tools), and the theme specimen (theme_preview).";

/// What an `ask_operator` call can return to the chat, besides the answer itself.
const CANNOT_ASK: &str =
    "this harness cannot ask the person through MCP; ask in your reply instead";
const NOT_ASKED: &str = "the person could not be asked";
const ANSWERED_PREFIX: &str = "The person answered:";
const NO_ANSWER: &str = "the person accepted but gave no answer";
const DECLINED: &str = "The person declined to answer.";
const DISMISSED: &str = "The person dismissed the question.";
/// Every text an `ask_operator` call returns in purlis's own words, for the vocabulary test.
#[cfg(test)]
pub(crate) const ASK_RESULTS: [&str; 6] = [
    CANNOT_ASK,
    NOT_ASKED,
    ANSWERED_PREFIX,
    NO_ANSWER,
    DECLINED,
    DISMISSED,
];

/// What the server tells the harness it is for: its tools, and the one line about its skills
/// ([`purlis_core::skilltools::briefing`]): how they are reached on the `Mcp` route, and on a
/// route that hands them, what to do with one the harness does not know.
fn instructions() -> String {
    let mut said = INSTRUCTIONS.to_owned();
    if let Ok(here) = crate::Here::read()
        && purlis_core::skills::reach_chats_here(here.plane.root())
        && let Some(line) = purlis_core::skilltools::briefing(route_here(&here))
    {
        said.push_str("\n\n");
        said.push_str(line);
    }
    said
}

/// The chat's harness, by the word the app named it with.
fn this_harness() -> Option<String> {
    purlis_core::hookwire::chat_harness(&purlis_core::envvar::var)
}

/// The set's folder this chat's harness was handed the plane's skills in, where the app named
/// one ([`purlis_core::skills::HANDED_ENV`]).
fn handed_here() -> Option<std::path::PathBuf> {
    purlis_core::envvar::var(purlis_core::skills::HANDED_ENV)
        .filter(|folder| !folder.is_empty())
        .map(std::path::PathBuf::from)
        .filter(|folder| folder.is_absolute())
}

/// The route this chat's skills take, by its harness and the project's harness declarations.
fn route_here(here: &crate::Here) -> Option<purlis_core::skills::Route> {
    purlis_core::skills::route_of(
        this_harness().as_deref(),
        &purlis_core::harness_declaration::read(here.plane.root()),
    )
}

/// One of the skill tools, for the chat where it works now; a load's run is opened as a hook
/// opens one ([`purlis_core::skilltools::start_run`]).
fn skill_tool(
    name: &str,
    args: &serde_json::Map<String, serde_json::Value>,
) -> Result<String, String> {
    let here = crate::Here::read()?;
    let workspace = here.workspace_if_any(None);
    let persona = here.active_persona(None);
    let harness = this_harness();
    let built_in = purlis_core::skills::built_in_here();
    let handed = handed_here();
    let chat = purlis_core::skilltools::Asking {
        plane: here.plane.root(),
        workspace: workspace.as_deref(),
        persona: persona.as_deref(),
        harness: harness.as_deref(),
        route: route_here(&here),
        built_in: built_in.as_deref(),
        handed: handed.as_deref(),
    };
    purlis_core::skilltools::call(&chat, name, args, &|skill| {
        crate::hooks::with_hook("", None, |hook| {
            purlis_core::skilltools::start_run(hook, skill);
        });
    })
}

/// `Err` with why, where the project this chat works in is one this purlis cannot write
/// (FR-24); `Ok` where it can, or where no project is found (each tool then says so itself).
fn read_only_here() -> Result<String, String> {
    let Ok(here) = crate::Here::read() else {
        return Ok(String::new());
    };
    match purlis_core::compat::read(here.plane.root()) {
        purlis_core::compat::Compat::ReadOnly(why) => Err(why.to_string()),
        purlis_core::compat::Compat::Writable => Ok(String::new()),
    }
}

/// `body`, off the runtime's one thread, so its file I/O never stalls a question in flight,
/// and with a panic answered as a tool error rather than a call that never returns. (A release
/// build aborts on a panic, so there the server ends and the harness says so; it still never
/// hangs.)
async fn blocking(
    body: impl FnOnce() -> Result<String, String> + Send + 'static,
) -> Result<String, String> {
    tokio::task::spawn_blocking(body)
        .await
        .unwrap_or_else(|e| Err(purlis_core::caught::tool_failed_inside(e)))
}

/// `session_record`: the one operation `purlis session record` run in the chat performs
/// ([`crate::session::write`]), so the app that started the chat writes it over the chat's hook
/// socket where it can, and this server writes it where it cannot (#1332). Answered with what
/// the command prints: the record, then what becomes of the chat.
fn session_record(args: &serde_json::Map<String, serde_json::Value>) -> Result<String, String> {
    let (title, body, pieces) = chattools::record_args(args)?;
    let here = crate::Here::read()?;
    // Outside the sandbox: in a chat the app started, never written here (#1408).
    purlis_core::sessionrecord::check(&title, &body)
        .map_err(|why| format!("nothing was written: {why}"))?;
    match crate::session::write(&here, &title, &body, &pieces, None, None, true) {
        Ok(saved) => {
            let mut said = vec![format!("Session record → {}", saved.shown)];
            said.extend(saved.warnings);
            said.push(saved.ends);
            Ok(said.join("\n"))
        }
        Err(crate::session::NotWritten::Refused(why) | crate::session::NotWritten::Failed(why)) => {
            Err(format!("nothing was written: {why}"))
        }
    }
}

/// `persona_remember`: the one operation `purlis persona remember` run in the chat performs, so
/// the app that started the chat writes it (a brokered write, #1333). Answered with what the
/// command says.
///
/// **This server runs outside the chat's sandbox, so in a chat the app started it never writes
/// itself.** It writes only where there is no app that could have: no chat, or an app that has
/// gone. A server handed no connection to the app, an app that dropped the ask, or one that did
/// not answer, is refused in a sentence: a write made here would be one no
/// sandbox bounds, no rate holds and the trace does not credit.
fn persona_remember(args: &serde_json::Map<String, serde_json::Value>) -> Result<String, String> {
    use crate::brokered::Forwarded;
    let (text, title, shared) = chattools::persona_remember_args(args)?;
    let write = purlis_core::brokered::Write::PersonaRemember {
        text: text.clone(),
        title: title.clone(),
        shared,
    };
    write.check()?;
    // Whose memory it is first: an entry of the project's allowlist may be for one persona's.
    let here = crate::Here::read()?;
    let shared_memory = purlis_core::contain::SHARED_PERSONA;
    let owner = if shared {
        Some(shared_memory.to_owned())
    } else {
        here.active_persona(None)
    };
    // Before anything is written, by the app or here.
    let warned = purlis_core::writecheck::before_a_tool_writes(
        here.plane.root(),
        purlis_core::enforcement::this_chat().as_deref(),
        &format!(
            "personas/{}/memory",
            owner.as_deref().unwrap_or(shared_memory)
        ),
        // The text first, so a line said is the text's own.
        &[text.as_str(), title.as_deref().unwrap_or_default()].join("\n"),
    )?;
    let said = |path: &str| {
        purlis_core::writecheck::with(
            format!(
                "Remembered ({}persistent) → {path}",
                if shared { "shared " } else { "" }
            ),
            warned.clone(),
        )
    };
    match crate::brokered::forwarded(write) {
        Forwarded::Written { path, .. } => Ok(said(&path)),
        Forwarded::Refused(why) | Forwarded::Unsure(why) => {
            Err(format!("nothing was written: {why}"))
        }
        Forwarded::NotTaken(not) if !not.may_write_outside() => Err(format!(
            "nothing was written: {}",
            not.refusal("purlis persona remember <persona> \"<fact>\"")
        )),
        Forwarded::NotTaken(_) => {
            let root = here.plane.root();
            if let purlis_core::compat::Compat::ReadOnly(why) = purlis_core::compat::read(root) {
                return Err(format!("nothing was written: {why}"));
            }
            let owner = owner.ok_or_else(|| {
                "this chat runs as no persona, so it has no persona memory of its own: \
                 remember it with shared, or in its workspace with memory_add"
                    .to_owned()
            })?;
            let path = purlis_core::brokered::remember_persona(
                root,
                &owner,
                &text,
                title.as_deref(),
                jiff::Zoned::now().datetime(),
            )?;
            Ok(said(&crate::voice::rel(root, &path)))
        }
    }
}

/// `workspace_vision` and `workspace_section`: the vision, or one entry of a section, of this
/// chat's workspace's `workspace.md`, which the app that started the chat writes (a brokered
/// write, #1384), as it does [`persona_remember`]'s, on the same terms: this server writes it
/// itself only where no app could have.
fn workspace_write(
    tool: &str,
    args: &serde_json::Map<String, serde_json::Value>,
) -> Result<String, String> {
    use crate::brokered::Forwarded;
    use purlis_core::brokered::Write;
    let write = chattools::workspace_write(tool, args)?;
    write.check()?;
    let said = |to: &str, path: &str| match &write {
        Write::WorkspaceSection { section, .. } => {
            format!("Added to ## {} of '{to}' → {path}", section.header())
        }
        _ => format!("Vision set for '{to}' → {path}"),
    };
    match crate::brokered::forwarded(write.clone()) {
        Forwarded::Written { to, path } => Ok(said(&to, &path)),
        Forwarded::Refused(why) | Forwarded::Unsure(why) => {
            Err(format!("nothing was written: {why}"))
        }
        Forwarded::NotTaken(not) if !not.may_write_outside() => {
            let instead = match &write {
                Write::WorkspaceVision { .. } => not.refusal("purlis workspace vision \"<text>\""),
                // No command writes a section (D-1384-5, in #1593's "Decided in
                // implementation"), and a chat in a clone is refused the file by its sandbox (ADR
                // 0067 §2), so the edit is not the only way named (#1598).
                _ => format!(
                    "{}: edit workspace.md to add it, or ask the person to",
                    not.why()
                ),
            };
            Err(format!("nothing was written: {instead}"))
        }
        Forwarded::NotTaken(_) => {
            let here = crate::Here::read()?;
            let root = here.plane.root();
            if let purlis_core::compat::Compat::ReadOnly(why) = purlis_core::compat::read(root) {
                return Err(format!("nothing was written: {why}"));
            }
            let place = here.place(None);
            let written = match &write {
                Write::WorkspaceVision { text } => {
                    purlis_core::brokered::set_vision(root, &place, "this chat", text)?
                }
                Write::WorkspaceSection { section, text } => purlis_core::brokered::add_to_section(
                    root,
                    &place,
                    "this chat",
                    *section,
                    text,
                )?,
                _ => return Err(format!("{tool} is not a workspace.md tool")),
            };
            Ok(said(&written.to, &written.path))
        }
    }
}

/// `dispatch`: the one operation `purlis dispatch` run in the chat performs
/// ([`crate::dispatch::send`]), so the app that started the chat decides and starts the persona
/// chat (#1436). Answered with what the command prints; a refusal is a tool error.
///
/// **Only the app starts a chat**, so where this server has no connection to it (it was handed
/// no [`chattools::CONNECTION_ENV`]) nothing is started, and the answer says to run the command
/// in the chat.
fn dispatch(args: &serde_json::Map<String, serde_json::Value>) -> Result<String, String> {
    let (to, name, brief) = chattools::dispatch_args(args)?;
    let profile = chattools::dispatch_profile(args)?;
    let waits = chattools::dispatch_waits(args)?;
    let place = chattools::dispatch_place(args)?;
    let long = chattools::dispatch_long(args)?;
    let (pool, this_machine) = chattools::dispatch_runs_on(args)?;
    let here = crate::Here::read()?;
    crate::dispatch::send(
        &here,
        to.as_deref(),
        &name,
        &brief,
        &crate::dispatch::Options {
            profile: profile.as_deref(),
            place: place.as_deref(),
            long,
            runs_on: crate::dispatch::RunsOn {
                pool: pool.as_deref(),
                this_machine,
            },
        },
        waits,
    )
    .map_err(|why| in_the_chat(&why))
}

/// `dispatch_read` (#2084): what task `chat` said last and the commands it ran, as
/// `purlis dispatch read` prints it ([`crate::dispatch::read`]).
fn dispatch_read(args: &serde_json::Map<String, serde_json::Value>) -> Result<String, String> {
    let chat = chattools::dispatch_read_args(args)?;
    crate::dispatch::read(chat).map_err(|why| in_the_chat(&why.for_a_tool()))
}

/// `dispatch_report`: the one operation `purlis dispatch report` performs
/// ([`crate::dispatch::report`]).
fn dispatch_report(args: &serde_json::Map<String, serde_json::Value>) -> Result<String, String> {
    let (outcome, text, changed) = chattools::dispatch_report_args(args)?;
    crate::dispatch::report(&outcome, &text, changed.as_deref())
        .map_err(|why| in_the_chat(&why.for_a_tool()))
}

/// What a tool about the chat's own tasks, or a task's to its asker, runs (#3786): the
/// function the matching `purlis dispatch` subcommand runs, with the tool's arguments.
type TaskTool =
    fn(&serde_json::Map<String, serde_json::Value>) -> Result<String, crate::clierror::CliError>;

/// The [`TaskTool`] named `name`, or `None` for any other tool.
fn task_tool(name: &str) -> Option<TaskTool> {
    use crate::dispatch;
    use chattools::{dispatch_task, dispatch_text, dispatch_wait_seconds};
    let run: TaskTool = match name {
        chattools::DISPATCH_WAIT => |args| {
            dispatch::wait(
                dispatch_task(args, chattools::DISPATCH_WAIT)?,
                dispatch_wait_seconds(args)?,
            )
        },
        // `all` sends it to every task still working (#3904), and then names no `chat`.
        chattools::DISPATCH_TELL => |args| {
            let text = dispatch_text(args, "text", chattools::DISPATCH_TELL)?;
            if chattools::dispatch_flag(args, "all", chattools::DISPATCH_TELL)? {
                return dispatch::tell_all(dispatch::Via::Tool, &text);
            }
            dispatch::tell(
                dispatch::Via::Tool,
                dispatch_task(args, chattools::DISPATCH_TELL)?,
                &text,
            )
        },
        chattools::DISPATCH_ANSWER => |args| {
            dispatch::answer(
                dispatch::Via::Tool,
                dispatch_task(args, chattools::DISPATCH_ANSWER)?,
                &dispatch_text(args, "text", chattools::DISPATCH_ANSWER)?,
            )
        },
        chattools::DISPATCH_PASS_ON => |args| {
            let note = match args.get("note") {
                None => None,
                Some(_) => Some(dispatch_text(args, "note", chattools::DISPATCH_PASS_ON)?),
            };
            dispatch::pass_on(
                dispatch_task(args, chattools::DISPATCH_PASS_ON)?,
                note.as_deref(),
            )
        },
        // `waiting` names a task of this chat's waiting on a question about the sandbox, which
        // has no chat number yet (#9940); `chat` every other task.
        chattools::DISPATCH_CANCEL => |args| match chattools::dispatch_waiting_task(args)? {
            Some(waiting) => dispatch::cancel_waiting(waiting),
            None => dispatch::cancel(dispatch_task(args, chattools::DISPATCH_CANCEL)?),
        },
        chattools::DISPATCH_CLOSE => {
            |args| dispatch::close(dispatch_task(args, chattools::DISPATCH_CLOSE)?)
        }
        // `ack` acknowledges an instruction (#3904), and `waiting` declares a wait (#9559): with
        // either, `text` may be left out.
        chattools::DISPATCH_NOTE => |args| {
            let ack = chattools::dispatch_ack(args)?;
            let waiting = chattools::dispatch_waiting(args)?;
            let text = match (args.get("text"), ack, &waiting) {
                (None, Some(_), _) | (None, _, Some(_)) => None,
                _ => Some(dispatch_text(args, "text", chattools::DISPATCH_NOTE)?),
            };
            dispatch::note(dispatch::Via::Tool, text.as_deref(), ack, waiting)
        },
        chattools::DISPATCH_ASK => |args| {
            dispatch::ask(
                dispatch::Via::Tool,
                &dispatch_text(args, "question", chattools::DISPATCH_ASK)?,
                dispatch_wait_seconds(args)?,
            )
        },
        _ => return None,
    };
    Some(run)
}

/// `why`, with where to go when this server was handed no connection to the app.
fn dispatch_tools_have_no_connection() -> bool {
    purlis_core::envvar::var_os(purlis_core::hookwire::SOCKET_ENV)
        .filter(|socket| !socket.is_empty())
        .is_none()
}

fn in_the_chat(why: &str) -> String {
    if dispatch_tools_have_no_connection() {
        format!(
            "{why} This harness hands purlis's tools no connection to the app: run `purlis \
             dispatch` in the chat instead."
        )
    } else {
        why.to_owned()
    }
}

fn tool(spec: &chattools::Tool) -> Tool {
    let schema = match (spec.schema)() {
        serde_json::Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    let mut annotations = ToolAnnotations::new();
    annotations.read_only_hint = Some(spec.read_only);
    Tool::new(spec.name, spec.description, schema).with_annotations(annotations)
}

/// A tool's answer, or its refusal as an error the model reads.
fn done(answered: Result<String, String>) -> CallToolResponse {
    done_with(answered, Vec::new())
}

/// [`done`], with what the app attached to its answer after the text (#1996): an image as an
/// image, anything else as an embedded resource of its media type, each base64 as MCP carries
/// bytes.
fn done_with(
    answered: Result<String, String>,
    attached: Vec<purlis_core::hookwire::framed::Attached>,
) -> CallToolResponse {
    let (ok, text) = match answered {
        Ok(text) => (true, text),
        Err(why) => (false, why),
    };
    let mut content = vec![ContentBlock::text(text)];
    for (n, one) in attached.into_iter().enumerate() {
        let data = one.base64();
        content.push(if one.media_type.starts_with("image/") {
            ContentBlock::image(data, one.media_type)
        } else {
            ContentBlock::resource(rmcp::model::ResourceContents::BlobResourceContents {
                uri: format!("purlis:attached/{}", n + 1),
                mime_type: Some(one.media_type),
                blob: data,
                meta: None,
            })
        });
    }
    if ok {
        CallToolResult::success(content)
    } else {
        CallToolResult::error(content)
    }
    .into()
}

/// The question, put to the person through the harness's own prompt: an elicitation, which the
/// harness shows to the person and the model never answers. From protocol 2026-07-28 it is asked
/// by returning `input_required` and read from the retried call (SEP-2322); before it, by a
/// request sent while the call is in flight.
///
/// **The wait is said to the app only once the question really goes to the person** ([`Waiting`]):
/// never for a question refused or a harness that cannot ask, and its end on every way out.
async fn ask_operator(
    request: &CallToolRequestParams,
    args: &serde_json::Map<String, serde_json::Value>,
    context: &RequestContext<RoleServer>,
    waiting: &Waiting,
) -> Result<CallToolResponse, ErrorData> {
    let question = match chattools::question(args) {
        Ok(question) => question,
        Err(why) => return Ok(done(Err(why))),
    };
    // A task's plain question takes the task's route (#4555, ADR 0107), by the app's own
    // record of the chat. A browser takeover never comes here, and any other chat, or an app
    // that does not answer, goes on as it always did. Not on a retried call: that one holds
    // the person's answer.
    if request.input_responses.is_none() {
        let asked = question.clone();
        let routed = tokio::task::spawn_blocking(move || crate::dispatch::ask_routed(&asked))
            .await
            .ok()
            .flatten();
        if let Some(answered) = routed {
            return Ok(done(answered));
        }
    }
    let state = chattools::question_state(&question);
    if let Some(answer) = request
        .input_responses
        .as_ref()
        .and_then(|responses| responses.get(ANSWER))
    {
        // An answer is read back only for the question it answers.
        if request.request_state.as_deref() != Some(state.as_str()) {
            return Ok(done(Err(
                "this answer was given to another question, so it was not read; ask again"
                    .to_owned(),
            )));
        }
        let answered = serde_json::from_value::<ElicitResult>(answer.clone())
            .map_err(|e| format!("the harness answered in a shape purlis cannot read: {e}"))
            .and_then(said);
        return Ok(done(answered));
    }
    let params = ElicitRequestParams::FormElicitationParams {
        meta: None,
        message: chattools::asked(&question),
        requested_schema: answer_schema(),
    };
    let asks_by_returning = context
        .protocol_version()
        .is_some_and(|v| v.as_str() >= ProtocolVersion::V_2026_07_28.as_str());
    // A 2026-07-28 harness says what it can do on each request; an older one said it once, at
    // `initialize`.
    let can_ask = if asks_by_returning {
        context
            .meta
            .client_capabilities()
            .and_then(|capabilities| capabilities.elicitation)
            .is_some_and(|elicitation| elicitation.form.is_some() || elicitation.url.is_none())
    } else {
        context
            .peer
            .supported_elicitation_modes()
            .contains(&rmcp::service::ElicitationMode::Form)
    };
    if !can_ask {
        return Ok(done(Err(CANNOT_ASK.to_owned())));
    }
    if asks_by_returning {
        let mut requests = InputRequests::new();
        requests.insert(
            ANSWER.to_owned(),
            InputRequest::Elicitation(rmcp::model::ElicitRequest::new(params)),
        );
        waiting.returned(&question);
        return Ok(InputRequiredResult::new(Some(requests), Some(state)).into());
    }
    // Held until the answer is read, the harness errs, or the call is dropped: each ends the wait.
    let _asked = waiting.asks(&question);
    let answered = context
        .peer
        .create_elicitation_with_timeout(params, None)
        .await
        .map_err(|e| format!("{NOT_ASKED}: {e}"))
        .and_then(said);
    Ok(done(answered))
}

/// The `notification_type` this server says a question waits on the person under (D-1089-2):
/// what it is, a form an MCP server asked the harness to show, in the word Claude Code says of
/// the same form, which the app reads as `Prompt::Form`. Not `question`: the app takes a
/// question's answer from the chat moving on, never from a notice, so a question said here
/// would stand past its answer.
const ASKS: &str = "elicitation_dialog";

/// The `notification_type` it says the form was answered under, as Claude Code says it of the
/// same form: the app reads it as the form answered, and the chat back at work.
const ANSWERED: &str = "elicitation_complete";

/// **Whether the chat's harness says an `ask_operator` wait itself** (#1089, D-1089-1), so this
/// server must not say it again. Read from the harness the app put into the chat's environment
/// ([`purlis_core::hookwire::HARNESS_ENV`]), the one the permission hook reads too, and never
/// from anything the chat or the harness says over MCP.
///
/// - **Claude Code says it**, as `Notification` `elicitation_dialog` and then
///   `elicitation_complete` for an MCP server's form, so the server is silent there. A chat with
///   no harness named is read as Claude Code, as the permission hook reads it.
/// - **Codex and opencode have no such notice**, so the server says it.
/// - **A harness purlis does not know** is left to say nothing: the question still asks in its
///   pane, and a wait said for a harness unmeasured could be said twice.
fn says_its_own_wait(harness: Option<&str>) -> bool {
    !matches!(
        purlis_core::harness::hooked::Source::of_harness(harness),
        Some(
            purlis_core::harness::hooked::Source::Codex
                | purlis_core::harness::hooked::Source::Opencode
        )
    )
}

/// The report of a question that now waits on the person (`waits`) or no longer does, as the
/// chat's hooks would make it, read from `env`; none where the harness says it itself or no
/// chat of the app's runs this server. It carries no word of the question: only the kind.
fn wait_report(
    waits: bool,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<purlis_core::hookwire::Report> {
    if says_its_own_wait(purlis_core::hookwire::chat_harness(env).as_deref()) {
        return None;
    }
    let kind = if waits { ASKS } else { ANSWERED };
    crate::permission::notification(kind, &serde_json::Value::Null, env)
}

/// What of this server's questions waits on the person now.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Open {
    /// Questions asked by a request in flight (before protocol 2026-07-28), each until its
    /// answer is read or its call ends.
    in_flight: usize,
    /// A question asked by returning `input_required`, until the harness calls again.
    returned: bool,
}

impl Open {
    fn waits(self) -> bool {
        self.in_flight > 0 || self.returned
    }
}

/// **Whether a question of this server's waits on the person, said to the app as it moves**
/// (#1089): the wait once, when the first question goes out, and its end once, when the last is
/// answered or let go.
///
/// **It never says a wait the person does not have.** A chat that could make itself look as if
/// it waits on the person would hold off what purlis does only to a chat that does not (a
/// stop's turn to report, a line typed into its pane), so:
///
/// - the wait is said only as a question goes to the harness to show, never for one refused,
///   nor where the harness cannot ask;
/// - its end is said on every way out: the answer read, the harness erring, the call dropped
///   ([`Asked`]'s drop), the harness's next call after a question it was handed to show, and
///   the session's end ([`Waiting::over`]);
/// - what is said carries no word of the question, and is judged by the app as any hook of the
///   chat's is: its token, and the conversation it names, which a server cannot name for a
///   chat its harness has already spoken in (ADR 0024), so the app takes it only where it may.
struct Waiting {
    open: std::sync::Mutex<Open>,
    /// Says the wait (`true`) or its end (`false`).
    tell: Box<dyn Fn(bool) + Send + Sync>,
    /// Says the words of the question that goes to the person (#4710), or, with none, that
    /// nothing of this server's waits on them any more: for every harness, Claude Code's
    /// included, whose own notice of the form says no word of it.
    words: SaysWords,
}

impl Waiting {
    /// For the chat this server runs in: said on the chat's hook socket, best effort.
    fn of_this_chat() -> Self {
        Self::telling_words(Box::new(tell_the_app), Box::new(say_the_question))
    }

    #[cfg(test)]
    fn telling(tell: Box<dyn Fn(bool) + Send + Sync>) -> Self {
        Self::telling_words(tell, Box::new(|_| {}))
    }

    fn telling_words(tell: Box<dyn Fn(bool) + Send + Sync>, words: SaysWords) -> Self {
        Self {
            open: std::sync::Mutex::new(Open::default()),
            tell,
            words,
        }
    }

    /// `change`, and the app told where it moved whether anything waits.
    fn moved(&self, change: impl FnOnce(&mut Open)) {
        let (was, is) = {
            let mut open = self
                .open
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let was = open.waits();
            change(&mut open);
            (was, open.waits())
        };
        if was != is {
            (self.tell)(is);
            if !is {
                (self.words)(None);
            }
        }
    }

    /// A question, `question`, goes to the person on a request in flight, until the guard is
    /// dropped. Its words are said first, so the app holds them as its wait begins.
    fn asks(&self, question: &str) -> Asked<'_> {
        (self.words)(Some(question));
        self.moved(|open| open.in_flight += 1);
        Asked(self)
    }

    /// A question, `question`, was handed to the harness to show, by returning
    /// `input_required`.
    fn returned(&self, question: &str) {
        (self.words)(Some(question));
        self.moved(|open| open.returned = true);
    }

    /// The harness called again: a question it was handed to show is behind it.
    fn heard_again(&self) {
        self.moved(|open| open.returned = false);
    }

    /// The session is over: nothing of it waits.
    fn over(&self) {
        self.moved(|open| *open = Open::default());
    }
}

/// What says a question's words to the app, or with none their end (#4710).
type SaysWords = Box<dyn Fn(Option<&str>) + Send + Sync>;

/// One question in flight; dropping it ends its wait.
struct Asked<'a>(&'a Waiting);

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        self.0
            .moved(|open| open.in_flight = open.in_flight.saturating_sub(1));
    }
}

/// Says the wait or its end on the chat's hook socket, where this server was handed one. A
/// server with no socket says nothing, and the question still asks.
fn tell_the_app(waits: bool) {
    use purlis_core::hookwire;
    let Some(socket) = purlis_core::envvar::var_os(hookwire::SOCKET_ENV).filter(|s| !s.is_empty())
    else {
        return;
    };
    let Some(report) = wait_report(waits, &|name| purlis_core::envvar::var(name)) else {
        return;
    };
    // Best effort, as every report is: the question asks in the pane either way.
    let _ = hookwire::deliver_report(
        std::path::Path::new(&socket),
        hookwire::ChatToken::from_env().as_ref(),
        &report,
    );
}

/// **The line that tells the app the question this server asks the person** (#4710), or with
/// none that it waits on them no more, for the chat read from `env`; none where no chat of the
/// app's runs this server. Its words are masked and bounded
/// ([`purlis_core::hookwire::Output::asking`]) before they leave, and again in the app.
/// A turn's output: heard by the app only from the run the chat adopted, and never recorded.
fn question_line(
    question: Option<&str>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<purlis_core::hookwire::TurnOutput> {
    use purlis_core::hookwire;
    let chat = env(hookwire::CHAT_ENV)?.parse().ok()?;
    let turn_output = match question {
        Some(question) => hookwire::Output::asking(question),
        None => hookwire::Output::Asked,
    };
    Some(hookwire::TurnOutput {
        chat,
        turn_output,
        speaker: hookwire::Speaker::read("{}", env),
    })
}

/// Says the question's words, or their end, on the chat's hook socket, best effort: the
/// question asks in the pane either way, shown there by its kind alone.
fn say_the_question(question: Option<&str>) {
    use purlis_core::hookwire;
    let Some(socket) = purlis_core::envvar::var_os(hookwire::SOCKET_ENV).filter(|s| !s.is_empty())
    else {
        return;
    };
    let Some(line) = question_line(question, &|name| purlis_core::envvar::var(name)) else {
        return;
    };
    let _ = hookwire::tell_turn_output(
        std::path::Path::new(&socket),
        hookwire::ChatToken::from_env().as_ref(),
        &line,
    );
}

/// What the person's answer says, as the chat reads it.
fn said(result: ElicitResult) -> Result<String, String> {
    match result.action {
        ElicitationAction::Accept => result
            .content
            .as_ref()
            .and_then(|content| content.get(ANSWER))
            .and_then(serde_json::Value::as_str)
            .map(|answer| format!("{ANSWERED_PREFIX} {answer}"))
            .ok_or_else(|| NO_ANSWER.to_owned()),
        ElicitationAction::Decline => Ok(DECLINED.to_owned()),
        ElicitationAction::Cancel => Ok(DISMISSED.to_owned()),
        _ => Err("the harness answered in a way purlis does not know".to_owned()),
    }
}

/// One line of text, the operator's answer.
fn answer_schema() -> ElicitationSchema {
    serde_json::from_value(serde_json::json!({
        "type": "object",
        "properties": { ANSWER: {
            "type": "string",
            "title": "Your answer",
            "description": chattools::NO_SECRET_HERE,
        } },
        "required": [ANSWER],
    }))
    .expect("a fixed schema")
}

#[cfg(test)]
mod tests;
