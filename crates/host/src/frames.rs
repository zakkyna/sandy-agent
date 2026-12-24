#[derive(Default)]
pub struct Frame(Vec<u8>);

pub enum Input {
    Pending,
    Complete(Vec<u8>),
    Invalid,
}
impl Frame {
    pub fn push(&mut self, byte: u8) -> Input {
        if byte == b'\n' {
            let bytes = std::mem::take(&mut self.0);
            if std::str::from_utf8(&bytes).is_ok() {
                Input::Complete(bytes)
            } else {
                Input::Invalid
            }
        } else if self.0.len() == 65536 {
            Input::Invalid
        } else {
            self.0.push(byte);
            Input::Pending
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Frame, Input};
    #[test]
    fn enforces_limit_and_reassembles_utf8() {
        let mut frame = Frame::default();
        for byte in "é".bytes() {
            assert!(matches!(frame.push(byte), Input::Pending));
        }
        assert!(matches!(frame.push(b'\n'), Input::Complete(bytes) if bytes == "é".as_bytes()));
        for _ in 0..65536 {
            assert!(matches!(frame.push(b'a'), Input::Pending));
        }
        assert!(matches!(frame.push(b'a'), Input::Invalid));
    }
}
