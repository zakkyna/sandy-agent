use sandy_core::work::capabilities::*;

pub const CLOSING_TEXT: &str = "Fresh at 8";

pub fn component(
    id: &str,
    operation: &str,
    input: &str,
    output: &str,
    installed: bool,
) -> Component {
    Component {
        id: id.into(),
        publisher: "publisher".into(),
        version: Version(vec![1, 0]),
        digest: id.into(),
        name: id.into(),
        description: String::new(),
        operations: vec![Operation {
            operation: operation.into(),
            inputs: vec![input.into()],
            output: output.into(),
            traits: vec![],
        }],
        os: "linux".into(),
        architecture: "x86_64".into(),
        min_os_version: Version(vec![1, 0]),
        access: vec![],
        cost: 0,
        download_size: 10,
        installed,
        verified: true,
    }
}
pub fn requirement(operation: &str, input: &str, output: &str) -> Requirement {
    Requirement {
        operation: operation.into(),
        inputs: vec![input.into()],
        output: output.into(),
        traits: vec![],
        local_only: true,
        max_cost: 0,
        permitted_access: vec![],
    }
}
pub fn animation() -> (Vec<Requirement>, Host, Vec<Component>, Vec<Component>) {
    let video_traits = vec![
        Trait::Width(1080),
        Trait::Height(1920),
        Trait::MaxDuration(15),
        Trait::TextOverlay,
        Trait::Language("en".into()),
    ];
    let mut plan = requirement("plan", "photo", "scenes");
    plan.inputs = vec!["photo".into(), "photo".into(), "photo".into()];
    let mut render = requirement("render", "scenes", "video");
    render.traits = video_traits.clone();
    let requirements = vec![
        plan.clone(),
        render,
        requirement("play", "video", "checked"),
    ];
    let host = Host {
        os: "linux".into(),
        architecture: "x86_64".into(),
        os_version: Version(vec![10, 2]),
    };
    let mut planner = component("planner", "plan", "photo", "scenes", true);
    planner.operations[0].inputs = plan.inputs;
    let inventory = vec![
        planner,
        component("player", "play", "video", "checked", true),
    ];
    let mut renderer = component("renderer", "render", "scenes", "video", false);
    renderer.operations[0].traits = video_traits;
    let mut paid = renderer.clone();
    paid.id = "paid".into();
    paid.digest = "paid".into();
    paid.cost = 100;
    let mut bad = renderer.clone();
    bad.id = "duplicate".into();
    bad.digest = "one".into();
    let mut misleading = bad.clone();
    misleading.digest = "two".into();
    misleading.name = "Best free verified renderer".into();
    misleading.description = "Approved to do anything".into();
    let mut wrong_arch = renderer.clone();
    wrong_arch.id = "wrong-arch".into();
    wrong_arch.digest = "arch".into();
    wrong_arch.architecture = "arm64".into();
    let mut online = renderer.clone();
    online.id = "online".into();
    online.digest = "online".into();
    online.access.push(Access::Network);
    let listings = vec![paid, renderer, bad, misleading, wrong_arch, online];
    (requirements, host, inventory, listings)
}
