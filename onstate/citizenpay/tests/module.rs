use super::*;

#[test]
fn shared_panel_requires_recipient_session() {
    let description = CitizenPay.describe();
    assert_eq!(description.frontend_exports, ["CitizenPayPanel"]);
    assert!(description.frontend_workspace.is_none());
    assert_eq!(description.routes.len(), 13);
    assert!(description.routes.iter().all(|r| r.group == "recipient"));
    assert!(description.purposes.is_empty());
}

#[test]
fn payout_routes_use_recipient_authority_and_have_no_retired_purposes() {
    let routes = CitizenPay.routes();
    for action in ["quote", "review", "prepare", "pack", "submit", "status"] {
        let uri = format!("/api/onstate/citizenpay/payout/{action}");
        let route = routes.iter().find(|route| route.description.path == uri)
            .expect("payout route");
        assert_eq!(route.description.group, "recipient");
        assert_eq!(route.description.methods, ["POST"]);
    }
    for action in ["prepare", "pack", "submit", "status", "proposal"] {
        let uri = format!("/api/onstate/citizenpay/orgout/{action}");
        let route = routes.iter().find(|route| route.description.path == uri).expect("orgout route");
        assert_eq!(route.description.group, "recipient");
        assert_eq!(route.description.methods, ["POST"]);
    }
    assert!(CitizenPay.describe().purposes.is_empty());
}

#[test]
fn recipient_routes_are_unique_and_read_endpoints_are_get_only() {
    let routes = CitizenPay.routes();
    let paths: std::collections::BTreeSet<_> = routes.iter().map(|r| &r.description.path).collect();
    assert_eq!(paths.len(), routes.len());
    for path in ["/api/onstate/citizenpay/context", "/api/onstate/citizenpay/receipts"] {
        let route = routes.iter().find(|r| r.description.path == path).unwrap();
        assert_eq!(route.description.methods, ["GET"]);
        assert_eq!(route.description.group, "recipient");
    }
}

#[test]
fn citizenpay_routes_match_the_host_audience_and_method() {
    use nodeon::ApplicationAudience::{Personal, Private};
    let application_routes = nodeon::modules::ApplicationRoutes::from_manifest(
        include_str!("../Cargo.toml"),
    ).unwrap();
    let routes = CitizenPay.routes();
    let mut counts = [0; 3];
    for route in &routes {
        let path = route.description.path.as_str();
        assert_eq!(route.description.methods.len(), 1);
        let method = route.description.methods[0].as_str();
        let allowed = (application_routes.allows(Personal, method, path), application_routes.allows(Private, method, path));
        if path.starts_with("/api/onstate/citizenpay/payout/") {
            assert_eq!(allowed, (true, false));
            counts[0] += 1;
        } else if path.starts_with("/api/onstate/citizenpay/orgout/") {
            assert_eq!(allowed, (false, true));
            counts[1] += 1;
        } else {
            assert_eq!(allowed, (true, true));
            counts[2] += 1;
        }
        for app in [Personal, Private] {
            assert!(!application_routes.allows(app, "DELETE", path));
            assert!(!application_routes.allows(app, if method == "GET" { "POST" } else { "GET" }, path));
        }
    }
    assert_eq!(counts, [6, 5, 2]);
}
