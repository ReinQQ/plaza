use serde::{Deserialize, Deserializer, Serialize};
use serde_repr::{Deserialize_repr, Serialize_repr};

#[derive(Serialize)]
pub struct Login<'a> {
    pub username: &'a str,
    pub password: &'a str,
    pub remember: bool,
}

#[derive(Serialize)]
pub struct Registration<'a> {
    pub username: &'a str,
    pub email: &'a str,
    pub password: &'a str,
    pub captcha_response: &'a str,
}

#[derive(Serialize)]
pub struct ProfileUpdate<'a> {
    pub username: &'a str,
    pub email: &'a str,
    pub current_password: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize_repr, Deserialize_repr)]
#[repr(u8)]
pub enum Reaction {
    #[default]
    None = 0,
    Heart = 1,
    Star = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RatingsRange {
    Overtime,
    Weekly,
    Monthly,
}

#[derive(Debug, Deserialize)]
pub struct Challenge {
    pub algorithm: String,
    pub challenge: String,
    #[serde(rename = "maxNumber")]
    pub max_number: u64,
    pub salt: String,
    pub signature: String,
}

#[derive(Debug, Deserialize)]
pub struct Resource<T> {
    pub data: T,
}

#[derive(Debug, Deserialize)]
pub struct Page<T> {
    pub data: Vec<T>,
    pub meta: PageMeta,
}

#[derive(Debug, Deserialize)]
pub struct PageMeta {
    pub current_page: u32,
    pub from: Option<u64>,
    pub last_page: u32,
    pub path: String,
    pub per_page: u32,
    pub to: Option<u64>,
    pub total: u64,
}

#[derive(Debug, Deserialize)]
pub struct ActionResult {
    pub result: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Song {
    pub id: String,
    pub artist: String,
    pub album: Option<String>,
    pub title: String,
    pub length: u32,
    pub artwork_src: Option<String>,
    pub artwork_sm_src: Option<String>,
    pub preview_src: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Status {
    pub song: Song,
    pub listeners: u64,
    pub updated_at: i64,
    pub reactions: u64,
    pub position: i64,
}

#[derive(Debug, Deserialize)]
pub struct SongDetails {
    pub data: Song,
    pub stats: SongStats,
    pub current_user: Option<SongUser>,
}

#[derive(Debug, Deserialize)]
pub struct SongUser {
    pub favorite_id: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct SongStats {
    #[serde(deserialize_with = "deserialize_likes")]
    pub likes: u64,
    pub first_played_at: Option<i64>,
}

// The TS contract specifies a string, but the API also sends integers.
fn deserialize_likes<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Count {
        Number(u64),
        Text(String),
    }
    match Count::deserialize(d)? {
        Count::Number(n) => Ok(n),
        Count::Text(s) => s.parse().map_err(serde::de::Error::custom),
    }
}

#[derive(Debug, Deserialize)]
pub struct History {
    pub data: Vec<Play>,
    pub meta: PageMeta,
    pub date_range: DateRange,
}

#[derive(Debug, Deserialize)]
pub struct DateRange {
    pub from_date: i64,
    pub to_date: i64,
}

#[derive(Debug, Deserialize)]
pub struct Play {
    pub played_at: i64,
    pub song: Song,
}

#[derive(Debug, Deserialize)]
pub struct News {
    pub id: u64,
    pub text: String,
    pub author: String,
    pub created_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct Rating {
    pub song: Song,
    #[serde(deserialize_with = "deserialize_likes")]
    pub likes: u64,
}

#[derive(Debug, Deserialize)]
pub struct ReactionCount {
    pub reactions: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct User {
    pub id: u64,
    pub username: String,
    pub email: String,
    pub created_at: i64,
}

#[derive(Deserialize)]
pub struct LoginResponse {
    pub data: User,
    pub token: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UserResource<T = User> {
    pub data: T,
    pub current_reaction: Option<Reaction>,
}

#[derive(Debug, Deserialize)]
pub struct UserStats {
    pub reactions: u64,
    pub favorites: u64,
}

#[derive(Debug, Deserialize)]
pub struct Favorite {
    pub id: u64,
    pub song: Song,
    pub created_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct FavoritesExport {
    pub link: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundImage {
    pub id: u64,
    pub filename: String,
    pub author: String,
    pub author_link: String,
    pub source: String,
    pub source_link: String,
    pub src: String,
    pub video_src: String,
    pub src_sm: Option<String>,
    pub video_sm_src: Option<String>,
}
