//! poocha-core: terminal parser, grid, scrollback, and modes.
//! No I/O and no threads in this crate.

pub mod parser;
pub mod terminal;

/// Returns the crate version from Cargo metadata.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_not_empty() {
        assert!(!crate::version().is_empty());
    }
}
