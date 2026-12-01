/// What a GraphQL answer that came with errors (or without data) held as
/// data: whether anything was carried out and returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphQlDataShape {
    /// The answer was not looked at (built in a test without its text).
    NotRead,
    /// No data, or `data: null`: nothing ran far enough to return.
    Absent,
    /// An object whose top-level fields (a mutation's result) are all
    /// `null`, or that has none.
    AllFieldsNull,
    /// At least one top-level field holds a value: something returned.
    SomeFields,
}

impl GraphQlDataShape {
    /// The shape of `data`, an answer's `data` member when present.
    pub(crate) fn of(data: Option<&serde_json::Value>) -> Self {
        match data {
            None | Some(serde_json::Value::Null) => Self::Absent,
            Some(serde_json::Value::Object(fields)) => {
                if fields.values().all(serde_json::Value::is_null) {
                    Self::AllFieldsNull
                } else {
                    Self::SomeFields
                }
            }
            Some(_) => Self::SomeFields,
        }
    }
}
