//! Single byte-range reads use indices into the verified immutable asset.
//! All end offsets here are exclusive, including for ranges ending at EOF.
use std::{ops::Range, sync::Arc};

#[derive(Clone)]
pub struct Asset {
    pub status: i32,
    pub mime: &'static str,
    bytes: Arc<Vec<u8>>,
    span: Range<usize>,
    pub length: usize,
    pub content_range: Option<String>,
    pub accepts_ranges: bool,
}

enum Selection {
    Full,
    Partial(Range<usize>),
    Unsatisfied,
}

fn number(text: &str) -> Option<usize> {
    if text.is_empty() || !text.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(text.parse().unwrap_or(usize::MAX))
}

fn select(header: &str, total: usize) -> Selection {
    let Some((unit, values)) = header.trim().split_once('=') else {
        return Selection::Full;
    };
    if !unit.eq_ignore_ascii_case("bytes") || values.contains(',') {
        return Selection::Full;
    }
    let Some((left, right)) = values.trim().split_once('-') else {
        return Selection::Full;
    };
    if left.is_empty() {
        let Some(suffix) = number(right) else {
            return Selection::Full;
        };
        return if suffix == 0 || total == 0 {
            Selection::Unsatisfied
        } else {
            Selection::Partial(total.saturating_sub(suffix)..total)
        };
    }
    let Some(start) = number(left) else {
        return Selection::Full;
    };
    let end = if right.is_empty() {
        total
    } else {
        let Some(last) = number(right) else {
            return Selection::Full;
        };
        if last < start {
            return Selection::Full;
        }
        last.saturating_add(1).min(total)
    };
    if start >= total {
        Selection::Unsatisfied
    } else {
        Selection::Partial(start..end)
    }
}

impl Asset {
    pub fn document(status: i32, mime: &'static str, bytes: Vec<u8>) -> Self {
        let length = bytes.len();
        Self {
            status,
            mime,
            bytes: Arc::new(bytes),
            span: 0..length,
            length,
            content_range: None,
            accepts_ranges: false,
        }
    }
    pub fn body(&self) -> &[u8] {
        &self.bytes[self.span.clone()]
    }

    pub(super) fn public(mime: &'static str, bytes: Arc<Vec<u8>>, head: bool, range: &str) -> Self {
        let total = bytes.len();
        let selection = if head {
            Selection::Full
        } else {
            select(range, total)
        };
        let (status, span, content_range) = match selection {
            Selection::Full => (200, 0..total, None),
            Selection::Partial(span) => {
                let content_range = format!("bytes {}-{}/{total}", span.start, span.end - 1);
                (206, span, Some(content_range))
            }
            Selection::Unsatisfied => (416, 0..0, Some(format!("bytes */{total}"))),
        };
        let length = span.len();
        let span = if head { 0..0 } else { span };
        Self {
            status,
            mime,
            bytes,
            span,
            length,
            content_range,
            accepts_ranges: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_only_selected_bytes_and_retains_the_underlying_asset() {
        let original = Arc::new(b"0123456789".to_vec());
        for (range, content, header) in [
            ("bytes=0-0", "0", "bytes 0-0/10"),
            ("bytes=3-6", "3456", "bytes 3-6/10"),
            ("bytes=6-", "6789", "bytes 6-9/10"),
            ("bytes=-3", "789", "bytes 7-9/10"),
            ("bytes=-16", "0123456789", "bytes 0-9/10"),
            ("BYTES=8-99999999999999999999999", "89", "bytes 8-9/10"),
        ] {
            let asset = Asset::public("text/plain", Arc::clone(&original), false, range);
            assert_eq!(asset.status, 206);
            assert_eq!(asset.body(), content.as_bytes());
            assert_eq!(asset.length, content.len());
            assert_eq!(asset.content_range.as_deref(), Some(header));
            assert!(Arc::ptr_eq(&asset.bytes, &original));
        }
    }

    #[test]
    fn handles_head_empty_invalid_and_out_of_bounds_ranges() {
        let get =
            |range: &str, head| Asset::public("text/plain", Arc::new(vec![0; 4]), head, range);
        for header in [
            "",
            "bogus=1-2",
            "bytes=1-2,3-4",
            "bytes=2-1",
            "bytes=+1-3",
            "bytes=-",
            "bytes=1--2",
        ] {
            let asset = get(header, false);
            assert_eq!((asset.status, asset.body().len()), (200, 4));
            assert!(asset.content_range.is_none());
        }
        for header in ["bytes=-0", "bytes=4-", "bytes=777777777777777777777-"] {
            let asset = get(header, false);
            assert_eq!((asset.status, asset.length), (416, 0));
            assert_eq!(asset.content_range.as_deref(), Some("bytes */4"));
        }
        let head = get("bytes=2-3", true);
        assert_eq!((head.status, head.length, head.body().len()), (200, 4, 0));
        for header in ["bytes=0-0", "bytes=-1"] {
            let asset = Asset::public("text/plain", Arc::default(), false, header);
            assert_eq!(asset.status, 416);
            assert_eq!(asset.content_range.as_deref(), Some("bytes */0"));
        }
    }
}
