// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Every command that writes a Project or Workspace setting asks for the calling window, and
//! no other command that names a project is left unlisted (#10003).

/// **Every command that writes a Project or Workspace setting** (#10003), with the source file
/// it is defined in: each takes the calling window and asks
/// [`written_from`](super::written_from) first, and none is served over the session link
/// (`purlis_session_protocol::ui::window_only`). The tests below
/// fail when one of them lacks the check, and when a command of the app that names a project
/// is neither here nor in [`NOT_SETTINGS_WRITES`].
const WINDOW_CHECKED_WRITES: &[(&str, &str)] = &[
    ("settings.rs", "save_project_settings"),
    ("settings.rs", "move_project_settings"),
    ("settings.rs", "add_project_forge"),
    ("settings.rs", "remove_project_forge"),
    ("settings.rs", "add_project_profile"),
    ("settings.rs", "remove_project_profile"),
    ("settings.rs", "rename_project_profile"),
    ("settings.rs", "add_sandbox_host"),
    ("settings.rs", "remove_sandbox_host"),
    ("settings.rs", "confirm_sandbox_host"),
    ("settings.rs", "save_workspace_settings"),
    ("sandboxing.rs", "revoke_sandbox_grant"),
    ("personas.rs", "persona_set_profile"),
    ("extensions.rs", "theme_choose"),
    ("extensions.rs", "theme_levels_adopt"),
    ("themegallery.rs", "theme_choose_option"),
    ("dockerpools.rs", "set_project_chats_run_on"),
    ("dockerpools.rs", "set_chats_run_on"),
    ("dockerpools.rs", "follow_project_chats_run_on"),
    ("dockerpools.rs", "set_send_leaves_out"),
    ("dockerpools.rs", "set_send_from_forge"),
    // #10267: the project's forge token on a machine without Docker, which its chats there push
    // with.
    ("hostforge.rs", "give_native_host_forge_token"),
    ("hostforge.rs", "revoke_native_host_forge_token"),
    ("saving.rs", "choose_plane_mode"),
    ("hibernation.rs", "set_hibernate_after"),
    ("chatcard.rs", "set_task_screens"),
    ("sandboxing.rs", "list_grantable_folder"),
    ("sandboxing.rs", "unlist_grantable_folder"),
    ("yoursandbox.rs", "confirm_sandbox_level"),
    // #10336: and the move of one of the project's plain-file vaults into the keychain, which
    // only that page offers.
    ("yoursandbox.rs", "move_vault_to_keychain"),
    // #10038: the Skill studio's and the Files tree's writes at project or workspace level.
    ("skillchange.rs", "skill_budget_set"),
    ("skillchange.rs", "skill_router_choose"),
    ("skillchange.rs", "skill_pin"),
    ("skillchange.rs", "skill_grant"),
    // #10087: the switch beside them, which turns a project skill on or off in a workspace.
    ("skillchange.rs", "skill_turn"),
    // #10286: and the switch for a harness's own skills, in the project's local file or the
    // workspace's settings file, as `save_project_settings` and `save_workspace_settings` write.
    ("skillstudio.rs", "skill_studio_switch"),
    ("piecefiles.rs", "workspace_save_with_the_project"),
    // #10038: Settings' Dispatch grants table, as its sibling `revoke_sandbox_grant` is.
    ("dispatchgrants.rs", "add_dispatch_grant"),
    ("dispatchgrants.rs", "revoke_dispatch_grant"),
    ("dispatchgrants.rs", "set_dispatch_workspace"),
    ("dispatchgrants.rs", "revoke_dispatch_to_any"),
    ("dispatchgrants.rs", "allow_dispatch_to_any"),
    // #10087: the rest of that table. They are this machine's consent records, kept with the
    // project, but only the table writes them.
    ("dispatchgrants.rs", "lift_dispatch_never"),
    ("dispatchgrants.rs", "give_back_dispatch"),
    ("dispatchgrants.rs", "remove_dormant_dispatch"),
    // #10322: a new secret in one of the project's vaults, which a Settings secret field's
    // New secret… (#3186) writes as the Vaults view does.
    ("vaults.rs", "vault_secret_add"),
    // #10329: every other write of a vault, its secrets, their marks and how it signs in, which
    // only the project's own views draw (the Vaults view, New vault…, Delete vault…).
    ("vaults.rs", "vault_create"),
    ("vaults.rs", "vault_remove"),
    ("vaults.rs", "vault_secret_set"),
    ("vaults.rs", "vault_secret_rename"),
    ("vaults.rs", "vault_secret_delete"),
    ("vaults.rs", "vault_secret_mark_no_seed"),
    ("vaults.rs", "vault_secret_unmark_no_seed"),
    ("vaults.rs", "vault_identity_put"),
    ("vaults.rs", "vault_identity_remove_left"),
    ("vaults.rs", "vault_identity_move"),
    ("vaults.rs", "vault_setup_create"),
    ("vaults.rs", "vault_setup_change"),
];

/// The source of a file [`WINDOW_CHECKED_WRITES`] or [`VAULT_MOVES_NAMING_NO_PROJECT`] names.
fn source_of(file: &str) -> &'static str {
    match file {
        "settings.rs" => include_str!("../../settings.rs"),
        "sandboxing.rs" => include_str!("../../sandboxing.rs"),
        "personas.rs" => include_str!("../../personas.rs"),
        "extensions.rs" => include_str!("../../extensions.rs"),
        "themegallery.rs" => include_str!("../../themegallery.rs"),
        "dockerpools.rs" => include_str!("../../dockerpools.rs"),
        "saving.rs" => include_str!("../../saving.rs"),
        "hibernation.rs" => include_str!("../../hibernation.rs"),
        "hostforge.rs" => include_str!("../../hostforge.rs"),
        "chatcard.rs" => include_str!("../../chatcard.rs"),
        "yoursandbox.rs" => include_str!("../../yoursandbox.rs"),
        "vaultswaiting.rs" => include_str!("../../vaultswaiting.rs"),
        "skillchange.rs" => include_str!("../../skillchange.rs"),
        "skillstudio.rs" => include_str!("../../skillstudio.rs"),
        "piecefiles.rs" => include_str!("../../piecefiles.rs"),
        "dispatchgrants.rs" => include_str!("../../dispatchgrants.rs"),
        "vaults.rs" => include_str!("../../vaults.rs"),
        other => panic!("the table names {other}, which this test does not read"),
    }
}

/// A body's opening and closing brace, spelled by their code points (which balance), so no
/// literal here holds a lone brace: `the_local_layer_has_one_reader` counts the braces of a
/// line, string and char literals included (#10060).
const OPEN: char = '\u{7b}';
const CLOSE: char = '\u{7d}';

/// The text of command `name` in `source`, from its `fn` line to its closing brace.
fn command_text<'a>(source: &'a str, name: &str) -> &'a str {
    let start = source
        .find(&format!("pub async fn {name}("))
        .or_else(|| source.find(&format!("pub fn {name}(")))
        .or_else(|| source.find(&format!("pub(crate) async fn {name}(")))
        .unwrap_or_else(|| panic!("no command {name} found"));
    let rest = &source[start..];
    let end = rest.find(&format!("\n{CLOSE}\n")).unwrap_or(rest.len());
    &rest[..end]
}

/// The parameter list of the `fn` that `signature` starts with, between its `(` and the `)`
/// that closes it, and the rest after that `)`. Ends at the body's brace, so a command with no
/// return type is read as one with one is.
fn parameters_of(signature: &str) -> Option<(&str, &str)> {
    let head = &signature[..signature.find(OPEN)?];
    // After the name: a `pub(crate)` before it has a paren of its own.
    let name = head.find("fn ").map_or(0, |at| at + 3);
    let open = name + head[name..].find('(')?;
    let mut depth = 0usize;
    for (at, c) in head[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    let close = open + at;
                    return Some((&head[open + 1..close], &signature[close + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

/// Every command declared in `source`, by name, with its parameter list.
fn commands_in(source: &str) -> Vec<(&str, &str)> {
    source
        // Spelled in two halves, so this line is no marker of its own.
        .split(concat!("#[tauri::", "command]"))
        .skip(1)
        .filter_map(|after| {
            let item = past_comments_and_attributes(after);
            let rest = &item[item.find("fn ")? + 3..];
            let name = &rest[..rest.find('(')?];
            let (params, _) = parameters_of(rest)?;
            Some((name, params))
        })
        .collect()
}

/// `text` from its first line of code: past the comments and the other attributes that may
/// stand between a command's marker and its `fn`, whose words are none of its signature.
fn past_comments_and_attributes(text: &str) -> &str {
    let mut rest = text.trim_start();
    loop {
        // The last character of what is passed over.
        let end = if rest.starts_with("//") {
            rest.find('\n')
        } else if rest.starts_with("/*") {
            rest.find("*/").map(|at| at + 1)
        } else if rest.starts_with("#[") {
            rest.find("]\n")
        } else {
            return rest;
        };
        rest = end.map_or("", |at| rest[at + 1..].trim_start());
    }
}

/// The words of `text`: its runs of letters, digits and `_`.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
}

/// **Every type that carries a project** in `sources`: `PlaneId`, and each struct or enum a
/// window can send (it derives `Deserialize`) with a field (or a variant's) of one of them, or
/// of a wrapper of one (`Option`, `Vec`, `Rc`; `ThemeAt`, `OpenProject`), to a fixed point, so
/// a type holding a type holding a `PlaneId` carries one too. A type that only keys by project
/// (`HashMap<PlaneId, _>`) carries none, and nor does the app's own state, which no window
/// sends (`Planes`).
fn types_carrying_a_project<'a>(sources: &[&'a str]) -> std::collections::BTreeSet<&'a str> {
    let mut definitions: Vec<(&str, &str)> = Vec::new();
    for source in sources {
        for keyword in ["struct ", "enum "] {
            let mut rest = *source;
            while let Some(at) = rest.find(keyword) {
                let start = source.len() - rest.len();
                let line_start = start + rest[..at].rfind('\n').map_or(0, |n| n + 1);
                let line = &source[line_start..start + at];
                let after = &rest[at + keyword.len()..];
                rest = after;
                // Only a definition: what comes before the keyword on its line is a visibility,
                // never a comment's words.
                let visibility = line.trim();
                if !(visibility.is_empty() || visibility.starts_with("pub")) {
                    continue;
                }
                if !attributes_above(&source[..line_start]).contains("Deserialize") {
                    continue;
                }
                let Some(name) = words(after).next() else {
                    continue;
                };
                definitions.push((name, body_of(&after[name.len()..])));
            }
        }
    }
    let mut carrying = std::collections::BTreeSet::from(["PlaneId"]);
    loop {
        let before = carrying.len();
        for (name, body) in &definitions {
            if fields_of(body).iter().any(|field| carrying.contains(field)) {
                carrying.insert(*name);
            }
        }
        if carrying.len() == before {
            return carrying;
        }
    }
}

/// The doc comment and attributes just above a definition, from the text `before` its line:
/// the lines back to a blank one or the end of the item before.
fn attributes_above(before: &str) -> &str {
    let mut from = before.len();
    for line in before.lines().rev() {
        let trimmed = line.trim();
        let ends_an_item = trimmed.ends_with([';', OPEN, CLOSE])
            && !(trimmed.starts_with('#') || trimmed.starts_with('/'));
        if trimmed.is_empty() || ends_an_item {
            break;
        }
        from = before[..from].rfind(line).unwrap_or(0);
    }
    &before[from..]
}

/// A definition's body, from the text after its name: a tuple or unit struct's up to its `;`,
/// a braced one's up to the brace that closes it, so a `;` in a field's comment or an array's
/// length does not end it, and an indented one ends where it does.
fn body_of(after: &str) -> &str {
    let open = after.find(OPEN).unwrap_or(after.len());
    if let Some(semi) = after[..open].find(';') {
        return &after[..semi];
    }
    let mut depth = 0usize;
    for (at, c) in after.char_indices().skip_while(|(at, _)| *at < open) {
        match c {
            OPEN => depth += 1,
            CLOSE => {
                depth -= 1;
                if depth == 0 {
                    return &after[..at];
                }
            }
            _ => {}
        }
    }
    after
}

/// The type of each field of a definition's `body` that is one type, or a wrapper of one
/// (`Option`, `Box`, `Vec`, any type of one argument, and one in another), by its name
/// (`crate::planes::PlaneId` is `PlaneId`) with its wrappers' names. A field is a `name: Type` or an item
/// of a tuple's parens, so a variant's name (`Project` of a `GrantLevel`) is none. Fields part
/// at a line, a `,`, a paren or a brace outside any `<…>`, so a map's `HashMap<PlaneId, Held>`
/// stays one field of three types. Comments and attributes are left out.
fn fields_of(body: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let (mut angle, mut tuple) = (0usize, 0usize);
    for line in body.lines() {
        let line = &line[..line.find("//").unwrap_or(line.len())];
        if line.trim().starts_with('#') {
            continue;
        }
        let mut from = 0;
        for (at, c) in line.char_indices() {
            match c {
                '<' => angle += 1,
                '>' => angle = angle.saturating_sub(1),
                '(' if angle == 0 => {
                    tuple += 1;
                    from = at + 1;
                }
                OPEN if angle == 0 => from = at + 1,
                ',' | ')' | CLOSE if angle == 0 => {
                    items.push((&line[from..at], tuple > 0));
                    if c == ')' {
                        tuple = tuple.saturating_sub(1);
                    }
                    from = at + 1;
                }
                _ => {}
            }
        }
        items.push((&line[from..], tuple > 0));
    }
    items
        .into_iter()
        .filter_map(|(item, in_a_tuple)| match item.find(':') {
            Some(at) if !item[at..].starts_with("::") => Some(&item[at + 1..]),
            _ => in_a_tuple.then_some(item),
        })
        // A `,` left in a type is between two arguments: a map, which holds no one type.
        .filter(|ty| !ty.contains(','))
        .flat_map(|ty| words(ty).filter(|word| word.starts_with(char::is_uppercase)))
        .collect()
}

/// Each parameter of a parameter list, as (name, type): the list parted at each `,` outside
/// any `<…>` or `(…)`.
fn each_parameter(params: &str) -> Vec<(&str, &str)> {
    let mut depth = 0usize;
    params
        .split(|c: char| {
            match c {
                '<' | '(' => depth += 1,
                '>' | ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
            c == ',' && depth == 0
        })
        .filter_map(|one| one.split_once(':'))
        .map(|(name, ty)| (name.trim(), ty.trim()))
        .collect()
}

/// Whether the body of `command`, a command's text from its `fn` line, opens with the window
/// check: its first statement is the call of [`written_from`](super::written_from) on the
/// calling window and **the command's own place**, with its refusal ending the command (`?`);
/// or, for an optional place, `if let Some(at) = &at` whose first statement that call is. The
/// own place is its one `PlaneId`, or, where it takes none, the `plane` of a parameter
/// (`at.plane`).
fn opens_with_the_window_check(command: &str) -> bool {
    let Some((params, after)) = parameters_of(command) else {
        return false;
    };
    let Some(open) = after.find(OPEN) else {
        return false;
    };
    let params_each = each_parameter(params);
    let planes: Vec<&str> = params_each
        .iter()
        .filter(|(_, ty)| words(ty).last() == Some("PlaneId"))
        .map(|(name, _)| *name)
        .collect();
    let places: Vec<String> = match planes[..] {
        [one] => vec![one.to_owned()],
        [] => params_each
            .iter()
            .map(|(name, _)| format!("{name}.plane"))
            .collect(),
        _ => return false,
    };
    let body = after[open + 1..].trim_start();
    let mut some = None;
    let first = match body.strip_prefix("if let Some(") {
        Some(rest) => {
            let Some((name, rest)) = rest.split_once(") = &") else {
                return false;
            };
            let Some(rest) = rest.strip_prefix(name) else {
                return false;
            };
            let Some(rest) = rest.trim_start().strip_prefix(OPEN) else {
                return false;
            };
            some = Some(name);
            rest.trim_start()
        }
        None => body,
    };
    params_each.contains(&("window", "tauri::Window"))
        && places
            .iter()
            // A check under `if let Some(at)` is of that place, never of one always there.
            .filter(|place| some.is_none_or(|at| place.split('.').next() == Some(at)))
            .any(|place| {
                first.starts_with(&format!(
                    "crate::settings::written_from(&window, &{place})?;"
                ))
            })
}

/// #10038: the scan reads a command whose `fn` line has no return type, which ended its
/// parameters only at `) ->` or a `)` at a line's end before, and so skipped it.
#[test]
fn the_scan_reads_a_command_with_no_return_type() {
    let source = concat!(
        "#[tauri::",
        "command]\npub async fn repos_view_closed(plane: PlaneId, open: bool) {}\n",
        "#[tauri::",
        "command]\npub fn other(\n    plane: PlaneId,\n) -> Result<(), String> {\n    Ok(())\n}\n",
    );
    assert_eq!(
        commands_in(source),
        vec![
            ("repos_view_closed", "plane: PlaneId, open: bool"),
            ("other", "\n    plane: PlaneId,\n"),
        ]
    );
}

/// #10087: the name is the one after the command's own `fn`, whatever a comment or another
/// attribute between the marker and the `fn` says.
#[test]
fn the_scan_reads_a_command_s_name_past_a_comment_that_says_fn() {
    let source = concat!(
        "#[tauri::",
        "command]\n// The fn other(x: u32) does the rest.\n/* and fn third(y: u32) */\n\
         #[specta::specta]\npub(crate) async fn real(plane: PlaneId) {}\n",
        "#[tauri::",
        "command]\n/// See fn first(\n#[doc = \"fn quoted(z: u32)\"]\npub fn second(plane: \
         PlaneId) {}\n",
    );
    assert_eq!(
        commands_in(source),
        [("real", "plane: PlaneId"), ("second", "plane: PlaneId")]
    );
}

/// #10087: a project inside any wrapper of one type (`Vec`, `Rc`, and one in another) is
/// carried as one in an `Option` is; a map's key still is not.
#[test]
fn a_project_in_a_wrapper_of_one_type_is_carried() {
    let source = concat!(
        "#[derive(Deserialize)]\npub struct Many {\n    pub planes: Vec<PlaneId>,\n}\n",
        "#[derive(Deserialize)]\npub struct Shared {\n    pub plane: \
         Rc<crate::planes::PlaneId>,\n}\n",
        "#[derive(Deserialize)]\npub struct Nested(Option<Vec<Many>>);\n",
        "#[derive(Deserialize)]\npub struct Names {\n    pub names: Vec<String>,\n}\n",
        "#[derive(Deserialize)]\npub struct Keyed {\n    pub held: HashMap<PlaneId, Held>,\n}\n",
    );
    assert_eq!(
        types_carrying_a_project(&[source]),
        std::collections::BTreeSet::from(["Many", "Nested", "PlaneId", "Shared"])
    );
}

/// #10038: a command that carries its project in a struct the window sends
/// (`at: Option<ThemeAt>`) names a project as one taking a `PlaneId` does, and so does a struct
/// holding that struct; the app's own state, which no window sends, does not.
#[test]
fn a_type_holding_a_plane_id_carries_a_project_and_so_does_one_holding_it() {
    let source = concat!(
        "#[derive(Deserialize)]\npub struct ThemeAt {\n    pub plane: crate::planes::PlaneId,\n    \
         pub workspace: Option<String>,\n}\n",
        "/// Wider.\n#[derive(Debug, Deserialize)]\npub struct Wider {\n    pub at: ThemeAt,\n}\n",
        "#[derive(Deserialize)]\npub struct OpenProject(Option<PlaneId>);\n",
        "#[derive(Deserialize)]\npub struct Elsewhere {\n    pub name: String,\n}\n",
        "#[derive(\n    Deserialize,\n)]\npub enum Placed {\n    Here(Wider),\n    Nowhere,\n}\n",
        "#[derive(Deserialize)]\npub enum Named {\n    Wider { id: String },\n    ThemeAt(String),\n    \
         Placed,\n}\n",
        "/// A struct named in a comment PlaneId is no definition.\n",
        "#[derive(Deserialize)]\npub struct Keyed {\n    held: Mutex<HashMap<PlaneId, Held>>,\n}\n",
        "#[derive(Deserialize)]\npub struct Listed {\n    /// The PlaneId of it.\n    pub of: \
         Vec<String>, // see: PlaneId\n}\n",
        "#[derive(Deserialize)]\npub struct Late {\n    /// The key; or none.\n    pub key: [u8; \
         32],\n    pub plane: PlaneId,\n}\n",
        "#[derive(Deserialize)]\npub struct Boxed {\n    pub at: Box<ThemeAt>,\n}\n",
        "mod inner {\n    #[derive(Deserialize)]\n    pub struct Indented {\n        pub plane: \
         Arc<PlaneId>,\n    }\n}\n",
        "#[derive(Debug, Default)]\npub struct Planes {\n    open: PlaneId,\n    gate: Arc<Gate>,\n}\n",
    );
    assert_eq!(
        types_carrying_a_project(&[source]),
        std::collections::BTreeSet::from([
            "Boxed",
            "Indented",
            "Late",
            "OpenProject",
            "PlaneId",
            "Placed",
            "ThemeAt",
            "Wider",
        ])
    );
}

/// #10038: the window check is the command's first statement, so nothing is read or written
/// for a window that does not show the project before it is refused.
#[test]
fn the_window_check_counts_only_as_the_first_statement() {
    let first = "pub async fn a(\n    window: tauri::Window,\n    plane: PlaneId,\n) -> \
                 Result<(), String> {\n    crate::settings::written_from(&window, \
                 &plane)?;\n    Ok(())\n}";
    let second = "pub async fn b(\n    window: tauri::Window,\n    plane: PlaneId,\n) -> \
                  Result<(), String> {\n    let held = planes.held(&plane)?;\n    \
                  crate::settings::written_from(&window, &plane)?;\n    Ok(())\n}";
    let restricted = "pub(crate) async fn e(\n    window: tauri::Window,\n    plane: PlaneId,\n) \
                      -> Result<(), String> {\n    crate::settings::written_from(&window, \
                      &plane)?;\n    Ok(())\n}";
    let optional = "pub async fn c(window: tauri::Window, at: Option<ThemeAt>) {\n    if let \
                    Some(at) = &at {\n        crate::settings::written_from(&window, \
                    &at.plane)?;\n    }\n}";
    let no_window = "pub async fn d(plane: PlaneId) {\n    \
                     crate::settings::written_from(&window, &plane)?;\n}";
    let guarded = "pub async fn f(window: tauri::Window, plane: PlaneId) {\n    if false {\n        \
                   crate::settings::written_from(&window, &plane)?;\n    }\n}";
    let other_option = "pub async fn g(window: tauri::Window, at: Option<ThemeAt>) {\n    if let \
                        Some(x) = &other {\n        crate::settings::written_from(&window, \
                        &x.plane)?;\n    }\n}";
    assert_eq!(
        [
            first,
            second,
            optional,
            no_window,
            restricted,
            guarded,
            other_option
        ]
        .map(opens_with_the_window_check),
        [true, false, true, false, true, false, false]
    );
}

/// #10087: the check counts only where its refusal ends the command (`?`), and only of the
/// project the command itself names.
#[test]
fn the_window_check_counts_only_with_its_refusal_kept_and_of_the_command_s_own_place() {
    let command = |params: &str, first: &str| {
        format!(
            "pub async fn a(window: tauri::Window, {params}) -> Result<(), String> {OPEN}\n    \
             {first}\n    Ok(())\n{CLOSE}"
        )
    };
    let check = "crate::settings::written_from(&window, ";
    let optional = |place: &str| {
        format!("if let Some(at) = &at {OPEN}\n        {check}&{place})?;\n    {CLOSE}")
    };
    let cases = [
        ("plane: PlaneId", format!("{check}&plane)?;"), true),
        (
            "project: crate::planes::PlaneId",
            format!("{check}&project)?;"),
            true,
        ),
        ("at: ThemeAt", format!("{check}&at.plane)?;"), true),
        ("at: Option<ThemeAt>", optional("at.plane"), true),
        // Its refusal dropped, or only looked at.
        ("plane: PlaneId", format!("{check}&plane).ok();"), false),
        ("plane: PlaneId", format!("{check}&plane);"), false),
        // Another place than the command's own.
        ("plane: PlaneId", format!("{check}&other)?;"), false),
        (
            "plane: PlaneId",
            format!("{check}&planes.front())?;"),
            false,
        ),
        (
            "at: ThemeAt, plane: String",
            format!("{check}&plane)?;"),
            false,
        ),
        ("at: Option<ThemeAt>", optional("other.plane"), false),
        (
            "plane: PlaneId, at: Option<String>",
            optional("plane"),
            false,
        ),
        // Two projects, and only one of them checked.
        (
            "from: PlaneId, to: PlaneId",
            format!("{check}&from)?;"),
            false,
        ),
    ];
    let wrong: Vec<_> = cases
        .iter()
        .filter(|(params, first, counts)| {
            opens_with_the_window_check(&command(params, first)) != *counts
        })
        .collect();
    assert!(wrong.is_empty(), "read the other way: {wrong:#?}");
}

/// #10003: a Project or Workspace settings write that does not take the calling window, or
/// takes it and does not ask the window check first, is caught here.
#[test]
fn every_project_and_workspace_settings_write_takes_the_calling_window_and_checks_it() {
    let unchecked: Vec<&str> = WINDOW_CHECKED_WRITES
        .iter()
        .filter(|(file, name)| !opens_with_the_window_check(command_text(source_of(file), name)))
        .map(|(_, name)| *name)
        .collect();
    assert!(
        unchecked.is_empty(),
        "these settings writes skip the window check: {unchecked:?}"
    );
}

/// #10003: none of them is served over the session link either.
#[test]
fn every_project_and_workspace_settings_write_is_refused_over_the_session_link() {
    let served: Vec<&str> = WINDOW_CHECKED_WRITES
        .iter()
        .map(|(_, name)| *name)
        .filter(|name| !purlis_session_protocol::ui::window_only(name))
        .collect();
    assert!(
        served.is_empty(),
        "these settings writes are served over the session link: {served:?}"
    );
}

/// **Every app command that names a project and is no Project or Workspace settings write**
/// (#10003), by the source file it is in (from `src/`), with why. With
/// [`WINDOW_CHECKED_WRITES`] it accounts for every command here that takes a `PlaneId`, so a
/// new one is either checked or named here with its reason.
const NOT_SETTINGS_WRITES: &[(&str, &str, &[&str])] = &[
    (
        "activity.rs",
        "reads, and writes nothing",
        &["activity", "activity_chat"],
    ),
    (
        "agentidentity.rs",
        "an agent identity on this machine, not a setting",
        &["agent_identities", "agent_identity_remove"],
    ),
    (
        "alerts.rs",
        "puts away a Notice",
        &[
            "put_away_left_messages",
            "put_away_arrived_files",
            "dismiss_not_a_secret",
        ],
    ),
    (
        "artifact_search.rs",
        "a workspace's artifacts",
        &["artifact_search"],
    ),
    (
        "artifactdiscuss.rs",
        "a workspace's artifacts",
        &["artifact_discuss"],
    ),
    (
        "artifacts.rs",
        "a workspace's artifacts and their pins",
        &[
            "artifact_pins",
            "artifact_about",
            "artifact_repin",
            "artifact_unpin",
            "artifact_open",
            "artifact_pin_ask",
            "artifact_pin",
            "artifact_reorder",
            "artifact_preview_open",
        ],
    ),
    (
        "asking.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "pending_asks",
            "asks_waiting",
            "answer_ask",
            "forget_sandbox_block",
            "persona_allow_not_now",
        ],
    ),
    ("asknotify.rs", "the window's own state", &["inbox_shown"]),
    ("askplaces.rs", "reads, and writes nothing", &["ask_places"]),
    (
        "askrules.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["ask_answered", "rule_made", "end_cool_off"],
    ),
    (
        "autosave.rs",
        "fetches the project's remote",
        &["plane_fetch"],
    ),
    (
        "awayrunners.rs",
        "reads, and writes nothing",
        &["runners_away"],
    ),
    (
        "blockedsave.rs",
        "opens a held file, and the person's answer to one: a consent, not a setting",
        &[
            "open_blocked_file",
            "mark_not_a_secret",
            "include_large_file",
            "ignore_large_file",
            "remove_not_a_secret",
        ],
    ),
    ("blockways.rs", "tells a chat", &["tell_chat_blocked"]),
    (
        "branchwatch.rs",
        "the window's watch on branches",
        &["branch_watch"],
    ),
    (
        "browserproof.rs",
        "a chat's browser",
        &[
            "browser_proof_requests",
            "show_browser_proof",
            "attach_browser_proof",
        ],
    ),
    (
        "browsers.rs",
        "a chat's browser",
        &["open_browser", "go_browser", "hand_browser_to_chat"],
    ),
    (
        "buildslots.rs",
        "reads, and writes nothing",
        &["build_slots"],
    ),
    (
        "changes.rs",
        "a cross-repo change's forge acts",
        &[
            "change_push_question",
            "change_push",
            "change_land_question",
            "change_land",
        ],
    ),
    (
        "chatbrowsers.rs",
        "a chat's browser and its site asks",
        &[
            "chat_browser_timeline",
            "chat_browser_timeline_shot",
            "chat_browsers",
            "browser_viewed",
            "browsers_taken_back",
            "allow_chat_browser",
            "keep_chat_browser_off",
            "answer_pool_login",
            "allow_browser_sites",
            "allow_person_browser_sites",
            "keep_browser_sites_blocked",
            "browsers_at_quit",
            "put_away_browsers_at_quit",
            "pin_chat_browser",
        ],
    ),
    (
        "chatcard.rs",
        "reads, and writes nothing",
        &[
            "closed_chats",
            "chat_by_number",
            "chat_by_id",
            "chat_screen",
            "task_screens",
        ],
    ),
    (
        "chatlog.rs",
        "reads, and writes nothing",
        &["chat_log", "chat_blocks"],
    ),
    (
        "chatpush.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["allow_chat_push", "keep_chat_push_blocked"],
    ),
    (
        "clonevouch.rs",
        "trusts a clone",
        &["clones_to_vouch", "vouch_clone"],
    ),
    ("clusterpools.rs", "a pool's runners", &["runner_stage"]),
    (
        "createproject.rs",
        "makes or publishes a project",
        &["project_lives_here", "publish_project"],
    ),
    (
        "curation.rs",
        "curates a chat",
        &["curation_offers", "curate"],
    ),
    (
        "dispatchaway.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "dispatch_away",
            "allow_dispatch_away",
            "never_dispatch_away",
            "dismiss_dispatch_away",
        ],
    ),
    (
        "dispatched.rs",
        "a dispatched task",
        &[
            "task_question",
            "task_question_answered",
            "answer_task_question",
        ],
    ),
    (
        "dispatches.rs",
        "a dispatched task",
        &[
            "dispatches",
            "dispatch_worktree_loss",
            "dispatch_worktree_discard",
        ],
    ),
    (
        "dispatchgrants.rs",
        "dispatch grants: consents the Inbox answers for every project, left out on purpose",
        &[
            "dispatch_grants_needed",
            "allow_dispatch",
            "keep_dispatch_blocked",
            "never_dispatch",
            "dispatch_standing",
            "decline_project_dispatch",
            "accept_project_dispatch",
            "allow_dispatch_anywhere",
            "accept_project_dispatch_in",
            "decline_project_dispatch_in",
            "dispatch_grants",
            "dispatch_arrival",
            "answer_dispatch_arrival",
            "dispatch_gone_told",
        ],
    ),
    (
        "dispatchlimits.rs",
        "reads, and writes nothing",
        &["dispatch_limits"],
    ),
    (
        "dispatchunattended.rs",
        "a dispatched task",
        &["chat_attended"],
    ),
    (
        "dockerpools.rs",
        "a settings read",
        &[
            "start_runs_on",
            "chats_run_on",
            "send_leaves_out",
            "send_from_forge",
            "project_chats_run_on",
        ],
    ),
    (
        "doctor.rs",
        "the plane doctor",
        &[
            "plane_doctor",
            "plane_doctor_fix",
            "plane_doctor_move_into_repos",
            "plane_doctor_move_into_repos_plan",
            "plane_doctor_fix_identity",
            "plane_doctor_identity",
        ],
    ),
    ("extensions.rs", "opens a file", &["open_extension_record"]),
    (
        "extensions.rs",
        "reads, and writes nothing",
        &[
            "project_extensions",
            "extensions_on",
            "extension_facts",
            "project_theme",
            "project_theme_drawn",
            "project_icons_drawn",
            "theme_in_force",
            "theme_in_force_at",
        ],
    ),
    (
        "filewatch.rs",
        "the window's watch on files",
        &["files_watch"],
    ),
    ("findfiles.rs", "the window's search", &["find_files"]),
    (
        "finished.rs",
        "finished tasks",
        &["finished_tasks", "clear_finished_tasks"],
    ),
    (
        "finishedturns.rs",
        "reads, and writes nothing",
        &["finished_turns"],
    ),
    (
        "firstrun.rs",
        "first-run acts in a shell or in memory",
        &["type_installer", "repo_instructions", "import_instructions"],
    ),
    (
        "firsttask.rs",
        "a first task",
        &["first_task_run", "first_task_started"],
    ),
    (
        "freshkept.rs",
        "a pool's runners",
        &[
            "fresh_runners_kept",
            "fetch_fresh_runner_again",
            "discard_fresh_runner",
        ],
    ),
    (
        "gitlabaccess.rs",
        "forge access on this machine",
        &["gitlab_access_list", "gitlab_access_remove"],
    ),
    (
        "handoff.rs",
        "a chat's own acts",
        &[
            "ask_persona_offer",
            "ask_persona_chat",
            "persona_chats_of",
            "close_chat_stopping",
        ],
    ),
    (
        "harnessdecls.rs",
        "reads, or opens a declaration file",
        &["project_harness_declarations", "open_harness_declaration"],
    ),
    (
        "heldacts.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["held_acts_waiting", "press_held_act", "dont_held_act"],
    ),
    (
        "hibernation.rs",
        "a chat's own acts, or a read",
        &[
            "hibernated_chats",
            "chat_hibernated",
            "hibernated_chat_screen",
            "hibernate_after",
            "hibernate_chat",
        ],
    ),
    ("homefacts.rs", "reads, and writes nothing", &["home_waits"]),
    (
        "hostlost.rs",
        "a chat lost with its host",
        &["chat_lost_with_the_host", "put_away_lost_chat"],
    ),
    (
        "humanedits.rs",
        "a chat's own acts",
        &["discard_hunk", "undo_turn"],
    ),
    (
        "inboxupdates.rs",
        "the Inbox's own state",
        &[
            "inbox_updates",
            "note_inbox_updates",
            "settle_inbox_updates",
            "snooze_inbox_asks",
            "wake_inbox_asks",
            "inbox_seen",
            "see_inbox",
            "inbox_first_open",
            "set_aside_inbox_findings",
        ],
    ),
    ("kubectl.rs", "a chat's own acts", &["point_kubectl"]),
    (
        "layout.rs",
        "the window's layout on this machine",
        &["window_layout", "reopened_layout"],
    ),
    (
        "lib.rs",
        "chats, sessions, the sidebar and this machine's pins",
        &[
            "close_plane",
            "plane_sidebar",
            "workspace_panels",
            "plane_root_panels",
            "session_record",
            "resume_session",
            "reopen_finished_task",
            "reopen_closed_chat",
            "resume_ended_chat",
            "workspace_repos",
            "start_options",
            "start_options_first",
            "start_details",
            "harness_cards",
            "approve_profile",
            "start_chat",
            "start_chat_on_item",
            "cancel_chat_start",
            "open_session",
            "open_one_job_shell",
            "open_shell_in_branch",
            "close_session",
            "ignore_needs_you",
            "task_failure_seen",
            "opened_chats",
            "chats_that_would_not_start",
            "end_task_that_did_not_start",
            "retry_chat_that_did_not_start",
            "forget_chat_that_did_not_start",
            "start_chat_fresh",
            "ask_chat_restart",
            "what_a_restart_ends",
            "restart_chat",
            "move_chat",
            "move_chat_now",
            "chat_moves",
            "put_away_chat_move",
            "chat_move_signed_in",
            "chats_on_older_sandbox",
            "chats_level_why",
            "chats_pass_on",
            "answer_pass_on",
            "cancel_pass_on_task",
            "restart_chat_without_sandbox",
            "chats_plane_updated",
            "plane_pins",
            "pin_project",
            "pin_workspace",
            "arrange_workspace_pins",
            "open_chat_tab",
            "close_chat_tab",
            "chat_order",
            "rename_chat",
            "chat_states",
            "chat_skill_runs",
            "chat_doings",
            "send_input",
            "send_input_bytes",
            "resize_session",
            "watch_session",
            "session_drawn",
            "unwatch_session",
            "running_sessions",
        ],
    ),
    (
        "live.rs",
        "a LIVE workspace's readers",
        &[
            "workspace_live_preview",
            "workspace_live",
            "plane_remote_readers",
        ],
    ),
    (
        "lockpress.rs",
        "accepts a lock's gap: a consent, left out on purpose",
        &["lock_gap_accept"],
    ),
    (
        "lockpress.rs",
        "withdraws a lock's acceptance: a consent",
        &["lock_gap_withdraw", "lock_acceptances_withdraw_all"],
    ),
    ("lockshown.rs", "reads, and writes nothing", &["lock_shown"]),
    (
        "lockwarning.rs",
        "reads, and writes nothing",
        &["lock_warning_shown"],
    ),
    (
        "loginasks.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["answer_browser_login"],
    ),
    (
        "machineprofiles.rs",
        "a harness profile on this machine",
        &[
            "type_profile_sign_in",
            "type_profile_sign_out",
            "dismiss_sign_in",
            "make_sandbox_only_profile",
            "dismiss_sandbox_only",
        ],
    ),
    (
        "mcpfailed.rs",
        "puts away a Notice",
        &["mcp_failures", "put_away_mcp_failure"],
    ),
    (
        "memories.rs",
        "memory",
        &[
            "memory_read",
            "memory_edit",
            "memory_archive",
            "memory_unarchive",
            "memory_archived",
            "memory_create",
            "memory_move",
            "memory_scopes",
        ],
    ),
    (
        "mergeholds.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "reread_held_merge",
            "view_held_merge",
            "merge_held_request",
            "dont_merge_held_request",
            "queued_merges_unread",
            "stop_waiting_for_queued_merge",
        ],
    ),
    (
        "network.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "sandbox_network",
            "chat_network",
            "sandbox_kept_blocked",
            "allow_blocked_host",
            "allow_next_time",
        ],
    ),
    (
        "oldplugins.rs",
        "a harness's old plugins",
        &["remove_old_harness_plugins", "dismiss_old_harness_plugins"],
    ),
    (
        "onelogin.rs",
        "trusts a clone",
        &["forge_trust_clone_repo", "forge_unconfirmed_clones"],
    ),
    (
        "opener.rs",
        "opens or reviews a project",
        &["retry_project", "review_plane"],
    ),
    (
        "opener.rs",
        "a window saying which projects its tabs hold, the window's own state: what the window \
         check trusts, so any but a tab window may claim a project no \
         other holds",
        &["window_holds_planes"],
    ),
    (
        "pausing.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["answer_pause"],
    ),
    (
        "personas.rs",
        "a persona's own definition, or a read",
        &[
            "persona_create",
            "persona_remove",
            "persona_marks",
            "persona_mark_set",
            "persona_edit",
            "persona_profile",
        ],
    ),
    (
        "pane_links.rs",
        "a pane's links: reads, or opens one",
        &[
            "pane_link_resolve",
            "pane_link_open",
            "pane_link_file",
            "pane_link_runner_file",
        ],
    ),
    (
        "phonereads.rs",
        "what a paired phone is told of each chat, held in memory, not a setting",
        &["phone_chat_states"],
    ),
    (
        "phonereads.rs",
        "the person's yes to phones being shown a chat, kept for this machine: a consent, not a \
         setting, listed for every open project in one place",
        &["show_chat_on_phones"],
    ),
    (
        "piecefiles.rs",
        "files and branches",
        &[
            "piece_file",
            "branch_tree",
            "branch_status",
            "repos_changed",
            "branch_ahead_behind",
            "what_changed",
            "turn_changed",
            "plane_tree",
            "plane_file",
            "workspace_tree",
            "workspace_file",
            "open_in_your_editor",
            "open_their_agents_md",
            "move_their_agents_md_aside",
            "copy_branch_path",
            "reveal_branch_path",
        ],
    ),
    ("pin.rs", "a workspace's pins", &["plane_pin"]),
    (
        "pinproposals.rs",
        "a workspace's pins",
        &["proposed_pin", "pin_proposed"],
    ),
    (
        "policypress.rs",
        "the policy press, sealed on this machine: a consent, not a setting",
        &[
            "policy_log",
            "project_policy_state",
            "accept_project_policy",
            "accept_project_policy_with_new_key",
            "keep_project_nevers",
            "seal_unvouched_project_nevers",
        ],
    ),
    (
        "poolconnection.rs",
        "a pool's record on this machine: the project names only the vault a TLS key is read from",
        &["pool_connection_meet", "pool_connection_trust"],
    ),
    (
        "hostforge.rs",
        "reads, and writes nothing",
        &["native_host_forge"],
    ),
    (
        "poolprofiles.rs",
        "reads, and writes nothing",
        &["pool_profiles"],
    ),
    (
        "poolprofiles.rs",
        "a pool's record on this machine: the project names only the default it starts from",
        &["pool_profile_add", "pool_profile_remove"],
    ),
    (
        "poolsetuptab.rs",
        "a pool's setup",
        &[
            "pool_setup",
            "pool_setup_try_now",
            "pool_setup_check_again",
            "pool_setup_get_help",
            "pool_setup_ask_admin",
            "pool_setup_tls_files",
            "pool_setup_connect",
            "pool_setup_trust",
            "pool_setup_trust_and_create",
            "pool_setup_check_and_trust_again",
            "pool_setup_trust_again",
            "pool_setup_sizes",
            "pool_setup_code_size",
            "pool_setup_try",
            "pool_setup_in_the_picker",
        ],
    ),
    (
        "pooltools.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["answer_pool_tool", "always_allow_pool_tool"],
    ),
    (
        "prerequisites.rs",
        "a prerequisite's list and its answer, kept in memory",
        &["project_prerequisites", "defer_project_prerequisite"],
    ),
    (
        "proposals.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "proposed_change",
            "apply_proposed_change",
            "dismiss_proposed_change",
            "secret_need_personas",
            "remember_secret_need",
        ],
    ),
    (
        "questiontrail.rs",
        "reads, and writes nothing",
        &["question_trail"],
    ),
    (
        "readiness.rs",
        "reads, and writes nothing",
        &["plane_readiness"],
    ),
    (
        "readonly.rs",
        "reads, and writes nothing",
        &["project_read_only"],
    ),
    (
        "reconnecting.rs",
        "a runner's link",
        &["runner_links_down", "runner_link_now", "chats_reconnecting"],
    ),
    (
        "references.rs",
        "a chat's own acts",
        &[
            "reference_into_chat",
            "references_into_chat",
            "start_chat_here",
        ],
    ),
    (
        "regenerate.rs",
        "a workspace's artifacts",
        &[
            "artifact_regenerate_about",
            "artifact_regenerate_approve",
            "artifact_regenerate",
        ],
    ),
    (
        "remotequestion.rs",
        "the remote question's presses, then a save",
        &["confirm_remote", "keep_recorded_remote"],
    ),
    (
        "removalasks.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["keep_asked_workspace"],
    ),
    (
        "reportdrafts.rs",
        "reads, and writes nothing",
        &["report_drafts", "members_may_always_send"],
    ),
    (
        "reposacts.rs",
        "a repo's forge and git acts",
        &[
            "repo_folder_push",
            "repo_clone_pull",
            "repo_folder_wire_again",
            "repo_check_page",
            "repo_branch_merge_when_checks_pass",
            "repo_branch_change",
        ],
    ),
    (
        "reposmodel.rs",
        "reads, and writes nothing",
        &[
            "repos_model",
            "folder_why_kept",
            "folders_preview",
            "proposal_preview",
            "low_disks",
        ],
    ),
    (
        "reposmodel.rs",
        "the window's own state",
        &["repos_view_closed"],
    ),
    (
        "routergrade.rs",
        "Skill studio",
        &[
            "router_grade_running",
            "router_grade_plan",
            "router_grade_set_cap",
            "router_grade_start",
            "router_grade_scorecard",
            "router_grade_chat",
        ],
    ),
    (
        "runnerdispatches.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "runner_dispatch",
            "approve_runner_dispatch",
            "approve_runner_dispatch_keeping",
            "refuse_runner_dispatch",
        ],
    ),
    (
        "runnerwrites.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["apply_runner_write", "runner_write", "dismiss_runner_write"],
    ),
    (
        "sandboxchoose.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "sandbox_block_choices",
            "choose_sandbox_block_target",
            "take_up_sandbox_block",
        ],
    ),
    (
        "sandboxing.rs",
        "the sandbox's asks and Notices, or a read",
        &[
            "answer_team_sandbox_off",
            "sandbox_state",
            "answer_sandbox_offer",
            "persona_grants_held",
            "allow_persona_grants",
            "acknowledge_project_hosts",
            "acknowledge_project_browser_sites",
            "acknowledge_project_presets",
            "decline_project_expects",
            "allow_persona_hosts",
            "press_persona_line",
            "allow_sandbox_block",
            "allow_sandbox_port",
            "keep_sandbox_block",
            "owed_restarts",
            "sandbox_grants",
            "grantable_folders",
        ],
    ),
    (
        "sandboxing.rs",
        "Allow on what a project expects: a consent, left out on purpose",
        &["allow_project_expects"],
    ),
    (
        "savefix.rs",
        "saves and syncs the project, not its settings",
        &["fix_save_request", "resolve_save_in_a_chat"],
    ),
    (
        "saving.rs",
        "saves and syncs the project, not its settings",
        &[
            "plane_saving",
            "save_plane",
            "update_project",
            "settle_save_conflict",
            "merge_save_request",
            "look_at_save_request",
            "workspace_saving",
            "save_repo",
        ],
    ),
    ("searchfiles.rs", "the window's search", &["search_files"]),
    (
        "secretasks.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "answer_secret_ask",
            "link_secret_ask",
            "answer_run_grant",
            "secret_ask_entries",
            "run_ask_entries",
        ],
    ),
    (
        "secretfills.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["answer_secret_fill"],
    ),
    ("setaside.rs", "reveals a folder", &["folder_reveal"]),
    (
        "foldersapply.rs",
        "removes the folders the person said yes to",
        &["folders_apply"],
    ),
    (
        "folderback.rs",
        "brings a folder back, as the person asked",
        &["folder_restore", "folder_recut"],
    ),
    (
        "startanyway.rs",
        "starts a task that waits for disk",
        &["task_start_anyway"],
    ),
    (
        "settings.rs",
        "a settings read",
        &[
            "project_settings",
            "project_saving_in_force",
            "workspace_settings",
        ],
    ),
    (
        "signingsetup.rs",
        "commit signing on this machine",
        &[
            "signing_waiting",
            "signing_sign_and_retry",
            "signing_forget",
        ],
    ),
    (
        "silence.rs",
        "a quiet task",
        &["task_quiet", "put_away_task_quiet"],
    ),
    (
        "skillchange.rs",
        "Skill studio",
        &[
            "skill_templates",
            "skill_lint",
            "skill_new",
            "skill_copy",
            "skill_text",
            "skill_save",
            "skill_hint_write",
            "skill_trigger_tests_start",
            "skill_rename",
            "skill_move",
            "skill_users",
            "skill_delete",
            "skill_deletes_cut_short",
            "skills_deleted",
            "skill_deleted_text",
            "skill_restore",
            "skill_routers",
            "skill_budget_preview",
            "skill_router_reads_prompts",
        ],
    ),
    (
        "skilldrafts.rs",
        "Skill studio",
        &[
            "studio_chats_closed",
            "skill_drafts",
            "skill_draft_accept",
            "skill_level_accept",
            "skill_levels_confirm",
            "skill_draft_reject",
            "skill_draft_chat",
            "skill_trigger_tests_chat",
            "skill_outcome_evals_chat",
            "skill_checks_chat",
            "skill_improve_chat",
            "skill_draft_try",
            "skill_draft_redo_in",
            "skill_draft_redo",
        ],
    ),
    (
        "skillfiles.rs",
        "Skill studio",
        &["skill_files", "skill_file", "skill_folder_open"],
    ),
    (
        "skillgrade.rs",
        "Skill studio",
        &[
            "skill_grade_plan",
            "skill_grade_start",
            "skill_grade_set_cap",
            "skill_grade_stop",
            "skill_grade_running",
            "skill_grades",
            "skill_grade_scorecard",
            "skill_grade_chat",
        ],
    ),
    (
        "skillhistory.rs",
        "Skill studio",
        &[
            "skill_details",
            "skill_diff",
            "skill_revert_widens",
            "skill_revert",
            "skill_lifecycle",
            "skill_owners",
        ],
    ),
    (
        "skillpublish.rs",
        "Skill studio",
        &[
            "skill_publish_review",
            "skill_publish",
            "skill_export_review",
            "skill_set_export_review",
            "skill_set_export",
            "skill_export",
        ],
    ),
    (
        "skillset.rs",
        "Skill studio",
        &[
            "skill_source_installed",
            "skill_set_review",
            "skill_set_delete",
            "skill_set_restore",
            "skill_set_turn",
            "skill_set_pin",
            "skill_set_lifecycle",
            "skill_set_move",
            "skill_set_delete_now",
            "skill_set_update",
            "skill_set_update_undo",
        ],
    ),
    (
        "skillsources.rs",
        "Skill studio",
        &[
            "skill_sources",
            "skill_sources_checked",
            "skill_sources_offered",
            "skill_source_add",
            "skill_source_remove",
            "skill_source_confirm",
            "skill_source_browse",
            "skill_install_review",
            "skill_install_set_review",
            "skill_install_widenings",
            "skill_install",
            "skill_updates",
            "skill_update_review",
            "skill_update",
        ],
    ),
    (
        "skillstudio.rs",
        "Skill studio",
        &[
            "skill_stats",
            "skill_runs",
            "skill_uses",
            "skill_panels",
            "skill_studio",
            "skill_persona_skills",
            "skill_share",
            "persona_skill",
            "chat_skills_missing",
            "chat_branch_folder_skills",
            "put_away_chat_skills_missing",
        ],
    ),
    (
        "smartclose.rs",
        "a chat's own acts",
        &[
            "smart_close_offer",
            "smart_close",
            "cancel_smart_close",
            "smart_closing",
        ],
    ),
    (
        "specimen.rs",
        "draws a theme, and writes nothing",
        &["theme_specimen"],
    ),
    (
        "staleclones.rs",
        "fixes a clone",
        &["stale_clones", "fix_stale_clone"],
    ),
    (
        "stopping.rs",
        "stops chats and tasks",
        &[
            "task_ending",
            "end_task",
            "all_tasks_ending",
            "stop_all_tasks",
            "stop_chat",
            "stopping_chats",
        ],
    ),
    (
        "stuck.rs",
        "a chat's own acts",
        &["chats_noticed", "stuck_fine"],
    ),
    (
        "tabwindows.rs",
        "the window's tabs",
        &[
            "move_to_window",
            "press_elsewhere",
            "pane_used",
            "tab_windows_back",
        ],
    ),
    (
        "taskblocks.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "allow_sandbox_block_for_tasks",
            "keep_sandbox_block_for_tasks",
        ],
    ),
    ("taskbrief.rs", "a dispatched task", &["task_brief"]),
    (
        "taskchanges.rs",
        "a task's branch",
        &[
            "task_changes",
            "task_branch_merge_question",
            "task_branch_merge",
            "task_branch_delete",
            "tasks_sharing_a_folder",
            "task_folder_shared",
        ],
    ),
    ("tasksused.rs", "reads, and writes nothing", &["tasks_used"]),
    (
        "themedrafts.rs",
        "theme drafts write theme folders, left out on purpose",
        &[
            "theme_drafts_of_chat",
            "hand_drafts_close_to_the_window",
            "theme_draft_keep",
            "theme_draft_revert",
            "theme_drafts_revert_here",
            "theme_move_to_project",
            "theme_copy_to_machine",
        ],
    ),
    (
        "themegallery.rs",
        "reads, and writes nothing",
        &["theme_gallery", "theme_card_drawn"],
    ),
    (
        "themegallery.rs",
        "a theme folder of the person's own, on this machine",
        &["theme_duplicate"],
    ),
    ("themegallery.rs", "opens a folder", &["theme_open_folder"]),
    ("themegallery.rs", "starts a chat", &["theme_chat"]),
    (
        "todos.rs",
        "todos",
        &[
            "todo_read",
            "todo_add",
            "todo_done",
            "todo_reopen",
            "todo_forget_done",
            "todo_forget",
        ],
    ),
    ("usage.rs", "reads, and writes nothing", &["chat_usage"]),
    (
        "usagedata.rs",
        "tells Usage data that the person looks at changes, not a setting",
        &["changes_looked_at"],
    ),
    (
        "useskill.rs",
        "a chat's own acts",
        &["chat_skills", "use_skill"],
    ),
    (
        "vaultroute.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "vault_refusals",
            "allow_refused_vault",
            "keep_vault_blocked",
            "put_away_refused_vault",
        ],
    ),
    (
        "vaults.rs",
        "reads a vault, or tries a sign-in before anything is written",
        &[
            "vault_list",
            "vault_entries",
            "vault_open",
            "vault_refresh",
            "vault_secret_reveal",
            "vault_secret_copy",
            "vault_setup_accounts",
            "vault_setup_begin",
            "vault_setup_test",
        ],
    ),
    (
        "views.rs",
        "the window's views on this machine",
        &[
            "open_view",
            "run_action",
            "reopened_views",
            "worked_here",
            "window_views",
            "reopened_focuses",
            "window_focus",
        ],
    ),
    (
        "windowprefs.rs",
        "the window's Notices on this machine",
        &["set_dismissed"],
    ),
    (
        "windows.rs",
        "which window shows a project",
        &["move_projects", "show_window_holding"],
    ),
    (
        "windows.rs",
        "asks the holder window to show Settings over it: writes no setting, and refuses another project's window",
        &["ask_settings_in_holder"],
    ),
    (
        "workitem.rs",
        "work items",
        &["work_item", "save_work_item"],
    ),
    (
        "worklinks.rs",
        "work items",
        &["chat_work_link", "chat_work_unlink", "chat_work_item"],
    ),
    ("workmodel.rs", "reads, and writes nothing", &["work_model"]),
    (
        "workspaces.rs",
        "a workspace's own life and repos",
        &[
            "workspace_create",
            "workspace_vision",
            "workspace_focused",
            "workspace_at_risk",
            "workspace_remove",
            "workspace_rename",
            "workspace_starts_fresh",
            "reachable_repos",
            "take_repos",
            "clone_repo",
            "cancel_clone_repo",
            "drop_repo",
            "drop_repo_membership",
        ],
    ),
    (
        "workspacewrites.rs",
        "the Files tree",
        &[
            "workspace_files_new_file",
            "workspace_files_new_folder",
            "workspace_files_rename",
            "workspace_files_trash",
            "workspace_files_import",
            "workspace_files_import_dropped",
        ],
    ),
    (
        "worktrees.rs",
        "branch folders",
        &[
            "worktree_of_chat",
            "worktree_list",
            "worktree_states",
            "worktree_remove",
            "worktree_done",
            "worktree_add",
            "worktree_merge",
            "worktree_merge_question",
        ],
    ),
    (
        "yoursandbox.rs",
        "reads, and writes nothing",
        &["plain_file_vaults", "sandbox_levels_waiting"],
    ),
    (
        "artifacts/history.rs",
        "a workspace's artifacts",
        &[
            "artifact_history",
            "artifact_open_as_of",
            "artifact_compare",
        ],
    ),
    (
        "skillgrade/after_edit.rs",
        "Skill studio",
        &[
            "skill_grade_after_edit",
            "skill_grade_after_edit_on",
            "skill_grade_after_edit_off",
        ],
    ),
    (
        "skillgrade/batch.rs",
        "Skill studio",
        &[
            "skill_grades_plan",
            "skill_grades_resume_plan",
            "skill_grades_start",
            "skill_grades_stop",
            "skill_grades_running",
        ],
    ),
    (
        "skillgrade/drafted.rs",
        "Skill studio",
        &[
            "skill_draft_grade",
            "skill_draft_grade_plan",
            "skill_draft_grade_set_cap",
            "skill_draft_grade_start",
        ],
    ),
    (
        "skillgrade/resumed.rs",
        "Skill studio",
        &["skill_grade_resume_plan", "skill_grade_resume"],
    ),
    (
        "skillsources/extension.rs",
        "Skill studio",
        &[
            "skill_extension_sources",
            "skill_extension_source_browse",
            "skill_extension_install_review",
            "skill_extension_install_set_review",
            "skill_extension_install",
            "skill_extension_update_review",
            "skill_extension_update",
        ],
    ),
    (
        "skillsources/policy.rs",
        "Skill studio",
        &["skill_policy", "skill_acts"],
    ),
];

/// **The vault moves that name no project** (#10336), as (file under `src/`, command, why no
/// window check). A window check asks whether the calling window shows the project a command
/// names; these name none, so there is nothing to check. Each is held here to taking no project:
/// one that comes to take one is caught, and is window-checked or listed in
/// [`NOT_SETTINGS_WRITES`].
const VAULT_MOVES_NAMING_NO_PROJECT: &[(&str, &str, &str)] = &[(
    "vaultswaiting.rs",
    "finish_moving_vaults",
    "finishes, across every project on this machine, the keychain copy this launch began \
     itself, over the list the launch left (no window chooses a project or a vault), and the \
     system asks the person for each item; every window draws its Notice (#1306, #1311)",
)];

/// #10336: each vault move listed as naming no project is a command of the app, in its file,
/// that takes no project.
#[test]
fn the_vault_moves_listed_as_naming_no_project_take_none() {
    let sources: Vec<&str> = VAULT_MOVES_NAMING_NO_PROJECT
        .iter()
        .map(|(file, _, _)| source_of(file))
        .collect();
    let carrying = types_carrying_a_project(&sources);
    let wrong: Vec<&str> = VAULT_MOVES_NAMING_NO_PROJECT
        .iter()
        .filter(|(file, name, _)| {
            commands_in(source_of(file))
                .into_iter()
                .find(|(command, _)| command == name)
                .is_none_or(|(_, params)| words(params).any(|word| carrying.contains(word)))
        })
        .map(|(_, name, _)| *name)
        .collect();
    assert!(
        wrong.is_empty(),
        "these are not commands there, or they take a project: {wrong:?}"
    );
}

/// Every command in this crate's sources that takes a project, a `PlaneId` or a type carrying
/// one ([`types_carrying_a_project`]), as (file under `src/`, name). Test modules are left
/// out: their stand-ins share a real command's name.
fn commands_naming_a_project() -> Vec<(String, String)> {
    fn walk(dir: &std::path::Path, src: &std::path::Path, found: &mut Vec<(String, String)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .unwrap_or_else(|err| panic!("{} could not be read: {err}", dir.display()))
            .map(|entry| entry.expect("a source entry reads").path())
            .collect();
        entries.sort();
        for path in entries {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if path.is_dir() {
                if name != "tests" {
                    walk(&path, src, found);
                }
                continue;
            }
            if !name.ends_with(".rs") || name == "tests.rs" {
                continue;
            }
            let file: Vec<_> = path
                .strip_prefix(src)
                .expect("under src")
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            let source = std::fs::read_to_string(&path).expect("a source file reads");
            found.push((file.join("/"), source));
        }
    }
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut sources = Vec::new();
    walk(&src, &src, &mut sources);
    let carrying =
        types_carrying_a_project(&sources.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>());
    sources
        .iter()
        .flat_map(|(file, source)| {
            commands_in(source)
                .into_iter()
                .filter(|(_, params)| words(params).any(|word| carrying.contains(word)))
                .map(|(command, _)| (file.clone(), command.to_owned()))
        })
        .collect()
}

/// #10003: every command of the app that names a project is a write the table checks or one
/// listed, with its reason, as no settings write, so a new write cannot skip the check
/// unnoticed.
#[test]
fn every_command_that_names_a_project_is_a_checked_write_or_listed_with_why_it_is_not_one() {
    let unlisted: Vec<String> = commands_naming_a_project()
        .into_iter()
        .filter(|(file, name)| {
            !WINDOW_CHECKED_WRITES
                .iter()
                .any(|(listed_file, listed)| listed_file == file && listed == name)
                && !NOT_SETTINGS_WRITES.iter().any(|(listed_file, _, names)| {
                    listed_file == file && names.contains(&name.as_str())
                })
        })
        .map(|(file, name)| format!("{file}: {name}"))
        .collect();
    assert!(
        unlisted.is_empty(),
        "these commands name a project and are on neither list: {unlisted:?}"
    );
}

/// #10003: the list of commands that are no settings writes names only commands that are
/// there, so a row left behind by a rename or a removal is caught.
#[test]
fn the_commands_listed_as_no_settings_writes_are_commands_that_name_a_project() {
    let there = commands_naming_a_project();
    let stale: Vec<String> = NOT_SETTINGS_WRITES
        .iter()
        .flat_map(|(file, _, names)| names.iter().map(move |name| (*file, *name)))
        .filter(|(file, name)| !there.iter().any(|(f, n)| f == file && n == name))
        .map(|(file, name)| format!("{file}: {name}"))
        .collect();
    assert!(
        stale.is_empty(),
        "these listed commands are not there: {stale:?}"
    );
}
