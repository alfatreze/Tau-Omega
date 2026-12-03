//! The one HTTP call made for plugins' online providers: a GET to a host the plugin's manifest names, over HTTPS, with
//! no redirects, a size limit and a pause between requests.

use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

const ANSWER_LIMIT: u64 = 1024 * 1024;

/// True for an HTTPS address on one of `hosts`, exactly: no user names, ports or look-alikes.
pub fn allowed(url: &str, hosts: &[String]) -> bool {
    url.strip_prefix("https://").is_some_and(|rest| {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        hosts.iter().any(|h| h == authority)
    })
}

fn wait(interval: Duration) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(at) = *last {
        std::thread::sleep(interval.saturating_sub(at.elapsed()));
    }
    *last = Some(Instant::now());
}

/// The status and body of the answer, whatever the status.
pub fn get(url: &str, hosts: &[String], interval: Duration) -> Result<(u16, Vec<u8>), String> {
    if !allowed(url, hosts) {
        return Err("Omega does not fetch from that address.".into());
    }
    wait(interval);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .user_agent(concat!("Tau-Omega/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let unreachable = |_| "Could not reach the service. Are you offline?".to_string();
    let mut response = agent
        .get(url)
        .header("Accept", "application/json")
        .call()
        .map_err(unreachable)?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .with_config()
        .limit(ANSWER_LIMIT)
        .read_to_vec()
        .map_err(unreachable)?;
    Ok((status, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_named_hosts_are_asked() {
        let hosts = vec!["api.zxinfo.dk".to_string()];
        assert!(allowed("https://api.zxinfo.dk/v3/filecheck/ab", &hosts));
        for url in [
            "http://api.zxinfo.dk/v3",
            "https://api.zxinfo.dk.example.com/v3",
            "https://api.zxinfo.dk@example.com/v3",
            "https://api.zxinfo.dk:8443/v3",
            "https://example.com/api.zxinfo.dk",
        ] {
            assert!(!allowed(url, &hosts), "{url}");
            assert!(get(url, &hosts, Duration::ZERO).is_err());
        }
    }
}
