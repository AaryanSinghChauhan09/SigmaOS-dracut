// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-dracut: dracut component model.
//!
//! Dracut-style initramfs assembly: module dirs with files/
//! payloads and *.sh hooks, staging, ordering, and cpio packing
//! (see modules.rs).

#![forbid(unsafe_code)]

pub mod modules;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modules_module_present() {
        assert!(modules::DracutBuilder::new(None).is_ok());
    }
}
