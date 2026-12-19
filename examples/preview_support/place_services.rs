//! The standalone picker has its own guest storage and no station or tile cache.
pub(crate) mod auth {
    pub(crate) struct Session {
        pub username: Option<String>,
        pub authenticated: bool,
        pub anonymous: bool,
    }

    pub(crate) fn current_status() -> Session {
        Session {
            username: None,
            authenticated: false,
            anonymous: true,
        }
    }
}

pub(crate) mod dashboard_connection {
    pub(crate) fn personal_dashboard_customization_key() -> &'static str {
        "flightforge_preview"
    }
}

pub(crate) mod station_settings_request {
    use std::future::{Ready, ready};

    #[derive(Clone, Copy)]
    pub(crate) struct Factory;

    pub(crate) fn use_factory() -> Factory {
        Factory
    }

    impl Factory {
        pub(crate) fn get<T>(&self, _path: &str) -> Ready<Result<T, String>> {
            ready(Err("The preview has no station connection.".into()))
        }
    }
}

pub(crate) mod sim_charts {
    pub(crate) async fn cached_tiles(tiles: Vec<(u32, u32, u32)>) -> Vec<Option<String>> {
        vec![None; tiles.len()]
    }
}
