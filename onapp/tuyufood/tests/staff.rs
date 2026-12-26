// 餐饮访客应用的页面边界和机构隔离回归。

#[cfg(test)]
macro_rules! shop_tests {
    (order) => {
        #[cfg(test)]
        #[test]
        fn shop_routes_limit_guest_access() {
            let fixture = Shop {
                origin: "https://shop.example.invalid".into(),
                institution_cid: "fixture".into(),
                pages: vec!["/".into(), "/menu".into()],
            };
            assert!(page_path("/menu"));
            assert!(!page_path("/desk/user"));
            assert!(allowed(&fixture, &Method::GET, "/menu").is_some());
            assert!(
                allowed(
                    &fixture,
                    &Method::POST,
                    "/api/onapp/tuyufood/ordering/add_customer_items"
                ) == Some(Operation::Add)
            );
            assert!(
                allowed(
                    &fixture,
                    &Method::POST,
                    "/api/onapp/tuyufood/ordering/generate_qr_token"
                )
                .is_none()
            );
            assert!(allowed(&fixture, &Method::GET, "/assets/%2e%2e/private").is_none());
            assert!(allowed(&fixture, &Method::POST, "/api/method/ury.ury.api.self_ordering.add_customer_items").is_none());
        }
    };

    (customer) => {
        #[cfg(test)]
        #[test]
        fn shop_origins_cannot_select_another_institution() {
            let mut shops = [
                Shop {
                    origin: "https://first.example.invalid".into(),
                    institution_cid: "first".into(),
                    pages: vec!["/menu".into()],
                },
                Shop {
                    origin: "https://second.example.invalid".into(),
                    institution_cid: "second".into(),
                    pages: vec!["/about".into()],
                },
            ];
            let first = reqwest::Url::parse(&shops[0].origin).unwrap();
            let second = reqwest::Url::parse(&shops[1].origin).unwrap();
            assert_eq!(
                select_shop(&shops, &first).unwrap().institution_cid,
                "first"
            );
            let scope = select_shop(&shops, &second).unwrap();
            assert_eq!(scope.institution_cid, "second");
            assert!(allowed(scope, &Method::GET, "/menu").is_none());
            shops[1].origin = shops[0].origin.clone();
            assert!(select_shop(&shops, &first).is_err());
            assert!(select_shop(&shops, &second).is_err());
        }
    };
}
