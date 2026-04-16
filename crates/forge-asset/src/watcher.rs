//! File watching for hot-reload support.

use std::path::PathBuf;

use crossbeam_channel::{Receiver, Sender};
use notify::{self, RecommendedWatcher, RecursiveMode, Watcher};

/// An event describing a file change.
#[derive(Debug, Clone)]
pub struct FileChangeEvent {
    /// The path that changed (relative to the watch root if possible).
    pub path: PathBuf,
    /// The kind of change.
    pub kind: FileChangeKind,
}

/// Kinds of file changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileChangeKind {
    Created,
    Modified,
    Removed,
    Other,
}

/// Watches a directory tree for file changes and sends events over a channel.
pub struct FileWatcher {
    _watcher: RecommendedWatcher,
    receiver: Receiver<FileChangeEvent>,
    root: PathBuf,
}

impl FileWatcher {
    /// Create a new file watcher on the given root directory.
    pub fn new(root: PathBuf) -> Result<Self, notify::Error> {
        let (tx, rx): (Sender<FileChangeEvent>, Receiver<FileChangeEvent>) =
            crossbeam_channel::unbounded();

        let watch_root = root.clone();
        let mut watcher =
            notify::recommended_watcher(move |res: Result<notify::Event, notify::Error>| {
                match res {
                    Ok(event) => {
                        let kind = match event.kind {
                            notify::EventKind::Create(_) => FileChangeKind::Created,
                            notify::EventKind::Modify(_) => FileChangeKind::Modified,
                            notify::EventKind::Remove(_) => FileChangeKind::Removed,
                            _ => FileChangeKind::Other,
                        };

                        for path in event.paths {
                            // Try to make the path relative to the watch root
                            let rel_path = path
                                .strip_prefix(&watch_root)
                                .map(|p| p.to_path_buf())
                                .unwrap_or_else(|_| path.clone());

                            let _ = tx.send(FileChangeEvent {
                                path: rel_path,
                                kind,
                            });
                        }
                    }
                    Err(e) => {
                        tracing::warn!("File watcher error: {}", e);
                    }
                }
            })?;

        watcher.watch(&root, RecursiveMode::Recursive)?;

        Ok(Self {
            _watcher: watcher,
            receiver: rx,
            root,
        })
    }

    /// Poll for all pending file change events (non-blocking).
    pub fn poll_events(&self) -> Vec<FileChangeEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.receiver.try_recv() {
            events.push(event);
        }
        events
    }

    /// Returns the root directory being watched.
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_file_watcher_detects_changes() {
        let dir = std::env::temp_dir().join("forge_watcher_test");
        let _ = std::fs::create_dir_all(&dir);

        let watcher = FileWatcher::new(dir.clone()).unwrap();

        // Create a file
        let file_path = dir.join("test_watch.txt");
        let mut f = std::fs::File::create(&file_path).unwrap();
        f.write_all(b"hello").unwrap();
        drop(f);

        // Give the OS a moment to deliver the event
        std::thread::sleep(std::time::Duration::from_millis(200));

        let events = watcher.poll_events();
        // We should get at least one event (create or modify)
        // Note: exact event count varies by OS
        assert!(
            !events.is_empty(),
            "Expected at least one file change event"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
