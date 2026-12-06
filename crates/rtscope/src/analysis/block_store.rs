use std::{
    collections::VecDeque,
    ops::{Index, Range},
    sync::Arc,
};

const PAGE: usize = 64;

pub(super) struct BlockStore<T> {
    pages: VecDeque<Arc<Vec<T>>>,
    head: usize,
    len: usize,
}

impl<T> Default for BlockStore<T> {
    fn default() -> Self {
        Self {
            pages: VecDeque::new(),
            head: 0,
            len: 0,
        }
    }
}

impl<T> Clone for BlockStore<T> {
    fn clone(&self) -> Self {
        Self {
            pages: self.pages.clone(),
            head: self.head,
            len: self.len,
        }
    }
}

impl<T> BlockStore<T> {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn front(&self) -> Option<&T> {
        self.pages.front().and_then(|page| page.get(self.head))
    }

    pub fn pop_front(&mut self) {
        if self.len == 0 {
            return;
        }
        self.len -= 1;
        self.head += 1;
        if self.head == self.pages.front().unwrap().len() {
            self.pages.pop_front();
            self.head = 0;
        }
    }

    pub fn partition_point(&self, predicate: impl Fn(&T) -> bool) -> usize {
        let (mut left, mut right) = (0, self.len);
        while left < right {
            let middle = left + (right - left) / 2;
            if predicate(&self[middle]) {
                left = middle + 1;
            } else {
                right = middle;
            }
        }
        left
    }

    pub fn range(&self, range: Range<usize>) -> impl Iterator<Item = &T> {
        assert!(range.start <= range.end && range.end <= self.len);
        let start = self.head + range.start;
        let end = self.head + range.end;
        let first = start / PAGE;
        self.pages
            .range(first..end.div_ceil(PAGE))
            .enumerate()
            .flat_map(move |(index, page)| {
                let offset = (first + index) * PAGE;
                page[start.saturating_sub(offset)..(end - offset).min(page.len())].iter()
            })
    }
}

impl<T: Clone> BlockStore<T> {
    pub fn push_back(&mut self, value: T) {
        if self.pages.back().is_none_or(|page| page.len() == PAGE) {
            self.pages.push_back(Arc::new(Vec::with_capacity(PAGE)));
        }
        let page = Arc::make_mut(self.pages.back_mut().unwrap());
        if page.capacity() < PAGE {
            page.reserve_exact(PAGE - page.len());
        }
        page.push(value);
        self.len += 1;
    }
}

impl<T> Index<usize> for BlockStore<T> {
    type Output = T;

    fn index(&self, index: usize) -> &Self::Output {
        assert!(index < self.len);
        let index = self.head + index;
        &self.pages[index / PAGE][index % PAGE]
    }
}


