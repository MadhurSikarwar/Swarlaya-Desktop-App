//! Share codes (core/share.js): a JSON object as 'z' + deflate-raw +
//! base64url, or 'j' + plain base64url. The desktop app has no web address
//! of its own, so a code is copied and pasted; a pasted web link
//! (…#s=… or …#n=…) is accepted too.

use std::io::{Read, Write};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;

pub fn encode(obj: &Value) -> String {
    let json = serde_json::to_vec(obj).unwrap_or_default();
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    if enc.write_all(&json).is_ok() {
        if let Ok(bytes) = enc.finish() {
            return format!("z{}", URL_SAFE_NO_PAD.encode(bytes));
        }
    }
    format!("j{}", URL_SAFE_NO_PAD.encode(json))
}

pub fn decode(payload: &str) -> Result<Value, String> {
    let payload = payload.trim();
    let mut chars = payload.chars();
    let kind = chars.next().ok_or("The code is empty.")?;
    let body = chars.as_str().trim_end_matches('=');
    let bytes = URL_SAFE_NO_PAD.decode(body).map_err(|_| "Unrecognised code.".to_string())?;
    let json = match kind {
        'z' => {
            let mut out = Vec::new();
            flate2::read::DeflateDecoder::new(&bytes[..])
                .take(16 << 20)
                .read_to_end(&mut out)
                .map_err(|_| "The code is damaged.".to_string())?;
            out
        }
        'j' => bytes,
        _ => return Err("Unrecognised code.".into()),
    };
    serde_json::from_slice(&json).map_err(|_| "The code is damaged.".into())
}

/// The payload of `key` in a pasted link (`…#s=PAYLOAD`), or the text
/// itself when it is a bare code.
pub fn payload_from(text: &str, key: &str) -> Option<String> {
    let text = text.trim();
    let valid = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if let Some(hash) = text.find('#').map(|i| &text[i + 1..]) {
        for part in hash.split('&') {
            if let Some(v) = part.strip_prefix(&format!("{key}=")) {
                return valid(v).then(|| v.to_string());
            }
        }
        return None;
    }
    let bare = text.strip_prefix(&format!("{key}=")).unwrap_or(text);
    (valid(bare) && (bare.starts_with('z') || bare.starts_with('j'))).then(|| bare.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let v = serde_json::json!({"app": "swaralaya-lehra", "s": {"bpm": 90, "raag": "Yaman"}});
        let code = encode(&v);
        assert!(code.starts_with('z'));
        assert_eq!(decode(&code).unwrap(), v);
        let plain = format!("j{}", URL_SAFE_NO_PAD.encode(serde_json::to_vec(&v).unwrap()));
        assert_eq!(decode(&plain).unwrap(), v);
    }

    #[test]
    fn links_and_codes() {
        assert_eq!(payload_from("https://x.app/lehra#s=zAbC_-", "s").as_deref(), Some("zAbC_-"));
        assert_eq!(payload_from("https://x.app/notation#a=1&n=jQQ", "n").as_deref(), Some("jQQ"));
        assert_eq!(payload_from("  zAbC  ", "s").as_deref(), Some("zAbC"));
        assert_eq!(payload_from("hello world", "s"), None);
    }
}
