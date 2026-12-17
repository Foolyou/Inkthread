//! Lossless source ranges. Opaque inline nodes always travel together.
use crate::capacity::{Node, measure};
use regex::Regex;
use std::{cmp::Ordering, collections::BTreeMap, sync::LazyLock};
use unicode_segmentation::UnicodeSegmentation;

static INLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)\x60\x60\x60.*?\x60\x60\x60|\x60[^\x60\n]*\x60|\\[\[\]*_$]|\[\[([a-zA-Z0-9_-]{1,96})\]\]|(!?)\[([^\]\n]*)\]\(([^\s()]+(?:\([^()]*\)[^\s()]*)*)\)|\$\$(.*?)\$\$|\$([^$\n]+)\$|https?://[^\s<>\x22。！？，]+|\*\*[^*\n]+\*\*|\*[^*\n]+\*"#).unwrap()
});
pub fn references(s: &str) -> Vec<String> {
    INLINE
        .captures_iter(s)
        .filter_map(|c| c.get(1).map(|v| v.as_str().to_owned()))
        .collect()
}
pub fn assets(s: &str) -> Vec<String> {
    INLINE
        .captures_iter(s)
        .filter_map(|c| {
            if c.get(2)?.as_str() == "!" {
                Some(c.get(4)?.as_str().strip_prefix("asset:")?.to_owned())
            } else {
                None
            }
        })
        .collect()
}
pub fn rewrite(s: &str, ids: &BTreeMap<String, String>) -> String {
    INLINE
        .replace_all(s, |c: &regex::Captures| {
            match c.get(1).and_then(|id| ids.get(id.as_str())) {
                Some(id) => format!("[[{id}]]"),
                None => c[0].to_owned(),
            }
        })
        .into_owned()
}
fn pieces(s: &str, labels: &BTreeMap<String, String>, mut push: impl FnMut(usize, usize)) {
    let mut pos = 0;
    let plain = |a: usize, b: usize, push: &mut dyn FnMut(usize, usize)| {
        for (i, g) in s[a..b].grapheme_indices(true) {
            push(a + i + g.len(), 1)
        }
    };
    for caps in INLINE.captures_iter(s) {
        let m = caps.get(0).unwrap();
        plain(pos, m.start(), &mut push);
        let raw = m.as_str();
        let n = if let Some(id) = caps.get(1) {
            labels
                .get(id.as_str())
                .map_or(1, |x| x.graphemes(true).count())
        } else if let Some(kind) = caps.get(2) {
            if kind.as_str() == "!" {
                1
            } else {
                caps[3].graphemes(true).count()
            }
        } else if raw.starts_with("http") {
            2
        } else if raw.starts_with('\\') {
            1
        } else {
            raw.trim_matches(['*', '$', '`']).graphemes(true).count()
        };
        push(m.end(), n);
        pos = m.end();
    }
    plain(pos, s.len(), &mut push)
}
#[derive(Debug, PartialEq)]
pub enum Limit {
    Exceeded { used: usize, limit: usize },
    Object { used: usize, limit: usize },
}
pub fn plan<'a>(
    title: &str,
    s: &'a str,
    labels: &BTreeMap<String, String>,
    limit: usize,
    split: bool,
) -> Result<Vec<&'a str>, Limit> {
    if limit == 0 {
        return Ok(vec![s]);
    }
    let first = measure(&[Node::Text(title)]);
    let mut total = first;
    let mut oversized = first;
    let mut used = first;
    let mut start = 0;
    let mut prev = 0;
    let mut out = Vec::new();
    pieces(s, labels, |end, size| {
        total += size;
        oversized = oversized.max(size);
        if split && used + size > limit {
            out.push(&s[start..prev]);
            start = prev;
            used = 0
        }
        used += size;
        prev = end;
    });
    if split && oversized > limit {
        return Err(Limit::Object {
            used: oversized,
            limit,
        });
    }
    if !split && total > limit {
        return Err(Limit::Exceeded { used: total, limit });
    }
    out.push(&s[start..]);
    Ok(out)
}

pub fn natural(mut a: &str, mut b: &str) -> Ordering {
    if a.is_empty() || b.is_empty() {
        return a.is_empty().cmp(&b.is_empty());
    }
    while !a.is_empty() && !b.is_empty() {
        let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
        let (i, j) = (digits(a), digits(b));
        let cmp = if i > 0 && j > 0 {
            let (x, y) = (
                a[..i].trim_start_matches('0'),
                b[..j].trim_start_matches('0'),
            );
            a = &a[i..];
            b = &b[j..];
            x.len().cmp(&y.len()).then(x.cmp(y))
        } else {
            let (x, y) = (a.chars().next().unwrap(), b.chars().next().unwrap());
            a = &a[x.len_utf8()..];
            b = &b[y.len_utf8()..];
            x.cmp(&y)
        };
        if cmp != Ordering::Equal {
            return cmp;
        }
    }
    a.len().cmp(&b.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lossless() {
        let text = format!(
            "{}[文](https://example.org/{})[[abc]]",
            "字".repeat(299),
            "x".repeat(400)
        );
        let parts = plan("", &text, &BTreeMap::new(), 300, true).unwrap();
        assert_eq!(parts[1], "[[abc]]");
        assert_eq!(parts.concat(), text);
        assert_eq!(references("`[[x]]`[[abc]]"), ["abc"]);
        assert!(natural("1a2", "1a10").is_lt());
    }
}
