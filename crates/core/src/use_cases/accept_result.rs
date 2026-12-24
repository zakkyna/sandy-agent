use crate::ports::UnixMillis;
use crate::work::state::WorkState;

pub struct Lease<'a> {
    pub leased: bool,
    pub generation: u64,
    pub expires: UnixMillis,
    pub direction_revision: &'a str,
}

pub const MAX_FAILURES: u32 = 2;

pub fn may_report(
    lease: &Lease<'_>,
    generation: u64,
    work: WorkState,
    work_revision: &str,
    now: UnixMillis,
) -> bool {
    lease.leased
        && lease.generation == generation
        && now.0 < lease.expires.0
        && work == WorkState::Running
        && lease.direction_revision == work_revision
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_live_lease_may_report() {
        let lease = Lease {
            leased: true,
            generation: 1,
            expires: UnixMillis(10),
            direction_revision: "1",
        };
        assert!(may_report(
            &lease,
            1,
            WorkState::Running,
            "1",
            UnixMillis(9)
        ));
        assert!(!may_report(
            &Lease {
                leased: false,
                ..lease
            },
            1,
            WorkState::Running,
            "1",
            UnixMillis(9)
        ));
        assert!(!may_report(
            &lease,
            2,
            WorkState::Running,
            "1",
            UnixMillis(9)
        ));
        assert!(!may_report(
            &lease,
            1,
            WorkState::Waiting,
            "1",
            UnixMillis(9)
        ));
        assert!(!may_report(
            &lease,
            1,
            WorkState::Running,
            "2",
            UnixMillis(9)
        ));
        assert!(!may_report(
            &lease,
            1,
            WorkState::Running,
            "1",
            UnixMillis(10)
        ));
    }
}
