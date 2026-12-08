//! How the phone trusts its station's HTTPS certificate, carried to the
//! watch in the snapshot's `station` block (docs/watch-companion.md "Tile
//! paths", "Station trust") so a watch without a provisioned direct link can
//! fetch map tiles from a station with a self-signed certificate.
//!
//! The phone verifies a station normally unless the operator turned on
//! "skip TLS verification" for that station. Only then does the watch get
//! anything: the SHA-256 of the leaf certificate the phone reads from the
//! station (`tls_sha256`, lower-case hex), which the watch pins for that host
//! alone, or, until the phone has read it, `skip_tls: true` for that host
//! alone. A station the phone verifies normally carries neither, and the
//! watch verifies it normally too. No credential travels this way.

/// The `station.tls_sha256` / `station.skip_tls` pair.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StationTrust {
    /// Lower-case hex SHA-256 of the station's leaf certificate (DER);
    /// empty when the watch should verify the station normally or the phone
    /// has not read it yet.
    pub tls_sha256: String,
    /// The phone skips TLS verification for this station and no fingerprint
    /// is known: the watch may accept that host's certificate unverified.
    pub skip_tls: bool,
}

/// A 64-digit hex SHA-256.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Lower-case hex SHA-256 of a DER certificate.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn cert_sha256_hex(der: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(der)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What the watch gets for the station at `base`: nothing for plain HTTP or
/// a station the phone verifies; the pinned fingerprint when the phone skips
/// verification and has read the certificate; else `skip_tls`.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn trust_for(base: &str, phone_skips_tls: bool, pinned: Option<&str>) -> StationTrust {
    let https = base
        .trim()
        .get(..8)
        .is_some_and(|s| s.eq_ignore_ascii_case("https://"));
    if !https || !phone_skips_tls {
        return StationTrust::default();
    }
    match pinned.filter(|p| is_sha256_hex(p)) {
        Some(pin) => StationTrust {
            tls_sha256: pin.to_ascii_lowercase(),
            skip_tls: false,
        },
        None => StationTrust {
            tls_sha256: String::new(),
            skip_tls: true,
        },
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod runtime {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// A failed certificate read is retried after this long.
    const RETRY_AFTER: Duration = Duration::from_secs(60);
    /// A known fingerprint is read again after this long (the station
    /// regenerates its certificate when its names change or it nears
    /// expiry); the old one stays in use meanwhile.
    const REFRESH_AFTER: Duration = Duration::from_secs(10 * 60);

    #[derive(Clone, Debug, Default)]
    struct Entry {
        pin: Option<String>,
        /// When the last read finished (or failed).
        read_at: Option<Instant>,
        reading: bool,
    }

    /// By station base (`scheme://host[:port]`).
    static PINS: Mutex<Option<HashMap<String, Entry>>> = Mutex::new(None);

    /// The trust for the phone's station at `base` (the base the phone
    /// connects to). Never blocks: the certificate is read on a thread of
    /// its own, and a new fingerprint asks for a publish.
    pub(crate) fn station_trust(base: &str) -> StationTrust {
        let skip = crate::telemetry_dashboard::persisted_skip_tls_for_base_for_native_io(base);
        let key = super::super::phone_status::station_base(base);
        let first = trust_for(&key, skip, None);
        if key.is_empty() || !first.skip_tls {
            return first;
        }
        let now = Instant::now();
        let Ok(mut guard) = PINS.lock() else {
            return first;
        };
        let entry = guard
            .get_or_insert_with(HashMap::new)
            .entry(key.clone())
            .or_default();
        let wait = if entry.pin.is_some() {
            REFRESH_AFTER
        } else {
            RETRY_AFTER
        };
        let due = entry
            .read_at
            .is_none_or(|at| now.duration_since(at) >= wait);
        if due && !entry.reading {
            entry.reading = true;
            let station = key.clone();
            let spawned = std::thread::Builder::new()
                .name("gs26-watch-cert".into())
                .spawn(move || read_pin(station));
            if spawned.is_err() {
                entry.reading = false;
                entry.read_at = Some(now);
            }
        }
        trust_for(&key, skip, entry.pin.as_deref())
    }

    /// The watch says the station's certificate is not the pinned one:
    /// read it again on the next [`station_trust`] call instead of waiting
    /// for the regular refresh (the station regenerates it when its names
    /// change).
    pub(crate) fn read_again(base: &str) {
        let key = super::super::phone_status::station_base(base);
        if let Ok(mut guard) = PINS.lock()
            && let Some(entry) = guard.as_mut().and_then(|pins| pins.get_mut(&key))
        {
            entry.read_at = None;
        }
    }

    fn read_pin(station: String) {
        let pin = crate::native_media::fetch_station_certificate(&station)
            .map(|der| cert_sha256_hex(&der));
        crate::debug_log::append(&format!(
            "[watch] station certificate for the watch: {}",
            match &pin {
                Some(p) => format!("pinned sha256 {}…", &p[..12]),
                None => "could not be read; the watch may skip verification for this host".into(),
            }
        ));
        let Ok(mut guard) = PINS.lock() else {
            return;
        };
        let entry = guard
            .get_or_insert_with(HashMap::new)
            .entry(station)
            .or_default();
        entry.reading = false;
        entry.read_at = Some(Instant::now());
        if pin.is_some() && entry.pin != pin {
            entry.pin = pin;
            super::super::PUBLISH_REQUESTED.store(true, std::sync::atomic::Ordering::Release);
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod runtime {
    use super::StationTrust;
    /// The browser build has no watch.
    pub(crate) fn station_trust(_base: &str) -> StationTrust {
        StationTrust::default()
    }
    pub(crate) fn read_again(_base: &str) {}
}

pub(crate) use runtime::{read_again, station_trust};

#[cfg(test)]
mod tests {
    use super::*;

    const PIN: &str = "3f0c5e2a9b7d41c8e6f1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6a1";

    #[test]
    fn only_a_station_the_phone_skips_verification_for_gets_anything() {
        assert_eq!(
            trust_for("http://192.168.3.7:3000", true, Some(PIN)),
            StationTrust::default()
        );
        assert_eq!(
            trust_for("https://gs.local", false, Some(PIN)),
            StationTrust::default()
        );
        assert_eq!(trust_for("", true, None), StationTrust::default());
    }

    #[test]
    fn a_known_fingerprint_beats_skipping_verification() {
        let pinned = trust_for("HTTPS://gs.local", true, Some(&PIN.to_ascii_uppercase()));
        assert_eq!(pinned.tls_sha256, PIN);
        assert!(!pinned.skip_tls);
        let unknown = trust_for("https://gs.local", true, None);
        assert_eq!(unknown.tls_sha256, "");
        assert!(unknown.skip_tls);
        // Anything but 64 hex digits is never sent as a pin.
        for bad in [
            "",
            "abc",
            &PIN[..63],
            &format!("{PIN}0"),
            &PIN.replace('a', "g"),
        ] {
            let t = trust_for("https://gs.local", true, Some(bad));
            assert_eq!((t.tls_sha256.as_str(), t.skip_tls), ("", true), "{bad}");
        }
    }

    #[test]
    fn fingerprints_are_lower_case_hex_sha256_of_the_der() {
        // SHA-256 of the empty input and of "abc" (FIPS 180-2 vectors).
        assert_eq!(
            cert_sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            cert_sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(is_sha256_hex(&cert_sha256_hex(&[0x30, 0x82, 0x01, 0x0a])));
        assert!(!is_sha256_hex("xyz"));
    }
}
