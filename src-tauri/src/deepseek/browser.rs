/// Browser-like header generation with randomized User-Agent.
///
/// DeepSeek's anti-bot detection flags requests that lack the
/// `Sec-CH-UA` / `Sec-Fetch-*` family that a real browser always sends.
/// This module builds a header set that mimics a current Chrome desktop
/// browser, rotating User-Agent (and the matching Sec-CH-UA) per request
/// so the traffic doesn't look static.
use std::sync::atomic::{AtomicUsize, Ordering};

const UA_CHROME: &[&str] = &[
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36",
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36",
];

const SEC_CH_UA: &[&str] = &[
    "\"Chromium\";v=\"134\", \"Not:A-Brand\";v=\"24\", \"Google Chrome\";v=\"134\"",
    "\"Chromium\";v=\"133\", \"Not:A-Brand\";v=\"24\", \"Google Chrome\";v=\"133\"",
];

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Pick a UA + matching Sec-CH-UA pair, rotating round-robin.
pub fn random_ua() -> (String, String) {
    let i = COUNTER.fetch_add(1, Ordering::Relaxed);
    let ua = UA_CHROME[i % UA_CHROME.len()].to_string();
    let ch = SEC_CH_UA[i % SEC_CH_UA.len()].to_string();
    (ua, ch)
}

/// Build a full browser-like HeaderMap for a DeepSeek API request.
pub fn browser_headers() -> reqwest::header::HeaderMap {
    let mut h = reqwest::header::HeaderMap::new();
    let (ua, ch_ua) = random_ua();
    h.insert(reqwest::header::ACCEPT, "application/json, text/plain, */*".parse().unwrap());
    h.insert(reqwest::header::ACCEPT_LANGUAGE, "en-US,en;q=0.9".parse().unwrap());
    h.insert(reqwest::header::CONTENT_TYPE, "application/json".parse().unwrap());
    h.insert("origin", "https://chat.deepseek.com".parse().unwrap());
    h.insert("referer", "https://chat.deepseek.com/".parse().unwrap());
    h.insert("user-agent", ua.parse().unwrap());
    h.insert("sec-ch-ua", ch_ua.parse().unwrap());
    h.insert("sec-ch-ua-mobile", "?0".parse().unwrap());
    h.insert("sec-ch-ua-platform", "\"macOS\"".parse().unwrap());
    h.insert("sec-fetch-dest", "empty".parse().unwrap());
    h.insert("sec-fetch-mode", "cors".parse().unwrap());
    h.insert("sec-fetch-site", "same-origin".parse().unwrap());
    h.insert("x-client-version", "2.0.2".parse().unwrap());
    h.insert("x-client-platform", "web".parse().unwrap());
    h
}