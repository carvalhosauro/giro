//! The Docker build always includes the local UI. A Rust-only checkout can
//! still run the API and all workspace tests without installing Bun.
use axum::{Router, routing::get};

#[cfg(not(giro_web))]
pub fn router() -> Router {
    Router::new().route(
        "/",
        get(|| async {
            "Compile o painel com (cd web && bun run build) e reinicie o servidor com Cargo."
        }),
    )
}

#[cfg(giro_web)]
pub fn router() -> Router {
    use axum::{http::header, response::Html};
    Router::new()
        .route("/", get(|| async {
            ([
                (header::CACHE_CONTROL, "no-store"),
                (header::CONTENT_SECURITY_POLICY, "default-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; form-action 'self'"),
                (header::REFERRER_POLICY, "no-referrer"),
            ], Html(include_str!("../../../web/index.html")))
        }))
        .route("/app.js", get(|| async {
            ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8"), (header::CACHE_CONTROL,"no-cache")], include_str!("../../../web/dist/app.js"))
        }))
        .route("/app.css", get(|| async {
            ([(header::CONTENT_TYPE, "text/css; charset=utf-8"), (header::CACHE_CONTROL,"no-cache")], include_str!("../../../web/dist/app.css"))
        }))
}
