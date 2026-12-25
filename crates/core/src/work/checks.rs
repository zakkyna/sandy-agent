use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Evidence {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    pub found: String,
}

impl From<&str> for Evidence {
    fn from(found: &str) -> Self {
        Self {
            item: None,
            expected: None,
            found: limited(found),
        }
    }
}

pub fn limited(value: &str) -> String {
    let mut chars = value.chars();
    let prefix: String = chars.by_ref().take(200).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

pub fn evidence(item: Option<String>, expected: &str, found: &str) -> Evidence {
    Evidence {
        item: item.map(|s| limited(&s)),
        expected: Some(limited(expected)),
        found: limited(found),
    }
}
