use serde::Deserialize;
#[derive(Clone, Deserialize,Default)]
pub(crate) struct Subtitle {
    #[serde(skip)]
    pub metadata: String,
    #[serde(skip)]
    pub ss_id: Option<u64>,
    #[serde(skip)]
    pub local: Option<std::path::PathBuf>,
    #[serde(skip)]
    pub rank_conflict: bool,
    #[serde(skip)]
    pub rank: i32,
    #[serde(skip)]
    pub evidence: String,
    #[serde(skip)]
    pub(crate) media: Media,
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

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Media {
    #[default]
    All,
    Movie,
    Series,
}

impl Media {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Movie => "Movies",
            Self::Series => "TV series",
        }
    }
}
