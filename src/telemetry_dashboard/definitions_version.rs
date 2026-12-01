//! The station's definition versions (`GET /api/definitions/version`,
//! docs/backend-contract.md): a content hash of the layout and of the System
//! overview's diagrams the station serves now. The dashboard polls it every
//! [`POLL_MS`] while the page shows; a view that draws a definition fetches it
//! again only when its version changed, so an edit on the station reaches an
//! open dashboard without a reload and an unchanged station costs one small
//! request. A local station (demo, replay file) never changes and is not
//! polled; a station without the route (404) is not asked again until the
//! app reloads.
use super::*;
use serde::Deserialize;

pub(crate) const POLL_MS: u64 = 10_000;
pub(crate) const PATH: &str = "/api/definitions/version";

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub(crate) struct DefinitionsVersion {
    #[serde(default)]
    pub layout: String,
    #[serde(default)]
    pub diagrams: String,
}

/// The latest versions with the station they came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Observed {
    pub base: String,
    pub version: DefinitionsVersion,
}

pub(crate) static STATION_DEFINITIONS: GlobalSignal<Option<Observed>> = Signal::global(|| None);

/// The diagrams version for `base`, if the station has reported one.
pub(crate) fn diagrams_version(base: &str) -> Option<String> {
    STATION_DEFINITIONS
        .peek()
        .as_ref()
        .filter(|o| o.base == base)
        .map(|o| o.version.diagrams.clone())
        .filter(|v| !v.is_empty())
}

/// Whether a view showing the definition at `shown` must read it again: the
/// station reported a version, and it is not the one shown.
pub(crate) fn needs_refetch(shown: Option<&str>, station: Option<&str>) -> bool {
    station.is_some_and(|now| shown != Some(now))
}

/// What a new poll result means for the layout: read it again only when the
/// same station reports a different, non-empty layout version. The first
/// report (the dashboard has just read the layout) and another station's
/// (a reconnect reads it anyway) do not.
pub(crate) fn layout_changed(previous: Option<&Observed>, next: &Observed) -> bool {
    previous.is_some_and(|p| {
        p.base == next.base
            && !next.version.layout.is_empty()
            && p.version.layout != next.version.layout
    })
}

/// A 404: the station predates the route.
fn unsupported(error: &str) -> bool {
    error.contains("(404)")
}

/// Polls the station's definition versions while the dashboard is mounted.
pub(super) fn use_definitions_version_poll() {
    use_future(move || async move {
        loop {
            super::live_diagrams::pace::until_visible().await;
            if !station_link::is_local() {
                let base = UrlConfig::base_http();
                match http_get_json::<DefinitionsVersion>(PATH).await {
                    Ok(version) if UrlConfig::base_http() == base => {
                        let next = Observed { base, version };
                        let previous = STATION_DEFINITIONS.peek().clone();
                        if previous.as_ref() != Some(&next) {
                            if layout_changed(previous.as_ref(), &next) {
                                log!(
                                    "[definitions] the station's layout changed; reading it again"
                                );
                                station_mode_layout::note_station_layout_changed();
                            }
                            *STATION_DEFINITIONS.write() = Some(next);
                        }
                    }
                    Ok(_) => {}
                    Err(error) if unsupported(&error) => {
                        log!("[definitions] the station does not report definition versions");
                        return;
                    }
                    Err(_) => {}
                }
            }
            sleep_ms(POLL_MS).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(base: &str, layout: &str, diagrams: &str) -> Observed {
        Observed {
            base: base.into(),
            version: DefinitionsVersion {
                layout: layout.into(),
                diagrams: diagrams.into(),
            },
        }
    }

    #[test]
    fn a_view_reads_its_definition_again_only_when_the_station_version_moved() {
        assert!(
            !needs_refetch(None, None),
            "no report yet: keep what was fetched"
        );
        assert!(
            !needs_refetch(Some("a"), Some("a")),
            "unchanged: built once"
        );
        assert!(
            needs_refetch(Some("a"), Some("b")),
            "changed on the station"
        );
        assert!(
            needs_refetch(None, Some("a")),
            "fetched before the first report"
        );
    }

    #[test]
    fn the_layout_is_read_again_when_the_same_station_changed_it() {
        let a = seen("http://gs", "l1", "d1");
        assert!(!layout_changed(None, &a), "first report");
        assert!(
            !layout_changed(Some(&a), &seen("http://gs", "l1", "d2")),
            "diagrams only"
        );
        assert!(layout_changed(Some(&a), &seen("http://gs", "l2", "d1")));
        assert!(
            !layout_changed(Some(&a), &seen("http://other", "l2", "d1")),
            "another station"
        );
        assert!(!layout_changed(Some(&a), &seen("http://gs", "", "d1")));
    }

    #[test]
    fn the_reply_matches_the_station_contract() {
        let fixture: DefinitionsVersion =
            serde_json::from_value(crate::backend_contract::fixture("definitions/version"))
                .unwrap();
        assert_eq!(fixture.layout.len(), 16);
        assert_eq!(fixture.diagrams.len(), 16);
        assert!(unsupported("Export request failed (404): Not Found"));
        assert!(!unsupported("Export request failed (503): busy"));
    }
}
