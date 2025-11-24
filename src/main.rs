use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{routing::get, Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::sqlite::SqlitePool;
use sqlx::QueryBuilder;
use sqlx::{FromRow, Sqlite};
use std::fmt::Debug;
use std::sync::atomic::AtomicU64;

static COUNT: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize, Deserialize, FromRow)]
struct Song {
    id: i64,
    title: String,
    artist: String,
    genre: String,
    play_count: i64,
}

#[derive(Deserialize)]
struct NewSongRequest {
    title: String,
    artist: String,
    genre: String,
}

#[derive(Debug, Deserialize)]
struct SearchParams {
    title: Option<String>,
    artist: Option<String>,
    genre: Option<String>,
}

async fn init_db() -> Result<SqlitePool, sqlx::Error> {
    let db_path = "music.db";
    if !std::path::Path::new(db_path).exists() {
        std::fs::File::create(db_path)?;
    }
    let pool = SqlitePool::connect(db_path).await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS songs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            title TEXT NOT NULL,
            artist TEXT NOT NULL,
            genre TEXT NOT NULL,
            play_count INTEGER DEFAULT 0
        )"
    ).execute(&pool).await?;
    Ok(pool)
}

#[tokio::main]
async fn main() {
    let pool = init_db().await.unwrap();
    let app = Router::new()
        .route("/", get(welcome))
        .route("/count", get(count_handler))
        .route("/songs/new", post(add_song))
        .route("/songs/search", get(search_song))
        .route("/songs/play/:id", get(play_song))
        .with_state(pool);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080")
        .await
        .unwrap();
    println!("The server is currently listening on localhost:8080.");
    axum::serve(listener, app).await.unwrap();
}

async fn welcome() -> String {
    String::from("Welcome to the Rust-powered web server!")
}

async fn count_handler() ->  String{
    let new = COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    format!("Visit count: {}", new + 1)
}
async fn add_song(State(pool): State<SqlitePool>, Json(payload): Json<NewSongRequest>) -> Result<Json<Song>, StatusCode>{
    let song:Song = sqlx::query_as(
        "INSERT INTO songs (title, artist, genre) VALUES (?, ?, ?)
         RETURNING id, title, artist, genre, play_count"
    ).bind(&payload.title).bind(&payload.artist).bind(&payload.genre).fetch_one(&pool)
        .await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(song))
}

async fn search_song(State(pool): State<SqlitePool>,
                     Query(params): Query<SearchParams>) -> Result<Json<Vec<Song>>, StatusCode> {
    let mut query_builder: QueryBuilder<Sqlite> = QueryBuilder::new(
        "SELECT * FROM songs WHERE 1=1"
    );

    if let Some(title) = params.title {
        query_builder.push(" AND title LIKE ");
        query_builder.push_bind(format!("%{}%", title));
    }

    if let Some(artist) = params.artist {
        query_builder.push(" AND artist LIKE ");
        query_builder.push_bind(format!("%{}%", artist));
    }

    if let Some(genre) = params.genre {
        query_builder.push(" AND genre LIKE ");
        query_builder.push_bind(format!("%{}%", genre));
    }
    let query = query_builder.build_query_as::<Song>();
    let songs = query
        .fetch_all(&pool)
        .await.unwrap_or_else(|error| {
        eprintln!("{}", error);
        Vec::new()
    });
    Ok(Json(songs))
}

async fn play_song(
    Path(id): Path<i64>,
    State(pool): State<SqlitePool>,
) -> Result<Json<Song>, (StatusCode, Json<serde_json::Value>)> {
    let song = sqlx::query_as(
        "UPDATE songs SET play_count = play_count + 1 WHERE id = ?
         RETURNING id, title, artist, genre, play_count"
    )
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Database error: {}", e) }))
            )
        })?
        .ok_or((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Song not found" }))
        ))?;

    Ok(Json(song))
}