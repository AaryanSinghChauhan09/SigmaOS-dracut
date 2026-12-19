// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

use dracut::find_backend;

#[test]
fn find_backend_returns_none_for_nonexistent_binary() {
    // Arrange & Act & Assert
    assert!(find_backend("sigmaos-nonexistent-dracut-backend-xyz").is_none());
}
