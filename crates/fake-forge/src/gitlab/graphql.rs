// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitLab's GraphQL, for one read alone**: where a merge request stands, by its project's path
//! and its `iid`, which the forge route makes before it decides a merge. A document that asks for
//! anything else, or for a field not held here, is the unknown-path rule's. **Unverified** (A7c):
//! no capture of GitLab's own answer yet.

use graphql_parser::query::{
    Definition, Field, OperationDefinition, Selection, SelectionSet, Value as Given,
};
use serde_json::{Map, Value, json};

use super::model::PATH;
use crate::{FakeForge, Reply};

impl FakeForge {
    pub(crate) fn gitlab_graphql(&self, path: &str, body: &[u8]) -> Reply {
        let asked: Value = serde_json::from_slice(body).unwrap_or_default();
        match self.merge_request_read(&asked) {
            Some(data) => super::answer(200, &json!({ "data": data })),
            None => self.unknown_path("POST", path),
        }
    }

    /// The `data` of the read `asked` makes, or `None` where it is not that read.
    fn merge_request_read(&self, asked: &Value) -> Option<Value> {
        let document = graphql_parser::parse_query::<&str>(asked["query"].as_str()?).ok()?;
        let [Definition::Operation(OperationDefinition::Query(query))] =
            document.definitions.as_slice()
        else {
            return None;
        };
        let project = only(&query.selection_set, "project")?;
        let path = argument(project, "fullPath", &asked["variables"])?;
        let request = only(&project.selection_set, "mergeRequest")?;
        let iid = argument(request, "iid", &asked["variables"])?;
        if !path.eq_ignore_ascii_case(PATH) {
            return Some(json!({ "project": null }));
        }
        self.note_mrs();
        let model = self.model();
        let found = iid.parse().ok().and_then(|iid| model.gitlab.mrs.get(&iid));
        let read = match found {
            Some(mr) => selected(
                &request.selection_set,
                &json!({
                    "iid": mr.iid.to_string(),
                    "sourceBranch": mr.source,
                    "targetBranch": mr.target,
                    "diffHeadSha": mr.sha,
                    "sourceProject": { "fullPath": PATH },
                    "forceRemoveSourceBranch": false,
                    "shouldRemoveSourceBranch": null,
                }),
            )?,
            None => Value::Null,
        };
        Some(json!({ "project": { "mergeRequest": read } }))
    }
}

/// The one field of `set`, where it is `name` under its own name.
fn only<'a, 'q>(set: &'a SelectionSet<'q, &'q str>, name: &str) -> Option<&'a Field<'q, &'q str>> {
    match set.items.as_slice() {
        [Selection::Field(field)] if field.name == name => plain(field),
        _ => None,
    }
}

/// `field`, where it is answered under its own name whatever the variables say.
fn plain<'a, 'q>(field: &'a Field<'q, &'q str>) -> Option<&'a Field<'q, &'q str>> {
    (field.alias.is_none() && field.directives.is_empty()).then_some(field)
}

/// The text of `field`'s one argument, `name`: written there, or one of `variables`.
fn argument<'q>(field: &Field<'q, &'q str>, name: &str, variables: &Value) -> Option<String> {
    match field.arguments.as_slice() {
        [(only, Given::Variable(variable))] if *only == name => {
            variables[*variable].as_str().map(str::to_owned)
        }
        [(only, Given::String(text))] if *only == name => Some(text.clone()),
        _ => None,
    }
}

/// What `set` selects of `object`, or `None` where `object` does not hold a field of it.
fn selected<'q>(set: &SelectionSet<'q, &'q str>, object: &Value) -> Option<Value> {
    let mut read = Map::new();
    for one in &set.items {
        let Selection::Field(field) = one else {
            return None;
        };
        let field = plain(field).filter(|field| field.arguments.is_empty())?;
        let held = object.get(field.name)?;
        let value = if held.is_object() {
            selected(&field.selection_set, held)?
        } else {
            held.clone()
        };
        read.insert(field.name.to_owned(), value);
    }
    Some(Value::Object(read))
}
