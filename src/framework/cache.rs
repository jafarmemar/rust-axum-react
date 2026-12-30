//! A small, process-local cache. Use cheap-to-clone values such as Bytes or Arc<T>.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::sync::OnceCell;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Key {
    pub namespace: &'static str,
    pub group: &'static str,
    pub id: String,
}

impl Key {
    pub fn new(namespace: &'static str, group: &'static str, id: impl Into<String>) -> Self {
        Self {
            namespace,
            group,
            id: id.into(),
        }
    }
}

pub struct Cache<T> {
    entries: Mutex<HashMap<Key, Arc<OnceCell<T>>>>,
    capacity: usize,
}

pub struct Loaded<T> {
    pub value: T,
    pub status: &'static str,
}

impl<T: Clone> Cache<T> {
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            capacity,
        }
    }

    fn slot(&self, key: Key) -> Option<Arc<OnceCell<T>>> {
        let mut entries = self.entries.lock().unwrap();
        if let Some(slot) = entries.get(&key) {
            return Some(slot.clone());
        }
        if entries.len() >= self.capacity {
            // Evict any idle slot. If every slot is busy, bypass for a distinct key.
            let victim = entries
                .iter()
                .find(|(_, slot)| Arc::strong_count(slot) == 1)?
                .0
                .clone();
            entries.remove(&victim);
        }
        let slot = Arc::new(OnceCell::new());
        entries.insert(key, slot.clone());
        Some(slot)
    }

    pub async fn get_or_try_init<E, F>(
        &self,
        key: Key,
        load: impl FnOnce() -> F,
    ) -> Result<Loaded<T>, E>
    where
        F: Future<Output = Result<T, E>>,
    {
        let Some(slot) = self.slot(key) else {
            return Ok(Loaded {
                value: load().await?,
                status: "BYPASS",
            });
        };
        // The map lock is gone. Invalidation removes this cell by identity.
        // Old loaders can only finish in their detached cell, never reinsert it.
        let mut status = "HIT";
        let value = slot
            .get_or_try_init(|| {
                status = "MISS";
                load()
            })
            .await?;
        Ok(Loaded {
            value: value.clone(),
            status,
        })
    }

    pub fn invalidate(&self, key: &Key) {
        self.entries.lock().unwrap().remove(key);
    }

    pub fn invalidate_group(&self, group: &str) {
        self.entries.lock().unwrap().retain(|k, _| k.group != group);
    }

    pub fn invalidate_namespace(&self, namespace: &str) {
        self.entries
            .lock()
            .unwrap()
            .retain(|k, _| k.namespace != namespace);
    }

    pub fn clear(&self) {
        self.entries.lock().unwrap().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::{sync::Notify, task::JoinSet};

    fn key(n: usize) -> Key {
        Key::new("html", "settings", n.to_string())
    }

    async fn read(cache: &Cache<usize>, key: Key, value: usize) -> Loaded<usize> {
        cache
            .get_or_try_init(key, || async { Ok::<_, ()>(value) })
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn invalidation_scopes_and_fresh_process() {
        let cache = Cache::new(8);
        let other = Key::new("html", "news", "0");
        let api = Key::new("api", "settings", "0");
        assert_eq!(read(&cache, key(0), 1).await.status, "MISS");
        assert_eq!(read(&cache, key(0), 2).await.value, 1);
        assert_eq!(read(&cache, other.clone(), 3).await.value, 3);
        assert_eq!(read(&cache, api.clone(), 4).await.value, 4);
        cache.invalidate(&key(0));
        assert_eq!(read(&cache, key(0), 5).await.value, 5);
        cache.invalidate_group("settings");
        assert_eq!(read(&cache, key(0), 6).await.status, "MISS");
        assert_eq!(read(&cache, api.clone(), 7).await.status, "MISS");
        assert_eq!(read(&cache, other.clone(), 8).await.value, 3);
        cache.invalidate_namespace("html");
        assert_eq!(read(&cache, other, 9).await.status, "MISS");
        assert_eq!(read(&cache, api.clone(), 10).await.value, 7);
        cache.clear();
        assert_eq!(read(&cache, api.clone(), 11).await.value, 11);
        assert_eq!(read(&Cache::new(8), api, 12).await.status, "MISS");
    }

    #[tokio::test]
    async fn bounded_even_with_failing_loaders() {
        let cache = Cache::new(4);
        for n in 0..500 {
            assert!(
                cache
                    .get_or_try_init(key(n), || async { Err(()) })
                    .await
                    .is_err()
            );
            assert_eq!(read(&cache, key(n), n).await.status, "MISS");
            assert!(cache.entries.lock().unwrap().len() <= 4);
        }
        assert_eq!(read(&Cache::new(0), key(1), 2).await.status, "BYPASS");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn one_load_for_64_callers() {
        let cache = Arc::new(Cache::new(4));
        let calls = Arc::new(AtomicUsize::new(0));
        let mut tasks = JoinSet::new();
        for _ in 0..64 {
            let (cache, calls) = (cache.clone(), calls.clone());
            tasks.spawn(async move {
                cache
                    .get_or_try_init(key(1), || async {
                        calls.fetch_add(1, Ordering::SeqCst);
                        tokio::task::yield_now().await;
                        Ok::<_, ()>(7)
                    })
                    .await
                    .unwrap()
                    .value
            });
        }
        while let Some(value) = tasks.join_next().await {
            assert_eq!(value.unwrap(), 7);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn invalidation_during_load_detaches_old_value() {
        let cache = Cache::new(1);
        let started = Notify::new();
        let resume = Notify::new();
        let loading = cache.get_or_try_init(key(1), || async {
            started.notify_one();
            resume.notified().await;
            Ok::<_, ()>(1)
        });
        let update = async {
            started.notified().await;
            assert_eq!(read(&cache, key(2), 3).await.status, "BYPASS");
            cache.invalidate_group("settings");
            assert_eq!(read(&cache, key(1), 2).await.status, "MISS");
            resume.notify_one();
        };
        let (old, _) = tokio::join!(loading, update);
        assert_eq!(old.unwrap().value, 1);
        assert_eq!(read(&cache, key(1), 9).await.value, 2);
    }

    #[tokio::test]
    async fn cancelled_loader_can_be_retried() {
        let cache = Cache::<usize>::new(1);
        tokio::select! {
            biased;
            _ = cache.get_or_try_init(key(1), std::future::pending::<Result<usize, ()>>) => unreachable!(),
            _ = tokio::task::yield_now() => {}
        }
        assert_eq!(read(&cache, key(1), 3).await.value, 3);
    }
}
