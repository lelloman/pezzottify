use simple_server::web::extract::FromState;

use crate::background_jobs::SchedulerHandle;
use crate::backup::DbRegistry;
use crate::catalog_store::CatalogStore;
use crate::db_executor::{DbExecutor, DbExecutorConfig, DbHandle, DbLane};
use crate::download_manager::DownloadManager;
use crate::enrichment_store::EnrichmentStore;
use crate::ingestion::IngestionManager;
use crate::mcp::handler::McpState;
use crate::oidc::{AuthStateStore, OidcClient};
use crate::search::{OrganicIndexer, SearchVault};
use crate::server_store::ServerStore;
use crate::user::{FullUserStore, UserManager};
use std::sync::Arc;
use std::time::Instant;

use super::filesystem_work::FilesystemWorkPool;
use super::maintenance::MaintenanceHandle;
use super::password_work::PasswordWorkPool;
use super::websocket::{ConnectionManager, PlaybackSessionManager};
use super::ServerConfig;
use crate::media::MediaManager;

pub type GuardedCatalogStore = Arc<dyn CatalogStore>;
/// SearchVault is internally thread-safe (uses separate read/write runtime_tasks with internal Mutex).
/// No external Mutex needed - the implementation handles concurrent access.
pub type GuardedSearchVault = Arc<dyn SearchVault>;
pub type GuardedUserManager = Arc<UserManager>;
pub type GuardedConnectionManager = Arc<ConnectionManager>;
pub type OptionalSchedulerHandle = Option<SchedulerHandle>;
pub type GuardedServerStore = Arc<dyn ServerStore>;
pub type OptionalOidcClient = Option<Arc<OidcClient>>;
pub type GuardedAuthStateStore = Arc<AuthStateStore>;
pub type GuardedMcpState = Arc<McpState>;
pub type OptionalOrganicIndexer = Option<Arc<OrganicIndexer>>;
pub type OptionalDownloadManager = Option<Arc<DownloadManager>>;
pub type GuardedMediaManager = Arc<MediaManager>;
pub type OptionalIngestionManager = Option<Arc<IngestionManager>>;
pub type OptionalEnrichmentStore = Option<Arc<dyn EnrichmentStore>>;
pub type GuardedPlaybackSessionManager = Arc<PlaybackSessionManager>;
pub type GuardedDbRegistry = Arc<DbRegistry>;

/// Typed executor handles for stores that are present for the server lifetime.
///
/// Existing code continues to use the legacy fields during the incremental
/// migration. Keeping both views backed by the same `Arc`s makes this wiring
/// behavior-neutral while giving every later migration an explicit lane.
#[derive(Clone)]
pub struct DatabaseHandles {
    pub executor: DbExecutor,
    pub catalog_read: DbHandle<dyn CatalogStore>,
    pub catalog_write: DbHandle<dyn CatalogStore>,
    pub search_read: DbHandle<dyn SearchVault>,
    pub search_write: DbHandle<dyn SearchVault>,
    pub user_store: DbHandle<dyn FullUserStore>,
    pub user_manager: DbHandle<UserManager>,
    pub server: DbHandle<dyn ServerStore>,
    pub backup: DbHandle<DbRegistry>,
    pub download: Option<DbHandle<DownloadManager>>,
    pub ingestion: Option<DbHandle<IngestionManager>>,
    pub enrichment_read: Option<DbHandle<dyn EnrichmentStore>>,
    pub enrichment_write: Option<DbHandle<dyn EnrichmentStore>>,
    pub mcp: DbHandle<()>,
}

impl DatabaseHandles {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        catalog_store: Arc<dyn CatalogStore>,
        search_vault: Arc<dyn SearchVault>,
        user_store: Arc<dyn FullUserStore>,
        user_manager: Arc<UserManager>,
        server_store: Arc<dyn ServerStore>,
        db_registry: Arc<DbRegistry>,
        enrichment_store: Option<Arc<dyn EnrichmentStore>>,
    ) -> Self {
        Self::new_with_executor(
            catalog_store,
            search_vault,
            user_store,
            user_manager,
            server_store,
            db_registry,
            enrichment_store,
            DbExecutor::new(DbExecutorConfig::default()),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_with_executor(
        catalog_store: Arc<dyn CatalogStore>,
        search_vault: Arc<dyn SearchVault>,
        user_store: Arc<dyn FullUserStore>,
        user_manager: Arc<UserManager>,
        server_store: Arc<dyn ServerStore>,
        db_registry: Arc<DbRegistry>,
        enrichment_store: Option<Arc<dyn EnrichmentStore>>,
        executor: DbExecutor,
    ) -> Self {
        Self {
            catalog_read: DbHandle::new(
                catalog_store.clone(),
                executor.clone(),
                DbLane::CatalogRead,
            ),
            catalog_write: DbHandle::new(catalog_store, executor.clone(), DbLane::CatalogWrite),
            search_read: DbHandle::new(search_vault.clone(), executor.clone(), DbLane::SearchRead),
            search_write: DbHandle::new(search_vault, executor.clone(), DbLane::SearchWrite),
            user_store: DbHandle::new(user_store, executor.clone(), DbLane::User),
            user_manager: DbHandle::new(user_manager, executor.clone(), DbLane::User),
            server: DbHandle::new(server_store, executor.clone(), DbLane::Server),
            backup: DbHandle::new(db_registry, executor.clone(), DbLane::Server),
            download: None,
            ingestion: None,
            enrichment_read: enrichment_store
                .clone()
                .map(|store| DbHandle::new(store, executor.clone(), DbLane::EnrichmentRead)),
            enrichment_write: enrichment_store
                .map(|store| DbHandle::new(store, executor.clone(), DbLane::EnrichmentWrite)),
            mcp: DbHandle::new(Arc::new(()), executor.clone(), DbLane::Mcp),
            executor,
        }
    }
}

#[derive(Clone)]
pub struct ServerState {
    pub runtime_tasks: super::lifecycle::RuntimeTasks,
    pub config: ServerConfig,
    pub start_time: Instant,
    pub catalog_store: GuardedCatalogStore,
    pub search_vault: GuardedSearchVault,
    pub user_manager: GuardedUserManager,
    pub ws_connection_manager: GuardedConnectionManager,
    pub scheduler_handle: OptionalSchedulerHandle,
    pub server_store: GuardedServerStore,
    pub hash: String,
    pub oidc_client: OptionalOidcClient,
    pub auth_state_store: GuardedAuthStateStore,
    pub mcp_state: GuardedMcpState,
    pub organic_indexer: OptionalOrganicIndexer,
    pub download_manager: OptionalDownloadManager,
    /// UnifiedPush wake-ups, present when `[push]` is configured.
    pub push: Option<std::sync::Arc<crate::push::PushService>>,
    pub media: GuardedMediaManager,
    pub ingestion_manager: OptionalIngestionManager,
    pub enrichment_store: OptionalEnrichmentStore,
    /// Priority-aware database handles used by incrementally migrated call sites.
    pub database: DatabaseHandles,
    pub(super) password_work: PasswordWorkPool,
    pub(super) filesystem_work: FilesystemWorkPool,
    /// Playback session manager for multi-device playback sync
    pub playback_session_manager: GuardedPlaybackSessionManager,
    /// Database registry for backup checkpoint operations
    pub db_registry: GuardedDbRegistry,
    /// Server-wide maintenance mode flag, persisted in `server_state`.
    pub maintenance: MaintenanceHandle,
    /// The playable library held in memory for structured search.
    pub library_index: SharedLibraryIndex,
}

impl FromState<ServerState> for super::lifecycle::RuntimeTasks {
    fn from_state(input: &ServerState) -> Self {
        input.runtime_tasks.clone()
    }
}

// Keep thread-safety checked by the compiler as fields are added to ServerState.
const _: () = assert_send_sync::<ServerState>();

const fn assert_send_sync<T: Send + Sync>() {}

impl FromState<ServerState> for GuardedCatalogStore {
    fn from_state(input: &ServerState) -> Self {
        input.catalog_store.clone()
    }
}

impl FromState<ServerState> for GuardedSearchVault {
    fn from_state(input: &ServerState) -> Self {
        input.search_vault.clone()
    }
}

impl FromState<ServerState> for GuardedUserManager {
    fn from_state(input: &ServerState) -> Self {
        input.user_manager.clone()
    }
}

/// The library search index, shared by every request.
#[derive(Clone, Default)]
pub struct SharedLibraryIndex(pub Arc<crate::search::library_find::LibraryIndex>);

impl FromState<ServerState> for SharedLibraryIndex {
    fn from_state(input: &ServerState) -> Self {
        input.library_index.clone()
    }
}

impl FromState<ServerState> for DatabaseHandles {
    fn from_state(input: &ServerState) -> Self {
        input.database.clone()
    }
}

impl FromState<ServerState> for PasswordWorkPool {
    fn from_state(input: &ServerState) -> Self {
        input.password_work.clone()
    }
}

impl FromState<ServerState> for FilesystemWorkPool {
    fn from_state(input: &ServerState) -> Self {
        input.filesystem_work.clone()
    }
}

impl FromState<ServerState> for ServerConfig {
    fn from_state(input: &ServerState) -> Self {
        input.config.clone()
    }
}

impl FromState<ServerState> for GuardedConnectionManager {
    fn from_state(input: &ServerState) -> Self {
        input.ws_connection_manager.clone()
    }
}

impl FromState<ServerState> for OptionalSchedulerHandle {
    fn from_state(input: &ServerState) -> Self {
        input.scheduler_handle.clone()
    }
}

impl FromState<ServerState> for GuardedServerStore {
    fn from_state(input: &ServerState) -> Self {
        input.server_store.clone()
    }
}

impl FromState<ServerState> for OptionalOidcClient {
    fn from_state(input: &ServerState) -> Self {
        input.oidc_client.clone()
    }
}

impl FromState<ServerState> for GuardedAuthStateStore {
    fn from_state(input: &ServerState) -> Self {
        input.auth_state_store.clone()
    }
}

impl FromState<ServerState> for GuardedMcpState {
    fn from_state(input: &ServerState) -> Self {
        input.mcp_state.clone()
    }
}

impl FromState<ServerState> for OptionalOrganicIndexer {
    fn from_state(input: &ServerState) -> Self {
        input.organic_indexer.clone()
    }
}

impl FromState<ServerState> for OptionalDownloadManager {
    fn from_state(input: &ServerState) -> Self {
        input.download_manager.clone()
    }
}

impl FromState<ServerState> for GuardedMediaManager {
    fn from_state(input: &ServerState) -> Self {
        input.media.clone()
    }
}

impl FromState<ServerState> for OptionalIngestionManager {
    fn from_state(input: &ServerState) -> Self {
        input.ingestion_manager.clone()
    }
}

impl FromState<ServerState> for GuardedPlaybackSessionManager {
    fn from_state(input: &ServerState) -> Self {
        input.playback_session_manager.clone()
    }
}

impl FromState<ServerState> for GuardedDbRegistry {
    fn from_state(input: &ServerState) -> Self {
        input.db_registry.clone()
    }
}

impl FromState<ServerState> for OptionalEnrichmentStore {
    fn from_state(input: &ServerState) -> Self {
        input.enrichment_store.clone()
    }
}

impl FromState<ServerState> for MaintenanceHandle {
    fn from_state(input: &ServerState) -> Self {
        input.maintenance.clone()
    }
}
