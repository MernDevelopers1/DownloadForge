use download_core::power::{MockPowerExecutor, PowerAction, PowerExecutor};

#[tokio::test]
async fn test_mock_power_executor_records_actions_safely() {
    let executor = MockPowerExecutor::new();

    // Verify initially empty
    assert!(executor.recorded_actions().is_empty());
    assert_eq!(executor.last_action(), None);

    // Execute series of actions
    executor.execute(PowerAction::Sleep).await.unwrap();
    assert_eq!(executor.last_action(), Some(PowerAction::Sleep));

    executor.execute(PowerAction::Hibernate).await.unwrap();
    assert_eq!(executor.last_action(), Some(PowerAction::Hibernate));

    executor.execute(PowerAction::Shutdown).await.unwrap();
    assert_eq!(executor.last_action(), Some(PowerAction::Shutdown));

    executor.execute(PowerAction::ExitApp).await.unwrap();
    assert_eq!(executor.last_action(), Some(PowerAction::ExitApp));

    let recorded = executor.recorded_actions();
    assert_eq!(recorded.len(), 4);
    assert_eq!(
        recorded,
        vec![
            PowerAction::Sleep,
            PowerAction::Hibernate,
            PowerAction::Shutdown,
            PowerAction::ExitApp
        ]
    );

    // Verify clear
    executor.clear();
    assert!(executor.recorded_actions().is_empty());
}

#[test]
fn test_power_action_conversions() {
    assert_eq!(PowerAction::from_u32(0), PowerAction::None);
    assert_eq!(PowerAction::from_u32(1), PowerAction::Shutdown);
    assert_eq!(PowerAction::from_u32(2), PowerAction::Sleep);
    assert_eq!(PowerAction::from_u32(3), PowerAction::ExitApp);
    assert_eq!(PowerAction::from_u32(4), PowerAction::Hibernate);
    assert_eq!(PowerAction::from_u32(99), PowerAction::None);

    assert_eq!(PowerAction::None.to_u32(), 0);
    assert_eq!(PowerAction::Shutdown.to_u32(), 1);
    assert_eq!(PowerAction::Sleep.to_u32(), 2);
    assert_eq!(PowerAction::ExitApp.to_u32(), 3);
    assert_eq!(PowerAction::Hibernate.to_u32(), 4);
}
