use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DecisionValue {
    Date { year: i32, month: u8, day: u8 },
    Month { year: i32, month: u8 },
    TextChoice { text: String },
}

impl DecisionValue {
    pub fn valid(&self) -> bool {
        match self {
            Self::Month { year, month } => *year > 0 && (1..=12).contains(month),
            Self::Date { year, month, day } => {
                if *year <= 0 || !(1..=12).contains(month) {
                    return false;
                }
                let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
                let days = match month {
                    2 if leap => 29,
                    2 => 28,
                    4 | 6 | 9 | 11 => 30,
                    _ => 31,
                };
                (1..=days).contains(day)
            }
            Self::TextChoice { text } => !text.trim().is_empty() && text.len() <= 1000,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DecisionValue;
    #[test]
    fn text_choice_requires_nonblank_and_at_most_1000_bytes() {
        assert!(
            !DecisionValue::TextChoice {
                text: "  \n".into()
            }
            .valid()
        );
        assert!(
            !DecisionValue::TextChoice {
                text: "é".repeat(501)
            }
            .valid()
        );
        assert!(
            DecisionValue::TextChoice {
                text: "é".repeat(500)
            }
            .valid()
        );
    }
}
