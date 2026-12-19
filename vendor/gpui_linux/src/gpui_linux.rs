#![cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux;
pub mod asks;

pub use linux::current_platform;
