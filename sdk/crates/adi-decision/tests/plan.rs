//! A model's plan at D2, checked against the declaration. ADI-P 9.3.
//!
//! Against the neutral example machine, so the checks are shown to hold for a
//! declaration that is not a coffee machine.

use std::collections::BTreeMap;

use adi_decision::{resolve_plan, DecisionError, PlannedStep};
use adi_protocol::declaration::Authority;
use adi_protocol::units::Unit;
use adi_protocol::Declaration;

fn declaration() -> Declaration {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/declarations/neutral-machine.yaml");
    let text = std::fs::read_to_string(&path).expect("reading the neutral machine");
    serde_yaml::from_str(&text).expect("parsing the neutral machine")
}

fn index_of(d: &Declaration, id: &str) -> usize {
    d.plannable_tools()
        .iter()
        .find(|t| t.tool.id.as_str() == id)
        .unwrap_or_else(|| panic!("{id} is not in the plannable list"))
        .index
}

fn step(tool: usize, values: &[(&str, f64)]) -> PlannedStep {
    PlannedStep {
        tool,
        values: values.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
    }
}

/// A tool needing a value that is not a number cannot be in a plan, and an
/// engine-only tool is not offered at all.
#[test]
fn the_list_holds_only_what_a_model_may_plan_with() {
    let mut d = declaration();
    let ids: Vec<String> = d.plannable_tools().iter().map(|t| t.tool.id.0.clone()).collect();
    assert!(
        !ids.iter().any(|i| i == "adi.example.additive.dispense"),
        "a required enum setting cannot be planned with a number"
    );
    assert!(ids.iter().any(|i| i == "adi.example.process.start"));

    // Reserve a tool to the engine: it leaves the list.
    let tool = d
        .tools
        .iter_mut()
        .find(|t| t.id.as_str() == "adi.example.container.empty")
        .unwrap();
    tool.authority = vec![Authority::Engine];
    assert!(!d
        .plannable_tools()
        .iter()
        .any(|t| t.tool.id.as_str() == "adi.example.container.empty"));
}

/// The values a model gives arrive in the declared unit, inside the range, on
/// the resolution - and where one was moved, what was asked for is kept.
#[test]
fn values_are_clamped_snapped_and_given_their_unit() {
    let d = declaration();
    let start = index_of(&d, "adi.example.process.start");

    let resolved = resolve_plan(&d, &[step(start, &[("stop_at_volume", 40.3)])]).unwrap();
    let sent = resolved[0].arguments["stop_at_volume"];
    assert_eq!(sent.unit, Unit::Ml);
    assert!((sent.value - 40.5).abs() < 1e-9, "snapped to 0.5: {}", sent.value);
    assert!(resolved[0].clamped_from.is_empty(), "in range, so nothing to admit");

    let resolved = resolve_plan(&d, &[step(start, &[("stop_at_volume", 500.0)])]).unwrap();
    assert_eq!(resolved[0].arguments["stop_at_volume"].value, 90.0);
    assert_eq!(resolved[0].clamped_from.len(), 1, "asked for 500: owed an admission");
}

/// The steps keep the order the model gave them.
#[test]
fn the_order_of_the_steps_is_kept() {
    let d = declaration();
    let position = index_of(&d, "adi.example.actuator.set_position");
    let start = index_of(&d, "adi.example.process.start");

    let resolved = resolve_plan(
        &d,
        &[step(position, &[("position", 12.0)]), step(start, &[("stop_at_volume", 40.0)])],
    )
    .unwrap();
    assert_eq!(resolved[0].tool.as_str(), "adi.example.actuator.set_position");
    assert_eq!(resolved[1].tool.as_str(), "adi.example.process.start");
}

/// Any malformed step refuses the whole plan, so none of it runs.
#[test]
fn a_malformed_step_refuses_the_whole_plan() {
    let d = declaration();
    let start = index_of(&d, "adi.example.process.start");
    let beyond = d.plannable_tools().len();

    let refused = |steps: &[PlannedStep]| {
        matches!(resolve_plan(&d, steps), Err(DecisionError::MalformedSelection(_)))
    };

    assert!(refused(&[step(start, &[("stop_at_volume", 40.0)]), step(beyond, &[])]),
        "a tool outside the list");
    assert!(refused(&[step(start, &[("stop_at_volume", 40.0), ("speed", 3.0)])]),
        "a setting the tool does not have");
    assert!(refused(&[step(start, &[])]), "a required setting with no default");
    assert!(refused(&[step(start, &[("stop_at_volume", f64::NAN)])]), "not a number");
    assert!(matches!(resolve_plan(&d, &[]), Err(DecisionError::EmptyPlan)));
}

/// A tool with no settings needs no values.
#[test]
fn a_tool_with_no_settings_takes_none() {
    let d = declaration();
    let empty = index_of(&d, "adi.example.container.empty");
    let resolved = resolve_plan(&d, &[step(empty, &[])]).unwrap();
    assert!(resolved[0].arguments.is_empty());
    let _: BTreeMap<String, f64> = BTreeMap::new();
}
