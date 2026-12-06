use regex::{Regex, RegexBuilder};
use std::ops::Range;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Query {
    pub text: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

pub(crate) struct Search {
    pub query: Query,
    prepared: Query,
    pattern: Result<Option<Regex>, String>,
    revision: u64,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            query: Query::default(),
            prepared: Query::default(),
            pattern: Ok(None),
            revision: 0,
        }
    }
}

impl Search {
    pub fn prepare(&mut self) -> u64 {
        if self.query != self.prepared {
            self.prepared = self.query.clone();
            self.revision = self.revision.wrapping_add(1);
            self.pattern = self.compile();
        }
        self.revision
    }

    fn compile(&self) -> Result<Option<Regex>, String> {
        if self.query.text.is_empty() {
            return Ok(None);
        }
        if self.query.text.len() > 4096 {
            return Err("搜索内容过长，最多支持 4096 字节。".into());
        }
        let expression = if self.query.regex {
            self.query.text.clone()
        } else {
            regex::escape(&self.query.text)
        };

        let expression = if self.query.whole_word {
            format!(r"\b{{start-half}}(?:{expression})\b{{end-half}}")
        } else {
            expression
        };
        RegexBuilder::new(&expression)
            .case_insensitive(!self.query.case_sensitive)
            .size_limit(1024 * 1024)
            .dfa_size_limit(1024 * 1024)
            .nest_limit(128)
            .build()
            .map(Some)
            .map_err(|error| format!("正则表达式无效\n{error}"))
    }

    pub fn error(&self) -> Option<&str> {
        self.pattern.as_ref().err().map(String::as_str)
    }

    pub fn is_match(&self, text: &str) -> bool {
        match &self.pattern {
            Ok(None) => true,
            Ok(Some(pattern)) => pattern.is_match(text),
            Err(_) => false,
        }
    }

    pub fn highlights(&self, text: &str) -> Vec<Range<usize>> {
        let Ok(Some(pattern)) = &self.pattern else {
            return Vec::new();
        };
        pattern
            .find_iter(text)
            .filter(|hit| !hit.is_empty())
            .take(64)
            .map(|hit| hit.range())
            .collect()
    }
}


