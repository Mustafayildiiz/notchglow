// SPDX-License-Identifier: MIT
//! UTF-16, NUL ile biten dize yardımcısı.

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
