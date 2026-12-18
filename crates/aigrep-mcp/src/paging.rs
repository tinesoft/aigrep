//! `limit`/`offset` paging over a full result list, so `total` is always exact.

/// One page of a list, with what a result reports about it.
#[derive(Debug)]
pub(crate) struct Page<T> {
    /// Items in the whole list.
    pub total: usize,
    /// Index of the first item of this page in the whole list.
    pub offset: usize,
    /// Whether items follow this page.
    pub truncated: bool,
    pub items: Vec<T>,
}

impl<T> Page<T> {
    /// The `limit` items of `all` from `offset` on. `limit` is capped at `max`.
    pub fn of(all: Vec<T>, offset: usize, limit: usize, max: usize) -> Self {
        let total = all.len();
        let items: Vec<T> = all.into_iter().skip(offset).take(limit.min(max)).collect();
        Page {
            total,
            offset,
            truncated: offset.saturating_add(items.len()) < total,
            items,
        }
    }

    /// The same page with each item mapped (fallibly, e.g. through the Index).
    pub fn try_map<U, E>(self, f: impl FnMut(T) -> Result<U, E>) -> Result<Page<U>, E> {
        Ok(Page {
            total: self.total,
            offset: self.offset,
            truncated: self.truncated,
            items: self.items.into_iter().map(f).collect::<Result<_, _>>()?,
        })
    }

    /// Offset of the first item after this page.
    pub fn next_offset(&self) -> usize {
        self.offset + self.items.len()
    }

    /// "N more: call again with offset=…", when `truncated`.
    pub fn footer(&self) -> Option<String> {
        self.truncated.then(|| {
            format!(
                "{} more: call again with offset={}",
                self.total - self.next_offset(),
                self.next_offset()
            )
        })
    }
}
