//! Plain data containers used across the pipeline.

/// A search result / series landing page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Series {
    pub title: String,
    pub slug: String,
    pub url: String,
}

/// A single playable episode (or movie). Season 0 is the films section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Episode {
    pub series_slug: String,
    pub url: String,
    pub season: u32,
    pub number: u32,
    pub title: String,
}

impl Episode {
    /// "S01E03 – Title" or "Film 2 – Title" (title part only when known).
    pub fn label(&self) -> String {
        let base = if self.season == 0 {
            format!("Film {}", self.number)
        } else {
            format!("S{:02}E{:02}", self.season, self.number)
        };
        if self.title.is_empty() { base } else { format!("{base} – {}", self.title) }
    }
}

/// A hoster entry on an episode page.
///
/// `lang_key` is the site's raw integer language marker, `lang` our canonical
/// token (see `config`), read off the button's language label.
/// `redirect_url` leads to the hoster's embed page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hoster {
    pub name: String,
    pub lang_key: i64,
    pub lang: String,
    pub redirect_url: String,
}

/// The final resolved stream handed to the player. Header order is kept.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stream {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_labels() {
        let ep = Episode { series_slug: "s".into(), url: "u".into(), season: 1, number: 3, title: "X".into() };
        assert_eq!(ep.label(), "S01E03 – X");
        let movie = Episode { series_slug: "s".into(), url: "u".into(), season: 0, number: 2, title: String::new() };
        assert_eq!(movie.label(), "Film 2");
        let series = Series { title: "Naruto".into(), slug: "naruto".into(), url: "u".into() };
        assert_eq!(series.title, "Naruto");
        let h = Hoster { name: "VOE".into(), lang_key: 1, lang: "ger-dub".into(), redirect_url: "/redirect/1".into() };
        assert_eq!(h.name, "VOE");
    }
}
