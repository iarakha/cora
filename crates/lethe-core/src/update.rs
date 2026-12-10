//! Comparing release versions for the manual update check (FR-SET-07).

/// "v1.2.3" or "1.2" as numbers; a pre-release suffix is ignored.
fn parts(version: &str) -> Option<[u64; 3]> {
    let core = version.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next()?;
    let mut out = [0; 3];
    let mut fields = core.split('.');
    for slot in &mut out {
        match fields.next() {
            Some(field) => *slot = field.parse().ok()?,
            None => break,
        }
    }
    fields.next().is_none().then_some(out)
}

/// `None` when either version cannot be read, so nothing is claimed about it.
pub fn is_newer(latest: &str, current: &str) -> Option<bool> {
    Some(parts(latest)? > parts(current)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_numerically_and_admits_not_knowing() {
        assert_eq!(is_newer("v0.0.10", "0.0.9"), Some(true));
        assert_eq!(is_newer("1.0", "1.0.0"), Some(false));
        assert_eq!(is_newer("0.0.1", "0.0.2"), Some(false));
        assert_eq!(is_newer("v2.0.0-beta.1", "1.9.9"), Some(true));
        assert_eq!(is_newer("nightly", "1.0.0"), None);
        assert_eq!(is_newer("1.2.3.4", "1.0.0"), None);
    }
}
