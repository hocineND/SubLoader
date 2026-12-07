use serde::Deserialize;
#[derive(Clone, Deserialize)]
pub(crate) struct Subtitle {
    pub(crate) release_name: String,
    #[serde(default,alias="season_number")]
    pub(crate) season: Option<u32>,
    #[serde(default,alias="episode_number")]
    pub(crate) episode: Option<u32>,
    #[serde(default)]
    pub(crate) language: String,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) url: String,
    #[serde(default)]
    pub(crate) os_id: Option<u64>,
    #[serde(default)]
    pub(crate) offline_id: Option<i64>,
}
