// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The executor**: a validated operation walked from its root, each field's arguments read
//! from the document and its variables, its value from a resolver ([`super::resolve`]), and its
//! selection completed against the type the schema says it returns. Fields are collected as the
//! specification collects them: by response key (alias or name), through inline fragments and
//! named ones whose type condition the object meets, `@skip` and `@include` honoured, so one key
//! selected twice merges its selections. A `null` where the schema says non-null goes up to the
//! nearest field that may be null, with an error, as the specification has it: a null item of
//! a `[T!]` list nulls the list where the list may be null, never more.
//!
//! A fragment that spreads itself is refused before execution ([`super::validate`]); as a
//! defence in depth, execution also stops [`MAX_DEPTH`] objects down with an error, so no
//! document can run the executor out of stack, and stops after [`MAX_FIELDS`] fields with one
//! error, so no document can make it work for hours through aliases that fan out.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};

use base64::Engine as _;
use graphql_parser::Pos;
use graphql_parser::query::{
    Definition, Document, Field, FragmentDefinition, Selection, SelectionSet, TypeCondition,
};
use serde_json::{Map, Value, json};

use super::resolve::{self, Obj};
use super::schema::{FieldDef, Schema, TypeRef, named, schema};
use super::validate::to_json;
use crate::FakeForge;

/// What a resolver answers: a value the executor completes against the field's type.
#[derive(Clone)]
pub(crate) enum Out {
    Null,
    /// A scalar or an enum value, as JSON.
    Leaf(Value),
    Obj(Obj),
    List(Vec<Out>),
    /// No value, and an error of GitHub's `type` at this place: one item of a list that is not
    /// found, while the others are.
    Error(&'static str, String),
}

impl Out {
    pub(crate) fn leaf(value: impl Into<Value>) -> Self {
        Self::Leaf(value.into())
    }

    /// `value`, or `null` where it is `None`.
    pub(crate) fn maybe<T: Into<Value>>(value: Option<T>) -> Self {
        value.map_or(Self::Null, |v| Self::Leaf(v.into()))
    }
}

/// Why a resolver gives no value.
pub(crate) enum Fail {
    /// A field of the schema the fake has no resolver for.
    NoResolver,
    /// What the fake does not model, named: an argument value, a search term, a method.
    NotModelled(String),
    /// GitHub's `NOT_FOUND`.
    NotFound(String),
    /// GitHub's `UNPROCESSABLE`: what a mutation refused.
    Unprocessable(String),
    /// A connection's paging refused, with GitHub's `type` for it.
    Paging(&'static str, String),
}

/// How many objects deep execution goes before it answers an error in place of the object.
/// GitHub's own documents go nowhere near it; it is there so that a document the validation
/// let through cannot overflow the stack.
pub(crate) const MAX_DEPTH: usize = 64;

/// How many fields one execution resolves before it answers one error and stops. Depth does not
/// bound work: aliases spreading acyclic fragments double it at each level, so a document well
/// inside [`MAX_DEPTH`] can ask for billions of fields. GitHub's own documents resolve a few
/// thousand at most; graphql-js's full `IntrospectionQuery` resolves about 120,000 against the
/// vendored schema, so the budget sits well above that. Introspection is counted like any other
/// field, not exempt: aliased `ofType` spreads fan out as well as any other field does.
pub(crate) const MAX_FIELDS: usize = 1_000_000;

/// What a field that spawned `git` costs besides itself, in fields. The budget counts fields,
/// not work: with this, a document can spawn about `MAX_FIELDS / GIT_COST` processes at most, and
/// [`Cx::git`] makes a repeated read free.
pub(crate) const GIT_COST: usize = 5_000;

/// GitHub's error types for a connection's paging. Unverified: the types wait for a capture
/// (A7c); the messages are GitHub's as its documentation and clients show them.
const MISSING_PAGINATION_BOUNDARIES: &str = "MISSING_PAGINATION_BOUNDARIES";
const EXCESSIVE_PAGINATION: &str = "EXCESSIVE_PAGINATION";
const INVALID_CURSOR_ARGUMENTS: &str = "INVALID_CURSOR_ARGUMENTS";

/// A field's arguments, as sent: an argument the client left out is not here, and each
/// resolver gives its own default, as GitHub's do. Reading one marks it, so an argument a
/// resolver never read is found ([`Self::unread`]) and named, never ignored.
pub(crate) struct Args {
    values: Map<String, Value>,
    read: RefCell<BTreeSet<String>>,
}

impl Args {
    pub(crate) fn new(values: Map<String, Value>) -> Self {
        Self {
            values,
            read: RefCell::new(BTreeSet::new()),
        }
    }

    /// Argument `name`, `null` where it was not sent.
    pub(crate) fn get(&self, name: &str) -> &Value {
        self.read.borrow_mut().insert(name.to_owned());
        self.values.get(name).unwrap_or(&Value::Null)
    }

    /// Whether argument `name` was sent at all, a null included.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.read.borrow_mut().insert(name.to_owned());
        self.values.contains_key(name)
    }

    /// A list argument's strings, without marking it read.
    pub(crate) fn strs_unread(&self, name: &str) -> Option<Vec<String>> {
        self.values.get(name)?.as_array().map(|items| {
            items
                .iter()
                .filter_map(|i| i.as_str().map(str::to_owned))
                .collect()
        })
    }

    pub(crate) fn str(&self, name: &str) -> Option<&str> {
        self.get(name).as_str()
    }

    pub(crate) fn u64(&self, name: &str) -> Option<u64> {
        self.get(name).as_u64()
    }

    pub(crate) fn bool(&self, name: &str) -> Option<bool> {
        self.get(name).as_bool()
    }

    /// A list argument's strings.
    pub(crate) fn strs(&self, name: &str) -> Option<Vec<String>> {
        self.get(name).as_array().map(|items| {
            items
                .iter()
                .filter_map(|i| i.as_str().map(str::to_owned))
                .collect()
        })
    }

    /// An input object argument, read field by field in its turn.
    pub(crate) fn object(&self, name: &str) -> Self {
        match self.get(name) {
            Value::Object(map) => Self::new(map.clone()),
            _ => Self::new(Map::new()),
        }
    }

    /// The arguments sent with a value that no resolver read, as `name: value`.
    pub(crate) fn unread(&self) -> Vec<String> {
        let read = self.read.borrow();
        self.values
            .iter()
            .filter(|(k, v)| !v.is_null() && !read.contains(*k))
            .map(|(k, v)| format!("{k}: {v}"))
            .collect()
    }
}

/// The fields of one response key, and what they share.
type Group<'q> = Vec<&'q Field<'q, &'q str>>;

/// One execution.
pub(crate) struct Cx<'q> {
    pub(crate) forge: &'q FakeForge,
    pub(crate) schema: &'static Schema,
    fragments: HashMap<&'q str, &'q FragmentDefinition<'q, &'q str>>,
    variables: Map<String, Value>,
    errors: RefCell<Vec<Value>>,
    /// How many objects deep execution is now.
    depth: Cell<usize>,
    /// How many fields this execution has resolved, against [`MAX_FIELDS`].
    resolved: Cell<usize>,
    /// Whether the budget's one error has been answered.
    stopped: Cell<bool>,
    /// Each pull request read in full in this execution, as REST's `pulls/{n}` reads it: a
    /// mutation clears it.
    pub(crate) pulls: RefCell<HashMap<u64, Value>>,
    /// What this execution has read from git, by the sha it read (a sha's object never changes):
    /// a document that names one commit a thousand times spawns one `git`.
    pub(crate) git: RefCell<GitReads>,
}

/// What an execution has read from git ([`Cx::git`]).
#[derive(Default)]
pub(crate) struct GitReads {
    pub(crate) commits: HashMap<String, Option<Value>>,
    /// The commits of `base..head`, by the two shas.
    pub(crate) ranges: HashMap<(String, String), Vec<Value>>,
    /// Whether the default branch's tip holds a path, by the tip and the path.
    pub(crate) paths: HashMap<(String, String), bool>,
    /// The pull request templates of the default branch's tip, by the tip.
    pub(crate) templates: HashMap<String, Vec<Out>>,
}

impl<'q> Cx<'q> {
    pub(crate) fn new(
        forge: &'q FakeForge,
        doc: &'q Document<'q, &'q str>,
        variables: Map<String, Value>,
    ) -> Self {
        let fragments = doc
            .definitions
            .iter()
            .filter_map(|d| match d {
                Definition::Fragment(f) => Some((f.name, f)),
                Definition::Operation(_) => None,
            })
            .collect();
        Self {
            forge,
            schema: schema(),
            fragments,
            variables,
            errors: RefCell::new(Vec::new()),
            depth: Cell::new(0),
            resolved: Cell::new(0),
            stopped: Cell::new(false),
            pulls: RefCell::new(HashMap::new()),
            git: RefCell::new(GitReads::default()),
        }
    }

    /// Charges `cost` fields against [`MAX_FIELDS`] for work one field is more than: a read that
    /// spawned `git`, so a document that fans out over distinct objects stops soon.
    pub(crate) fn charge(&self, cost: usize) {
        self.resolved.set(self.resolved.get().saturating_add(cost));
    }

    pub(crate) fn into_errors(self) -> Vec<Value> {
        self.errors.into_inner()
    }

    /// The operation's root selection on `root`: `None` where a non-null field's null reached it.
    pub(crate) fn root(
        &self,
        root: &Obj,
        type_name: &'static str,
        set: &'q SelectionSet<'q, &'q str>,
    ) -> Option<Value> {
        self.object(root, type_name, &[set], &mut Vec::new(), set.span.0)
    }

    fn record(&self, kind: Option<&str>, message: String, path: &[Value], pos: Pos) {
        let mut error = json!({
            "path": path,
            "locations": [{"line": pos.line, "column": pos.column}],
            "message": message,
        });
        if let Some(kind) = kind {
            error["type"] = json!(kind);
        }
        self.errors.borrow_mut().push(error);
    }

    /// An error for what the fake does not model, and its unknown row.
    fn not_modelled(&self, what: &str, path: &[Value], pos: Pos) {
        let row = format!("POST {} {what}", super::PATH);
        self.forge
            .unknown
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(row);
        self.record(
            Some("NOT_MODELLED"),
            format!("the fake forge does not model {what}"),
            path,
            pos,
        );
    }

    fn skipped(&self, directives: &[graphql_parser::query::Directive<'q, &'q str>]) -> bool {
        directives.iter().any(|d| {
            let condition = d
                .arguments
                .iter()
                .find(|(name, _)| *name == "if")
                .map(|(_, v)| to_json(v, &self.variables))
                .and_then(|v| v.as_bool());
            matches!(
                (d.name, condition),
                ("skip", Some(true)) | ("include", Some(false))
            )
        })
    }

    /// The fields of `sets` for an object of type `object`, grouped by response key in the
    /// order they are first selected.
    fn collect(
        &self,
        object: &str,
        sets: &[&'q SelectionSet<'q, &'q str>],
        groups: &mut Vec<(&'q str, Group<'q>)>,
        visited: &mut BTreeSet<&'q str>,
    ) {
        for set in sets {
            for selection in &set.items {
                match selection {
                    Selection::Field(f) => {
                        if self.skipped(&f.directives) {
                            continue;
                        }
                        let key = f.alias.unwrap_or(f.name);
                        match groups.iter_mut().find(|(k, _)| *k == key) {
                            Some((_, group)) => group.push(f),
                            None => groups.push((key, vec![f])),
                        }
                    }
                    Selection::InlineFragment(i) => {
                        if self.skipped(&i.directives) {
                            continue;
                        }
                        let applies = match &i.type_condition {
                            Some(TypeCondition::On(on)) => self.schema.is_a(object, on),
                            None => true,
                        };
                        if applies {
                            self.collect(object, &[&i.selection_set], groups, visited);
                        }
                    }
                    Selection::FragmentSpread(s) => {
                        if self.skipped(&s.directives) || !visited.insert(s.fragment_name) {
                            continue;
                        }
                        let Some(f) = self.fragments.get(s.fragment_name) else {
                            continue;
                        };
                        let TypeCondition::On(on) = f.type_condition;
                        if self.schema.is_a(object, on) {
                            self.collect(object, &[&f.selection_set], groups, visited);
                        }
                    }
                }
            }
        }
    }

    /// `obj`'s fields that `sets` select, where field `pos` reads it.
    fn object(
        &self,
        obj: &Obj,
        declared: &'static str,
        sets: &[&'q SelectionSet<'q, &'q str>],
        path: &mut Vec<Value>,
        pos: Pos,
    ) -> Option<Value> {
        if self.depth.get() >= MAX_DEPTH {
            // Unverified: the fake's own words, as GitHub answers no such depth (A7c).
            self.record(
                None,
                format!("the fake forge stops executing at a depth of {MAX_DEPTH} objects"),
                path,
                pos,
            );
            return None;
        }
        self.depth.set(self.depth.get() + 1);
        let value = self.fields(obj, declared, sets, path);
        self.depth.set(self.depth.get() - 1);
        value
    }

    fn fields(
        &self,
        obj: &Obj,
        declared: &'static str,
        sets: &[&'q SelectionSet<'q, &'q str>],
        path: &mut Vec<Value>,
    ) -> Option<Value> {
        let runtime = resolve::typename(obj, declared);
        let mut groups = Vec::new();
        self.collect(runtime, sets, &mut groups, &mut BTreeSet::new());
        let mut map = Map::new();
        for (key, group) in groups {
            path.push(json!(key));
            let value = if group[0].name == "__typename" {
                Some(json!(runtime))
            } else {
                self.field(obj, runtime, &group, path)
            };
            path.pop();
            map.insert(key.to_owned(), value?);
        }
        Some(Value::Object(map))
    }

    /// The arguments of field `f`, as `def` types them: a single value where a list is asked
    /// for is a list of one, as the specification coerces it.
    fn args(&self, def: &FieldDef, f: &Field<'q, &'q str>) -> Args {
        let mut values = Map::new();
        for (name, value) in &f.arguments {
            let json = to_json(value, &self.variables);
            let ty = def.arguments.iter().find(|a| a.name == *name);
            let json = match ty {
                Some(arg) => listed(&arg.value_type, json),
                None => json,
            };
            values.insert((*name).to_owned(), json);
        }
        Args::new(values)
    }

    fn field(
        &self,
        obj: &Obj,
        runtime: &'static str,
        group: &Group<'q>,
        path: &mut Vec<Value>,
    ) -> Option<Value> {
        let f = group[0];
        // Past the budget, every field stops at once, and only the first says why: its `None`
        // empties each object it is in, so the rest of the document is never walked.
        let resolved = self.resolved.get() + 1;
        self.resolved.set(resolved);
        if resolved > MAX_FIELDS {
            // Charged work can jump past `MAX_FIELDS + 1`, so the first field over says why.
            if !self.stopped.replace(true) {
                // Unverified: the fake's own words, as GitHub limits a document by its cost
                // before it runs (A7c). Not modelled, so an unknown row names it.
                self.not_modelled(
                    &format!("a document that resolves more than {MAX_FIELDS} fields"),
                    path,
                    f.position,
                );
            }
            return None;
        }
        let def = self
            .schema
            .field(runtime, f.name)
            .expect("a validated document selects only fields its types have");
        let nullable = !matches!(def.field_type, TypeRef::NonNullType(_));
        let fail = |this: &Self| {
            let _ = this;
            if nullable { Some(Value::Null) } else { None }
        };
        let args = self.args(def, f);
        if let Some((kind, message)) = self.paging(def, group, &args) {
            self.record(kind, message, path, f.position);
            return fail(self);
        }
        let named_here = format!("{runtime}.{}", f.name);
        match resolve::field(self, obj, f.name, &args) {
            Ok(out) => {
                let unread = args.unread();
                if !unread.is_empty() {
                    self.not_modelled(
                        &format!("{named_here}({})", unread.join(", ")),
                        path,
                        f.position,
                    );
                    return fail(self);
                }
                let sets: Vec<&SelectionSet<'q, &'q str>> =
                    group.iter().map(|f| &f.selection_set).collect();
                self.complete(&def.field_type, out, &sets, path, &named_here, f.position)
            }
            Err(Fail::NoResolver) => {
                self.not_modelled(&named_here, path, f.position);
                fail(self)
            }
            Err(Fail::NotModelled(what)) => {
                self.not_modelled(&format!("{named_here}: {what}"), path, f.position);
                fail(self)
            }
            Err(Fail::NotFound(message)) => {
                self.record(Some("NOT_FOUND"), message, path, f.position);
                fail(self)
            }
            Err(Fail::Unprocessable(message)) => {
                self.record(Some("UNPROCESSABLE"), message, path, f.position);
                fail(self)
            }
            Err(Fail::Paging(kind, message)) => {
                self.record(Some(kind), message, path, f.position);
                fail(self)
            }
        }
    }

    /// A list's `items`, each completed as type `inner`: `None` where an item's null met a
    /// non-null `inner`, which the list's own place then answers.
    fn items(
        &self,
        inner: &'static TypeRef,
        items: Vec<Out>,
        sets: &[&'q SelectionSet<'q, &'q str>],
        path: &mut Vec<Value>,
        field: &str,
        pos: Pos,
    ) -> Option<Value> {
        let mut values = Vec::with_capacity(items.len());
        for (i, item) in items.into_iter().enumerate() {
            path.push(json!(i));
            let value = self.complete(inner, item, sets, path, field, pos);
            path.pop();
            values.push(value?);
        }
        Some(Value::Array(values))
    }

    /// GitHub's own errors for a connection's paging, with their types: `first` and `last`
    /// together, more than 100 of either, or its `nodes` or `edges` asked for (directly or
    /// through a fragment) with neither. Unverified: the message for `first` with `last` and the
    /// types wait for a capture (A7c).
    fn paging(
        &self,
        def: &FieldDef,
        group: &Group<'q>,
        args: &Args,
    ) -> Option<(Option<&'static str>, String)> {
        let takes = |name: &str| def.arguments.iter().any(|a| a.name == name);
        let connection = named(&def.field_type);
        if !(takes("first") && takes("last") && connection.ends_with("Connection")) {
            return None;
        }
        let name = group[0].name;
        let first = args.values.get("first").and_then(Value::as_i64);
        let last = args.values.get("last").and_then(Value::as_i64);
        if first.is_some() && last.is_some() {
            return Some((
                None,
                format!(
                    "Passing both `first` and `last` to paginate the `{name}` connection is not supported."
                ),
            ));
        }
        for (arg, n) in [("first", first), ("last", last)] {
            if let Some(n) = n.filter(|n| *n > 100) {
                return Some((
                    Some(EXCESSIVE_PAGINATION),
                    format!(
                        "Requesting {n} records on the `{name}` connection exceeds the `{arg}` limit of 100 records."
                    ),
                ));
            }
        }
        if first.is_some() || last.is_some() {
            return None;
        }
        let sets: Vec<&'q SelectionSet<'q, &'q str>> =
            group.iter().map(|f| &f.selection_set).collect();
        let mut groups = Vec::new();
        self.collect(connection, &sets, &mut groups, &mut BTreeSet::new());
        let lists = groups
            .iter()
            .flat_map(|(_, fields)| fields)
            .any(|f| f.name == "nodes" || f.name == "edges");
        lists.then(|| {
            (
                Some(MISSING_PAGINATION_BOUNDARIES),
                format!(
                    "You must provide a `first` or `last` value to properly paginate the `{name}` connection."
                ),
            )
        })
    }

    /// `out` completed as type `ty`: `None` where a null met a non-null type.
    fn complete(
        &self,
        ty: &'static TypeRef,
        out: Out,
        sets: &[&'q SelectionSet<'q, &'q str>],
        path: &mut Vec<Value>,
        field: &str,
        pos: Pos,
    ) -> Option<Value> {
        match ty {
            TypeRef::NonNullType(inner) => {
                let errors = self.errors.borrow().len();
                match self.complete(inner, out, sets, path, field, pos) {
                    Some(Value::Null) | None => {
                        // A null with no error of its own beneath it is the resolver's fault.
                        if self.errors.borrow().len() == errors {
                            self.record(
                                None,
                                format!("Cannot return null for non-nullable field {field}"),
                                path,
                                pos,
                            );
                        }
                        None
                    }
                    some => some,
                }
            }
            // A nullable position: a null from below stops here.
            TypeRef::ListType(inner) => match out {
                Out::Null => Some(Value::Null),
                Out::List(items) => self.items(inner, items, sets, path, field, pos),
                one => self.complete(inner, one, sets, path, field, pos),
            }
            .or(Some(Value::Null)),
            TypeRef::NamedType(name) => match out {
                Out::Null => Some(Value::Null),
                Out::Leaf(value) => Some(value),
                Out::Obj(obj) => self
                    .object(&obj, name, sets, path, pos)
                    .or(Some(Value::Null)),
                Out::Error(kind, message) => {
                    self.record(Some(kind), message, path, pos);
                    Some(Value::Null)
                }
                Out::List(_) => {
                    self.record(
                        None,
                        format!("the fake forge answered a list for {field}, which is no list"),
                        path,
                        pos,
                    );
                    Some(Value::Null)
                }
            },
        }
    }
}

/// `value` as a list where `ty` is one and `value` is a single value.
fn listed(ty: &TypeRef, value: Value) -> Value {
    match ty {
        TypeRef::NonNullType(inner) => listed(inner, value),
        TypeRef::ListType(_) => match value {
            Value::Array(_) | Value::Null => value,
            one => Value::Array(vec![one]),
        },
        TypeRef::NamedType(_) => value,
    }
}

/// A connection's page: what `nodes`, `edges`, `pageInfo` and `totalCount` read.
#[derive(Clone)]
pub(crate) struct Page {
    /// Each item, with its 1-based place in the whole list (its cursor).
    pub(crate) items: Vec<(usize, Out)>,
    pub(crate) total: usize,
    pub(crate) has_next: bool,
    pub(crate) has_previous: bool,
    /// Fields a connection has besides these (a rollup's `checkRunCount`), by name.
    pub(crate) extra: Vec<(&'static str, Out)>,
}

/// The cursor of the item at 1-based place `n`. **A cursor is a position**, not an item's
/// identity: it is stable only while the list does not change, so a page read after an item was
/// added, closed or reordered may repeat or skip one, where GitHub's cursor names the item.
pub(crate) fn cursor(n: usize) -> String {
    base64::engine::general_purpose::STANDARD.encode(format!("cursor:{n}"))
}

fn place(cursor: &str) -> Option<usize> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(cursor)
        .ok()?;
    String::from_utf8(bytes)
        .ok()?
        .strip_prefix("cursor:")?
        .parse()
        .ok()
}

/// The page of `all` that `first`, `last`, `after` and `before` ask for.
pub(crate) fn page(all: Vec<Out>, args: &Args) -> Result<Page, Fail> {
    let total = all.len();
    let mut items: Vec<(usize, Out)> = all
        .into_iter()
        .enumerate()
        .map(|(i, o)| (i + 1, o))
        .collect();
    for (name, keep_after) in [("after", true), ("before", false)] {
        let Some(c) = args.str(name) else {
            continue;
        };
        let n = place(c).ok_or_else(|| {
            Fail::Paging(
                INVALID_CURSOR_ARGUMENTS,
                format!("`{c}` does not appear to be a valid cursor."),
            )
        })?;
        items.retain(|(i, _)| if keep_after { *i > n } else { *i < n });
    }
    let mut has_next = false;
    let mut has_previous = false;
    if let Some(first) = args.u64("first") {
        let first = usize::try_from(first).unwrap_or(usize::MAX);
        has_next = items.len() > first;
        items.truncate(first);
    }
    if let Some(last) = args.u64("last") {
        let last = usize::try_from(last).unwrap_or(usize::MAX);
        has_previous = items.len() > last;
        let skip = items.len().saturating_sub(last);
        items.drain(..skip);
    }
    Ok(Page {
        items,
        total,
        has_next,
        has_previous,
        extra: Vec::new(),
    })
}
