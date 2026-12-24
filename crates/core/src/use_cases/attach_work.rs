use crate::protocol::RefusalCode;

pub enum Interpretation {
    None,
    Outcomes(Vec<Option<String>>),
}

pub fn attach_work(
    interpreted: Option<bool>,
    interpretation: Interpretation,
) -> Result<Vec<Option<String>>, RefusalCode> {
    match interpreted {
        None => Err(RefusalCode::Unavailable),
        Some(true) => Err(RefusalCode::Conflict),
        Some(false) => Ok(match interpretation {
            Interpretation::None => Vec::new(),
            Interpretation::Outcomes(outcomes) => outcomes,
        }),
    }
}
