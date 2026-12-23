//! 链上中国宿主只装配本产品的档案和公开查询路由，业务模块各自独立启动。
use nodeon::*;

#[path = "client.rs"]
mod citizenapp;
#[path = "docs.rs"]
mod documents;
mod http;

fn main() {
    nodeon::serve_modules(None, http::product_routes);
}
