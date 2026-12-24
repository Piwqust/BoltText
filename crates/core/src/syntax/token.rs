use std::{cell::RefCell, collections::HashMap};

use syntect::parsing::Scope;

/// What a piece of code is. A theme gives each of them a colour.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Token {
    Comment,
    Keyword,
    Operator,
    Punctuation,
    String,
    Escape,
    Number,
    Constant,
    Function,
    Type,
    Property,
    Parameter,
    /// `self`, `this`, `$_`.
    Special,
    Tag,
    Attribute,
    Heading,
    Strong,
    Emphasis,
    Link,
    Added,
    Removed,
    /// Headers of a patch, directives, annotations.
    Meta,
}

/// The longest fitting beginning counts, so the order does not matter.
const RULES: &[(&str, Option<Token>)] = {
    use Token::*;
    &[
        ("comment", Some(Comment)),
        ("punctuation.definition.comment", Some(Comment)),
        ("string", Some(String)),
        ("string.regexp", Some(Escape)),
        ("punctuation.definition.string", Some(String)),
        ("constant.character.escape", Some(Escape)),
        ("constant.character", Some(String)),
        ("constant.numeric", Some(Number)),
        ("constant", Some(Constant)),
        ("support.constant", Some(Constant)),
        ("entity.name.constant", Some(Constant)),
        ("entity.name.label", Some(Constant)),
        ("entity.name.function", Some(Function)),
        ("entity.name.macro", Some(Function)),
        ("support.function", Some(Function)),
        ("support.macro", Some(Function)),
        ("variable.function", Some(Function)),
        ("entity.name", Some(Type)),
        ("entity.other.inherited-class", Some(Type)),
        ("support.type", Some(Type)),
        ("support.class", Some(Type)),
        ("support.struct", Some(Type)),
        ("support.type.property-name", Some(Property)),
        ("storage", Some(Keyword)),
        ("storage.type.function.arrow", Some(Operator)),
        ("keyword", Some(Keyword)),
        ("keyword.operator", Some(Operator)),
        ("keyword.operator.word", Some(Keyword)),
        ("keyword.operator.logical.python", Some(Keyword)),
        ("keyword.operator.new", Some(Keyword)),
        ("keyword.other.unit", Some(Number)),
        ("punctuation", Some(Punctuation)),
        ("punctuation.definition.variable", Some(Special)),
        ("punctuation.definition.heading", Some(Heading)),
        ("punctuation.definition.annotation", Some(Meta)),
        ("punctuation.definition.bold", Some(Strong)),
        ("punctuation.definition.italic", Some(Emphasis)),
        ("punctuation.section.interpolation", Some(Escape)),
        ("variable.language", Some(Special)),
        ("variable.parameter", Some(Parameter)),
        ("variable.other.member", Some(Property)),
        ("variable.other.property", Some(Property)),
        ("variable.other.key", Some(Property)),
        ("variable.annotation", Some(Meta)),
        ("meta.mapping.key", Some(Property)),
        ("meta.property-name", Some(Property)),
        ("entity.name.tag", Some(Tag)),
        ("entity.name.tag.yaml", Some(Property)),
        ("entity.name.tag.toml", Some(Property)),
        ("entity.other.attribute-name", Some(Attribute)),
        ("entity.name.section", Some(Heading)),
        ("markup.heading", Some(Heading)),
        ("markup.bold", Some(Strong)),
        ("markup.italic", Some(Emphasis)),
        ("markup.raw", Some(String)),
        ("markup.underline.link", Some(Link)),
        ("markup.inserted", Some(Added)),
        ("markup.deleted", Some(Removed)),
        ("meta.diff", Some(Meta)),
        ("meta.annotation", Some(Meta)),
        ("meta.preprocessor", Some(Meta)),
        // A log: how bad it is stands out, when it was does not.
        ("meta.annotation.error-line", None),
        ("meta.annotation.warning-line", None),
        ("meta.annotation.info-line", None),
        ("meta.annotation.debug-line", None),
        ("meta.annotation.trace-line", None),
        ("markup.debug", Some(Punctuation)),
        ("markup.trace", Some(Punctuation)),
        ("markup.error", Some(Removed)),
        ("markup.warning", Some(Constant)),
        ("markup.info", Some(Added)),
        ("meta.date", Some(Punctuation)),
        ("meta.time", Some(Punctuation)),
        ("keyword.name.ini", Some(Property)),
        ("entity.section.ini", Some(Heading)),
        ("meta.interpolation", None),
        ("meta.template.expression", None),
    ]
};

/// A scope either says what the text is, or cancels what the ones around it say.
type Meaning = Option<Option<Token>>;

thread_local! {
    static SEEN: RefCell<HashMap<Scope, Meaning>> = RefCell::default();
}

fn meaning(scope: Scope) -> Meaning {
    SEEN.with_borrow_mut(|seen| {
        *seen.entry(scope).or_insert_with(|| {
            let name = scope.build_string();
            let fits =
                |rule: &str| name.strip_prefix(rule).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
            RULES.iter().filter(|(rule, _)| fits(rule)).max_by_key(|(rule, _)| rule.len()).map(|(_, token)| *token)
        })
    })
}

impl Token {
    /// The innermost scope that means something decides.
    pub(super) fn of(scopes: &[Scope]) -> Option<Self> {
        let mut found = None;
        for (above, scope) in scopes.iter().rev().enumerate() {
            match (meaning(*scope), found) {
                (Some(None), None) => return None,
                (Some(token), None) => found = token.map(|t| (t, above)),
                // The key of a JSON object is a string first of all; its place tells more.
                (Some(Some(Self::Property)), Some((Self::String, _))) => return Some(Self::Property),
                // So does the place of the numbers of a date.
                (Some(Some(Self::Punctuation)), Some((Self::Number | Self::Keyword, _))) => {
                    return Some(Self::Punctuation);
                }
                _ => {}
            }
        }
        found.map(|f| f.0)
    }
}
