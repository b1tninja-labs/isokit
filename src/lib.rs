//! Read-only, sans-I/O reader for ISO 9660 / ECMA-119 volumes: volume descriptors, directories, Joliet, Rock Ridge and El Torito

/// The name of this crate, as Cargo knows it.
#[must_use]
pub const fn name() -> &'static str {
    env!("CARGO_PKG_NAME")
}

#[cfg(test)]
mod tests {
    #[test]
    fn name_is_the_package_name() {
        assert_eq!(super::name(), "isokit");
    }
}
