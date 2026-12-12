use super::*;

#[test]
fn personal_declares_its_own_workbench_and_authenticated_profile() {
    let description = Personal.describe();
    assert_eq!(
        description.frontend_workspace.as_deref(),
        Some("PersonalWorkspace")
    );
    assert_eq!(description.routes.len(), 1);
    assert_eq!(description.routes[0].group, "recipient");
    assert_eq!(description.routes[0].path, "/api/personal/profile");
}
