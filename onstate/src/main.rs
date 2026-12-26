//! 链上中国宿主进程入口。

fn main() {
    onstate::serve_modules(None, onstate::product_routes);
}
