//! The in-memory store of the critique lists.

use crate::{
    FILE_ITEMS, ITEM_BATCHES, Item, MAX_BATCHES, MAX_ITEMS, MAX_WORKSPACE_FILES,
    MAX_WORKSPACE_ITEMS, ReviewError, ReviewStore, Status, WORKSPACE_FILES, WORKSPACE_ITEMS,
    check_batch, check_item, check_texts,
};
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Lists in memory, for tests and a server without a database. A restart loses them.
#[derive(Debug, Default)]
pub struct MemoryReviews {
    lists: Mutex<HashMap<(String, String), Vec<Item>>>,
}

impl MemoryReviews {
    /// Drop the list of a file that was removed (ADR-0029), as the transaction of the Postgres delete does.
    pub fn forget(&self, workspace: &str, file: &str) {
        self.lists
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&(workspace.to_owned(), file.to_owned()));
    }

    /// Run `f` on the item `n` of the file's list, or refuse when there is none.
    fn with_item<T>(
        &self,
        workspace: &str,
        file: &str,
        n: u32,
        f: impl FnOnce(&mut Item) -> Result<T, ReviewError>,
    ) -> Result<T, ReviewError> {
        let mut lists = self.lists.lock().unwrap_or_else(PoisonError::into_inner);
        let item = lists
            .get_mut(&(workspace.to_owned(), file.to_owned()))
            .and_then(|l| l.iter_mut().find(|i| i.n == n))
            .ok_or(ReviewError::ItemNotFound(n))?;
        f(item)
    }
}

impl ReviewStore for MemoryReviews {
    fn add(
        &self,
        workspace: &str,
        file: &str,
        actor: &str,
        texts: &[String],
    ) -> Result<Vec<Item>, ReviewError> {
        let texts = check_texts(texts)?;
        let mut lists = self.lists.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (workspace.to_owned(), file.to_owned());
        let in_file = lists.get(&key).map_or(0, Vec::len);
        let (items, files) = lists
            .iter()
            .filter(|((w, _), l)| w == workspace && !l.is_empty())
            .fold((0, 0), |(i, f), (_, l)| (i + l.len(), f + 1));
        if in_file + texts.len() > MAX_ITEMS {
            return Err(ReviewError::Full {
                limit: MAX_ITEMS,
                what: FILE_ITEMS,
            });
        }
        if items + texts.len() > MAX_WORKSPACE_ITEMS {
            return Err(ReviewError::Full {
                limit: MAX_WORKSPACE_ITEMS,
                what: WORKSPACE_ITEMS,
            });
        }
        if in_file == 0 && files >= MAX_WORKSPACE_FILES {
            return Err(ReviewError::Full {
                limit: MAX_WORKSPACE_FILES,
                what: WORKSPACE_FILES,
            });
        }
        let list = lists.entry(key).or_default();
        // Items are never removed, so the next number is the count plus one.
        let first = list.len() as u32 + 1;
        let added: Vec<Item> = texts
            .into_iter()
            .zip(first..)
            .map(|(text, n)| Item {
                n,
                text,
                by: actor.to_owned(),
                status: Status::Open,
                batches: Vec::new(),
            })
            .collect();
        list.extend(added.iter().cloned());
        Ok(added)
    }

    fn list(&self, workspace: &str, file: &str) -> Result<Vec<Item>, ReviewError> {
        let lists = self.lists.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(lists
            .get(&(workspace.to_owned(), file.to_owned()))
            .cloned()
            .unwrap_or_default())
    }

    fn link(&self, workspace: &str, file: &str, n: u32, batch: &str) -> Result<Item, ReviewError> {
        check_item(n)?;
        check_batch(batch)?;
        self.with_item(workspace, file, n, |item| {
            if !item.batches.iter().any(|b| b == batch) {
                if item.batches.len() >= MAX_BATCHES {
                    return Err(ReviewError::Full {
                        limit: MAX_BATCHES,
                        what: ITEM_BATCHES,
                    });
                }
                item.batches.push(batch.to_owned());
            }
            Ok(item.clone())
        })
    }

    fn mark(
        &self,
        workspace: &str,
        file: &str,
        n: u32,
        status: Status,
    ) -> Result<Item, ReviewError> {
        check_item(n)?;
        self.with_item(workspace, file, n, |item| {
            item.status = status;
            Ok(item.clone())
        })
    }
}
