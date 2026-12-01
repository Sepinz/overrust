//! Versions (`X.Y.Z` only) and caret-style requirements.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Version {
            major,
            minor,
            patch,
        }
    }

    /// Parse `1.2.3` or the tag form `v1.2.3`. Pre-release and build metadata are rejected.
    pub fn parse(s: &str) -> Result<Version, String> {
        let t = s.strip_prefix('v').unwrap_or(s);
        if t.contains(['-', '+']) {
            return Err(format!(
                "`{s}`: pre-release and build metadata are not supported; use a plain X.Y.Z version"
            ));
        }
        let nums = parse_parts(t, s)?;
        match nums[..] {
            [major, minor, patch] => Ok(Version {
                major,
                minor,
                patch,
            }),
            _ => Err(format!(
                "`{s}` is not a version; write it as X.Y.Z, for example 1.2.0"
            )),
        }
    }

    /// The compatibility key: versions with equal keys may be swapped for one another.
    pub fn compatible_key(&self) -> (u64, u64, u64) {
        match (self.major, self.minor) {
            (0, 0) => (0, 0, self.patch),
            (0, m) => (0, m, 0),
            (major, _) => (major, 0, 0),
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

fn parse_parts(t: &str, whole: &str) -> Result<Vec<u64>, String> {
    let mut out = Vec::new();
    for part in t.split('.') {
        let ok = !part.is_empty()
            && part.bytes().all(|b| b.is_ascii_digit())
            && (part.len() == 1 || !part.starts_with('0'));
        if !ok {
            return Err(format!(
                "`{whole}` is not a valid version: `{part}` must be a number without leading zeros"
            ));
        }
        out.push(
            part.parse::<u64>()
                .map_err(|_| format!("`{whole}`: `{part}` is too large"))?,
        );
    }
    if out.len() > 3 {
        return Err(format!(
            "`{whole}` has too many parts; use at most MAJOR.MINOR.PATCH"
        ));
    }
    Ok(out)
}

/// A requirement: `1`, `1.2`, `1.2.3` (caret semantics, like Cargo), `^1.2`, or `=1.2.3`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Req {
    min: Version,
    /// Number of components written (1 to 3); ignored when `exact`.
    parts: u8,
    exact: bool,
}

impl Req {
    pub fn parse(s: &str) -> Result<Req, String> {
        let (exact, body) = match (s.strip_prefix('='), s.strip_prefix('^')) {
            (Some(b), _) => (true, b),
            (_, Some(b)) => (false, b),
            _ => (false, s),
        };
        let body = body.trim();
        if body.starts_with(['>', '<', '~', '*'])
            || body.contains(['*', ',', ' '])
            || body.starts_with(['=', '^'])
        {
            return Err(format!(
                "`{s}`: only `1.2` (compatible with 1.2.0 up to 2.0.0), `^1.2` and `=1.2.3` are supported"
            ));
        }
        if body.contains(['-', '+']) {
            return Err(format!(
                "`{s}`: pre-release and build metadata are not supported"
            ));
        }
        let nums = parse_parts(body, s)?;
        let parts = nums.len() as u8;
        if exact && parts != 3 {
            return Err(format!(
                "`{s}`: an exact requirement needs all three parts, like `=1.2.3`"
            ));
        }
        let min = Version::new(
            nums[0],
            nums.get(1).copied().unwrap_or(0),
            nums.get(2).copied().unwrap_or(0),
        );
        if min.major == 0 && min.minor == 0 && parts < 3 {
            return Err(format!(
                "`{s}` is ambiguous; write at least `0.MINOR`, such as `0.1`"
            ));
        }
        Ok(Req { min, parts, exact })
    }

    pub fn minimum(&self) -> Version {
        self.min
    }

    pub fn compatible_key(&self) -> (u64, u64, u64) {
        self.min.compatible_key()
    }

    /// First version outside the range (exclusive upper bound); none when
    /// it would not fit in a `u64`.
    fn upper(&self) -> Option<Version> {
        let v = self.min;
        Some(match (v.major, v.minor, self.parts) {
            (0, 0, 1) => Version::new(1, 0, 0),
            (0, 0, 2) => Version::new(0, 1, 0),
            (0, 0, _) => Version::new(0, 0, v.patch.checked_add(1)?),
            (0, m, _) => Version::new(0, m.checked_add(1)?, 0),
            (m, _, _) => Version::new(m.checked_add(1)?, 0, 0),
        })
    }

    pub fn matches(&self, v: &Version) -> bool {
        if self.exact {
            *v == self.min
        } else {
            *v >= self.min
                && match self.upper() {
                    Some(u) => *v < u,
                    // The bound overflowed: the range is every version
                    // compatible with the minimum.
                    None => v.compatible_key() == self.min.compatible_key(),
                }
        }
    }
}

impl fmt::Display for Req {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = self.min;
        if self.exact {
            return write!(f, "={v}");
        }
        match self.parts {
            1 => write!(f, "^{}", v.major),
            2 => write!(f, "^{}.{}", v.major, v.minor),
            _ => write!(f, "^{v}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }
    fn r(s: &str) -> Req {
        Req::parse(s).unwrap()
    }

    #[test]
    fn parses_versions_and_tags() {
        assert_eq!(v("1.2.3"), Version::new(1, 2, 3));
        assert_eq!(v("v10.0.1"), Version::new(10, 0, 1));
        assert!(v("1.2.3") < v("1.10.0"));
        assert_eq!(v("1.2.3").to_string(), "1.2.3");
    }

    #[test]
    fn rejects_bad_versions() {
        assert!(
            Version::parse("1.2.3-rc1")
                .unwrap_err()
                .contains("pre-release")
        );
        assert!(
            Version::parse("1.2.3+b")
                .unwrap_err()
                .contains("build metadata")
        );
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "a.b.c",
            "1..3",
            "-1.0.0x",
            "99999999999999999999.0.0",
        ] {
            assert!(Version::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn largest_versions_do_not_overflow() {
        let m = u64::MAX;
        assert!(r(&format!("{m}")).matches(&v(&format!("{m}.5.5"))));
        assert!(r(&format!("0.{m}")).matches(&v(&format!("0.{m}.3"))));
        assert!(r(&format!("0.0.{m}")).matches(&v(&format!("0.0.{m}"))));
        assert!(!r(&format!("0.0.{m}")).matches(&v("0.1.0")));
    }

    #[test]
    fn caret_ranges() {
        let c = |req: &str, ver: &str| r(req).matches(&v(ver));
        assert!(c("1", "1.9.9") && !c("1", "2.0.0") && !c("1", "0.9.0"));
        assert!(
            c("1.2", "1.2.0") && c("1.2", "1.99.0") && !c("1.2", "1.1.9") && !c("1.2", "2.0.0")
        );
        assert!(c("0.3", "0.3.7") && !c("0.3", "0.4.0") && !c("0.3", "0.2.9"));
        assert!(c("0.0.4", "0.0.4") && !c("0.0.4", "0.0.5"));
        assert!(c("^1.2", "1.5.0") && c("=1.2.3", "1.2.3") && !c("=1.2.3", "1.2.4"));
        assert!(c("1.2.3", "1.4.0") && !c("1.2.3", "1.2.2"));
    }

    #[test]
    fn rejects_unsupported_requirements() {
        for bad in [
            ">=1.2", "~1.2", "*", "1.*", "1.2, <2", "=1.2", "0", "0.0", "==1.0.0", "^",
        ] {
            assert!(Req::parse(bad).is_err(), "{bad}");
        }
        assert!(Req::parse(">=1.2").unwrap_err().contains("only"));
        assert!(Req::parse("1.0.0-rc").unwrap_err().contains("pre-release"));
    }

    #[test]
    fn keys_and_minimum() {
        assert_eq!(r("1.2").minimum(), Version::new(1, 2, 0));
        assert_eq!(r("1.2").compatible_key(), r("1.9").compatible_key());
        assert_ne!(r("1.2").compatible_key(), r("2.0").compatible_key());
        assert_ne!(r("0.3").compatible_key(), r("0.4").compatible_key());
        assert_eq!(r("0.3.1").compatible_key(), r("0.3").compatible_key());
        assert_eq!(r("^1.2").to_string(), "^1.2");
        assert_eq!(r("=1.2.3").to_string(), "=1.2.3");
        assert_eq!(r("1").to_string(), "^1");
    }
}
