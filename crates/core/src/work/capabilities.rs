#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub Vec<u32>);
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    ReadChosenFiles,
    WriteResults,
    Network,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Trait {
    Width(u32),
    Height(u32),
    MaxDuration(u32),
    TextOverlay,
    Language(String),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirement {
    pub operation: String,
    pub inputs: Vec<String>,
    pub output: String,
    pub traits: Vec<Trait>,
    pub local_only: bool,
    pub max_cost: u64,
    pub permitted_access: Vec<Access>,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Operation {
    pub operation: String,
    pub inputs: Vec<String>,
    pub output: String,
    pub traits: Vec<Trait>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub os: String,
    pub architecture: String,
    pub os_version: Version,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Component {
    pub id: String,
    pub publisher: String,
    pub version: Version,
    pub digest: String,
    pub name: String,
    pub description: String,
    pub operations: Vec<Operation>,
    pub os: String,
    pub architecture: String,
    pub min_os_version: Version,
    pub access: Vec<Access>,
    pub cost: u64,
    pub download_size: u64,
    pub installed: bool,
    pub verified: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Blocker {
    WrongOperation,
    InputType,
    OutputType,
    MissingTrait,
    OperatingSystem,
    Architecture,
    OsVersion,
    Access,
    Cost,
    Unverified,
    ConflictingDigest,
    NoListing,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Installed,
    Catalog,
    ExplicitChoice,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rejected {
    pub component: Component,
    pub blockers: Vec<Blocker>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub requirement: Requirement,
    pub component: Component,
    pub reason: Reason,
    pub rejected: Vec<Rejected>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    pub requirement: Requirement,
    pub choice: Option<String>,
    pub blockers: Vec<Blocker>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Step(Box<Step>),
    Gap(Gap),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub outcomes: Vec<Outcome>,
    pub catalog_consulted: Vec<String>,
}
fn supports_trait(available: &Trait, needed: &Trait) -> bool {
    match (available, needed) {
        (Trait::Width(a), Trait::Width(b))
        | (Trait::Height(a), Trait::Height(b))
        | (Trait::MaxDuration(a), Trait::MaxDuration(b)) => a >= b,
        _ => available == needed,
    }
}

fn blockers(
    requirement: &Requirement,
    host: &Host,
    component: &Component,
    all: &[&Component],
) -> Vec<Blocker> {
    let mut result = Vec::new();
    if all.iter().any(|other| {
        other.id == component.id
            && other.version == component.version
            && other.digest != component.digest
    }) {
        result.push(Blocker::ConflictingDigest);
    }
    if !component.verified {
        result.push(Blocker::Unverified);
    }
    if component.os != host.os {
        result.push(Blocker::OperatingSystem);
    }
    if component.architecture != host.architecture {
        result.push(Blocker::Architecture);
    }
    if component.min_os_version > host.os_version {
        result.push(Blocker::OsVersion);
    }
    if component.cost > requirement.max_cost {
        result.push(Blocker::Cost);
    }
    if component.access.iter().any(|a| {
        !requirement.permitted_access.contains(a)
            || (requirement.local_only && *a == Access::Network)
    }) {
        result.push(Blocker::Access);
    }
    let operations: Vec<_> = component
        .operations
        .iter()
        .filter(|o| o.operation == requirement.operation)
        .collect();
    if operations.is_empty() {
        result.push(Blocker::WrongOperation);
    } else if !operations.iter().any(|o| {
        o.inputs == requirement.inputs
            && o.output == requirement.output
            && requirement.traits.iter().all(|needed| {
                o.traits
                    .iter()
                    .any(|available| supports_trait(available, needed))
            })
    }) {
        // Pick one operation's complete set of mismatches, never mix different operations.
        let mut alternatives: Vec<Vec<Blocker>> = operations
            .iter()
            .map(|o| {
                let mut reasons = Vec::new();
                if o.inputs != requirement.inputs {
                    reasons.push(Blocker::InputType);
                }
                if o.output != requirement.output {
                    reasons.push(Blocker::OutputType);
                }
                if !requirement.traits.iter().all(|needed| {
                    o.traits
                        .iter()
                        .any(|available| supports_trait(available, needed))
                }) {
                    reasons.push(Blocker::MissingTrait);
                }
                reasons
            })
            .collect();
        alternatives.sort_by(|a, b| a.len().cmp(&b.len()).then(a.cmp(b)));
        result.extend(alternatives.remove(0));
    }
    result.sort();
    result.dedup();
    result
}

fn compare_components(a: &Component, b: &Component) -> std::cmp::Ordering {
    (
        &a.publisher,
        &a.digest,
        &a.operations,
        &a.os,
        &a.architecture,
        &a.min_os_version,
        &a.access,
        a.cost,
        a.download_size,
        a.installed,
        a.verified,
    )
        .cmp(&(
            &b.publisher,
            &b.digest,
            &b.operations,
            &b.os,
            &b.architecture,
            &b.min_os_version,
            &b.access,
            b.cost,
            b.download_size,
            b.installed,
            b.verified,
        ))
        .then(a.name.cmp(&b.name))
        .then(a.description.cmp(&b.description))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplicitChoice {
    pub operation: String,
    pub component_id: String,
}

pub fn plan_capabilities(
    requirements: &[Requirement],
    host: &Host,
    inventory: &[Component],
    catalog: &[Component],
    explicit_choice: Option<&ExplicitChoice>,
) -> Plan {
    let known: Vec<_> = inventory.iter().collect();
    let all: Vec<_> = inventory.iter().chain(catalog).collect();
    let mut plan = Plan {
        outcomes: Vec::new(),
        catalog_consulted: Vec::new(),
    };
    for (index, requirement) in requirements.iter().enumerate() {
        let chosen_for_operation = explicit_choice
            .filter(|choice| choice.operation == requirement.operation)
            .map(|choice| choice.component_id.as_str());
        if index > 0
            && !requirements[..index]
                .iter()
                .any(|earlier| requirement.inputs.contains(&earlier.output))
        {
            plan.outcomes.push(Outcome::Gap(Gap {
                requirement: requirement.clone(),
                choice: chosen_for_operation.map(str::to_owned),
                blockers: vec![Blocker::InputType],
            }));
            continue;
        }
        let mut rejected = Vec::new();
        let mut selected = None;
        for (list, installed) in [(inventory, true), (catalog, false)] {
            if !installed {
                plan.catalog_consulted.push(requirement.operation.clone());
            }
            let mut eligible = Vec::new();
            for component in list {
                if component.installed != installed {
                    continue;
                }
                if let Some(id) = chosen_for_operation
                    && component.id != id
                {
                    continue;
                }
                // The catalog is untrusted, so it never counts against an installed tool.
                let peers = if installed { &known } else { &all };
                let reasons = blockers(requirement, host, component, peers);
                if reasons.is_empty() {
                    eligible.push(component);
                } else if !reasons.contains(&Blocker::WrongOperation) {
                    rejected.push(Rejected {
                        component: component.clone(),
                        blockers: reasons,
                    });
                }
            }
            eligible.sort_by(|a, b| {
                let count = |c: &Component| {
                    let mut access = c.access.clone();
                    access.sort();
                    access.dedup();
                    access.len()
                };
                (a.cost != 0, count(a), a.download_size, &a.id, &a.version)
                    .cmp(&(b.cost != 0, count(b), b.download_size, &b.id, &b.version))
                    .then_with(|| compare_components(a, b))
            });
            if let Some(component) = eligible.first() {
                selected = Some(((*component).clone(), installed));
                break;
            }
        }
        rejected.sort_by(|a, b| {
            a.component
                .cmp(&b.component)
                .then(a.blockers.cmp(&b.blockers))
        });
        if let Some((component, installed)) = selected {
            let reason = if chosen_for_operation.is_some() {
                Reason::ExplicitChoice
            } else if installed {
                Reason::Installed
            } else {
                Reason::Catalog
            };
            plan.outcomes.push(Outcome::Step(Box::new(Step {
                requirement: requirement.clone(),
                component,
                reason,
                rejected,
            })));
        } else {
            let mut reasons: Vec<_> = rejected
                .iter()
                .flat_map(|r| r.blockers.iter().cloned())
                .collect();
            if reasons.is_empty() {
                reasons.push(Blocker::NoListing);
            }
            reasons.sort();
            reasons.dedup();
            plan.outcomes.push(Outcome::Gap(Gap {
                requirement: requirement.clone(),
                choice: chosen_for_operation.map(str::to_owned),
                blockers: reasons,
            }));
        }
    }
    plan
}
