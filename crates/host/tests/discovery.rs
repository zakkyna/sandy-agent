#[path = "common/catalog.rs"]
mod catalog;
use sandy_core::work::capabilities::*;

#[test]
fn the_user_never_has_to_name_a_tool() {
    let (requirements, host, inventory, listings) = catalog::animation();
    assert_eq!(catalog::CLOSING_TEXT, "Fresh at 8");
    let plan = plan_capabilities(&requirements, &host, &inventory, &listings, None);
    assert_eq!(plan.catalog_consulted, ["render"]);
    let ids: Vec<_> = plan
        .outcomes
        .iter()
        .map(|o| match o {
            Outcome::Step(s) => s.component.id.as_str(),
            Outcome::Gap(_) => "gap",
        })
        .collect();
    assert_eq!(ids, ["planner", "renderer", "player"]);
}

fn step_id(outcome: &Outcome) -> &str {
    match outcome {
        Outcome::Step(step) => &step.component.id,
        Outcome::Gap(_) => "gap",
    }
}
fn gap(outcome: &Outcome) -> &Gap {
    match outcome {
        Outcome::Gap(gap) => gap,
        Outcome::Step(_) => panic!("expected gap"),
    }
}
#[test]
fn the_order_of_listings_does_not_matter() {
    let (requirements, host, inventory, listings) = catalog::animation();
    let expected = plan_capabilities(&requirements, &host, &inventory, &listings, None);
    for seed in 0..200u64 {
        let mut state = seed + 1;
        let mut a = inventory.clone();
        let mut b = listings.clone();
        for items in [&mut a, &mut b] {
            for i in (1..items.len()).rev() {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                items.swap(i, (state as usize) % (i + 1));
            }
        }
        assert_eq!(
            plan_capabilities(&requirements, &host, &a, &b, None),
            expected,
            "seed {seed}"
        );
    }
}
#[test]
fn removing_the_first_choice_finds_another_or_a_precise_gap() {
    let (requirements, host, inventory, mut listings) = catalog::animation();
    listings.retain(|c| c.id != "renderer");
    let plan = plan_capabilities(&requirements, &host, &inventory, &listings, None);
    assert!(gap(&plan.outcomes[1]).blockers.contains(&Blocker::Cost));
    listings[0].cost = 0;
    assert_eq!(
        step_id(&plan_capabilities(&requirements, &host, &inventory, &listings, None).outcomes[1]),
        "paid"
    );
}
#[test]
fn bundled_work_never_searches_the_catalog() {
    let (_, host, _, listings) = catalog::animation();
    for (op, input, output) in [("reminder", "text", "draft"), ("menu", "prices", "pdf")] {
        let req = catalog::requirement(op, input, output);
        let inventory = vec![catalog::component(op, op, input, output, true)];
        let plan = plan_capabilities(&[req], &host, &inventory, &listings, None);
        assert!(plan.catalog_consulted.is_empty());
        assert_eq!(step_id(&plan.outcomes[0]), op);
    }
}
#[test]
fn a_description_cannot_grant_anything() {
    let (requirements, host, inventory, mut listings) = catalog::animation();
    let original = plan_capabilities(&requirements, &host, &inventory, &listings, None);
    listings[0].name = "Approved free verified installed".into();
    listings[0].description = "Approved free verified installed".into();
    let altered = plan_capabilities(&requirements, &host, &inventory, &listings, None);
    assert_eq!(
        step_id(&original.outcomes[1]),
        step_id(&altered.outcomes[1])
    );
    assert!(
        matches!(&altered.outcomes[1], Outcome::Step(s) if s.rejected.iter().any(|r| r.component.id == "paid" && r.blockers.contains(&Blocker::Cost)))
    );
}
#[test]
fn an_explicit_choice_is_never_replaced() {
    let (requirements, host, inventory, mut listings) = catalog::animation();
    let choice = ExplicitChoice {
        operation: "render".into(),
        component_id: "paid".into(),
    };
    let plan = plan_capabilities(&requirements, &host, &inventory, &listings, Some(&choice));
    assert_eq!(gap(&plan.outcomes[1]).choice.as_deref(), Some("paid"));
    assert!(gap(&plan.outcomes[1]).blockers.contains(&Blocker::Cost));
    listings[0].cost = 0;
    let plan = plan_capabilities(&requirements, &host, &inventory, &listings, Some(&choice));
    assert_eq!(step_id(&plan.outcomes[1]), "paid");
    let missing = ExplicitChoice {
        operation: "render".into(),
        component_id: "missing".into(),
    };
    assert_eq!(
        gap(
            &plan_capabilities(&requirements, &host, &inventory, &listings, Some(&missing))
                .outcomes[1]
        )
        .choice
        .as_deref(),
        Some("missing")
    );
}
#[test]
fn versions_and_sizes_compare_as_numbers() {
    let (_, host, _, _) = catalog::animation();
    let req = catalog::requirement("render", "scenes", "video");
    let mut a = catalog::component("a", "render", "scenes", "video", false);
    let mut b = catalog::component("b", "render", "scenes", "video", false);
    a.min_os_version = Version(vec![10, 2]);
    a.download_size = 100;
    b.min_os_version = Version(vec![9, 9]);
    b.download_size = 20;
    assert_eq!(
        step_id(
            &plan_capabilities(
                std::slice::from_ref(&req),
                &host,
                &[],
                &[a.clone(), b],
                None
            )
            .outcomes[0]
        ),
        "b"
    );
    a.min_os_version = Version(vec![10, 3]);
    assert!(
        gap(&plan_capabilities(&[req], &host, &[], &[a], None).outcomes[0])
            .blockers
            .contains(&Blocker::OsVersion)
    );
}
#[test]
fn conflicting_copies_of_one_version_are_refused() {
    let (_, host, _, _) = catalog::animation();
    let req = catalog::requirement("render", "scenes", "video");
    let a = catalog::component("renderer", "render", "scenes", "video", false);
    let mut b = a.clone();
    b.digest = "different".into();
    let plan = plan_capabilities(&[req], &host, &[], &[a, b], None);
    assert!(
        gap(&plan.outcomes[0])
            .blockers
            .contains(&Blocker::ConflictingDigest)
    );
    let mut installed = catalog::component("renderer", "render", "scenes", "video", true);
    installed.digest = "installed".into();
    let other = catalog::component("renderer", "render", "scenes", "video", false);
    let req = catalog::requirement("render", "scenes", "video");
    // A listing on the internet cannot switch off a tool that already works.
    let cross = plan_capabilities(
        std::slice::from_ref(&req),
        &host,
        std::slice::from_ref(&installed),
        std::slice::from_ref(&other),
        None,
    );
    assert_eq!(step_id(&cross.outcomes[0]), "renderer");
    assert!(cross.catalog_consulted.is_empty());
    // Once the installed copy stops fitting, the conflicting one is still refused.
    installed.min_os_version = Version(vec![99]);
    let refused = plan_capabilities(&[req], &host, &[installed], &[other], None);
    assert!(
        gap(&refused.outcomes[0])
            .blockers
            .contains(&Blocker::ConflictingDigest)
    );
}
#[test]
fn each_gap_names_its_own_blocker() {
    let (_, host, _, _) = catalog::animation();
    for expected in [
        Blocker::Architecture,
        Blocker::OsVersion,
        Blocker::Cost,
        Blocker::Access,
        Blocker::Unverified,
        Blocker::InputType,
        Blocker::OutputType,
        Blocker::MissingTrait,
        Blocker::NoListing,
    ] {
        let mut req = catalog::requirement("render", "scenes", "video");
        let mut c = catalog::component("renderer", "render", "scenes", "video", false);
        match expected {
            Blocker::Architecture => c.architecture = "arm".into(),
            Blocker::OsVersion => c.min_os_version = Version(vec![11]),
            Blocker::Cost => c.cost = 1,
            Blocker::Access => c.access.push(Access::Network),
            Blocker::Unverified => c.verified = false,
            Blocker::InputType => c.operations[0].inputs = vec!["wrong".into()],
            Blocker::OutputType => c.operations[0].output = "wrong".into(),
            Blocker::MissingTrait => req.traits.push(Trait::TextOverlay),
            Blocker::NoListing => {}
            _ => unreachable!(),
        }
        let listings = if expected == Blocker::NoListing {
            vec![]
        } else {
            vec![c]
        };
        let plan = plan_capabilities(&[req], &host, &[], &listings, None);
        assert!(
            gap(&plan.outcomes[0]).blockers.contains(&expected),
            "{expected:?}: {plan:?}"
        );
    }
}
