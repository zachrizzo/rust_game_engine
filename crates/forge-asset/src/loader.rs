//! Asset loading traits and the asset server.

use parking_lot::RwLock;
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use forge_core::{ForgeError, ForgeResult};

use crate::handle::{AssetId, Handle, HandleUntyped};

/// Trait implemented by asset loaders for specific file types.
pub trait AssetLoader: Send + Sync + 'static {
    /// The asset type this loader produces.
    type Asset: Send + Sync + 'static;

    /// File extensions this loader handles (e.g., `["png", "jpg"]`).
    fn extensions(&self) -> &[&str];

    /// Load an asset from raw bytes.
    fn load(&self, bytes: &[u8]) -> ForgeResult<Self::Asset>;
}

/// Internal stored asset — type-erased.
struct StoredAsset {
    data: Box<dyn Any + Send + Sync>,
    type_id: TypeId,
}

/// Internal entry tracking load state.
enum AssetEntry {
    Loaded(StoredAsset),
}

/// Registered loader — type-erased.
struct LoaderEntry {
    loader: Box<dyn Any + Send + Sync>,
    load_fn: Box<
        dyn Fn(&dyn Any, &[u8]) -> Result<Box<dyn Any + Send + Sync>, ForgeError> + Send + Sync,
    >,
}

/// The central asset server that loads, caches, and serves assets.
pub struct AssetServer {
    /// Root directory for assets.
    root: PathBuf,
    /// Loaded assets keyed by asset ID.
    assets: RwLock<HashMap<AssetId, AssetEntry>>,
    /// Path -> (AssetId, TypeId) mapping for deduplication.
    path_map: RwLock<HashMap<String, (AssetId, TypeId)>>,
    /// Extension -> loader index.
    loaders: RwLock<Vec<LoaderEntry>>,
    /// Extension -> loader index mapping.
    ext_map: RwLock<HashMap<String, usize>>,
}

impl AssetServer {
    /// Create a new asset server with the given root directory.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            assets: RwLock::new(HashMap::new()),
            path_map: RwLock::new(HashMap::new()),
            loaders: RwLock::new(Vec::new()),
            ext_map: RwLock::new(HashMap::new()),
        }
    }

    /// Register an asset loader.
    pub fn add_loader<L: AssetLoader>(&self, loader: L) {
        let extensions: Vec<String> = loader
            .extensions()
            .iter()
            .map(|s| s.to_lowercase())
            .collect();

        let entry = LoaderEntry {
            load_fn: Box::new(|any_loader: &dyn Any, bytes: &[u8]| {
                let loader = any_loader.downcast_ref::<L>().unwrap();
                let asset = loader.load(bytes)?;
                Ok(Box::new(asset) as Box<dyn Any + Send + Sync>)
            }),
            loader: Box::new(loader),
        };

        let mut loaders = self.loaders.write();
        let idx = loaders.len();
        loaders.push(entry);

        let mut ext_map = self.ext_map.write();
        for ext in extensions {
            ext_map.insert(ext, idx);
        }
    }

    /// Load an asset from a path (relative to root), returning a typed handle.
    /// If the asset is already loaded, returns the existing handle.
    pub fn load<T: Send + Sync + 'static>(&self, path: &str) -> ForgeResult<Handle<T>> {
        // Check if already loaded
        {
            let path_map = self.path_map.read();
            if let Some(&(id, ref_type_id)) = path_map.get(path) {
                if ref_type_id == TypeId::of::<T>() {
                    return Ok(Handle::new(id));
                }
            }
        }

        // Find loader by extension
        let ext = Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .ok_or_else(|| ForgeError::AssetNotFound(format!("no extension: {}", path)))?;

        let loader_idx = {
            let ext_map = self.ext_map.read();
            *ext_map
                .get(&ext)
                .ok_or_else(|| ForgeError::AssetNotFound(format!("no loader for .{}", ext)))?
        };

        // Read file
        let full_path = self.root.join(path);
        let bytes = std::fs::read(&full_path).map_err(|e| ForgeError::AssetLoadFailed {
            path: path.to_string(),
            source: Box::new(e),
        })?;

        // Load via the registered loader
        let loaders = self.loaders.read();
        let entry = &loaders[loader_idx];
        let data =
            (entry.load_fn)(&*entry.loader, &bytes).map_err(|e| ForgeError::AssetLoadFailed {
                path: path.to_string(),
                source: Box::new(e),
            })?;

        let id = AssetId::new();

        // Store the asset
        {
            let mut assets = self.assets.write();
            assets.insert(
                id,
                AssetEntry::Loaded(StoredAsset {
                    data,
                    type_id: TypeId::of::<T>(),
                }),
            );
        }

        // Register path mapping
        {
            let mut path_map = self.path_map.write();
            path_map.insert(path.to_string(), (id, TypeId::of::<T>()));
        }

        tracing::debug!("Loaded asset: {} (id: {:?})", path, id);
        Ok(Handle::new(id))
    }

    /// Get a reference to a loaded asset by its handle.
    pub fn get<T: Send + Sync + 'static>(&self, handle: &Handle<T>) -> Option<AssetRef<'_, T>> {
        let assets = self.assets.read();
        match assets.get(&handle.id) {
            Some(AssetEntry::Loaded(stored)) => {
                if stored.type_id == TypeId::of::<T>() {
                    // Safety: we verified the type matches
                    Some(AssetRef {
                        _guard: assets,
                        id: handle.id,
                        _marker: std::marker::PhantomData,
                    })
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Check if an asset has finished loading.
    pub fn is_loaded(&self, handle: &HandleUntyped) -> bool {
        let assets = self.assets.read();
        matches!(assets.get(&handle.id), Some(AssetEntry::Loaded(_)))
    }

    /// Check if a typed handle's asset is loaded.
    pub fn is_loaded_typed<T: 'static>(&self, handle: &Handle<T>) -> bool {
        let assets = self.assets.read();
        matches!(assets.get(&handle.id), Some(AssetEntry::Loaded(_)))
    }

    /// Reload an asset from disk.
    pub fn reload(&self, path: &str) -> ForgeResult<()> {
        let (id, type_id) = {
            let path_map = self.path_map.read();
            match path_map.get(path) {
                Some(&entry) => entry,
                None => return Err(ForgeError::AssetNotFound(path.to_string())),
            }
        };

        // Find loader
        let ext = Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .ok_or_else(|| ForgeError::AssetNotFound(format!("no extension: {}", path)))?;

        let loader_idx = {
            let ext_map = self.ext_map.read();
            *ext_map
                .get(&ext)
                .ok_or_else(|| ForgeError::AssetNotFound(format!("no loader for .{}", ext)))?
        };

        let full_path = self.root.join(path);
        let bytes = std::fs::read(&full_path).map_err(|e| ForgeError::AssetLoadFailed {
            path: path.to_string(),
            source: Box::new(e),
        })?;

        let loaders = self.loaders.read();
        let entry = &loaders[loader_idx];
        let data =
            (entry.load_fn)(&*entry.loader, &bytes).map_err(|e| ForgeError::AssetLoadFailed {
                path: path.to_string(),
                source: Box::new(e),
            })?;

        let mut assets = self.assets.write();
        assets.insert(id, AssetEntry::Loaded(StoredAsset { data, type_id }));

        tracing::debug!("Reloaded asset: {} (id: {:?})", path, id);
        Ok(())
    }

    /// Returns the root path.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

/// RAII guard providing access to a loaded asset.
/// Holds a read-lock on the asset storage.
pub struct AssetRef<'a, T: 'static> {
    _guard: parking_lot::RwLockReadGuard<'a, HashMap<AssetId, AssetEntry>>,
    id: AssetId,
    _marker: std::marker::PhantomData<&'a T>,
}

impl<'a, T: 'static> AssetRef<'a, T> {
    pub fn get(&self) -> &T {
        match self._guard.get(&self.id) {
            Some(AssetEntry::Loaded(stored)) => stored.data.downcast_ref::<T>().unwrap(),
            _ => unreachable!("AssetRef should only exist for loaded assets"),
        }
    }
}

impl<'a, T: 'static> std::ops::Deref for AssetRef<'a, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct TextLoader;

    impl AssetLoader for TextLoader {
        type Asset = String;

        fn extensions(&self) -> &[&str] {
            &["txt"]
        }

        fn load(&self, bytes: &[u8]) -> ForgeResult<String> {
            String::from_utf8(bytes.to_vec()).map_err(|e| ForgeError::AssetLoadFailed {
                path: String::new(),
                source: Box::new(e),
            })
        }
    }

    #[test]
    fn test_asset_server_load() {
        let dir = std::env::temp_dir().join("forge_asset_test_load");
        let _ = std::fs::create_dir_all(&dir);

        let file_path = dir.join("hello.txt");
        let mut f = std::fs::File::create(&file_path).unwrap();
        f.write_all(b"Hello, Forge!").unwrap();

        let server = AssetServer::new(&dir);
        server.add_loader(TextLoader);

        let handle: Handle<String> = server.load("hello.txt").unwrap();
        assert!(server.is_loaded_typed(&handle));

        let asset = server.get(&handle).unwrap();
        assert_eq!(asset.get(), "Hello, Forge!");

        // Cleanup
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_asset_server_dedup() {
        let dir = std::env::temp_dir().join("forge_asset_test_dedup");
        let _ = std::fs::create_dir_all(&dir);

        let file_path = dir.join("dup.txt");
        std::fs::write(&file_path, b"data").unwrap();

        let server = AssetServer::new(&dir);
        server.add_loader(TextLoader);

        let h1: Handle<String> = server.load("dup.txt").unwrap();
        let h2: Handle<String> = server.load("dup.txt").unwrap();
        assert_eq!(h1.id, h2.id);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
