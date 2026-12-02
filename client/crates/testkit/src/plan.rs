//! Scenario plans and their compile-only builder.

use std::{
    collections::{HashMap, HashSet},
    fmt,
};

use crate::{logical_time_ms, BindingSpec, LogicalDelta, LogicalTime, SelectorError, TestCommand};

/// Top-level coverage categories.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    /// World, maps, camera, minimap, and HUD.
    World,
    /// Player identity and character attributes.
    Character,
    /// Movement and state synchronization.
    Movement,
    /// Skills and combat.
    Combat,
    /// BOSS and monster presentation.
    Boss,
    /// NPC dialogue and portraits.
    Dialogue,
    /// Tasks and task monsters.
    Task,
    /// Inventory, equipment, and item UI.
    Inventory,
    /// Skill and life-skill windows.
    Skill,
    /// Economy, storage, trade, and shop.
    Economy,
    /// Social, party, guild, and auxiliary UI.
    Social,
    /// Test infrastructure and reliability.
    Reliability,
}

/// The minimum runtime boundary required by a scenario.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TestLayer {
    /// Pure native policy and projection code.
    PurePolicy,
    /// One native in-memory component.
    Component,
    /// A composed client with replaceable ports.
    ComposedClient,
    /// WASM/browser adapter integration.
    BrowserIntegration,
    /// Production client, server, SQLite storage, and FlatBuffers path.
    RealE2e,
}

/// How a scenario's initial state is established.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FixtureProvenance {
    /// Direct pure-model construction.
    PureModel,
    /// Replaceable in-memory ports.
    InMemoryAdapter,
    /// Isolated identity or state seeded by the test server.
    TestServerSeed,
    /// State reached through normal production gameplay commands.
    ProductionGameplayFlow,
}

/// A named fixture and its provenance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixtureSpec {
    /// Stable fixture identity.
    pub name: String,
    /// How the fixture is established.
    pub provenance: FixtureProvenance,
}

impl FixtureSpec {
    /// Constructs a fixture declaration.
    pub fn new(name: impl Into<String>, provenance: FixtureProvenance) -> Self {
        Self {
            name: name.into(),
            provenance,
        }
    }
}

/// When a plan step executes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepMoment {
    /// Execute at an absolute logical timestamp in the current clock segment.
    At(LogicalTime),
    /// Execute immediately after another named step completes.
    After,
}

/// One command step in a validated plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanStep {
    /// Stable step identity.
    pub id: String,
    /// Timing rule.
    pub moment: StepMoment,
    /// Optional predecessor when the moment is `After`.
    pub after_step: Option<String>,
    /// Typed command.
    pub command: TestCommand,
}

/// Semantic trace observation schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObservationSchedule {
    /// Observe one exact logical timestamp.
    At(LogicalTime),
    /// Observe at a fixed interval from zero through the duration.
    Every {
        /// Interval between semantic frames.
        delta: LogicalDelta,
        /// Total logical duration.
        duration: LogicalDelta,
    },
}

/// Intermediate builder for `every(delta).during(duration)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EveryBuilder {
    delta: LogicalDelta,
}

impl EveryBuilder {
    /// Completes a periodic observation schedule.
    pub const fn during(self, duration: LogicalDelta) -> ObservationSchedule {
        ObservationSchedule::Every {
            delta: self.delta,
            duration,
        }
    }
}

/// Begins a periodic observation schedule.
pub const fn every(delta: LogicalDelta) -> EveryBuilder {
    EveryBuilder { delta }
}

/// Places a step at scenario start.
pub const fn at_start() -> StepMoment {
    StepMoment::At(logical_time_ms(0))
}

/// Places a step at an absolute logical timestamp.
pub const fn at(time: LogicalTime) -> StepMoment {
    StepMoment::At(time)
}

/// A fully validated, printable scenario plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioPlan {
    /// Stable hierarchical scenario identity.
    id: String,
    /// Coverage category.
    category: Category,
    /// Minimum execution layer.
    layer: TestLayer,
    /// Initial-state declaration.
    fixture: FixtureSpec,
    /// Dynamic identity bindings.
    bindings: Vec<BindingSpec>,
    /// Semantic trace schedules.
    observations: Vec<ObservationSchedule>,
    /// Ordered typed commands.
    steps: Vec<PlanStep>,
}

impl ScenarioPlan {
    /// Returns the stable hierarchical identity.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Returns the coverage category.
    pub const fn category(&self) -> Category {
        self.category
    }

    /// Returns the minimum execution layer.
    pub const fn layer(&self) -> TestLayer {
        self.layer
    }

    /// Returns the validated fixture declaration.
    pub const fn fixture(&self) -> &FixtureSpec {
        &self.fixture
    }

    /// Returns the validated dynamic bindings.
    pub fn bindings(&self) -> &[BindingSpec] {
        &self.bindings
    }

    /// Returns the validated observation schedules.
    pub fn observations(&self) -> &[ObservationSchedule] {
        &self.observations
    }

    /// Returns the validated command steps.
    pub fn steps(&self) -> &[PlanStep] {
        &self.steps
    }
}

impl fmt::Display for ScenarioPlan {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(formatter, "scenario: {}", self.id)?;
        writeln!(formatter, "category: {:?}", self.category)?;
        writeln!(formatter, "layer: {:?}", self.layer)?;
        writeln!(
            formatter,
            "fixture: {} ({:?})",
            self.fixture.name, self.fixture.provenance
        )?;
        writeln!(formatter, "bindings: {}", self.bindings.len())?;
        for binding in &self.bindings {
            writeln!(formatter, "  - {}: {:?}", binding.name, binding.selector)?;
        }
        writeln!(formatter, "observations: {}", self.observations.len())?;
        for observation in &self.observations {
            match observation {
                ObservationSchedule::At(time) => writeln!(formatter, "  - at {time}")?,
                ObservationSchedule::Every { delta, duration } => {
                    writeln!(formatter, "  - every {delta} during {duration}")?
                }
            }
        }
        writeln!(formatter, "steps: {}", self.steps.len())?;
        for step in &self.steps {
            let timing = match (&step.moment, &step.after_step) {
                (StepMoment::At(time), _) => format!("at {time}"),
                (StepMoment::After, Some(previous)) => format!("after {previous}"),
                (StepMoment::After, None) => "after <invalid>".to_string(),
            };
            writeln!(formatter, "  - {} {timing}: {}", step.id, step.command)?;
        }
        Ok(())
    }
}

/// Incrementally constructs a scenario plan.
#[derive(Clone, Debug)]
pub struct ScenarioBuilder {
    id: String,
    category: Option<Category>,
    layer: Option<TestLayer>,
    fixture: Option<FixtureSpec>,
    bindings: Vec<BindingSpec>,
    observations: Vec<ObservationSchedule>,
    steps: Vec<PlanStep>,
    construction_errors: Vec<PlanError>,
}

/// Begins a scenario plan.
pub fn scenario(id: impl Into<String>) -> ScenarioBuilder {
    ScenarioBuilder {
        id: id.into(),
        category: None,
        layer: None,
        fixture: None,
        bindings: Vec::new(),
        observations: Vec::new(),
        steps: Vec::new(),
        construction_errors: Vec::new(),
    }
}

impl ScenarioBuilder {
    /// Declares the coverage category.
    pub fn category(mut self, category: Category) -> Self {
        self.category = Some(category);
        self
    }

    /// Declares the minimum execution layer.
    pub fn layer(mut self, layer: TestLayer) -> Self {
        self.layer = Some(layer);
        self
    }

    /// Declares the fixture.
    pub fn fixture(mut self, fixture: FixtureSpec) -> Self {
        self.fixture = Some(fixture);
        self
    }

    /// Adds a dynamic identity binding.
    pub fn bind(mut self, binding: Result<BindingSpec, SelectorError>) -> Self {
        match binding {
            Ok(binding) => self.bindings.push(binding),
            Err(error) => self
                .construction_errors
                .push(PlanError::Selector(error.to_string())),
        }
        self
    }

    /// Adds a semantic trace schedule.
    pub fn observe(mut self, schedule: ObservationSchedule) -> Self {
        self.observations.push(schedule);
        self
    }

    /// Adds a command at an absolute logical time.
    pub fn when(mut self, id: impl Into<String>, moment: StepMoment, command: TestCommand) -> Self {
        self.steps.push(PlanStep {
            id: id.into(),
            moment,
            after_step: None,
            command,
        });
        self
    }

    /// Adds a command after another named step.
    pub fn after(
        mut self,
        id: impl Into<String>,
        previous_step: impl Into<String>,
        command: TestCommand,
    ) -> Self {
        self.steps.push(PlanStep {
            id: id.into(),
            moment: StepMoment::After,
            after_step: Some(previous_step.into()),
            command,
        });
        self
    }

    /// Validates and returns the immutable plan.
    pub fn build(self) -> Result<ScenarioPlan, Vec<PlanError>> {
        let mut errors = self.construction_errors;
        if !is_scenario_id(&self.id) {
            errors.push(PlanError::InvalidScenarioId(self.id.clone()));
        }
        let category = self.category.unwrap_or_else(|| {
            errors.push(PlanError::MissingCategory);
            Category::Reliability
        });
        let layer = self.layer.unwrap_or_else(|| {
            errors.push(PlanError::MissingLayer);
            TestLayer::PurePolicy
        });
        let fixture = self.fixture.unwrap_or_else(|| {
            errors.push(PlanError::MissingFixture);
            FixtureSpec::new("<missing>", FixtureProvenance::PureModel)
        });
        if fixture.name.trim().is_empty() {
            errors.push(PlanError::EmptyFixtureName);
        }
        if self.observations.is_empty() {
            errors.push(PlanError::MissingObservation);
        }
        for observation in &self.observations {
            if let ObservationSchedule::Every { delta, duration } = observation {
                if delta.is_zero() {
                    errors.push(PlanError::ZeroObservationDelta);
                }
                if duration.is_zero() {
                    errors.push(PlanError::ZeroObservationDuration);
                }
            }
        }
        validate_unique_names(
            self.bindings.iter().map(|binding| binding.name.as_str()),
            |name| PlanError::DuplicateBinding(name.to_string()),
            &mut errors,
        );
        validate_unique_names(
            self.steps.iter().map(|step| step.id.as_str()),
            |name| PlanError::DuplicateStep(name.to_string()),
            &mut errors,
        );
        let step_ids = self
            .steps
            .iter()
            .map(|step| step.id.as_str())
            .collect::<HashSet<_>>();
        for step in &self.steps {
            if !is_identifier(&step.id) {
                errors.push(PlanError::InvalidStepId(step.id.clone()));
            }
            if let Some(previous) = &step.after_step {
                if previous == &step.id || !step_ids.contains(previous.as_str()) {
                    errors.push(PlanError::UnknownPredecessor {
                        step: step.id.clone(),
                        predecessor: previous.clone(),
                    });
                }
            }
            if let TestCommand::Talk(binding) = &step.command {
                if !self
                    .bindings
                    .iter()
                    .any(|candidate| candidate.name == *binding)
                {
                    errors.push(PlanError::UnknownBinding(binding.to_string()));
                }
            }
        }
        validate_acyclic_step_dependencies(&self.steps, &mut errors);
        validate_fixture_layer(layer, fixture.provenance, &mut errors);

        if errors.is_empty() {
            Ok(ScenarioPlan {
                id: self.id,
                category,
                layer,
                fixture,
                bindings: self.bindings,
                observations: self.observations,
                steps: self.steps,
            })
        } else {
            Err(errors)
        }
    }
}

/// A deterministic plan-validation failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// Scenario IDs must be stable hierarchical identifiers.
    InvalidScenarioId(String),
    /// A scenario omitted its category.
    MissingCategory,
    /// A scenario omitted its minimum execution layer.
    MissingLayer,
    /// A scenario omitted its fixture.
    MissingFixture,
    /// The fixture name was empty.
    EmptyFixtureName,
    /// A scenario omitted its semantic observation schedule.
    MissingObservation,
    /// A periodic observation used a zero interval.
    ZeroObservationDelta,
    /// A periodic observation used a zero duration.
    ZeroObservationDuration,
    /// Two bindings used the same name.
    DuplicateBinding(String),
    /// Two steps used the same name.
    DuplicateStep(String),
    /// A step identity was malformed.
    InvalidStepId(String),
    /// A step refers to an absent or self predecessor.
    UnknownPredecessor {
        /// Step containing the reference.
        step: String,
        /// Missing predecessor identity.
        predecessor: String,
    },
    /// Two or more `after` steps form a dependency cycle.
    DependencyCycle(Vec<String>),
    /// A command refers to an absent binding.
    UnknownBinding(String),
    /// The fixture provenance is invalid at the selected execution layer.
    FixtureLayerMismatch {
        /// Selected execution layer.
        layer: TestLayer,
        /// Fixture provenance rejected at that layer.
        provenance: FixtureProvenance,
    },
    /// Selector construction failed before final validation.
    Selector(String),
}

impl fmt::Display for PlanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidScenarioId(id) => write!(formatter, "invalid scenario id: {id:?}"),
            Self::MissingCategory => formatter.write_str("scenario category is required"),
            Self::MissingLayer => formatter.write_str("scenario execution layer is required"),
            Self::MissingFixture => formatter.write_str("scenario fixture is required"),
            Self::EmptyFixtureName => formatter.write_str("fixture name must not be empty"),
            Self::MissingObservation => {
                formatter.write_str("at least one semantic observation schedule is required")
            }
            Self::ZeroObservationDelta => {
                formatter.write_str("periodic observation delta must be greater than zero")
            }
            Self::ZeroObservationDuration => {
                formatter.write_str("periodic observation duration must be greater than zero")
            }
            Self::DuplicateBinding(name) => write!(formatter, "duplicate binding: {name}"),
            Self::DuplicateStep(name) => write!(formatter, "duplicate step: {name}"),
            Self::InvalidStepId(id) => write!(formatter, "invalid step id: {id:?}"),
            Self::UnknownPredecessor { step, predecessor } => write!(
                formatter,
                "step {step:?} refers to unknown predecessor {predecessor:?}"
            ),
            Self::DependencyCycle(steps) => {
                write!(formatter, "step dependency cycle: {}", steps.join(" -> "))
            }
            Self::UnknownBinding(name) => write!(formatter, "unknown binding: {name}"),
            Self::FixtureLayerMismatch { layer, provenance } => write!(
                formatter,
                "fixture provenance {provenance:?} is not allowed at layer {layer:?}"
            ),
            Self::Selector(message) => write!(formatter, "invalid selector: {message}"),
        }
    }
}

impl std::error::Error for PlanError {}

fn is_scenario_id(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('/')
        && !value.ends_with('/')
        && value.split('/').all(is_identifier)
}

fn is_identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
}

fn validate_unique_names<'a>(
    names: impl Iterator<Item = &'a str>,
    error: impl Fn(&str) -> PlanError,
    errors: &mut Vec<PlanError>,
) {
    let mut seen = HashSet::new();
    for name in names {
        if !seen.insert(name) {
            errors.push(error(name));
        }
    }
}

fn validate_fixture_layer(
    layer: TestLayer,
    provenance: FixtureProvenance,
    errors: &mut Vec<PlanError>,
) {
    let allowed = match layer {
        TestLayer::PurePolicy => matches!(provenance, FixtureProvenance::PureModel),
        TestLayer::Component | TestLayer::ComposedClient => matches!(
            provenance,
            FixtureProvenance::PureModel | FixtureProvenance::InMemoryAdapter
        ),
        TestLayer::BrowserIntegration => matches!(
            provenance,
            FixtureProvenance::InMemoryAdapter | FixtureProvenance::TestServerSeed
        ),
        TestLayer::RealE2e => matches!(
            provenance,
            FixtureProvenance::TestServerSeed | FixtureProvenance::ProductionGameplayFlow
        ),
    };
    if !allowed {
        errors.push(PlanError::FixtureLayerMismatch { layer, provenance });
    }
}

fn validate_acyclic_step_dependencies(steps: &[PlanStep], errors: &mut Vec<PlanError>) {
    let predecessors = steps
        .iter()
        .map(|step| (step.id.as_str(), step.after_step.as_deref()))
        .collect::<HashMap<_, _>>();
    let mut reported = HashSet::new();

    for start in predecessors.keys().copied() {
        if reported.contains(start) {
            continue;
        }
        let mut path = Vec::new();
        let mut path_indices = HashMap::new();
        let mut current = Some(start);
        while let Some(step) = current {
            if let Some(&cycle_start) = path_indices.get(step) {
                let mut cycle = path[cycle_start..]
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>();
                cycle.push(step.to_string());
                reported.extend(path[cycle_start..].iter().copied());
                errors.push(PlanError::DependencyCycle(cycle));
                break;
            }
            path_indices.insert(step, path.len());
            path.push(step);
            current = predecessors.get(step).copied().flatten();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{entity, logical_ms, logical_secs, BindingName, EntityKind, WorldPos};

    fn valid_plan() -> ScenarioBuilder {
        scenario("movement/run-frame-selection")
            .category(Category::Movement)
            .layer(TestLayer::RealE2e)
            .fixture(FixtureSpec::new(
                "fresh-runner",
                FixtureProvenance::TestServerSeed,
            ))
            .observe(every(logical_ms(10)).during(logical_secs(2)))
            .when(
                "walk",
                at_start(),
                TestCommand::WalkTo(WorldPos::new(8_800, 7_500)),
            )
    }

    #[test]
    fn valid_plan_is_printable_and_preserves_typed_commands() {
        let plan = valid_plan().build().unwrap();
        assert_eq!(plan.id(), "movement/run-frame-selection");
        assert_eq!(plan.steps().len(), 1);
        assert!(plan.to_string().contains("every 10ms during 2000ms"));
        assert!(plan.to_string().contains("walk-to(8800, 7500)"));
    }

    #[test]
    fn invalid_plan_accumulates_actionable_errors() {
        let errors = scenario("bad id")
            .fixture(FixtureSpec::new("", FixtureProvenance::PureModel))
            .observe(every(logical_ms(0)).during(logical_ms(0)))
            .when("same", at_start(), TestCommand::Reconnect)
            .when("same", at_start(), TestCommand::Reconnect)
            .build()
            .unwrap_err();
        assert!(errors.contains(&PlanError::InvalidScenarioId("bad id".into())));
        assert!(errors.contains(&PlanError::MissingCategory));
        assert!(errors.contains(&PlanError::MissingLayer));
        assert!(errors.contains(&PlanError::EmptyFixtureName));
        assert!(errors.contains(&PlanError::ZeroObservationDelta));
        assert!(errors.contains(&PlanError::ZeroObservationDuration));
        assert!(errors.contains(&PlanError::DuplicateStep("same".into())));
    }

    #[test]
    fn fixture_provenance_is_restricted_by_execution_layer() {
        let errors = scenario("movement/invalid-fixture")
            .category(Category::Movement)
            .layer(TestLayer::RealE2e)
            .fixture(FixtureSpec::new(
                "in-memory-player",
                FixtureProvenance::PureModel,
            ))
            .observe(ObservationSchedule::At(LogicalTime::ZERO))
            .build()
            .unwrap_err();
        assert!(errors.contains(&PlanError::FixtureLayerMismatch {
            layer: TestLayer::RealE2e,
            provenance: FixtureProvenance::PureModel,
        }));
    }

    #[test]
    fn talk_command_must_reference_a_declared_binding() {
        let missing = BindingName::new("guide").unwrap();
        let errors = valid_plan()
            .when("talk", at_start(), TestCommand::Talk(missing))
            .build()
            .unwrap_err();
        assert!(errors.contains(&PlanError::UnknownBinding("guide".into())));

        let binding = BindingSpec::new(
            "guide",
            entity().kind(EntityKind::Npc).name("新手指导员").unique(),
        );
        let guide = BindingName::new("guide").unwrap();
        assert!(valid_plan()
            .bind(binding)
            .when("talk", at_start(), TestCommand::Talk(guide))
            .build()
            .is_ok());
    }

    #[test]
    fn predecessor_must_exist_and_cannot_reference_itself() {
        let errors = valid_plan()
            .after("stop", "missing", TestCommand::Reconnect)
            .after("self-step", "self-step", TestCommand::Reconnect)
            .build()
            .unwrap_err();
        assert!(errors.contains(&PlanError::UnknownPredecessor {
            step: "stop".into(),
            predecessor: "missing".into(),
        }));
        assert!(errors.contains(&PlanError::UnknownPredecessor {
            step: "self-step".into(),
            predecessor: "self-step".into(),
        }));
    }

    #[test]
    fn predecessor_graph_rejects_multi_step_cycles() {
        let errors = valid_plan()
            .after("alpha", "beta", TestCommand::Reconnect)
            .after("beta", "gamma", TestCommand::Reconnect)
            .after("gamma", "alpha", TestCommand::Reconnect)
            .build()
            .unwrap_err();
        let cycle = errors
            .iter()
            .find_map(|error| match error {
                PlanError::DependencyCycle(steps) => Some(steps),
                _ => None,
            })
            .expect("a dependency cycle must be reported");
        assert_eq!(cycle.first(), cycle.last());
        assert_eq!(cycle.len(), 4);
    }
}
