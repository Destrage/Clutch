//! Small HTTP helpers for the platform APIs (status codes are returned, not errors).

use serde_json::Value;
use std::time::Duration;

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent(concat!("Clutch/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// POSTs a form: `(status, body)` (`Null` when the body isn't JSON).
pub fn post_form(url: &str, form: &[(&str, &str)]) -> Result<(u16, Value), String> {
    let mut response = agent()
        .post(url)
        .send_form(form.iter().copied())
        .map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_json::<Value>()
        .unwrap_or(Value::Null);
    Ok((status, body))
}

/// GETs JSON with a bearer token: `(status, body)`.
pub fn get_bearer(url: &str, token: &str, headers: &[(&str, &str)]) -> Option<(u16, Value)> {
    let mut request = agent()
        .get(url)
        .header("Authorization", &format!("Bearer {token}"));
    for (k, v) in headers {
        request = request.header(*k, *v);
    }
    let mut response = request
        .call()
        .map_err(|e| tracing::debug!(error = %e, url, "platform API"))
        .ok()?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_json::<Value>()
        .unwrap_or(Value::Null);
    crate::youtube_quota::record("GET", url, status, is_quota_error(status, &body));
    Some((status, body))
}

/// DELETEs with a bearer token: the status.
pub fn delete_bearer(url: &str, token: &str) -> Option<u16> {
    let response = agent()
        .delete(url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| tracing::debug!(error = %e, url, "platform API"))
        .ok()?;
    crate::youtube_quota::record("DELETE", url, response.status().as_u16(), false);
    Some(response.status().as_u16())
}

/// POSTs JSON: `(status, body)` (`Null` when the reply isn't JSON).
pub fn post_json(url: &str, json: &Value) -> Option<(u16, Value)> {
    let mut response = agent()
        .post(url)
        .send_json(json)
        .map_err(|e| tracing::debug!(error = %e, url, "platform API"))
        .ok()?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_json::<Value>()
        .unwrap_or(Value::Null);
    Some((status, body))
}

/// POSTs JSON with a bearer token: `(status, body)` (`Null` when the reply isn't JSON).
pub fn post_json_bearer(
    url: &str,
    token: &str,
    headers: &[(&str, &str)],
    json: &Value,
) -> Option<(u16, Value)> {
    send_json_bearer("POST", url, token, headers, json)
}

/// Sends JSON with a bearer token and `method` (POST, PUT, PATCH): `(status, body)`.
pub fn send_json_bearer(
    method: &str,
    url: &str,
    token: &str,
    headers: &[(&str, &str)],
    json: &Value,
) -> Option<(u16, Value)> {
    let agent = agent();
    let request = match method {
        "PUT" => agent.put(url),
        "PATCH" => agent.patch(url),
        _ => agent.post(url),
    };
    let mut request = request.header("Authorization", &format!("Bearer {token}"));
    for (k, v) in headers {
        request = request.header(*k, *v);
    }
    let mut response = request
        .send_json(json)
        .map_err(|e| tracing::debug!(error = %e, url, "platform API"))
        .ok()?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_json::<Value>()
        .unwrap_or(Value::Null);
    crate::youtube_quota::record(method, url, status, is_quota_error(status, &body));
    Some((status, body))
}

/// POSTs `bytes` (an upload of type `content_type`) with a bearer token: `(status, body)`. Allows
/// a minute, for a slow upload.
pub fn post_bytes_bearer(
    url: &str,
    token: &str,
    content_type: &str,
    bytes: &[u8],
) -> Option<(u16, Value)> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent(concat!("Clutch/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut response = agent
        .post(url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", content_type)
        .send(bytes)
        .map_err(|e| tracing::debug!(error = %e, url, "platform upload"))
        .ok()?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_json::<Value>()
        .unwrap_or(Value::Null);
    crate::youtube_quota::record("POST", url, status, is_quota_error(status, &body));
    Some((status, body))
}

/// Whether a reply says the YouTube quota is used up.
pub fn is_quota_error(status: u16, body: &Value) -> bool {
    status == 403
        && body
            .get("error")
            .and_then(|e| e.get("errors"))
            .and_then(|e| e.get(0))
            .and_then(|e| e.get("reason"))
            .and_then(Value::as_str)
            == Some("quotaExceeded")
}

/// The error message in a platform's JSON reply ("" when there is none).
pub fn error_message(body: &Value) -> String {
    let error = body.get("error");
    let nested = error.and_then(|e| e.get("message")).and_then(Value::as_str);
    let message = nested
        .or_else(|| body.get("message").and_then(Value::as_str))
        .or_else(|| error.and_then(Value::as_str))
        .unwrap_or_default();
    let reason = error
        .and_then(|e| e.get("errors"))
        .and_then(|e| e.get(0))
        .and_then(|e| e.get("reason"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    if reason == "quotaExceeded" || message.contains("exceeded your <a") {
        return quota_message(chrono::Utc::now());
    }
    without_tags(message)
}

/// Google's "quota exceeded" in plain words. YouTube's daily API allowance is shared by everyone
/// using Clutch and starts again at midnight Pacific time.
pub fn quota_message(now: chrono::DateTime<chrono::Utc>) -> String {
    let reset = pacific_midnight_after(now).with_timezone(&chrono::Local);
    format!(
        "YouTube's daily limit for Clutch is used up. It starts again at {} (midnight in California); until then YouTube details, chat and sign-in wait.",
        reset.format("%-I:%M %p")
    )
}

/// The next midnight in US Pacific time after `now` (PDT from the second Sunday of March to the
/// first Sunday of November, PST otherwise).
pub fn pacific_midnight_after(now: chrono::DateTime<chrono::Utc>) -> chrono::DateTime<chrono::Utc> {
    use chrono::{Datelike, Duration, NaiveDate, TimeZone, Weekday};
    let offset_hours = |day: NaiveDate| -> i64 {
        let nth_sunday = |month: u32, n: u8| {
            NaiveDate::from_weekday_of_month_opt(day.year(), month, Weekday::Sun, n)
        };
        match (nth_sunday(3, 2), nth_sunday(11, 1)) {
            (Some(start), Some(end)) if day >= start && day < end => -7,
            _ => -8,
        }
    };
    // Pacific date now, then the midnight that starts the next Pacific day.
    let today = (now + Duration::hours(offset_hours(now.date_naive()))).date_naive();
    let tomorrow = today.succ_opt().unwrap_or(today);
    let midnight = tomorrow.and_hms_opt(0, 0, 0).unwrap_or_default();
    chrono::Utc.from_utc_datetime(&(midnight - Duration::hours(offset_hours(tomorrow))))
}

/// `text` without HTML tags (Google puts links in some error messages).
fn without_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// A string field of a JSON object ("" when missing).
pub fn text(body: &Value, key: &str) -> String {
    body.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn quota_resets_at_pacific_midnight_in_winter_and_summer() {
        let at = |y, m, d, h, min| chrono::Utc.with_ymd_and_hms(y, m, d, h, min, 0).unwrap();
        // 1:31 PM PST on Dec 13 → midnight PST = 08:00 UTC on Dec 14.
        assert_eq!(
            pacific_midnight_after(at(2026, 12, 13, 21, 31)),
            at(2026, 12, 14, 8, 0)
        );
        // 5:00 AM PDT on Jul 1 → midnight PDT = 07:00 UTC on Jul 2.
        assert_eq!(
            pacific_midnight_after(at(2026, 7, 1, 12, 0)),
            at(2026, 7, 2, 7, 0)
        );
    }

    #[test]
    fn google_errors_are_plain_words() {
        let quota = serde_json::json!({ "error": {
            "code": 403,
            "message": "The request cannot be completed because you have exceeded your <a href=\"/youtube/data/getting-started#quota\">quota</a>.",
            "errors": [{ "reason": "quotaExceeded" }],
        }});
        let text = error_message(&quota);
        assert!(
            text.starts_with("YouTube's daily limit for Clutch is used up"),
            "{text}"
        );
        assert!(!text.contains('<'));
        let linked =
            serde_json::json!({ "error": { "message": "See <a href=\"/x\">the docs</a>." } });
        assert_eq!(error_message(&linked), "See the docs.");
    }
}
