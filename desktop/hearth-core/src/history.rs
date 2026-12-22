//! Walks the server's backwards paging (`before` = ms, response oldest-first) forwards in time. Used for the
//! first load of a room and for reconnect backfill: everything strictly newer than `stop_after_exclusive`,
//! returned ascending.

use crate::error::{Error, Result};
use crate::message_store;
use crate::models::Message;
use std::collections::HashSet;
use std::future::Future;
use tokio_util::sync::CancellationToken;

/// The most messages the server returns in one page.
pub const SERVER_PAGE_CAP: usize = 200;

/// `fetch(before, limit)` returns one page; `before = None` means "the newest page".
/// Stops once a page contains nothing newer than `stop_after_exclusive`, on a short page, or after `max_pages`.
pub async fn load<F, Fut>(
    mut fetch: F,
    stop_after_exclusive: Option<i64>,
    page_size: usize,
    max_pages: usize,
    cancel: Option<&CancellationToken>,
) -> Result<Vec<Message>>
where
    F: FnMut(Option<i64>, usize) -> Fut,
    Fut: Future<Output = Result<Vec<Message>>>,
{
    let page_size = page_size.clamp(1, SERVER_PAGE_CAP);
    let max_pages = max_pages.max(1);

    let mut collected: Vec<Message> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut before: Option<i64> = None;

    for _ in 0..max_pages {
        if cancel.map(|c| c.is_cancelled()).unwrap_or(false) {
            return Err(Error::Cancelled);
        }
        let batch = match cancel {
            Some(c) => tokio::select! {
                _ = c.cancelled() => return Err(Error::Cancelled),
                b = fetch(before, page_size) => b?,
            },
            None => fetch(before, page_size).await?,
        };
        if batch.is_empty() {
            break;
        }
        let count = batch.len();
        let mut reached_known = false;
        let mut oldest = i64::MAX;

        for message in batch {
            let id = match message.id.as_deref() {
                Some(id) if !id.is_empty() => id.to_string(),
                _ => continue,
            };
            if message.created_at < oldest {
                oldest = message.created_at;
            }
            if let Some(stop) = stop_after_exclusive {
                if message.created_at <= stop {
                    reached_known = true;
                    continue;
                }
            }
            if seen.insert(id) {
                collected.push(message);
            }
        }

        if reached_known || count < page_size || oldest == i64::MAX {
            break;
        }
        // The server's `before` is exclusive and timestamps can collide, so ask for the same millisecond
        // again; id de-duplication absorbs the overlap.
        before = Some(oldest);
    }

    collected.sort_by(|a, b| message_store::compare(Some(a), Some(b)));
    Ok(collected)
}

/// What [`catch_up`] fetched.
pub struct CaughtUp {
    /// Every message of the pages read, oldest first, the already known ones included (they may have been
    /// edited or deleted meanwhile).
    pub messages: Vec<Message>,
    /// The pages join up with what was known, or go back to the start of the chat. When false, there may be
    /// messages between the known ones and these.
    pub joined: bool,
}

/// Reads backwards from the newest message until a page reaches `known_up_to`, the time up to which nothing is
/// missing. Always reads at least the newest page. With `known_up_to = None` it reads just that one.
pub async fn catch_up<F, Fut>(mut fetch: F, known_up_to: Option<i64>, page_size: usize, max_pages: usize) -> Result<CaughtUp>
where
    F: FnMut(Option<i64>, usize) -> Fut,
    Fut: Future<Output = Result<Vec<Message>>>,
{
    let page_size = page_size.clamp(1, SERVER_PAGE_CAP);
    let max_pages = if known_up_to.is_some() { max_pages.max(1) } else { 1 };
    let mut messages: Vec<Message> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut before: Option<i64> = None;
    let mut joined = false;

    for _ in 0..max_pages {
        let batch = fetch(before, page_size).await?;
        let short = batch.len() < page_size;
        let oldest = batch.iter().map(|m| m.created_at).min();
        let known = seen.len();
        for message in batch {
            let id = message.id.clone().unwrap_or_default();
            if !id.is_empty() && seen.insert(id) {
                messages.push(message);
            }
        }
        let reached = matches!((oldest, known_up_to), (Some(o), Some(k)) if o <= k);
        if short || reached {
            joined = true;
            break;
        }
        // `before` is exclusive and times can collide, so the page's oldest millisecond is asked for again.
        // A page that brings nothing new that way (one full page in a single millisecond) steps past it.
        before = oldest.map(|o| if seen.len() == known { o } else { o + 1 });
    }

    messages.sort_by(|a, b| message_store::compare(Some(a), Some(b)));
    Ok(CaughtUp { messages, joined })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn corpus(count: usize) -> Vec<Message> {
        (0..count)
            .map(|i| Message { id: Some(format!("m{i:04}")), room_id: Some("r1".into()), created_at: 1000 + i as i64, ..Default::default() })
            .collect()
    }

    /// Mimics GET /api/rooms/:id/messages: the newest `limit` strictly below `before`, ascending.
    fn serve(all: &[Message], before: Option<i64>, limit: usize) -> Vec<Message> {
        let q: Vec<&Message> = all.iter().filter(|m| before.map(|b| m.created_at < b).unwrap_or(true)).collect();
        let start = q.len().saturating_sub(limit);
        q[start..].iter().map(|m| (*m).clone()).collect()
    }

    #[tokio::test]
    async fn loads_entire_history_across_pages() {
        let all = corpus(250);
        let r = load(|b, l| { let p = serve(&all, b, l); async move { Ok(p) } }, None, 50, 100, None).await.unwrap();
        assert_eq!(r.len(), 250);
        assert_eq!(r.first().unwrap().id_str(), "m0000");
        assert_eq!(r.last().unwrap().id_str(), "m0249");
    }

    #[tokio::test]
    async fn stops_at_known_boundary() {
        let all = corpus(250);
        let r = load(|b, l| { let p = serve(&all, b, l); async move { Ok(p) } }, Some(1200), 50, 100, None).await.unwrap();
        assert_eq!(r.len(), 49);
        assert_eq!(r.first().unwrap().id_str(), "m0201");
        assert_eq!(r.last().unwrap().id_str(), "m0249");
    }

    #[tokio::test]
    async fn first_page_only_when_asked_for_one_page() {
        let all = corpus(250);
        let r = load(|b, l| { let p = serve(&all, b, l); async move { Ok(p) } }, None, 50, 1, None).await.unwrap();
        assert_eq!(r.len(), 50);
        assert_eq!(r.first().unwrap().id_str(), "m0200");
        assert_eq!(r.last().unwrap().id_str(), "m0249");
    }

    #[tokio::test]
    async fn empty_room_yields_empty_list() {
        let r = load(|_, _| async { Ok(Vec::new()) }, None, 50, 10, None).await.unwrap();
        assert!(r.is_empty());
    }

    #[tokio::test]
    async fn partial_last_page_ends_the_walk() {
        let all = corpus(12);
        let calls = Cell::new(0);
        let r = load(|b, l| { calls.set(calls.get() + 1); let p = serve(&all, b, l); async move { Ok(p) } }, None, 50, 100, None).await.unwrap();
        assert_eq!(r.len(), 12);
        assert_eq!(calls.get(), 1);
    }

    #[tokio::test]
    async fn page_size_is_clamped_to_server_cap() {
        let all = corpus(300);
        let observed = Cell::new(0);
        load(|b, l| { observed.set(l); let p = serve(&all, b, l); async move { Ok(p) } }, None, 5000, 5, None).await.unwrap();
        assert_eq!(observed.get(), SERVER_PAGE_CAP);
    }

    #[tokio::test]
    async fn max_pages_is_honoured() {
        let all = corpus(1000);
        let r = load(|b, l| { let p = serve(&all, b, l); async move { Ok(p) } }, None, 50, 3, None).await.unwrap();
        assert_eq!(r.len(), 150);
        assert_eq!(r.first().unwrap().id_str(), "m0850");
    }

    #[tokio::test]
    async fn duplicate_ids_across_pages_are_collapsed() {
        let all = corpus(60);
        let r = load(
            |b, l| {
                let mut p = serve(&all, b, l);
                p.push(all[all.len() - 1].clone());
                async move { Ok(p) }
            },
            None,
            50,
            10,
            None,
        )
        .await
        .unwrap();
        let unique: HashSet<&str> = r.iter().map(|m| m.id_str()).collect();
        assert_eq!(unique.len(), 60);
        assert_eq!(r.len(), 60);
    }

    #[tokio::test]
    async fn cancellation_is_observed() {
        let all = corpus(10);
        let token = CancellationToken::new();
        token.cancel();
        let r = load(|b, l| { let p = serve(&all, b, l); async move { Ok(p) } }, None, 50, 10, Some(&token)).await;
        assert!(matches!(r, Err(Error::Cancelled)));
    }
}
