//! The vault's `Files` folder in Windows Explorer: a Cloud Files sync root per remembered account,
//! served by this process over the app's own store (`FinderVault`), so Explorer works whether or
//! not Bunkerli Photos is running. Started at sign-in (the Run key, or the MSIX startup task) and by
//! the app; one instance per Windows session.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    win::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("bunkerli_files serves Windows Explorer only");
}
