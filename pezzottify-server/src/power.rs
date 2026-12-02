//! Optional local activity admission. A guard survives until the work really ends.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

struct Client {
    runtime: tokio::runtime::Handle,
    http: reqwest::Client,
    token: String,
    service: String,
    instance: String,
    initialized: AtomicBool,
    healthy: AtomicBool,
    sequence: AtomicU64,
    schedules_synced: AtomicBool,
    worker_synced: AtomicBool,
    media_probe: AtomicBool,
    wanted_epoch: AtomicU64,
    checked_epoch: AtomicU64,
    probe_notify: tokio::sync::Notify,
    /// One controller lease shared by all background ("work") guards.
    shared_work: tokio::sync::Mutex<SharedWork>,
    work_linger: Duration,
    /// Last successful wake schedule publication per key.
    published: std::sync::Mutex<std::collections::HashMap<String, Published>>,
}

/// Background work (database operations, scheduler and worker ticks) shares
/// one lease while any of it is running; the node agent refuses to suspend
/// while it exists. It is released as soon as the last holder ends: periodic
/// polls (report delivery every second, the album queue and the media probe
/// every five) also take work guards, so any linger would bridge every gap and
/// keep the node awake forever.
#[derive(Default)]
struct SharedWork {
    holders: usize,
    key: Option<String>,
    renewal: Option<tokio::task::JoinHandle<()>>,
    release: Option<tokio::task::JoinHandle<()>>,
}

const SHARED_WORK_LINGER: Duration = Duration::ZERO;
/// Unchanged wake schedules are re-sent at most this often.
const SCHEDULE_RESYNC: Duration = Duration::from_secs(60);

struct Published {
    revision: i64,
    run_at: Option<String>,
    at: std::time::Instant,
}

static CLIENT: OnceLock<Arc<Client>> = OnceLock::new();

impl Client {
    fn endpoint(&self, suffix: &str) -> String {
        format!("http://localhost/services/{}{}", self.service, suffix)
    }

    async fn call(
        &self,
        method: reqwest::Method,
        suffix: &str,
        body: serde_json::Value,
    ) -> anyhow::Result<()> {
        self.http
            .request(method, self.endpoint(suffix))
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    async fn report(&self) -> anyhow::Result<()> {
        self.call(reqwest::Method::POST, "/activity", serde_json::json!({
            "ready": self.initialized.load(Ordering::Acquire) && self.healthy.load(Ordering::Acquire) && self.schedules_synced.load(Ordering::Acquire) && self.worker_synced.load(Ordering::Acquire),
            "instance": self.instance,
        })).await
    }
}

pub struct Guard {
    client: Arc<Client>,
    /// Own lease key; None for a holder of the shared work lease.
    key: Option<String>,
    renewal: Option<tokio::task::JoinHandle<()>>,
    runtime: tokio::runtime::Handle,
}

async fn delete_lease(client: &Client, key: &str) {
    for attempt in 0..3 {
        if client
            .call(
                reqwest::Method::DELETE,
                &format!("/leases/{key}"),
                serde_json::Value::Null,
            )
            .await
            .is_ok()
        {
            return;
        }
        tokio::time::sleep(Duration::from_secs(1 + attempt)).await;
    }
    tracing::error!("Activity release failed; node agent retains the guard until reconciliation");
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(task) = self.renewal.take() {
            task.abort();
        }
        let client = self.client.clone();
        match self.key.take() {
            Some(key) => {
                self.runtime
                    .spawn(async move { delete_lease(&client, &key).await });
            }
            None => {
                let runtime = self.runtime.clone();
                self.runtime.spawn(async move {
                    let mut shared = client.shared_work.lock().await;
                    shared.holders = shared.holders.saturating_sub(1);
                    if shared.holders == 0 && shared.key.is_some() && shared.release.is_none() {
                        let linger_client = client.clone();
                        shared.release = Some(runtime.spawn(async move {
                            tokio::time::sleep(linger_client.work_linger).await;
                            let mut shared = linger_client.shared_work.lock().await;
                            shared.release = None;
                            if shared.holders > 0 {
                                return;
                            }
                            if let Some(task) = shared.renewal.take() {
                                task.abort();
                            }
                            if let Some(key) = shared.key.take() {
                                // Keep the lock: a new holder must not reuse a key being deleted.
                                delete_lease(&linger_client, &key).await;
                            }
                        }));
                    }
                });
            }
        }
    }
}

pub fn enabled() -> bool {
    CLIENT.get().is_some()
}

pub async fn initialize() -> anyhow::Result<Option<Guard>> {
    let Some(socket) = std::env::var_os("POWER_AGENT_SOCKET") else {
        return Ok(None);
    };
    let service = std::env::var("POWER_SERVICE")?;
    anyhow::ensure!(
        !service.is_empty()
            && service.len() <= 100
            && service
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c)),
        "Invalid POWER_SERVICE"
    );
    let token = std::fs::read_to_string(std::env::var("POWER_TOKEN_FILE")?)?
        .trim()
        .to_owned();
    anyhow::ensure!(token.len() >= 32, "Invalid power token");
    let client = Arc::new(Client {
        runtime: tokio::runtime::Handle::current(),
        http: reqwest::Client::builder()
            .unix_socket(std::path::PathBuf::from(socket))
            .timeout(Duration::from_secs(5))
            .build()?,
        token,
        service,
        instance: format!(
            "{}.{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ),
        initialized: AtomicBool::new(false),
        healthy: AtomicBool::new(true),
        sequence: AtomicU64::new(0),
        schedules_synced: AtomicBool::new(
            std::env::var("POWER_REQUIRE_SCHEDULES").as_deref() != Ok("1"),
        ),
        worker_synced: AtomicBool::new(std::env::var("ALBUM_WORKER_ENABLED").as_deref() != Ok("1")),
        media_probe: AtomicBool::new(false),
        wanted_epoch: AtomicU64::new(0),
        checked_epoch: AtomicU64::new(0),
        probe_notify: tokio::sync::Notify::new(),
        shared_work: tokio::sync::Mutex::new(SharedWork::default()),
        work_linger: SHARED_WORK_LINGER,
        published: std::sync::Mutex::new(std::collections::HashMap::new()),
    });
    client.report().await?;
    anyhow::ensure!(
        CLIENT.set(client.clone()).is_ok(),
        "Power client already initialized"
    );
    let startup = acquire(true).await?;
    tokio::spawn(async move {
        loop {
            if let Err(error) = client.report().await {
                tracing::warn!(%error, "Activity heartbeat unavailable");
            }
            tokio::time::sleep(Duration::from_secs(15)).await;
        }
    });
    Ok(startup)
}

pub async fn acquire(demand: bool) -> anyhow::Result<Option<Guard>> {
    let Some(client) = CLIENT.get() else {
        return Ok(None);
    };
    acquire_for(client, demand).await.map(Some)
}

async fn acquire_for(client: &Arc<Client>, demand: bool) -> anyhow::Result<Guard> {
    if !demand {
        return acquire_shared_work(client).await;
    }
    acquire_own(client, demand).await
}

fn spawn_renewal(
    client: &Arc<Client>,
    key: String,
    body: serde_json::Value,
) -> tokio::task::JoinHandle<()> {
    let renew_client = client.clone();
    client.runtime.spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            if let Err(error) = renew_client
                .call(
                    reqwest::Method::PUT,
                    &format!("/leases/{key}"),
                    body.clone(),
                )
                .await
            {
                // Local guards never expire into "idle". The host inhibitor
                // remains even if a controller lease expires during an outage.
                tracing::warn!(%error, "Activity renewal unavailable");
            }
        }
    })
}

async fn acquire_shared_work(client: &Arc<Client>) -> anyhow::Result<Guard> {
    let mut shared = client.shared_work.lock().await;
    if let Some(task) = shared.release.take() {
        task.abort();
    }
    if shared.key.is_none() {
        let key = format!(
            "{}.{}",
            client.instance,
            client.sequence.fetch_add(1, Ordering::Relaxed)
        );
        let body = serde_json::json!({"kind": "work", "wake": false});
        // Admission: the node agent rejects a new lease while it is fenced for suspend.
        client
            .call(
                reqwest::Method::PUT,
                &format!("/leases/{key}"),
                body.clone(),
            )
            .await?;
        shared.renewal = Some(spawn_renewal(client, key.clone(), body));
        shared.key = Some(key);
    }
    shared.holders += 1;
    Ok(Guard {
        client: client.clone(),
        key: None,
        renewal: None,
        runtime: client.runtime.clone(),
    })
}

async fn acquire_own(client: &Arc<Client>, demand: bool) -> anyhow::Result<Guard> {
    let key = format!(
        "{}.{}",
        client.instance,
        client.sequence.fetch_add(1, Ordering::Relaxed)
    );
    let body = serde_json::json!({"kind": if demand { "demand" } else { "work" }, "wake": false});
    let mut guard = Guard {
        client: client.clone(),
        key: Some(key.clone()),
        renewal: None,
        // Background jobs can enter a temporary runtime. Guard renewal and
        // release must survive that runtime, including on errors/cancellation.
        runtime: client.runtime.clone(),
    };
    client
        .call(
            reqwest::Method::PUT,
            &format!("/leases/{key}"),
            body.clone(),
        )
        .await?;
    guard.renewal = Some(spawn_renewal(client, key, body));
    Ok(guard)
}

pub async fn initialized() -> anyhow::Result<()> {
    if let Some(client) = CLIENT.get() {
        client.initialized.store(true, Ordering::Release);
        client.report().await?;
    }
    Ok(())
}

pub fn set_healthy(healthy: bool) {
    if let Some(client) = CLIENT.get() {
        client.healthy.store(healthy, Ordering::Release);
    }
}

pub(crate) async fn admission_open() -> bool {
    let Some(client) = CLIENT.get() else {
        return true;
    };
    match client
        .http
        .get(client.endpoint(""))
        .bearer_auth(&client.token)
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => response
            .json::<serde_json::Value>()
            .await
            .is_ok_and(|value| value["fenced"].as_bool() == Some(false)),
        _ => false,
    }
}

pub async fn ready() -> bool {
    let Some(client) = CLIENT.get() else {
        return false;
    };
    if !client.initialized.load(Ordering::Acquire)
        || !client.healthy.load(Ordering::Acquire)
        || !client.schedules_synced.load(Ordering::Acquire)
        || !client.worker_synced.load(Ordering::Acquire)
    {
        return false;
    }
    match client
        .http
        .get(client.endpoint(""))
        .bearer_auth(&client.token)
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => {
            let Some(value) = response.json::<serde_json::Value>().await.ok() else {
                return false;
            };
            let epoch = value["resume_epoch"].as_u64().unwrap_or(0);
            if client.media_probe.load(Ordering::Acquire)
                && epoch != client.checked_epoch.load(Ordering::Acquire)
            {
                client.wanted_epoch.store(epoch, Ordering::Release);
                client.probe_notify.notify_one();
                return false;
            }
            value["ready"].as_bool().unwrap_or(false)
        }
        _ => false,
    }
}

pub async fn schedule(key: &str, revision: i64, run_at: Option<String>) -> anyhow::Result<()> {
    if let Some(client) = CLIENT.get() {
        let method = if run_at.is_some() {
            reqwest::Method::PUT
        } else {
            reqwest::Method::DELETE
        };
        client
            .call(
                method,
                &format!("/wakeups/{key}"),
                serde_json::json!({"revision":revision,"run_at":run_at}),
            )
            .await?;
        client.published.lock().unwrap().insert(
            key.to_owned(),
            Published {
                revision,
                run_at,
                at: std::time::Instant::now(),
            },
        );
    }
    Ok(())
}

/// True when this exact schedule was published successfully within the last
/// minute. Callers skip the remote revision check and the PUT in that case:
/// the scheduler loop runs every second and the album worker every five.
pub fn recently_published(key: &str, revision: i64, run_at: &Option<String>) -> bool {
    let Some(client) = CLIENT.get() else {
        return false;
    };
    client
        .published
        .lock()
        .unwrap()
        .get(key)
        .is_some_and(|last| {
            last.revision == revision
                && &last.run_at == run_at
                && last.at.elapsed() < SCHEDULE_RESYNC
        })
}

pub async fn schedules_synced(value: bool) {
    if let Some(client) = CLIENT.get() {
        client.schedules_synced.store(value, Ordering::Release);
        if let Err(error) = client.report().await {
            tracing::warn!(%error, "Schedule readiness publication failed");
        }
    }
}

pub(crate) async fn worker_synced(value: bool) {
    if let Some(client) = CLIENT.get() {
        client.worker_synced.store(value, Ordering::Release);
        if let Err(error) = client.report().await {
            tracing::warn!(%error, "Worker readiness publication failed");
        }
    }
}

pub async fn schedule_revision(key: &str) -> anyhow::Result<i64> {
    let Some(client) = CLIENT.get() else {
        return Ok(0);
    };
    let response = client
        .http
        .get(client.endpoint(&format!("/wakeups/{key}")))
        .bearer_auth(&client.token)
        .send()
        .await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(0);
    }
    let value: serde_json::Value = response.error_for_status()?.json().await?;
    value["revision"]
        .as_i64()
        .ok_or_else(|| anyhow::anyhow!("Invalid wake revision"))
}

fn media_probe(root: &std::path::Path, expected: &str, identity: &str) -> anyhow::Result<()> {
    use std::io::Write;
    anyhow::ensure!(
        std::fs::read_to_string(root.join(".export-id"))?.trim() == expected,
        "Media export identity mismatch"
    );
    let managed = root.join(".media");
    let metadata = std::fs::symlink_metadata(&managed)?;
    anyhow::ensure!(
        metadata.is_dir() && !metadata.file_type().is_symlink(),
        "Invalid managed media directory"
    );
    // A unique write + fsync confirms server-side I/O rather than an NFS cache
    // hit. Only one probe may run, including during an indefinitely blocked I/O.
    let path = managed.join(format!(".health-{identity}"));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        file.write_all(b"pezzottify media health\n")?;
        file.sync_all()?;
        std::fs::remove_file(&path)?;
        std::fs::File::open(&managed)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&path);
    }
    result
}

pub async fn watch_media(root: std::path::PathBuf) -> anyhow::Result<()> {
    let Some(client) = CLIENT.get() else {
        return Ok(());
    };
    let expected = std::env::var("POWER_MEDIA_EXPORT_ID")?;
    let client = client.clone();
    client.media_probe.store(true, Ordering::Release);
    client.healthy.store(false, Ordering::Release);
    let first_activity = acquire(false).await?;
    let first_root = root.clone();
    let first_expected = expected.clone();
    let first_identity = format!("{}.first", client.instance);
    tokio::task::spawn_blocking(move || {
        let _activity = first_activity;
        media_probe(&first_root, &first_expected, &first_identity)
    })
    .await??;
    client.healthy.store(true, Ordering::Release);
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(5)) => {},
                _ = client.probe_notify.notified() => {},
            }
            let Ok(activity) = acquire(false).await else {
                continue;
            };
            let wanted = client.wanted_epoch.load(Ordering::Acquire);
            let check_root = root.clone();
            let check_expected = expected.clone();
            let identity = format!(
                "{}.{}",
                client.instance,
                client.sequence.fetch_add(1, Ordering::Relaxed)
            );
            let mut check = tokio::task::spawn_blocking(move || {
                let _activity = activity;
                media_probe(&check_root, &check_expected, &identity)
            });
            let result = match tokio::time::timeout(Duration::from_secs(2), &mut check).await {
                Ok(result) => result,
                Err(_) => {
                    client.healthy.store(false, Ordering::Release);
                    let _ = client.report().await;
                    // Do not spawn another blocked NFS operation or release the
                    // guard before the original syscall actually finishes.
                    check.await
                }
            };
            let healthy = matches!(result, Ok(Ok(())));
            client.healthy.store(healthy, Ordering::Release);
            if healthy {
                client.checked_epoch.store(wanted, Ordering::Release);
            }
            let _ = client.report().await;
        }
    });
    Ok(())
}

#[cfg(test)]
mod runtime_tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Fake node agent: answers 200 and counts lease PUTs and DELETEs.
    async fn fake_agent() -> (
        tempfile::TempDir,
        std::path::PathBuf,
        Arc<AtomicU64>,
        Arc<AtomicU64>,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let socket = directory.path().join("agent.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let (puts, deletes) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        let (p, d) = (puts.clone(), deletes.clone());
        tokio::spawn(async move {
            loop {
                let (mut connection, _) = listener.accept().await.unwrap();
                let (p, d) = (p.clone(), d.clone());
                tokio::spawn(async move {
                    let mut request = vec![0; 8192];
                    let size = connection.read(&mut request).await.unwrap_or(0);
                    let head = &request[..size];
                    if head.starts_with(b"PUT /services/test/leases/") {
                        p.fetch_add(1, Ordering::SeqCst);
                    } else if head.starts_with(b"DELETE /services/test/leases/") {
                        d.fetch_add(1, Ordering::SeqCst);
                    }
                    let _ = connection
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                });
            }
        });
        (directory, socket, puts, deletes)
    }

    fn test_client(socket: std::path::PathBuf, linger: Duration) -> Arc<Client> {
        Arc::new(Client {
            runtime: tokio::runtime::Handle::current(),
            http: reqwest::Client::builder()
                .unix_socket(socket)
                .build()
                .unwrap(),
            token: "test-token".into(),
            service: "test".into(),
            instance: "test".into(),
            initialized: AtomicBool::new(true),
            healthy: AtomicBool::new(true),
            sequence: AtomicU64::new(0),
            schedules_synced: AtomicBool::new(true),
            worker_synced: AtomicBool::new(true),
            media_probe: AtomicBool::new(false),
            wanted_epoch: AtomicU64::new(0),
            checked_epoch: AtomicU64::new(0),
            probe_notify: tokio::sync::Notify::new(),
            shared_work: tokio::sync::Mutex::new(SharedWork::default()),
            work_linger: linger,
            published: std::sync::Mutex::new(std::collections::HashMap::new()),
        })
    }

    async fn wait_for(counter: &AtomicU64, value: u64) {
        tokio::time::timeout(Duration::from_secs(3), async {
            while counter.load(Ordering::SeqCst) < value {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn guard_release_survives_background_job_runtime_shutdown() {
        let (_dir, socket, puts, deletes) = fake_agent().await;
        let client = test_client(socket, Duration::from_millis(50));
        tokio::task::spawn_blocking(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let _guard = acquire_for(&client, false).await.unwrap();
                // No further yield: the job's runtime ends as the guard drops.
            });
            drop(runtime);
        })
        .await
        .unwrap();
        wait_for(&deletes, 1).await;
        assert_eq!(puts.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn background_work_shares_one_lease_until_it_goes_quiet() {
        let (_dir, socket, puts, deletes) = fake_agent().await;
        let client = test_client(socket, Duration::from_millis(200));
        // A burst of short operations, sequential and overlapping.
        for _ in 0..20 {
            let guard = acquire_for(&client, false).await.unwrap();
            drop(guard);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let overlapping: Vec<_> =
            futures::future::join_all((0..10).map(|_| acquire_for(&client, false)))
                .await
                .into_iter()
                .map(Result::unwrap)
                .collect();
        drop(overlapping);
        assert_eq!(
            puts.load(Ordering::SeqCst),
            1,
            "one lease for the whole burst"
        );
        assert_eq!(deletes.load(Ordering::SeqCst), 0, "still lingering");
        wait_for(&deletes, 1).await;
        // After it lapsed, new work takes a fresh lease (admission is checked again).
        let _guard = acquire_for(&client, false).await.unwrap();
        assert_eq!(puts.load(Ordering::SeqCst), 2);
        assert!(client.shared_work.lock().await.key.is_some());
    }

    /// Regression: a one-second poller must leave the node lease-free between
    /// polls, or the node agent can never fence for suspend.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn periodic_polls_release_the_shared_lease_between_ticks() {
        let (_dir, socket, puts, deletes) = fake_agent().await;
        let client = test_client(socket, SHARED_WORK_LINGER);
        for tick in 1..=5u64 {
            drop(acquire_for(&client, false).await.unwrap());
            wait_for(&deletes, tick).await;
            let shared = client.shared_work.lock().await;
            assert!(shared.key.is_none(), "lease still held between polls");
            assert_eq!(shared.holders, 0);
            drop(shared);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(puts.load(Ordering::SeqCst), 5);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn demand_guards_keep_their_own_leases() {
        let (_dir, socket, puts, deletes) = fake_agent().await;
        let client = test_client(socket, Duration::from_millis(50));
        for _ in 0..3 {
            drop(acquire_for(&client, true).await.unwrap());
        }
        wait_for(&deletes, 3).await;
        assert_eq!(puts.load(Ordering::SeqCst), 3);
    }
}
