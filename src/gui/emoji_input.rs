//! Local composer shortcuts for Unicode emoji and common Zalo aliases.
use std::borrow::Cow;

pub(super) const EMOJI_SHORTCUTS: &[(&str, &str)] = &[
    (":smile:", "😄"),
    (":joy:", "😂"),
    (":skull:", "💀"),
    (":heart:", "❤️"),
    (":thumbsup:", "👍"),
    (":fire:", "🔥"),
    (":sob:", "😭"),
    (":thinking:", "🤔"),
    (":eyes:", "👀"),
    (":wave:", "👋"),
    (":pray:", "🙏"),
    (":ok_hand:", "👌"),
];

fn lookup(token: &str) -> Option<&'static str> {
    if matches!(token, "/-strong" | "/-heart" | ":>" | ":o" | ":-((" | ":-h") {
        return Some(crate::chat::icon_to_emoji(token));
    }
    EMOJI_SHORTCUTS
        .iter()
        .find(|(code, _)| *code == token)
        .map(|(_, emoji)| *emoji)
}

/// Expand only the completed token directly before the caret. Code spans are literal.
pub(super) fn expand_before_cursor(text: &mut String, cursor: usize) -> Option<usize> {
    let end = text
        .char_indices()
        .nth(cursor)
        .map_or(text.len(), |(at, _)| at);
    let prefix = &text[..end];
    if prefix.bytes().filter(|&byte| byte == b'`').count() % 2 != 0 {
        return None;
    }
    let token_end = prefix.trim_end_matches(char::is_whitespace).len();
    if token_end == end && text[end..].starts_with(|ch: char| !ch.is_whitespace()) {
        return None;
    }
    let token_start = text[..token_end]
        .char_indices()
        .rev()
        .find(|(_, ch)| ch.is_whitespace())
        .map_or(0, |(at, ch)| at + ch.len_utf8());
    let token = &text[token_start..token_end];
    let emoji = lookup(token)?;
    let next = cursor - token.chars().count() + emoji.chars().count();
    text.replace_range(token_start..token_end, emoji);
    Some(next)
}

/// Handles Enter/send while the final shortcut has no trailing space, including pasted drafts.
pub(super) fn expand_for_send(text: &str) -> Cow<'_, str> {
    if !text.contains([':', '/']) {
        return Cow::Borrowed(text);
    }
    let mut result = None::<String>;
    let mut literal = false;
    let mut offset = 0;
    for part in text.split_inclusive(char::is_whitespace) {
        let token = part.trim_end_matches(char::is_whitespace);
        let replacement = (!literal).then(|| lookup(token)).flatten();
        if let Some(emoji) = replacement {
            let output = result.get_or_insert_with(|| text[..offset].to_owned());
            output.push_str(emoji);
            output.push_str(&part[token.len()..]);
        } else if let Some(output) = &mut result {
            output.push_str(part);
        }
        if part.bytes().filter(|&byte| byte == b'`').count() % 2 == 1 {
            literal = !literal;
        }
        offset += part.len();
    }
    result.map_or(Cow::Borrowed(text), Cow::Owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_work_after_vietnamese_mentions_and_keep_urls_and_code_literal() {
        let text = "@Trí Tâm :skull: /-strong\nhttps://example.invalid/:skull: `x :skull: y`";
        assert_eq!(
            expand_for_send(text),
            "@Trí Tâm 💀 👍\nhttps://example.invalid/:skull: `x :skull: y`"
        );
        let mut draft = "@Trí Tâm :skull:  x".to_owned();
        let cursor = "@Trí Tâm :skull: ".chars().count();
        assert_eq!(
            expand_before_cursor(&mut draft, cursor),
            Some("@Trí Tâm 💀 ".chars().count())
        );
        assert_eq!(draft, "@Trí Tâm 💀  x");
    }
}
