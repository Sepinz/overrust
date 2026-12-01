//! Content hash of a package: SHA-256 over its `.ovr` files and `overrust.toml`.

use crate::sha256::{Sha256, hex};

/// Whether a file (path with `/` separators, relative to the package root) is part of the
/// package's content.
pub fn is_package_file(path: &str) -> bool {
    path == "overrust.toml" || path.ends_with(".ovr")
}

/// `sha256-` plus the hex SHA-256 over, for each file sorted by path:
/// `path NUL decimal-length NUL bytes`.
pub fn content_hash(files: &[(String, Vec<u8>)]) -> String {
    let mut order: Vec<&(String, Vec<u8>)> = files.iter().collect();
    order.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut h = Sha256::new();
    for (path, bytes) in order {
        h.update(path.as_bytes());
        h.update(&[0]);
        h.update(bytes.len().to_string().as_bytes());
        h.update(&[0]);
        h.update(bytes);
    }
    format!("sha256-{}", hex(&h.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(p: &str, b: &str) -> (String, Vec<u8>) {
        (p.to_string(), b.as_bytes().to_vec())
    }

    #[test]
    fn package_files() {
        assert!(is_package_file("overrust.toml") && is_package_file("a/b.ovr"));
        assert!(
            !is_package_file("sub/overrust.toml")
                && !is_package_file("README.md")
                && !is_package_file("x.ovr.txt")
        );
    }

    #[test]
    fn order_independent_and_content_sensitive() {
        let a = [f("b.ovr", "2"), f("a.ovr", "1")];
        let b = [f("a.ovr", "1"), f("b.ovr", "2")];
        assert_eq!(content_hash(&a), content_hash(&b));
        assert!(content_hash(&a).starts_with("sha256-") && content_hash(&a).len() == 71);
        assert_ne!(
            content_hash(&a),
            content_hash(&[f("a.ovr", "1"), f("b.ovr", "3")])
        );
        // length framing: moving a byte between path and content changes the hash
        assert_ne!(
            content_hash(&[f("a.ovr", "1")]),
            content_hash(&[f("a.ov", "r1")])
        );
    }

    #[test]
    fn matches_the_documented_layout() {
        let want = crate::sha256::sha256(b"a.ovr\x001\x00x");
        assert_eq!(
            content_hash(&[f("a.ovr", "x")]),
            format!("sha256-{}", hex(&want))
        );
    }
}
