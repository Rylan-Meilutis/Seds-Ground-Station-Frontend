use super::*;
fn admin(permissions: Permissions) -> SessionStatus {
    SessionStatus {
        authenticated: true,
        roles: vec!["admin".into()],
        permissions,
        allowed_commands: vec!["Pilot".into()],
        can_view_calibration: Some(false),
        can_edit_calibration: None,
        ..Default::default()
    }
}
#[test]
fn permission_names_cover_every_serialized_flag() {
    let value = serde_json::to_value(Permissions::default()).unwrap();
    let mut stored: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
    let mut listed: Vec<_> = PERMISSION_NAMES.iter().map(|n| n.to_string()).collect();
    stored.sort();
    listed.sort();
    assert_eq!(stored, listed);
    let all = serde_json::to_value(Permissions::all()).unwrap();
    assert!(
        all.as_object()
            .unwrap()
            .values()
            .all(|v| v == &serde_json::Value::Bool(true))
    );
}
#[test]
fn admin_status_holds_every_permission_whatever_was_reported() {
    let mut variants = vec![Permissions::default(), Permissions::all()];
    for name in PERMISSION_NAMES {
        let mut only = serde_json::to_value(Permissions::default()).unwrap();
        only[*name] = true.into();
        variants.push(serde_json::from_value(only).unwrap());
    }
    for reported in variants {
        let status = admin(reported).with_role_authority();
        assert_eq!(status.permissions, Permissions::all());
        let value = serde_json::to_value(status.permissions).unwrap();
        for name in PERMISSION_NAMES {
            assert_eq!(value[*name], true, "{name}");
        }
        assert!(status.allowed_commands.is_empty());
        assert_eq!(status.can_edit_calibration, Some(true));
        assert!(camera_permission(&status) && voice_permission(&status));
        assert!(can_send_command_for_status(&status, "FirmwareUpdate"));
    }
}
#[test]
fn non_admin_and_anonymous_status_is_unchanged() {
    let operator = Permissions {
        view_data: true,
        ..Default::default()
    };
    let mut status = admin(operator);
    status.roles = vec!["stream_admin".into()];
    assert_eq!(status.clone().with_role_authority().permissions, operator);
    let mut status = admin(operator);
    status.anonymous = true;
    assert_eq!(status.with_role_authority().permissions, operator);
    let mut status = admin(operator);
    status.authenticated = false;
    assert_eq!(status.with_role_authority().permissions, operator);
}

#[test]
fn optional_worker_permission_follows_the_station_for_every_role() {
    for reported in [None, Some(false), Some(true)] {
        let mut permissions = serde_json::json!({"view_data": true});
        if let Some(granted) = reported {
            permissions["run_simulations"] = granted.into();
        }
        let permissions: Permissions = serde_json::from_value(permissions).unwrap();
        assert_eq!(
            admin(permissions)
                .with_role_authority()
                .permissions
                .run_simulations,
            reported
        );
        let mut reader = admin(permissions);
        reader.roles.clear();
        assert_eq!(
            reader.with_role_authority().permissions.run_simulations,
            reported
        );
    }
}

#[test]
fn flightforge_uses_live_station_grants_for_admins() {
    for (view_data, run, simulator_settings) in [
        (false, Some(false), false),
        (true, None, false),
        (true, Some(true), true),
        (true, Some(false), true),
    ] {
        let status = admin(Permissions {
            view_data,
            run_simulations: run,
            simulator_settings,
            ..Default::default()
        })
        .with_station_grants()
        .with_role_authority();
        let grants = FlightForgeGrants {
            view_data,
            run_simulations: run == Some(true),
            simulator_settings,
        };
        assert_eq!(status.flightforge_grants, Some(grants));
        assert_eq!(
            status.clone().with_station_grants().flightforge_grants,
            Some(grants)
        );
        assert!(status.permissions.view_data);
        let encoded = serde_json::to_value(status).unwrap();
        let cached: SessionStatus = serde_json::from_value(encoded).unwrap();
        assert_eq!(cached.flightforge_grants, None);
    }
}
