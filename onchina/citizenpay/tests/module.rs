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

#[test]
fn payout_routes_use_recipient_authority_and_leave_the_existing_chain_purpose_intact() {
    let routes = CitizenPay.routes();
    for action in ["quote", "review", "prepare", "pack", "submit", "status"] {
        let uri = format!("/api/citizenpay/payout/{action}");
        let route = routes.iter().find(|route| route.description.path == uri)
            .expect("payout route");
        assert_eq!(route.description.group, "recipient");
        assert_eq!(route.description.methods, ["POST"]);
    }
    for action in ["prepare", "pack", "submit", "status", "proposal"] {
        let uri = format!("/api/citizenpay/orgout/{action}");
        let route = routes.iter().find(|route| route.description.path == uri).expect("orgout route");
        assert_eq!(route.description.group, "recipient");
        assert_eq!(route.description.methods, ["POST"]);
    }
    assert_eq!(CitizenPay.describe().purposes, [agreements::TERMINATE]);
}
