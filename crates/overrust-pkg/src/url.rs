//! Git URL policy: https, ssh and scp-like only, and nothing that could be read as an option.

/// Check a URL before it reaches `git`. `allow_file` is for tests only.
pub fn check(url: &str, allow_file: bool) -> Result<(), String> {
    let shown = redact(url);
    let bad = |why: &str| Err(format!("unsupported Git URL `{shown}`: {why}"));
    if url.is_empty() {
        return bad("it is empty");
    }
    if url.starts_with('-') {
        return bad("it starts with `-`");
    }
    if url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return bad("it contains whitespace, control characters or a backslash");
    }
    if url.contains("::") {
        return bad("transport helpers such as `ext::` are not allowed");
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://") {
        return bad("plain http is not allowed; use https://");
    }
    if lower.starts_with("file:") {
        return if allow_file && lower.starts_with("file://") && url.len() > 7 {
            Ok(())
        } else {
            bad("file URLs are not allowed; use a path dependency for local code")
        };
    }
    if let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("ssh://"))
    {
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        if let Some((user, _)) = host.rsplit_once('@')
            && (lower.starts_with("https://") || user.contains(':'))
        {
            return bad(
                "it contains credentials, which would be written to overrust.lock; \
                 use Git's credential helper or an SSH key instead",
            );
        }
        let host = host.rsplit('@').next().unwrap_or("");
        let host = host.split(':').next().unwrap_or("");
        if host.is_empty() || host.starts_with('-') {
            return bad("the host name is missing");
        }
        if path.trim_matches('/').is_empty() {
            return bad("the repository path is missing");
        }
        return Ok(());
    }
    if lower.contains("://") {
        return bad("only https://, ssh:// and git@host:path are supported");
    }
    // scp-like: user@host:path
    if let Some((left, path)) = url.split_once(':')
        && let Some((user, host)) = left.split_once('@')
    {
        let word = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        };
        if word(user) && word(host) && !host.starts_with('-') && !path.is_empty() {
            return Ok(());
        }
    }
    bad("use https://host/path, ssh://host/path or git@host:path")
}

/// The URL with any credentials replaced by `***`, for messages and the lockfile:
/// `https://user:token@host/x` becomes `https://***@host/x`; `ssh://git@host/x` and
/// `git@host:x` are unchanged.
pub fn redact(url: &str) -> String {
    let Some(i) = url.find("://") else {
        return url.to_string();
    };
    let rest = &url[i + 3..];
    let auth_end = rest.find('/').unwrap_or(rest.len());
    let Some(at) = rest[..auth_end].rfind('@') else {
        return url.to_string();
    };
    let user = &rest[..at];
    let https = url[..i].eq_ignore_ascii_case("https");
    if https || user.contains(':') {
        format!("{}://***{}", &url[..i], &rest[at..])
    } else {
        url.to_string()
    }
}

/// The identity of a repository: lowercase scheme and host, no trailing `/` or `.git`.
/// Expects a URL that passed [`check`].
pub fn normalize(url: &str) -> String {
    let (head, tail) = match url.find("://") {
        Some(i) => {
            let rest = &url[i + 3..];
            let (auth, path) = rest.find('/').map_or((rest, ""), |j| rest.split_at(j));
            (
                format!(
                    "{}://{}",
                    url[..i].to_ascii_lowercase(),
                    auth.to_ascii_lowercase()
                ),
                path,
            )
        }
        None => match url.split_once(':') {
            Some((l, p)) => (format!("{}:", l.to_ascii_lowercase()), p),
            None => (String::new(), url),
        },
    };
    let mut path = tail.trim_end_matches('/');
    path = path.strip_suffix(".git").unwrap_or(path);
    path = path.trim_end_matches('/');
    format!("{head}{path}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_supported_forms() {
        for u in [
            "https://github.com/x/y",
            "https://github.com/x/y.git",
            "ssh://git@host.example:2222/x/y",
            "git@github.com:x/y.git",
        ] {
            assert_eq!(check(u, false), Ok(()), "{u}");
        }
    }

    #[test]
    fn rejects_dangerous_forms() {
        for u in [
            "",
            "-oProxyCommand=x",
            "--upload-pack=x",
            "http://github.com/x/y",
            "ext::sh -c id",
            "ext::sh%20x",
            "file:///tmp/x",
            "https://host/a b",
            "https://host/a\nb",
            "https://",
            "https://host",
            "git://host/x",
            "ftp://host/x",
            "/local/path",
            "host:path",
            "-x@host:path",
            "git@-host:path",
            "https://host\\x",
        ] {
            assert!(check(u, false).is_err(), "{u:?}");
        }
        assert!(check("file:///tmp/x", true).is_ok());
        assert!(check("file:", true).is_err());
        assert!(check("http://h/x", true).is_err());
    }

    #[test]
    fn credentials_are_refused_and_never_shown() {
        for u in [
            "https://user:s3cr3t@github.com/x/y",
            "https://s3cr3t@github.com/x/y",
            "ssh://git:s3cr3t@host/x/y",
        ] {
            let e = check(u, false).unwrap_err();
            assert!(!e.contains("s3cr3t"), "{e}");
        }
        assert_eq!(redact("https://user:s3cr3t@h/x"), "https://***@h/x");
        assert_eq!(redact("https://tok@h/x"), "https://***@h/x");
        assert_eq!(redact("ssh://git@h/x"), "ssh://git@h/x");
        assert_eq!(redact("git@h:x/y"), "git@h:x/y");
        assert!(check("ssh://git@host.example/x/y", false).is_ok());
    }

    #[test]
    fn normalizes_identity() {
        assert_eq!(
            normalize("HTTPS://GitHub.com/X/Y.git/"),
            "https://github.com/X/Y"
        );
        assert_eq!(
            normalize("https://github.com/X/Y"),
            "https://github.com/X/Y"
        );
        assert_eq!(normalize("git@GitHub.com:x/y.git"), "git@github.com:x/y");
        assert_eq!(normalize("https://h/x//"), "https://h/x");
    }
}
