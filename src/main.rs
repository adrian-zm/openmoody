use sqlx::SqlitePool;
use tokio::net::TcpListener;
use tower_http::services::{ServeDir, ServeFile};

mod db;
mod detect;

#[derive(Clone)]
struct AppState {
    db: SqlitePool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let db = db::connectdb().await?;
    let state = AppState { db };
    let app = axum::Router::new()
        .route_service("/", ServeFile::new("index.html"))
        .route_service("/index.css", ServeFile::new("index.css"))
        .nest_service("/js", ServeDir::new("js"))
        .with_state(state);
    let listener = TcpListener::bind("0.0.0.0:8080").await?;
    axum::serve(listener, app).await?;
    Ok(())
}
