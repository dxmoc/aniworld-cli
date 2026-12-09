//! Extractor registry and dispatch. Port of `aniworld_cli/extractors/__init__.py`.
//!
//! An extractor takes the client and the hoster's redirect/embed URL and
//! returns a `Stream`, or None on any failure so the caller falls through to
//! the next hoster. Only hosters that resolve on the live site are registered
//! (Doodstream, Filemoon, Vidoza, SpeedFiles, Streamtape were dropped).

pub mod vidmoly;
pub mod voe;

use crate::http::Client;
use crate::models::Stream;

pub type ExtractFn = fn(&Client, &str) -> Option<Stream>;

/// Keys are lowercase hoster names.
pub const REGISTRY: &[(&str, ExtractFn)] = &[("voe", voe::extract), ("vidmoly", vidmoly::extract)];

/// The extractor for `hoster_name` (trimmed, case-insensitive), or None.
pub fn dispatch(hoster_name: &str) -> Option<ExtractFn> {
    let key = hoster_name.trim().to_lowercase();
    REGISTRY.iter().find(|(name, _)| *name == key).map(|(_, f)| *f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_covers_priority_hosters() {
        for name in crate::config::DEFAULT_HOSTER_PRIORITY {
            assert!(dispatch(name).is_some(), "{name}");
        }
        let mut names: Vec<&str> = REGISTRY.iter().map(|(name, _)| *name).collect();
        names.sort();
        assert_eq!(names, ["vidmoly", "voe"]);
    }
}
