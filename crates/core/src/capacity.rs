//! Capacity of one face. Supply the title and body together in display order.
use std::{borrow::Cow, num::NonZeroUsize};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Grow,
    Scroll,
    Physical(NonZeroUsize),
}

pub struct Settings {
    pub front: Mode,
    pub back: Mode,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            front: Mode::Physical(NonZeroUsize::new(300).unwrap()),
            back: Mode::Grow,
        }
    }
}

/// Borrowed projection of parsed content. Labels are fixed at insertion time.
/// The caller supplies a short display label for a bare URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Node<'a> {
    Text(&'a str),
    Link { label: &'a str, target: &'a str },
    Reference { label: &'a str, id: &'a str },
    Image(&'a str),
    Formula(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overflow {
    Reject,
    Continue,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Exceeded {
        used: usize,
        limit: usize,
    },
    TooLarge {
        index: usize,
        used: usize,
        limit: usize,
    },
}

fn count(s: &str) -> usize {
    s.graphemes(true).count()
}

// Segment adjacent text together, including graphemes spanning style changes.
fn runs<'a>(nodes: &'a [Node<'_>]) -> impl Iterator<Item = (usize, &'a [Node<'a>], Cow<'a, str>)> {
    let mut start = 0;
    std::iter::from_fn(move || {
        let i = start;
        let first = nodes.get(i)?;
        start += 1;
        let visible = match first {
            Node::Text(s) => {
                let mut text = Cow::Borrowed(*s);
                while let Some(Node::Text(next)) = nodes.get(start) {
                    text.to_mut().push_str(next);
                    start += 1;
                }
                text
            }
            Node::Link { label, .. } | Node::Reference { label, .. } => Cow::Borrowed(*label),
            Node::Image(_) => Cow::Borrowed("\u{fffc}"),
            Node::Formula(source) => Cow::Borrowed(*source),
        };
        Some((i, &nodes[i..start], visible))
    })
}

pub fn measure(nodes: &[Node<'_>]) -> usize {
    runs(nodes).map(|(_, _, s)| count(&s)).sum()
}

impl Mode {
    /// Returns a complete plan or an error, leaving the source draft untouched.
    pub fn plan<'a>(
        self,
        nodes: &'a [Node<'_>],
        overflow: Overflow,
    ) -> Result<Vec<Vec<Node<'a>>>, Error> {
        let Self::Physical(max) = self else {
            return Ok(vec![nodes.to_vec()]);
        };
        let limit = max.get();
        if overflow == Overflow::Reject {
            let used = measure(nodes);
            return if used > limit {
                Err(Error::Exceeded { used, limit })
            } else {
                Ok(vec![nodes.to_vec()])
            };
        }
        let mut pages = Vec::new();
        let mut page = Vec::new();
        let mut left = limit;
        for (index, parts, visible) in runs(nodes) {
            if !matches!(parts[0], Node::Text(_)) {
                let used = count(&visible);
                if used > limit {
                    return Err(Error::TooLarge { index, used, limit });
                }
                if used > left {
                    pages.push(std::mem::take(&mut page));
                    left = limit;
                }
                page.push(parts[0]);
                left -= used;
                continue;
            }
            // Map boundaries in joined text back to slices of the original nodes.
            let mut boundaries = visible.grapheme_indices(true).peekable();
            let mut offset = 0;
            for part in parts {
                let Node::Text(text) = *part else {
                    unreachable!()
                };
                let mut start = 0;
                while let Some(&(pos, _)) = boundaries.peek() {
                    if pos >= offset + text.len() {
                        break;
                    }
                    if left == 0 {
                        let end = pos - offset;
                        if end > start {
                            page.push(Node::Text(&text[start..end]))
                        }
                        pages.push(std::mem::take(&mut page));
                        left = limit;
                        start = end;
                    }
                    left -= 1;
                    boundaries.next();
                }
                page.push(Node::Text(&text[start..]));
                offset += text.len();
            }
        }
        pages.push(page);
        Ok(pages)
    }
}
