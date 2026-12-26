use enzui_webkit::{
    content_filter::ContentFilterId,
    ffi::{content_filters::ContentFilterStore, native_task::NativeTaskError},
};
use std::{
    cell::RefCell,
    sync::{Arc, Weak},
};

const CAPACITY: usize = 8;

type Entry = (Weak<crate::filters::Source>, ContentFilterId);

#[derive(Default)]
struct IdentityCache(Vec<Entry>);

impl IdentityCache {
    fn identifier(
        &mut self,
        source: &Arc<crate::filters::Source>,
    ) -> Result<ContentFilterId, NativeTaskError> {
        self.0.retain(|(source, _)| source.strong_count() != 0);
        if let Some(index) = self.0.iter().position(|(known, _)| {
            known
                .upgrade()
                .is_some_and(|known| Arc::ptr_eq(&known, source))
        }) {
            let entry = self.0.remove(index);
            let id = entry.1.clone();
            self.0.push(entry);
            return Ok(id);
        }
        let id = match crate::filters::known_identifier(source) {
            Some(identifier) => identifier,
            None => ContentFilterStore::identifier_for(source)?,
        };
        if self.0.len() == CAPACITY {
            self.0.remove(0);
        }
        // Weak ownership prevents stale allocation reuse without retaining rule sources.
        self.0.push((Arc::downgrade(source), id.clone()));
        Ok(id)
    }
}

pub(crate) fn identifier(
    source: &Arc<crate::filters::Source>,
) -> Result<ContentFilterId, NativeTaskError> {
    thread_local! {
        static CACHE: RefCell<IdentityCache> = RefCell::default();
    }
    CACHE.with(|cache| cache.borrow_mut().identifier(source))
}
