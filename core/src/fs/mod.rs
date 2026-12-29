//! Files, on the blocking pool: tokio's own code.

// Of tokio's files, which stay as they are.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::undocumented_unsafe_blocks,
    clippy::missing_safety_doc,
    missing_docs,
    unused_imports
)]

use std::io;

use crate::blocking::spawn_blocking;

macro_rules! files {
    ($($(#[$cfg:meta])* $module:ident: $($name:ident),+;)*) => {$(
        $(#[$cfg])*
        #[rustfmt::skip]
        mod $module;
        $(#[$cfg])*
        pub use $module::{$($name),+};
    )*};
}
files! {
    canonicalize: canonicalize;
    copy: copy;
    create_dir: create_dir;
    create_dir_all: create_dir_all;
    dir_builder: DirBuilder;
    file: File;
    file_times: FileTimes;
    hard_link: hard_link;
    metadata: metadata;
    open_options: OpenOptions;
    read: read;
    read_dir: DirEntry, ReadDir, read_dir;
    read_link: read_link;
    read_to_string: read_to_string;
    remove_dir: remove_dir;
    remove_dir_all: remove_dir_all;
    remove_file: remove_file;
    rename: rename;
    set_permissions: set_permissions;
    #[cfg(unix)] symlink: symlink;
    #[cfg(windows)] symlink_dir: symlink_dir;
    #[cfg(windows)] symlink_file: symlink_file;
    symlink_metadata: symlink_metadata;
    try_exists: try_exists;
    write: write;
}

pub(crate) async fn asyncify<F, T>(f: F) -> io::Result<T>
where
    F: FnOnce() -> io::Result<T> + Send + 'static,
    T: Send + 'static,
{
    spawn_blocking(f).await?
}
