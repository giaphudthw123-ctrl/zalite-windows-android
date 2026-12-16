//! Classification and routing helpers for `zalo.me` and `zaloapp.com` URLs.
//!
//! Distinguishes group invite links (`/g/<code>`), phone links, numeric UID links,
//! username links, Official Account links, QR profile links, and bare/external web links
//! so non-phone links never fall into the phone-search error modal.

/// Semantic classification of a `zalo.me` / `zaloapp.com` URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZaloLinkKind {
    /// Group invite link such as `https://zalo.me/g/abc123`.
    GroupInvite { url: String, code: String },
    /// Direct phone-number link such as `https://zalo.me/0912345678` or `https://zalo.me/84912345678`.
    Phone(String),
    /// Direct numeric Zalo UID link (>12 digits).
    Uid(String),
    /// Direct username link such as `https://zalo.me/minhkhang`.
    Username(String),
    /// Official Account link such as `https://zalo.me/s/<slug>`, `https://zalo.me/oa/<slug>`, or `https://oa.zalo.me/...`.
    OfficialAccount { url: String, slug: String },
    /// QR profile link such as `https://zaloapp.com/qr/p/<code>`.
    QrProfile { url: String, code: String },
    /// General Zalo web link (bare `https://zaloapp.com`, `/pc`, `/download`, etc.) — open in browser.
    ExternalWeb(String),
}

const RESERVED_WEB_SEGMENTS: &[&str] = &[
    "g",
    "qr",
    "s",
    "oa",
    "pc",
    "download",
    "app",
    "help",
    "privacy",
    "terms",
    "support",
    "blog",
    "news",
    "login",
    "register",
    "web",
    "chat",
    "about",
    "contact",
    "careers",
    "developers",
    "developer",
    "api",
    "docs",
    "zalo",
];

/// Classify a `zalo.me` / `zaloapp.com` URL into its concrete target kind.
///
/// Returns `None` for non-Zalo hosts or unparseable URLs.
pub fn classify_zalo_link(url: &str) -> Option<ZaloLinkKind> {
    let trimmed = url.trim();
    let parsed = reqwest::Url::parse(trimmed).ok()?;
    if !crate::session::is_trusted_zalo_url(parsed.as_str()) {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host == "oa.zalo.me" {
        let slug = parsed
            .path_segments()
            .and_then(|mut s| s.find(|seg| !seg.trim().is_empty()))
            .unwrap_or_default()
            .to_string();
        return Some(ZaloLinkKind::OfficialAccount {
            url: trimmed.to_string(),
            slug,
        });
    }
    if !matches!(
        host.as_str(),
        "zalo.me" | "www.zalo.me" | "zaloapp.com" | "www.zaloapp.com"
    ) {
        return None;
    }

    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|s| s.filter(|seg| !seg.trim().is_empty()).collect())
        .unwrap_or_default();

    let Some(&first) = segments.first() else {
        return Some(ZaloLinkKind::ExternalWeb(trimmed.to_string()));
    };
    let first_lower = first.to_ascii_lowercase();

    // Group invite: zalo.me/g/<code> or zaloapp.com/g/<code>
    if first_lower == "g" {
        if let Some(&code) = segments.get(1) {
            if !code.trim().is_empty() {
                return Some(ZaloLinkKind::GroupInvite {
                    url: trimmed.to_string(),
                    code: code.trim().to_string(),
                });
            }
        }
        return Some(ZaloLinkKind::ExternalWeb(trimmed.to_string()));
    }

    // Official Account: zalo.me/s/<slug> or zalo.me/oa/<slug>
    if matches!(first_lower.as_str(), "s" | "oa") {
        if let Some(&slug) = segments.get(1) {
            if !slug.trim().is_empty() {
                return Some(ZaloLinkKind::OfficialAccount {
                    url: trimmed.to_string(),
                    slug: slug.trim().to_string(),
                });
            }
        }
        return Some(ZaloLinkKind::ExternalWeb(trimmed.to_string()));
    }

    // QR profile: zaloapp.com/qr/p/<code> or zalo.me/qr/p/<code>
    if first_lower == "qr" {
        if let Some(&code) = segments.get(2).or_else(|| segments.get(1)) {
            if !code.trim().is_empty() {
                return Some(ZaloLinkKind::QrProfile {
                    url: trimmed.to_string(),
                    code: code.trim().to_string(),
                });
            }
        }
        return Some(ZaloLinkKind::ExternalWeb(trimmed.to_string()));
    }

    // Single-segment phone / UID / username links
    if segments.len() == 1 {
        let digits_only = first.bytes().all(|b| b.is_ascii_digit());
        if digits_only
            && (9..=12).contains(&first.len())
            && (first.starts_with('0') || first.starts_with("84"))
        {
            return Some(ZaloLinkKind::Phone(first.to_string()));
        }
        if digits_only && first.len() > 12 {
            return Some(ZaloLinkKind::Uid(first.to_string()));
        }
        if !RESERVED_WEB_SEGMENTS.contains(&first_lower.as_str())
            && first.len() >= 3
            && first
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Some(ZaloLinkKind::Username(first.to_string()));
        }
    }

    Some(ZaloLinkKind::ExternalWeb(trimmed.to_string()))
}

/// Human-readable Vietnamese action label for a classified Zalo link.
pub fn zalo_link_action_label(kind: &ZaloLinkKind) -> &'static str {
    match kind {
        ZaloLinkKind::GroupInvite { .. } => "Xem nhóm Zalo",
        ZaloLinkKind::Phone(_) | ZaloLinkKind::Uid(_) | ZaloLinkKind::Username(_) => {
            "Mở trong Zalite"
        }
        ZaloLinkKind::OfficialAccount { .. } => "Mở Official Account",
        ZaloLinkKind::QrProfile { .. } | ZaloLinkKind::ExternalWeb(_) => "Mở liên kết",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_group_invite_phone_uid_username_oa_and_bare_links() {
        assert_eq!(
            classify_zalo_link("https://zalo.me/g/abcXYZ123"),
            Some(ZaloLinkKind::GroupInvite {
                url: "https://zalo.me/g/abcXYZ123".into(),
                code: "abcXYZ123".into(),
            })
        );
        assert_eq!(
            classify_zalo_link("https://zalo.me/0912345678"),
            Some(ZaloLinkKind::Phone("0912345678".into()))
        );
        assert_eq!(
            classify_zalo_link("https://zalo.me/84912345678"),
            Some(ZaloLinkKind::Phone("84912345678".into()))
        );
        assert_eq!(
            classify_zalo_link("https://zalo.me/9007199254740993"),
            Some(ZaloLinkKind::Uid("9007199254740993".into()))
        );
        assert_eq!(
            classify_zalo_link("https://zalo.me/minhkhang.dev"),
            Some(ZaloLinkKind::Username("minhkhang.dev".into()))
        );
        assert_eq!(
            classify_zalo_link("https://zalo.me/s/my-official-account"),
            Some(ZaloLinkKind::OfficialAccount {
                url: "https://zalo.me/s/my-official-account".into(),
                slug: "my-official-account".into(),
            })
        );
        assert_eq!(
            classify_zalo_link("https://zaloapp.com/qr/p/abcdef"),
            Some(ZaloLinkKind::QrProfile {
                url: "https://zaloapp.com/qr/p/abcdef".into(),
                code: "abcdef".into(),
            })
        );
        assert_eq!(
            classify_zalo_link("https://zaloapp.com"),
            Some(ZaloLinkKind::ExternalWeb("https://zaloapp.com".into()))
        );
        assert_eq!(
            classify_zalo_link("https://zalo.me/pc"),
            Some(ZaloLinkKind::ExternalWeb("https://zalo.me/pc".into()))
        );
        assert_eq!(
            classify_zalo_link("https://example.com/zalo.me/g/abc"),
            None
        );
    }
}
