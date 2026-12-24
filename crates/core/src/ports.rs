#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnixMillis(pub u64);

pub trait Clock {
    fn now(&self) -> UnixMillis;
}
