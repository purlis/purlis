// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What GitHub refuses before it runs anything**, in graphql-ruby's words (GitHub runs
//! graphql-ruby): the whole document is checked against the schema, and a document with any
//! error is answered with its errors and no `data`.

use std::collections::{BTreeSet, HashMap};

use graphql_parser::Pos;
use graphql_parser::query::{
    Definition, Document, Field, OperationDefinition, Selection, SelectionSet, Type, TypeCondition,
    Value as Gql, VariableDefinition,
};
use serde_json::{Map, Value, json};

use super::schema::{Kind as TypeKind, Schema, written};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Query,
    Mutation,
    Subscription,
}

/// One operation of a document.
pub(crate) struct Operation<'q> {
    pub(crate) kind: Kind,
    name: Option<&'q str>,
    pub(crate) root_type: &'static str,
    variables: &'q [VariableDefinition<'q, &'q str>],
    pub(crate) selection_set: &'q SelectionSet<'q, &'q str>,
}

impl Operation<'_> {
    /// How graphql-ruby names an operation in a message: `PullRequestList`, or
    /// `anonymous query`.
    fn label(&self) -> String {
        match self.name {
            Some(name) => name.to_owned(),
            None => format!("anonymous {}", self.keyword()),
        }
    }

    fn keyword(&self) -> &'static str {
        match self.kind {
            Kind::Query => "query",
            Kind::Mutation => "mutation",
            Kind::Subscription => "subscription",
        }
    }
}

fn operations<'q>(doc: &'q Document<'q, &'q str>) -> Vec<Operation<'q>> {
    doc.definitions
        .iter()
        .filter_map(|d| match d {
            Definition::Operation(op) => Some(op),
            Definition::Fragment(_) => None,
        })
        .map(|op| match op {
            OperationDefinition::SelectionSet(set) => Operation {
                kind: Kind::Query,
                name: None,
                root_type: "Query",
                variables: &[],
                selection_set: set,
            },
            OperationDefinition::Query(q) => Operation {
                kind: Kind::Query,
                name: q.name,
                root_type: "Query",
                variables: &q.variable_definitions,
                selection_set: &q.selection_set,
            },
            OperationDefinition::Mutation(m) => Operation {
                kind: Kind::Mutation,
                name: m.name,
                root_type: "Mutation",
                variables: &m.variable_definitions,
                selection_set: &m.selection_set,
            },
            OperationDefinition::Subscription(s) => Operation {
                kind: Kind::Subscription,
                name: s.name,
                root_type: "Subscription",
                variables: &s.variable_definitions,
                selection_set: &s.selection_set,
            },
        })
        .collect()
}

/// The operation `name` picks, or the one operation there is.
pub(crate) fn operation<'q>(
    doc: &'q Document<'q, &'q str>,
    name: Option<&str>,
) -> Result<Operation<'q>, String> {
    let mut all = operations(doc);
    match name {
        Some(name) => all
            .into_iter()
            .find(|op| op.name == Some(name))
            .ok_or_else(|| format!("No operation named \"{name}\"")),
        None if all.len() == 1 => Ok(all.remove(0)),
        None if all.is_empty() => Err("No operations in query document".to_owned()),
        None => Err("An operation name is required".to_owned()),
    }
}

fn located(message: String, pos: Pos, path: &[String], extensions: Value) -> Value {
    let mut error = json!({
        "path": path,
        "locations": [{"line": pos.line, "column": pos.column}],
        "message": message,
    });
    if !extensions.is_null() {
        error["extensions"] = extensions;
    }
    error
}

/// Every error GitHub would find in `doc`, in document order.
pub(crate) fn document<'a>(schema: &Schema, doc: &'a Document<'a, &'a str>) -> Vec<Value> {
    let fragments: HashMap<&str, _> = doc
        .definitions
        .iter()
        .filter_map(|d| match d {
            Definition::Fragment(f) => Some((f.name, f)),
            Definition::Operation(_) => None,
        })
        .collect();
    let mut walk = Walk {
        schema,
        fragments: &fragments,
        errors: Vec::new(),
        spread: BTreeSet::new(),
    };
    for definition in &doc.definitions {
        match definition {
            Definition::Operation(_) => {}
            Definition::Fragment(f) => {
                let TypeCondition::On(on) = f.type_condition;
                let path = vec![format!("fragment {}", f.name)];
                if schema.kind(on).is_none() {
                    walk.errors.push(located(
                        format!("No such type {on}, so it can't be a fragment condition"),
                        f.position,
                        &path,
                        json!({"code": "undefinedType", "typeName": on}),
                    ));
                } else {
                    walk.selections(&f.selection_set, on, &path);
                }
            }
        }
    }
    for op in operations(doc) {
        let path = vec![match op.name {
            Some(name) => format!("{} {name}", op.keyword()),
            None => op.keyword().to_owned(),
        }];
        walk.selections(op.selection_set, op.root_type, &path);
        // Variables: each one used is declared, and each one declared is used.
        let mut used = BTreeSet::new();
        let mut seen = BTreeSet::new();
        uses(op.selection_set, &fragments, &mut used, &mut seen);
        let declared: BTreeSet<&str> = op.variables.iter().map(|v| v.name).collect();
        for (name, pos) in &used {
            if !declared.contains(name.as_str()) {
                walk.errors.push(located(
                    format!(
                        "Variable ${name} is used by {} but not declared",
                        op.label()
                    ),
                    *pos,
                    &path,
                    json!({"code": "variableNotDefined", "variableName": name}),
                ));
            }
        }
        for variable in op.variables {
            if !used.iter().any(|(name, _)| name == variable.name) {
                walk.errors.push(located(
                    format!(
                        "Variable ${} is declared by {} but not used",
                        variable.name,
                        op.label()
                    ),
                    variable.position,
                    &path,
                    json!({"code": "variableNotUsed", "variableName": variable.name}),
                ));
            }
        }
    }
    walk.errors.extend(infinite_loops(doc, &fragments));
    for (name, f) in &fragments {
        if !walk.spread.contains(*name) {
            walk.errors.push(located(
                format!("Fragment {name} was defined, but not used"),
                f.position,
                &[format!("fragment {name}")],
                json!({"code": "useAndDefineFragment", "fragmentName": name}),
            ));
        }
    }
    walk.errors
}

/// graphql-ruby's `FragmentsAreFinite`: each fragment that reaches itself through the fragments
/// it spreads, in document order. Unverified: the error's shape past its message and code waits
/// for a capture (A7c).
fn infinite_loops<'q>(
    doc: &'q Document<'q, &'q str>,
    fragments: &HashMap<&'q str, &'q graphql_parser::query::FragmentDefinition<'q, &'q str>>,
) -> Vec<Value> {
    let mut errors = Vec::new();
    for definition in &doc.definitions {
        let Definition::Fragment(f) = definition else {
            continue;
        };
        let mut reached = BTreeSet::new();
        let mut next = Vec::new();
        spreads(&f.selection_set, &mut next);
        while let Some(name) = next.pop() {
            if reached.insert(name)
                && let Some(spread) = fragments.get(name)
            {
                spreads(&spread.selection_set, &mut next);
            }
        }
        if reached.contains(f.name) {
            errors.push(located(
                format!("Fragment {} contains an infinite loop", f.name),
                f.position,
                &[format!("fragment {}", f.name)],
                json!({"code": "infiniteLoop", "fragmentName": f.name}),
            ));
        }
    }
    errors
}

/// The name of each fragment `set` spreads, inline fragments and fields' selections included.
fn spreads<'q>(set: &'q SelectionSet<'q, &'q str>, names: &mut Vec<&'q str>) {
    for selection in &set.items {
        match selection {
            Selection::Field(f) => spreads(&f.selection_set, names),
            Selection::InlineFragment(i) => spreads(&i.selection_set, names),
            Selection::FragmentSpread(s) => names.push(s.fragment_name),
        }
    }
}

/// Every variable `set` uses, through the fragments it spreads, with where it is first used.
fn uses<'q>(
    set: &'q SelectionSet<'q, &'q str>,
    fragments: &HashMap<&'q str, &'q graphql_parser::query::FragmentDefinition<'q, &'q str>>,
    used: &mut BTreeSet<(String, Pos)>,
    seen: &mut BTreeSet<&'q str>,
) {
    fn value<'a>(v: &Gql<'a, &'a str>, pos: Pos, used: &mut BTreeSet<(String, Pos)>) {
        match v {
            Gql::Variable(name) => {
                if !used.iter().any(|(n, _)| n == name) {
                    used.insert(((*name).to_owned(), pos));
                }
            }
            Gql::List(items) => items.iter().for_each(|i| value(i, pos, used)),
            Gql::Object(fields) => fields.values().for_each(|i| value(i, pos, used)),
            _ => {}
        }
    }
    for selection in &set.items {
        match selection {
            Selection::Field(f) => {
                for (_, v) in &f.arguments {
                    value(v, f.position, used);
                }
                for d in &f.directives {
                    for (_, v) in &d.arguments {
                        value(v, d.position, used);
                    }
                }
                uses(&f.selection_set, fragments, used, seen);
            }
            Selection::InlineFragment(i) => uses(&i.selection_set, fragments, used, seen),
            Selection::FragmentSpread(s) => {
                if seen.insert(s.fragment_name)
                    && let Some(f) = fragments.get(s.fragment_name)
                {
                    uses(&f.selection_set, fragments, used, seen);
                }
            }
        }
    }
}

struct Walk<'s, 'q> {
    schema: &'s Schema,
    fragments: &'s HashMap<&'q str, &'q graphql_parser::query::FragmentDefinition<'q, &'q str>>,
    errors: Vec<Value>,
    spread: BTreeSet<&'q str>,
}

impl<'q> Walk<'_, 'q> {
    fn selections(&mut self, set: &'q SelectionSet<'q, &'q str>, on: &str, path: &[String]) {
        for selection in &set.items {
            match selection {
                Selection::Field(f) => self.field(f, on, path),
                Selection::InlineFragment(i) => {
                    let directives = i.directives.iter().map(|d| (d.name, d.position));
                    self.directives(directives, path);
                    let on = match &i.type_condition {
                        Some(TypeCondition::On(t)) => {
                            if self.schema.kind(t).is_none() {
                                self.errors.push(located(
                                    format!(
                                        "No such type {t}, so it can't be a fragment condition"
                                    ),
                                    i.position,
                                    path,
                                    json!({"code": "undefinedType", "typeName": t}),
                                ));
                                continue;
                            }
                            *t
                        }
                        None => on,
                    };
                    let mut path = path.to_vec();
                    path.push(format!("... on {on}"));
                    self.selections(&i.selection_set, on, &path);
                }
                Selection::FragmentSpread(s) => {
                    let directives = s.directives.iter().map(|d| (d.name, d.position));
                    self.directives(directives, path);
                    self.spread.insert(s.fragment_name);
                    if !self.fragments.contains_key(s.fragment_name) {
                        self.errors.push(located(
                            format!("Fragment {} was used, but not defined", s.fragment_name),
                            s.position,
                            path,
                            json!({"code": "useAndDefineFragment", "fragmentName": s.fragment_name}),
                        ));
                    }
                }
            }
        }
    }

    fn directives(&mut self, directives: impl Iterator<Item = (&'q str, Pos)>, path: &[String]) {
        for (name, pos) in directives {
            if !matches!(name, "include" | "skip") {
                self.errors.push(located(
                    format!("Directive @{name} is not defined"),
                    pos,
                    path,
                    json!({"code": "undefinedDirective", "directiveName": name}),
                ));
            }
        }
    }

    fn field(&mut self, f: &'q Field<'q, &'q str>, on: &str, path: &[String]) {
        let mut path = path.to_vec();
        path.push(f.alias.unwrap_or(f.name).to_owned());
        let directives = f.directives.iter().map(|d| (d.name, d.position));
        self.directives(directives, &path);
        if f.name == "__typename" {
            return;
        }
        if self.schema.kind(on) == Some(TypeKind::Union) {
            self.errors.push(located(
                format!("Selections can't be made directly on unions (see selections on {on})"),
                f.position,
                &path,
                json!({"code": "selectionMismatch", "nodeName": on}),
            ));
            return;
        }
        let Some(def) = self.schema.field(on, f.name) else {
            self.errors.push(located(
                format!("Field '{}' doesn't exist on type '{on}'", f.name),
                f.position,
                &path,
                json!({"code": "undefinedField", "typeName": on, "fieldName": f.name}),
            ));
            return;
        };
        for (name, value) in &f.arguments {
            match def.arguments.iter().find(|a| a.name == *name) {
                None => self.errors.push(located(
                    format!("Field '{}' doesn't accept argument '{name}'", f.name),
                    f.position,
                    &path,
                    json!({"code": "argumentNotAccepted", "name": f.name, "typeName": "Field", "argumentName": name}),
                )),
                Some(arg) => {
                    let mut problems = Vec::new();
                    literal_problems(self.schema, &arg.value_type, value, &mut problems);
                    if !problems.is_empty() {
                        self.errors.push(located(
                            format!(
                                "Argument '{name}' on Field '{}' has an invalid value ({}). Expected type '{}'.",
                                f.name,
                                shown(value),
                                written(&arg.value_type)
                            ),
                            f.position,
                            &path,
                            json!({"code": "argumentLiteralsIncompatible", "typeName": "Field", "argumentName": name}),
                        ));
                    }
                }
            }
        }
        let missing: Vec<&str> = def
            .arguments
            .iter()
            .filter(|a| matches!(a.value_type, Type::NonNullType(_)) && a.default_value.is_none())
            .filter(|a| !f.arguments.iter().any(|(n, _)| *n == a.name))
            .map(|a| a.name)
            .collect();
        if !missing.is_empty() {
            self.errors.push(located(
                format!(
                    "Field '{}' is missing required arguments: {}",
                    f.name,
                    missing.join(", ")
                ),
                f.position,
                &path,
                json!({"code": "missingRequiredArguments", "className": "Field", "name": f.name, "arguments": missing.join(", ")}),
            ));
        }
        let returns = super::schema::named(&def.field_type);
        let selected = !f.selection_set.items.is_empty();
        if self.schema.is_leaf(returns) && selected {
            let names: Vec<&str> = f
                .selection_set
                .items
                .iter()
                .filter_map(|s| match s {
                    Selection::Field(f) => Some(f.name),
                    _ => None,
                })
                .collect();
            let kind = if self.schema.kind(returns) == Some(TypeKind::Enum) {
                "enums"
            } else {
                "scalars"
            };
            self.errors.push(located(
                format!(
                    "Selections can't be made on {kind} (field '{}' returns {returns} but has selections [{}])",
                    f.name,
                    names.join(", ")
                ),
                f.position,
                &path,
                json!({"code": "selectionMismatch", "nodeName": format!("field '{}'", f.name), "typeName": returns}),
            ));
        } else if !self.schema.is_leaf(returns) && !selected {
            self.errors.push(located(
                format!(
                    "Field must have selections (field '{}' returns {returns} but has no selections. Did you mean '{} {{ ... }}'?)",
                    f.name, f.name
                ),
                f.position,
                &path,
                json!({"code": "selectionMismatch", "nodeName": format!("field '{}'", f.name), "typeName": returns}),
            ));
        } else if selected {
            self.selections(&f.selection_set, returns, &path);
        }
    }
}

/// A literal value as graphql-ruby prints it in a message.
pub(crate) fn shown<'a>(value: &Gql<'a, &'a str>) -> String {
    match value {
        Gql::Variable(name) => format!("${name}"),
        Gql::Int(n) => n.as_i64().unwrap_or_default().to_string(),
        Gql::Float(f) => f.to_string(),
        Gql::String(s) => format!("{s:?}"),
        Gql::Boolean(b) => b.to_string(),
        Gql::Null => "null".to_owned(),
        Gql::Enum(e) => (*e).to_owned(),
        Gql::List(items) => format!(
            "[{}]",
            items.iter().map(shown).collect::<Vec<_>>().join(", ")
        ),
        Gql::Object(fields) => format!(
            "{{{}}}",
            fields
                .iter()
                .map(|(k, v)| format!("{k}: {}", shown(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// One thing wrong with an input value: where in the value (input field names and list
/// places), and graphql-ruby's explanation.
struct Problem {
    path: Vec<Value>,
    explanation: String,
}

impl Problem {
    /// As graphql-ruby words it in a message: `for <path> (<explanation>)`, or the bare
    /// explanation at the top.
    fn worded(&self) -> String {
        if self.path.is_empty() {
            return self.explanation.clone();
        }
        let at: Vec<String> = self
            .path
            .iter()
            .map(|p| p.as_str().map_or_else(|| p.to_string(), str::to_owned))
            .collect();
        format!("for {} ({})", at.join("."), self.explanation)
    }
}

/// What is wrong with a literal argument for type `ty`: an input field its type does not have,
/// or a required one left out. A variable inside it is checked where the variable is.
fn literal_problems<'a, 'b>(
    schema: &Schema,
    ty: &Type<'a, &'a str>,
    value: &Gql<'b, &'b str>,
    problems: &mut Vec<Problem>,
) {
    if let Gql::Variable(_) = value {
        return;
    }
    // A variable inside the literal reads as null here; what would be said of that null is
    // said, if at all, of the variable.
    let mut at_variables = Vec::new();
    variable_paths(value, &mut Vec::new(), &mut at_variables);
    let json = to_json(value, &Map::new());
    let mut found = Vec::new();
    input_problems(schema, ty, &json, &mut Vec::new(), &mut found);
    problems.extend(
        found
            .into_iter()
            .filter(|p| !at_variables.contains(&p.path)),
    );
}

/// Where in literal `value` each variable stands, as a [`Problem`]'s path.
fn variable_paths<'a>(value: &Gql<'a, &'a str>, at: &mut Vec<Value>, out: &mut Vec<Vec<Value>>) {
    match value {
        Gql::Variable(_) => out.push(at.clone()),
        Gql::List(items) => {
            for (i, item) in items.iter().enumerate() {
                at.push(json!(i));
                variable_paths(item, at, out);
                at.pop();
            }
        }
        Gql::Object(fields) => {
            for (key, item) in fields {
                at.push(json!(key));
                variable_paths(item, at, out);
                at.pop();
            }
        }
        _ => {}
    }
}

/// What is wrong with input value `value`, at `at` in the whole, for type `ty`.
fn input_problems<'a>(
    schema: &Schema,
    ty: &Type<'a, &'a str>,
    value: &Value,
    at: &mut Vec<Value>,
    problems: &mut Vec<Problem>,
) {
    let problem = |at: &[Value], explanation: String| Problem {
        path: at.to_vec(),
        explanation,
    };
    match ty {
        Type::NonNullType(inner) => {
            if value.is_null() {
                problems.push(problem(at, "Expected value to not be null".to_owned()));
            } else {
                input_problems(schema, inner, value, at, problems);
            }
        }
        Type::ListType(inner) => match value {
            Value::Null => {}
            Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    at.push(json!(i));
                    input_problems(schema, inner, item, at, problems);
                    at.pop();
                }
            }
            one => input_problems(schema, inner, one, at, problems),
        },
        Type::NamedType(name) => match (schema.kind(name), value) {
            (_, Value::Null) => {}
            (Some(TypeKind::Input), Value::Object(fields)) => {
                let defs = schema.input_fields(name);
                for key in fields.keys() {
                    if !defs.iter().any(|d| d.name == key) {
                        at.push(json!(key));
                        problems.push(problem(at, format!("Field is not defined on {name}")));
                        at.pop();
                    }
                }
                for def in defs {
                    let given = fields.get(def.name).unwrap_or(&Value::Null);
                    if def.default_value.is_some() && given.is_null() {
                        continue;
                    }
                    at.push(json!(def.name));
                    input_problems(schema, &def.value_type, given, at, problems);
                    at.pop();
                }
            }
            (Some(TypeKind::Input), _) => problems.push(problem(at, format!("Expected {name}"))),
            (Some(TypeKind::Enum), Value::String(v))
                if !schema.enum_values(name).iter().any(|e| e.name == v) =>
            {
                let names: Vec<&str> = schema.enum_values(name).iter().map(|e| e.name).collect();
                problems.push(problem(
                    at,
                    format!("Expected \"{v}\" to be one of: {}", names.join(", ")),
                ));
            }
            _ => {}
        },
    }
}

/// A literal value as JSON, with each variable replaced by its value (null where it has none).
pub(crate) fn to_json<'a>(value: &Gql<'a, &'a str>, variables: &Map<String, Value>) -> Value {
    match value {
        Gql::Variable(name) => variables.get(*name).cloned().unwrap_or(Value::Null),
        Gql::Int(n) => json!(n.as_i64()),
        Gql::Float(f) => json!(f),
        Gql::String(s) => json!(s),
        Gql::Boolean(b) => json!(b),
        Gql::Null => Value::Null,
        Gql::Enum(e) => json!(e),
        Gql::List(items) => Value::Array(items.iter().map(|i| to_json(i, variables)).collect()),
        Gql::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(k, v)| ((*k).to_owned(), to_json(v, variables)))
                .collect(),
        ),
    }
}

/// The operation's variables: each as sent (a null as null), else its default, else left out;
/// or GitHub's error for each one that does not fit its type.
pub(crate) fn variables(
    schema: &Schema,
    op: &Operation<'_>,
    sent: &Map<String, Value>,
) -> Result<Map<String, Value>, Vec<Value>> {
    let mut values = Map::new();
    let mut errors = Vec::new();
    for def in op.variables {
        let value = match (sent.get(def.name), &def.default_value) {
            (Some(v), _) => Some(v.clone()),
            (None, Some(default)) => Some(to_json(default, &Map::new())),
            (None, None) => None,
        };
        let mut problems = Vec::new();
        input_problems(
            schema,
            &def.var_type,
            value.as_ref().unwrap_or(&Value::Null),
            &mut Vec::new(),
            &mut problems,
        );
        if problems.is_empty() {
            if let Some(value) = value {
                values.insert(def.name.to_owned(), value);
            }
            continue;
        }
        let top = problems.iter().any(|p| p.path.is_empty());
        let message = if top {
            format!(
                "Variable ${} of type {} was provided invalid value",
                def.name,
                written(&def.var_type)
            )
        } else {
            format!(
                "Variable ${} of type {} was provided invalid value {}",
                def.name,
                written(&def.var_type),
                problems
                    .iter()
                    .map(Problem::worded)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        // Unverified: each problem's `path` and `explanation` are graphql-ruby's
        // `extensions.problems`; GitHub's own waits for a capture (A7c).
        let problems: Vec<Value> = problems
            .iter()
            .map(|p| json!({"path": p.path, "explanation": p.explanation}))
            .collect();
        errors.push(json!({
            "extensions": {"value": value, "problems": problems},
            "locations": [{"line": def.position.line, "column": def.position.column}],
            "message": message,
        }));
    }
    if errors.is_empty() {
        Ok(values)
    } else {
        Err(errors)
    }
}
