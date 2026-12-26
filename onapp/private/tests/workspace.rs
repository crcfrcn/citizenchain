use super::*;

#[test]
fn application_scope_and_routes_match_golden() {
    let cases: Vec<(String, String, bool)> = serde_json::from_str(include_str!("routes.json")).unwrap();
    let payment_routes = nodeon::modules::ApplicationRoutes::from_manifest(include_str!(
        "../../../onstate/citizenpay/Cargo.toml"
    )).unwrap();
    for (method, path, allowed) in cases {
        let actual = if path.starts_with("/api/onstate/citizenpay/") {
            payment_routes.allows(nodeon::ApplicationAudience::Private, &method, &path)
        } else {
            allows(&method, &path)
        };
        assert_eq!(actual, allowed, "{method} {path}");
    }
}
