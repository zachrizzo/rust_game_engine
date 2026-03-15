//! Shader registry — loading, compiling, caching, and hot-reloading shaders.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use rustc_hash::FxHashMap;
use tracing::{debug, error, info, warn};

use crate::permutation::ShaderPermutationKey;
use crate::source::ShaderSource;
use forge_core::{ForgeError, ForgeResult};

/// A compiled shader module cached in the registry.
#[derive(Debug, Clone)]
pub struct CompiledShader {
    pub source: ShaderSource,
    pub module: Arc<wgpu::ShaderModule>,
}

/// Cache key: shader name + permutation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CacheKey {
    name: String,
    permutation: ShaderPermutationKey,
}

/// Shader registry that loads, compiles, and caches WGSL shaders.
///
/// Supports hot-reloading via a file watcher on the shader directory.
pub struct ShaderRegistry {
    device: Arc<wgpu::Device>,
    /// Raw sources indexed by shader name.
    sources: FxHashMap<String, ShaderSource>,
    /// Compiled module cache: (name, permutation) -> compiled.
    cache: FxHashMap<CacheKey, CompiledShader>,
    /// File watcher for hot-reload.
    #[allow(dead_code)]
    watcher: Option<RecommendedWatcher>,
    /// Channel receiving file change events.
    change_rx: Option<Receiver<PathBuf>>,
    /// The shader directory being watched, if any.
    #[allow(dead_code)]
    watch_dir: Option<PathBuf>,
}

impl std::fmt::Debug for ShaderRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShaderRegistry")
            .field("shader_count", &self.sources.len())
            .field("cache_entries", &self.cache.len())
            .finish()
    }
}

impl ShaderRegistry {
    /// Create a new shader registry with a wgpu device.
    pub fn new(device: Arc<wgpu::Device>) -> Self {
        Self {
            device,
            sources: FxHashMap::default(),
            cache: FxHashMap::default(),
            watcher: None,
            change_rx: None,
            watch_dir: None,
        }
    }

    /// Register a shader from a WGSL source string.
    pub fn register(&mut self, name: &str, source: ShaderSource) {
        debug!("Registered shader '{}'", name);
        // Invalidate cache entries for this shader.
        self.cache.retain(|k, _| k.name != name);
        self.sources.insert(name.to_string(), source);
    }

    /// Load all .wgsl files from a directory and register them.
    pub fn load_directory(&mut self, dir: &Path) -> ForgeResult<usize> {
        if !dir.is_dir() {
            return Err(ForgeError::Render(format!(
                "Shader directory does not exist: {}",
                dir.display()
            )));
        }

        let mut count = 0;
        let entries = std::fs::read_dir(dir)
            .map_err(|e| ForgeError::Render(format!("Failed to read shader dir: {e}")))?;

        for entry in entries {
            let entry = entry
                .map_err(|e| ForgeError::Render(format!("Failed to read dir entry: {e}")))?;
            let path = entry.path();

            if path.extension().is_some_and(|ext| ext == "wgsl") {
                let source_text = std::fs::read_to_string(&path)
                    .map_err(|e| ForgeError::Render(format!("Failed to read {}: {e}", path.display())))?;

                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "unnamed".to_string());

                let shader_source = ShaderSource::from_file(path, source_text);
                self.register(&name, shader_source);
                count += 1;
            }
        }

        info!("Loaded {} shader(s) from {}", count, dir.display());
        Ok(count)
    }

    /// Get or compile a shader with the default (empty) permutation.
    pub fn get(&mut self, name: &str) -> ForgeResult<CompiledShader> {
        self.get_permutation(name, ShaderPermutationKey::empty())
    }

    /// Get or compile a shader with a specific permutation.
    pub fn get_permutation(
        &mut self,
        name: &str,
        permutation: ShaderPermutationKey,
    ) -> ForgeResult<CompiledShader> {
        let key = CacheKey {
            name: name.to_string(),
            permutation,
        };

        if let Some(cached) = self.cache.get(&key) {
            return Ok(cached.clone());
        }

        let source = self
            .sources
            .get(name)
            .ok_or_else(|| ForgeError::Render(format!("Shader '{}' not found in registry", name)))?
            .clone();

        let compiled = self.compile_shader(&source, permutation)?;

        self.cache.insert(key, compiled.clone());
        Ok(compiled)
    }

    /// Compile a shader source into a wgpu::ShaderModule.
    fn compile_shader(
        &self,
        source: &ShaderSource,
        permutation: ShaderPermutationKey,
    ) -> ForgeResult<CompiledShader> {
        let full_source = if permutation.is_empty() {
            source.source.clone()
        } else {
            let defines = permutation.to_wgsl_defines();
            format!("{defines}\n{}", source.source)
        };

        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&source.label),
                source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Owned(full_source)),
            });

        debug!("Compiled shader '{}' (permutation: {:?})", source.label, permutation);

        Ok(CompiledShader {
            source: source.clone(),
            module: Arc::new(module),
        })
    }

    /// Start watching the shader directory for hot-reload changes.
    pub fn watch_directory(&mut self, dir: &Path) -> ForgeResult<()> {
        let (tx, rx): (Sender<PathBuf>, Receiver<PathBuf>) = crossbeam_channel::unbounded();

        let dir_path = dir.to_path_buf();
        let tx_clone = tx.clone();

        let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            match res {
                Ok(event) => {
                    if matches!(
                        event.kind,
                        EventKind::Modify(_) | EventKind::Create(_)
                    ) {
                        for path in event.paths {
                            if path.extension().is_some_and(|ext| ext == "wgsl") {
                                let _ = tx_clone.send(path);
                            }
                        }
                    }
                }
                Err(e) => {
                    warn!("File watcher error: {e}");
                }
            }
        })
        .map_err(|e| ForgeError::Render(format!("Failed to create file watcher: {e}")))?;

        watcher
            .watch(dir, RecursiveMode::Recursive)
            .map_err(|e| ForgeError::Render(format!("Failed to watch directory: {e}")))?;

        info!("Watching shader directory: {}", dir.display());

        self.watcher = Some(watcher);
        self.change_rx = Some(rx);
        self.watch_dir = Some(dir_path);

        Ok(())
    }

    /// Poll for shader changes and reload any modified shaders.
    /// Returns the list of shader names that were reloaded.
    pub fn poll_changes(&mut self) -> Vec<String> {
        let mut reloaded = Vec::new();

        let rx = match &self.change_rx {
            Some(rx) => rx.clone(),
            None => return reloaded,
        };

        while let Ok(path) = rx.try_recv() {
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();

            if name.is_empty() {
                continue;
            }

            match std::fs::read_to_string(&path) {
                Ok(source_text) => {
                    info!("Hot-reloading shader '{}'", name);
                    let shader_source = ShaderSource::from_file(path, source_text);
                    self.register(&name, shader_source);
                    reloaded.push(name);
                }
                Err(e) => {
                    error!("Failed to read changed shader {}: {e}", path.display());
                }
            }
        }

        reloaded
    }

    /// Returns the number of registered shader sources.
    pub fn shader_count(&self) -> usize {
        self.sources.len()
    }

    /// Returns the number of cached compiled modules.
    pub fn cache_count(&self) -> usize {
        self.cache.len()
    }

    /// Check if a shader is registered.
    pub fn contains(&self, name: &str) -> bool {
        self.sources.contains_key(name)
    }
}
