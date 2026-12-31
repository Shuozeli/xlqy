//! The system's own file choosers. They run on a thread of their own: a
//! modal dialog opened from inside a game update would re-enter the window
//! event loop.

fn run(work: impl FnOnce() + Send + 'static) {
    let started = std::thread::Builder::new()
        .name("xlqy-file-dialog".into())
        .spawn(work);
    if let Err(error) = started {
        eprintln!("file dialog: {error}");
    }
}

/// Let the player choose a file; nothing happens when they cancel.
pub(crate) fn open(extension: &'static str, chosen: impl FnOnce(Vec<u8>) + Send + 'static) {
    run(move || {
        let file = rfd::FileDialog::new()
            .add_filter(extension, &[extension, "txt"])
            .pick_file();
        match file.map(std::fs::read) {
            Some(Ok(bytes)) => chosen(bytes),
            Some(Err(error)) => eprintln!("file dialog: {error}"),
            None => {}
        }
    });
}

/// Let the player choose where to write `bytes`.
pub(crate) fn save(
    name: &'static str,
    bytes: Vec<u8>,
    done: impl FnOnce(std::io::Result<()>) + Send + 'static,
) {
    run(move || {
        if let Some(path) = rfd::FileDialog::new().set_file_name(name).save_file() {
            done(std::fs::write(path, bytes));
        }
    });
}
