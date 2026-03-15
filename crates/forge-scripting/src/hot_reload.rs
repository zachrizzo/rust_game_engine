//! Script hot-reloading via file system watching.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender};
use notify::{RecommendedWatcher, RecursiveMode, Watcher, Event, EventKind};
use tracing;

/// A message indicating a script file has changed.
#[derive(Debug, Clone)]
pub struct ScriptChanged {
    pub path: PathBuf,
}

/// Watches a directory for .rhai file changes and sends notifications.
pub struct ScriptWatcher {
    _watcher: RecommendedWatcher,
    pub receiver: Receiver<ScriptChanged>,
}

impl ScriptWatcher {
    /// Creates a new ScriptWatcher that monitors the given directory.
    pub fn new(watch_dir: &Path) -> Result<Self, notify::Error> {
        let (tx, rx): (Sender<ScriptChanged>, Receiver<ScriptChanged>) =
            crossbeam_channel::unbounded();

        let tx = Arc::new(tx);
        let tx_clone = tx.clone();

        let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            match res {
                Ok(event) => {
                    if matches!(
                        event.kind,
                        EventKind::Modify(_) | EventKind::Create(_)
                    ) {
                        for path in event.paths {
                            if path.extension().is_some_and(|ext| ext == "rhai") {
                                tracing::info!(?path, "Script file changed");
                                let _ = tx_clone.send(ScriptChanged { path });
                            }
                        }
                    }
                }
                Err(e) => {
                    tracing::error!("File watcher error: {}", e);
                }
            }
        })?;

        watcher.watch(watch_dir, RecursiveMode::Recursive)?;

        Ok(Self {
            _watcher: watcher,
            receiver: rx,
        })
    }

    /// Drains all pending change notifications.
    pub fn drain_changes(&self) -> Vec<ScriptChanged> {
        let mut changes = Vec::new();
        while let Ok(change) = self.receiver.try_recv() {
            changes.push(change);
        }
        changes
    }
}
