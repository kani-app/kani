/// An error produced during YAML extension parsing or validation.
#[derive(Debug, Clone, thiserror::Error)]
pub enum YamlError {
    #[error("{message} at position {span:?}")]
    DslConversion {
        message: String,
        span: std::ops::Range<usize>,
    },
    #[error("{field_path}: {} in {expression:?}", problems(.errors))]
    DslParse {
        field_path: String,
        expression: String,
        errors: Vec<crate::dsl::DslParseError>,
    },
    #[error("{0}")]
    Validation(String),
}

fn problems(errors: &[crate::dsl::DslParseError]) -> String {
    let messages: Vec<String> = errors.iter().map(ToString::to_string).collect();
    messages.join("; ")
}
