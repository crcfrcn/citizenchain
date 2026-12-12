use super::*;

#[test]
fn exports_one_shared_panel_and_registers_recipient_routes() {
    let description = CitizenPay.describe();
    assert_eq!(description.frontend_exports, ["CitizenPayPanel"]);
    assert!(description.frontend_workspace.is_none());
    assert!(description
        .routes
        .iter()
        .all(|route| route.group == "recipient"));
    assert_eq!(description.purposes, [agreements::TERMINATE]);
}
