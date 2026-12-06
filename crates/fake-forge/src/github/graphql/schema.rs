// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitHub's public GraphQL schema**, as A0b (#8827) vendored it for the census:
//! `crates/purlis-core/src/forge/github/schema.graphql` (octocat/graphql-schema, MIT, its commit
//! and date in the file's header). It is read from there, not copied, so the census and the fake
//! hold one schema, and its licence was checked once (spec-verified-forge §3.3).
//!
//! The introspection types (`__Schema`, `__Type`, …) are the GraphQL specification's and are in
//! no SDL file; [`INTROSPECTION`] writes them out, with the two fields a query root has for them.

use std::collections::HashMap;
use std::sync::OnceLock;

use graphql_parser::schema::{
    Definition, DirectiveDefinition, Document, EnumValue, Field, InputValue, Type, TypeDefinition,
    TypeExtension,
};

/// The schema's text, as the census reads it.
const GITHUB: &str = include_str!("../../../../purlis-core/src/forge/github/schema.graphql");

/// The specification's introspection types, its directives, and `__QueryRoot`: the fields every
/// query root has besides its own, which [`Schema::field`] looks in for `Query`.
const INTROSPECTION: &str = r#"
type __QueryRoot {
  __schema: __Schema!
  __type(name: String!): __Type
}
type __Schema {
  description: String
  types: [__Type!]!
  queryType: __Type!
  mutationType: __Type
  subscriptionType: __Type
  directives: [__Directive!]!
}
type __Type {
  kind: __TypeKind!
  name: String
  description: String
  fields(includeDeprecated: Boolean = false): [__Field!]
  interfaces: [__Type!]
  possibleTypes: [__Type!]
  enumValues(includeDeprecated: Boolean = false): [__EnumValue!]
  inputFields(includeDeprecated: Boolean = false): [__InputValue!]
  ofType: __Type
  specifiedByURL: String
  isOneOf: Boolean
}
type __Field {
  name: String!
  description: String
  args(includeDeprecated: Boolean = false): [__InputValue!]!
  type: __Type!
  isDeprecated: Boolean!
  deprecationReason: String
}
type __InputValue {
  name: String!
  description: String
  type: __Type!
  defaultValue: String
  isDeprecated: Boolean!
  deprecationReason: String
}
type __EnumValue {
  name: String!
  description: String
  isDeprecated: Boolean!
  deprecationReason: String
}
type __Directive {
  name: String!
  description: String
  isRepeatable: Boolean!
  locations: [__DirectiveLocation!]!
  args(includeDeprecated: Boolean = false): [__InputValue!]!
}
enum __TypeKind { SCALAR OBJECT INTERFACE UNION ENUM INPUT_OBJECT LIST NON_NULL }
directive @include(if: Boolean!) on FIELD | FRAGMENT_SPREAD | INLINE_FRAGMENT
directive @skip(if: Boolean!) on FIELD | FRAGMENT_SPREAD | INLINE_FRAGMENT
directive @deprecated(reason: String = "No longer supported") on FIELD_DEFINITION | ARGUMENT_DEFINITION | INPUT_FIELD_DEFINITION | ENUM_VALUE
directive @specifiedBy(url: String!) on SCALAR
enum __DirectiveLocation { QUERY MUTATION SUBSCRIPTION FIELD FRAGMENT_DEFINITION FRAGMENT_SPREAD INLINE_FRAGMENT VARIABLE_DEFINITION SCHEMA SCALAR OBJECT FIELD_DEFINITION ARGUMENT_DEFINITION INTERFACE UNION ENUM ENUM_VALUE INPUT_OBJECT INPUT_FIELD_DEFINITION }
"#;

/// **What github.com serves and the pinned public schema leaves out**: fields in GitHub's public
/// preview when octokit's dump was taken, so not in it, which `gh` sends and github.com answers
/// (`gh issue view`, in `tests/fixtures/one-login-graphql/gh-captured.json`, and `gh pr edit`'s
/// `assignedActors`, #8023). Only what a capture shows `gh` selecting, plus the paging every
/// connection takes. A test fails once the pinned schema has any of them, so each leaves this
/// list when the schema is refreshed.
pub(crate) const PREVIEW: &str = r#"
extend type PullRequest {
  assignedActors(after: String, before: String, first: Int, last: Int): AssigneeConnection!
}
type AssigneeConnection {
  edges: [AssigneeEdge]
  nodes: [Assignee]
  pageInfo: PageInfo!
  totalCount: Int!
}
type AssigneeEdge {
  cursor: String!
  node: Assignee
}
extend type Issue {
  issueType: IssueType
  blockedBy(after: String, before: String, first: Int, last: Int): IssueConnection!
  blocking(after: String, before: String, first: Int, last: Int): IssueConnection!
  issueDependenciesSummary: IssueDependenciesSummary!
}
type IssueType implements Node {
  id: ID!
  name: String!
  description: String
  color: IssueTypeColor!
  isEnabled: Boolean!
}
enum IssueTypeColor { BLUE GRAY GREEN ORANGE PINK PURPLE RED YELLOW }
type IssueDependenciesSummary {
  blockedBy: Int!
  blocking: Int!
  totalBlockedBy: Int!
  totalBlocking: Int!
}
"#;

/// The specification's scalars, which no SDL declares.
const BUILT_IN: &[&str] = &["String", "Int", "Float", "Boolean", "ID"];

pub(crate) type Def = TypeDefinition<'static, &'static str>;
pub(crate) type FieldDef = Field<'static, &'static str>;
pub(crate) type ArgDef = InputValue<'static, &'static str>;
pub(crate) type EnumDef = EnumValue<'static, &'static str>;
pub(crate) type TypeRef = Type<'static, &'static str>;
pub(crate) type DirectiveDef = DirectiveDefinition<'static, &'static str>;

/// The schema, indexed by type name.
pub(crate) struct Schema {
    types: HashMap<&'static str, &'static Def>,
    /// Every type name, in the order the schema writes them.
    names: Vec<&'static str>,
    /// The fields of each object and interface type, an extension's after the type's own.
    fields: HashMap<&'static str, Vec<&'static FieldDef>>,
    /// Each interface's object types.
    implementors: HashMap<&'static str, Vec<&'static str>>,
    /// The directives `__schema { directives }` lists: GitHub's own, then the specification's.
    directives: Vec<&'static DirectiveDef>,
}

/// What kind of type a name is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Scalar,
    Object,
    Interface,
    Union,
    Enum,
    Input,
}

impl Kind {
    /// The kind as `__Type.kind` names it.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Scalar => "SCALAR",
            Self::Object => "OBJECT",
            Self::Interface => "INTERFACE",
            Self::Union => "UNION",
            Self::Enum => "ENUM",
            Self::Input => "INPUT_OBJECT",
        }
    }
}

/// The schema, parsed once per process: GitHub's file is about 1.2 MB.
pub(crate) fn schema() -> &'static Schema {
    static SCHEMA: OnceLock<Schema> = OnceLock::new();
    SCHEMA.get_or_init(|| {
        static DOCS: OnceLock<[Document<'static, &'static str>; 3]> = OnceLock::new();
        let docs = DOCS.get_or_init(|| {
            [
                graphql_parser::parse_schema(GITHUB).expect("GitHub's schema parses"),
                graphql_parser::parse_schema(PREVIEW).expect("the preview fields parse"),
                graphql_parser::parse_schema(INTROSPECTION).expect("the introspection types parse"),
            ]
        });
        let mut schema = Schema {
            types: HashMap::new(),
            names: Vec::new(),
            fields: HashMap::new(),
            implementors: HashMap::new(),
            directives: Vec::new(),
        };
        let mut extensions = Vec::new();
        for doc in docs {
            for definition in &doc.definitions {
                match definition {
                    Definition::TypeDefinition(def) => {
                        let name = name_of(def);
                        schema.types.insert(name, def);
                        schema.names.push(name);
                        let (fields, interfaces): (&[FieldDef], &[&str]) = match def {
                            TypeDefinition::Object(t) => (&t.fields, &t.implements_interfaces),
                            TypeDefinition::Interface(t) => (&t.fields, &[]),
                            _ => (&[], &[]),
                        };
                        schema
                            .fields
                            .insert(name, fields.iter().collect::<Vec<_>>());
                        for interface in interfaces {
                            schema
                                .implementors
                                .entry(*interface)
                                .or_default()
                                .push(name);
                        }
                    }
                    Definition::TypeExtension(TypeExtension::Object(extension)) => {
                        extensions.push(extension);
                    }
                    Definition::DirectiveDefinition(directive) => {
                        schema.directives.push(directive);
                    }
                    _ => {}
                }
            }
        }
        for extension in extensions {
            schema
                .fields
                .entry(extension.name)
                .or_default()
                .extend(extension.fields.iter());
        }
        schema
    })
}

fn name_of(def: &'static Def) -> &'static str {
    match def {
        TypeDefinition::Scalar(t) => t.name,
        TypeDefinition::Object(t) => t.name,
        TypeDefinition::Interface(t) => t.name,
        TypeDefinition::Union(t) => t.name,
        TypeDefinition::Enum(t) => t.name,
        TypeDefinition::InputObject(t) => t.name,
    }
}

/// The name a type reference ends in: `PullRequest` of `[PullRequest!]!`.
pub(crate) fn named(ty: &TypeRef) -> &'static str {
    match ty {
        Type::NamedType(name) => name,
        Type::ListType(inner) | Type::NonNullType(inner) => named(inner),
    }
}

/// A type reference as GraphQL writes it: `[PullRequestState!]`.
pub(crate) fn written<'a>(ty: &Type<'a, &'a str>) -> String {
    match ty {
        Type::NamedType(name) => (*name).to_owned(),
        Type::ListType(inner) => format!("[{}]", written(inner)),
        Type::NonNullType(inner) => format!("{}!", written(inner)),
    }
}

/// The deprecation reason a field or a value carries, where it is deprecated.
pub(crate) fn deprecation(
    directives: &[graphql_parser::schema::Directive<'static, &'static str>],
) -> Option<String> {
    let directive = directives.iter().find(|d| d.name == "deprecated")?;
    Some(
        directive
            .arguments
            .iter()
            .find(|(name, _)| *name == "reason")
            .and_then(|(_, value)| match value {
                graphql_parser::schema::Value::String(reason) => Some(reason.clone()),
                _ => None,
            })
            .unwrap_or_else(|| "No longer supported".to_owned()),
    )
}

impl Schema {
    pub(crate) fn def(&self, name: &str) -> Option<&'static Def> {
        self.types.get(name).copied()
    }

    /// Every type name the schema has, built-in scalars first.
    pub(crate) fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        BUILT_IN.iter().copied().chain(self.names.iter().copied())
    }

    /// Every directive the schema defines, the specification's included.
    pub(crate) fn directives(&self) -> &[&'static DirectiveDef] {
        &self.directives
    }

    /// The kind of type `name` is, or `None` for a name the schema does not have.
    pub(crate) fn kind(&self, name: &str) -> Option<Kind> {
        if BUILT_IN.contains(&name) {
            return Some(Kind::Scalar);
        }
        Some(match self.def(name)? {
            TypeDefinition::Scalar(_) => Kind::Scalar,
            TypeDefinition::Object(_) => Kind::Object,
            TypeDefinition::Interface(_) => Kind::Interface,
            TypeDefinition::Union(_) => Kind::Union,
            TypeDefinition::Enum(_) => Kind::Enum,
            TypeDefinition::InputObject(_) => Kind::Input,
        })
    }

    /// Whether `name` is a leaf: a scalar or an enum, below which nothing is selected.
    pub(crate) fn is_leaf(&self, name: &str) -> bool {
        matches!(self.kind(name), Some(Kind::Scalar | Kind::Enum))
    }

    /// The fields of an object or interface type, in the schema's order.
    pub(crate) fn fields(&self, type_name: &str) -> &[&'static FieldDef] {
        self.fields.get(type_name).map_or(&[], Vec::as_slice)
    }

    /// Field `name` of an object or interface type; on the query root also `__schema` and
    /// `__type`.
    pub(crate) fn field(&self, type_name: &str, name: &str) -> Option<&'static FieldDef> {
        let found = self
            .fields(type_name)
            .iter()
            .find(|f| f.name == name)
            .copied();
        if found.is_none() && type_name == "Query" {
            return self.field("__QueryRoot", name);
        }
        found
    }

    /// The input fields of an input object type.
    pub(crate) fn input_fields(&self, type_name: &str) -> &'static [ArgDef] {
        match self.def(type_name) {
            Some(TypeDefinition::InputObject(t)) => &t.fields,
            _ => &[],
        }
    }

    /// The values of an enum type.
    pub(crate) fn enum_values(&self, type_name: &str) -> &'static [EnumDef] {
        match self.def(type_name) {
            Some(TypeDefinition::Enum(t)) => &t.values,
            _ => &[],
        }
    }

    /// The interfaces an object or interface type implements.
    pub(crate) fn interfaces(&self, type_name: &str) -> &'static [&'static str] {
        match self.def(type_name) {
            Some(TypeDefinition::Object(t)) => &t.implements_interfaces,
            Some(TypeDefinition::Interface(t)) => &t.implements_interfaces,
            _ => &[],
        }
    }

    /// The object types an interface or a union may be.
    pub(crate) fn possible(&self, type_name: &str) -> Vec<&'static str> {
        match self.def(type_name) {
            Some(TypeDefinition::Union(t)) => t.types.clone(),
            Some(TypeDefinition::Interface(_)) => self
                .implementors
                .get(type_name)
                .cloned()
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// Whether an object of type `object` is a `condition`, as a fragment's type condition
    /// asks: the type itself, an interface it implements, or a union it is in.
    pub(crate) fn is_a(&self, object: &str, condition: &str) -> bool {
        object == condition
            || self.interfaces(object).contains(&condition)
            || self.possible(condition).contains(&object)
    }

    /// The description of type `name`.
    pub(crate) fn description(&self, name: &str) -> Option<&'static str> {
        match self.def(name)? {
            TypeDefinition::Scalar(t) => t.description.as_deref(),
            TypeDefinition::Object(t) => t.description.as_deref(),
            TypeDefinition::Interface(t) => t.description.as_deref(),
            TypeDefinition::Union(t) => t.description.as_deref(),
            TypeDefinition::Enum(t) => t.description.as_deref(),
            TypeDefinition::InputObject(t) => t.description.as_deref(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Once the pinned schema has a preview field, the overlay's copy of it must go.
    #[test]
    fn no_preview_field_is_one_the_pinned_schema_already_has() {
        let github = graphql_parser::parse_schema::<&str>(GITHUB).unwrap();
        let preview = graphql_parser::parse_schema::<&str>(PREVIEW).unwrap();
        let has = |type_name: &str, field: Option<&str>| {
            github.definitions.iter().any(|d| match d {
                Definition::TypeDefinition(def) if name_of_any(def) == type_name => field
                    .is_none_or(|f| match def {
                        TypeDefinition::Object(t) => t.fields.iter().any(|x| x.name == f),
                        _ => false,
                    }),
                _ => false,
            })
        };
        let mut both = Vec::new();
        for definition in &preview.definitions {
            match definition {
                Definition::TypeExtension(TypeExtension::Object(ext)) => {
                    for f in &ext.fields {
                        if has(ext.name, Some(f.name)) {
                            both.push(format!("{}.{}", ext.name, f.name));
                        }
                    }
                }
                Definition::TypeDefinition(def) if has(name_of_any(def), None) => {
                    both.push(name_of_any(def).to_owned());
                }
                _ => {}
            }
        }
        assert!(
            both.is_empty(),
            "the pinned schema now has these; drop them from PREVIEW: {both:?}"
        );
    }

    fn name_of_any<'a>(def: &TypeDefinition<'a, &'a str>) -> &'a str {
        match def {
            TypeDefinition::Scalar(t) => t.name,
            TypeDefinition::Object(t) => t.name,
            TypeDefinition::Interface(t) => t.name,
            TypeDefinition::Union(t) => t.name,
            TypeDefinition::Enum(t) => t.name,
            TypeDefinition::InputObject(t) => t.name,
        }
    }
}
