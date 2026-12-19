use super::*;

#[test]
fn application_scope_and_routes_match_golden() {
    let cases: Vec<(String, String, bool)> = serde_json::from_str(include_str!("routes.json")).unwrap();
    for (method, path, allowed) in cases {
        let actual = if path.starts_with("/api/citizenpay/") {
            onstate::ApplicationAudience::Private.allows_citizenpay(&method, &path)
        } else {
            allows(&method, &path)
        };
        assert_eq!(actual, allowed, "{method} {path}");
    }
}
