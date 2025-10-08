use common::config::Settings;
use common::utils::init_logger;
use common::models::goal::{Goal, GoalType, Priority, GoalStatus};
use std::collections::HashMap;

#[test]
fn test_common_end_to_end() {
    // 1️⃣ Initialize logger
    init_logger();

    tracing::info!("🔧 Logger initialized successfully.");

    // 2️⃣ Load configuration
    let settings = Settings::load().expect("Failed to load settings");
    tracing::info!(
        "✅ Loaded config: app_name={} env={} port={}",
        settings.app_name,
        settings.environment,
        settings.port
    );

    // 3️⃣ Create a goal
    let mut context = HashMap::new();
    context.insert("team".into(), "AI-Core".into());
    context.insert("module".into(), "NeuralBus".into());

    let mut goal = Goal::new(
        "Deploy Thinkr Core",
        Some("Deploy NeuralBus microservice".into()),
        GoalType::Deployment,
        Priority::High,
        Some(context),
    );

    tracing::info!("🎯 Created goal: {:?}", goal);

    // 4️⃣ Transition through valid states
    assert!(goal.update_status(GoalStatus::Planning).is_ok());
    assert!(goal.update_status(GoalStatus::Executing).is_ok());
    assert!(goal.update_status(GoalStatus::Reasoning).is_ok());
    assert!(goal.update_status(GoalStatus::Completed).is_ok());

    tracing::info!("✅ Goal transitioned successfully through all stages.");

    // 5️⃣ Invalid transition should fail
    let invalid = goal.update_status(GoalStatus::Planning);
    assert!(invalid.is_err());

    tracing::info!("🚫 Invalid transition correctly prevented.");
}
