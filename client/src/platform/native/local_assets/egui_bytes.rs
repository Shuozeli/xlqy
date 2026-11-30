use std::io;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use bevy_egui::egui;
use egui::load::{Bytes, BytesLoadResult, BytesLoader, BytesPoll, LoadError};

use super::{AssetReference, PackageAssets};
use crate::package_assets::egui_cache::{CacheState, Lookup};

const WORKERS: usize = 2;
const QUEUED_JOBS: usize = 16;

struct Job {
    uri: String,
    ticket: u64,
    context: egui::Context,
}

pub struct PackageBytesLoader {
    cache: Arc<Mutex<CacheState>>,
    sender: mpsc::SyncSender<Job>,
}

impl PackageBytesLoader {
    pub const ID: &'static str = egui::generate_loader_id!(PackageBytesLoader);

    pub fn new(package: Arc<PackageAssets>) -> io::Result<Self> {
        let cache = Arc::new(Mutex::new(CacheState::default()));
        let (sender, receiver) = mpsc::sync_channel(QUEUED_JOBS);
        let receiver = Arc::new(Mutex::new(receiver));
        for index in 0..WORKERS {
            let cache = Arc::clone(&cache);
            let receiver = Arc::clone(&receiver);
            let package = Arc::clone(&package);
            thread::Builder::new()
                .name(format!("xlqy-egui-assets-{index}"))
                .spawn(move || worker(package, receiver, cache))?;
        }
        Ok(Self { cache, sender })
    }

    fn poll(&self, uri: &str) -> Option<BytesLoadResult> {
        let found = self
            .cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .lookup(uri)?;
        Some(match found {
            Lookup::Pending => Ok(BytesPoll::Pending { size: None }),
            Lookup::Ready(bytes, mime) => Ok(BytesPoll::Ready {
                size: None,
                bytes: Bytes::Shared(bytes),
                mime,
            }),
            Lookup::Failed(message) => Err(LoadError::Loading(message)),
        })
    }
}

impl BytesLoader for PackageBytesLoader {
    fn id(&self) -> &str {
        Self::ID
    }

    fn load(&self, ctx: &egui::Context, uri: &str) -> BytesLoadResult {
        if !uri.starts_with("xlqy://") {
            return Err(LoadError::NotSupported);
        }
        AssetReference::from_package_uri(uri)
            .map_err(|error| LoadError::Loading(error.to_string()))?;
        if let Some(result) = self.poll(uri) {
            return result;
        }
        let ticket = {
            let mut cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
            match cache.begin(uri) {
                Some(ticket) => ticket,
                None => {
                    ctx.request_repaint_after(Duration::from_millis(50));
                    return Ok(BytesPoll::Pending { size: None });
                }
            }
        };
        let job = Job {
            uri: uri.to_owned(),
            ticket,
            context: ctx.clone(),
        };
        match self.sender.try_send(job) {
            Ok(()) => Ok(BytesPoll::Pending { size: None }),
            Err(mpsc::TrySendError::Full(_)) => {
                self.cache
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .forget(uri);
                ctx.request_repaint_after(Duration::from_millis(50));
                Ok(BytesPoll::Pending { size: None })
            }
            Err(mpsc::TrySendError::Disconnected(_)) => {
                let message = "package asset workers stopped".to_owned();
                self.cache.lock().unwrap_or_else(|p| p.into_inner()).finish(
                    uri,
                    ticket,
                    Err(message.clone()),
                );
                Err(LoadError::Loading(message))
            }
        }
    }

    fn forget(&self, uri: &str) {
        self.cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .forget(uri);
    }

    fn forget_all(&self) {
        self.cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .forget_all();
    }

    fn byte_size(&self) -> usize {
        self.cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .byte_size()
    }

    fn has_pending(&self) -> bool {
        self.cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .has_pending()
    }
}

fn worker(
    package: Arc<PackageAssets>,
    receiver: Arc<Mutex<mpsc::Receiver<Job>>>,
    cache: Arc<Mutex<CacheState>>,
) {
    loop {
        let job = receiver.lock().unwrap_or_else(|p| p.into_inner()).recv();
        let Ok(job) = job else { return };
        let result = package
            .read_uri(&job.uri)
            .map(|bytes| {
                let mime = guess_mime(&bytes).map(str::to_owned);
                let bytes: Arc<[u8]> = bytes.into();
                (bytes, mime)
            })
            .map_err(|error| error.to_string());
        let repaint = cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .finish(&job.uri, job.ticket, result);
        if repaint {
            job.context.request_repaint();
        }
    }
}

fn guess_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(&b"WEBP"[..]) {
        Some("image/webp")
    } else {
        None
    }
}

/// Call once per egui context, after installing the standard image decoders.
pub fn register_egui_bytes_loader(
    context: &egui::Context,
    package: Arc<PackageAssets>,
) -> io::Result<()> {
    if context.is_loader_installed(PackageBytesLoader::ID) {
        return Ok(());
    }
    context.add_bytes_loader(Arc::new(PackageBytesLoader::new(package)?));
    Ok(())
}

#[cfg(test)]
#[path = "egui_bytes_tests.rs"]
mod tests;
