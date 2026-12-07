// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitHub's GraphQL for `acme/app`** (spec-verified-forge §3.3, ticket A2b #8830): a document
//! is parsed with `graphql-parser` and executed **by selection against GitHub's public schema**
//! ([`mod@schema`]), over the same model GitHub's REST reads ([`super::model`]). Nothing is matched
//! as text, so an alias, a fragment (on a repo and again on its parent), several operations in one
//! document and a variable sent as null all work as they do on github.com (#7485, #7680, #8023,
//! #8677).
//!
//! **Three kinds of "no".**
//! - A document GitHub would refuse is refused with GitHub's own words and no `data`
//!   ([`validate`]): `Field 'x' doesn't exist on type 'Y'`, an argument a field does not take or
//!   lacks, a selection on a scalar or none on an object, an undeclared or unused variable, a
//!   fragment used and not defined or defined and not used, a fragment that spreads itself (an
//!   infinite loop), an operation name missing where there
//!   are several, a non-null variable sent as null, an input field its type does not have.
//! - What GitHub would answer `NOT_FOUND` or `UNPROCESSABLE` is answered so, with a `null` where
//!   the object would be ([`resolve`], [`mutate`]).
//! - **What the fake does not model** — a schema field with no resolver, or an argument value a
//!   resolver does not read (`filterBy: {mentioned: …}`, a search term, a rebase) — is an error
//!   that names it, with `type: NOT_MODELLED`, and an unknown row ([`FakeForge::unknown`]): never
//!   a silent `null`, and never a list GitHub would have filtered.
//!
//! **What it leaves out:** subscriptions, a directive other than `@include` and `@skip`, and the
//! checks GitHub makes on a variable's type against the argument it is used for. GitHub's error
//! texts for a parse error and for REST's `Validation Failed` seen through a mutation are this
//! fake's reading and wait for a capture (A7c); the rest are graphql-ruby's, which GitHub runs.

use serde_json::{Map, Value, json};

use crate::{FakeForge, Reply};

pub(super) mod exec;
mod mutate;
pub(super) mod resolve;
mod schema;
mod validate;

use exec::Cx;
use resolve::Obj;
use schema::schema;

/// Where a request carrying a document arrives.
pub(crate) const PATH: &str = "api.github.com/graphql";

/// An error as GitHub's GraphQL lists one.
fn error(message: impl Into<String>) -> Value {
    json!({ "message": message.into() })
}

impl FakeForge {
    /// `POST /graphql`: the document in `body` executed against the model.
    pub(crate) fn github_graphql(&self, body: &[u8]) -> Reply {
        let Ok(request) = serde_json::from_slice::<Value>(body) else {
            return super::error(400, "Problems parsing JSON", "graphql", None);
        };
        super::answer(200, &self.graphql_answer(&request))
    }

    fn graphql_answer(&self, request: &Value) -> Value {
        let Some(text) = request["query"].as_str() else {
            return json!({"errors": [error("A query attribute must be specified and must be a string.")]});
        };
        let document = match graphql_parser::parse_query::<&str>(text) {
            Ok(document) => document,
            // Unverified: GitHub's own text names the token (`Parse error on "}" (RCURLY) at
            // [1, 5]`); this is the parser's, and waits for a capture (A7c).
            Err(e) => return json!({"errors": [error(e.to_string())]}),
        };
        let errors = validate::document(schema(), &document);
        if !errors.is_empty() {
            return json!({ "errors": errors });
        }
        let operation = match validate::operation(&document, request["operationName"].as_str()) {
            Ok(operation) => operation,
            Err(message) => return json!({"errors": [error(message)]}),
        };
        let variables = match request.get("variables") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(map)) => map.clone(),
            // A string of JSON, as some clients send the variables.
            Some(Value::String(text)) => match serde_json::from_str(text) {
                Ok(Value::Object(map)) => map,
                _ => return json!({"errors": [error("Variables are invalid JSON.")]}),
            },
            Some(_) => return json!({"errors": [error("Variables are invalid JSON.")]}),
        };
        let variables = match validate::variables(schema(), &operation, &variables) {
            Ok(variables) => variables,
            Err(errors) => return json!({ "errors": errors }),
        };
        let root = match operation.kind {
            validate::Kind::Query => Obj::Query,
            validate::Kind::Mutation => Obj::Mutation,
            validate::Kind::Subscription => {
                return json!({"errors": [error("Subscriptions are not supported")]});
            }
        };
        self.settle_queue();
        let cx = Cx::new(self, &document, variables);
        let data = cx.root(&root, operation.root_type, operation.selection_set);
        let mut answer = json!({ "data": data.unwrap_or(Value::Null) });
        let errors = cx.into_errors();
        if !errors.is_empty() {
            answer["errors"] = Value::Array(errors);
        }
        answer
    }
}

#[cfg(test)]
mod tests;
