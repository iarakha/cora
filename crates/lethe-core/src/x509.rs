//! Reads what Site info shows about a DER certificate (FR-SEC-01): who it was issued to, who
//! issued it and when it is valid. The Security framework's accessors for these need a newer macOS
//! than Lethe supports. This only describes a certificate and never decides whether to trust it.

const SEQUENCE: u8 = 0x30;
const INTEGER: u8 = 0x02;
const VERSION: u8 = 0xA0;
const UTC_TIME: u8 = 0x17;
const GENERALIZED_TIME: u8 = 0x18;
const SET: u8 = 0x31;
const OID: u8 = 0x06;
const BOOLEAN: u8 = 0x01;
const OCTET_STRING: u8 = 0x04;
const BMP_STRING: u8 = 0x1E;
const EXTENSIONS: u8 = 0xA3;
const DNS_NAME: u8 = 0x82;
const IP_ADDRESS: u8 = 0x87;

const COMMON_NAME: &[u8] = &[0x55, 0x04, 0x03];
const ORGANIZATION: &[u8] = &[0x55, 0x04, 0x0A];
const SUBJECT_ALT_NAME: &[u8] = &[0x55, 0x1D, 0x11];

/// The facts Site info lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Certificate {
    /// Common name of the subject, or its organization.
    pub subject: Option<String>,
    /// Organization of the issuer, or its common name.
    pub issuer: Option<String>,
    /// Unix seconds.
    pub not_before: i64,
    pub not_after: i64,
    /// Host names and addresses the certificate covers.
    pub names: usize,
}

/// The next value in `data`: its tag, its content, and what follows it.
fn next(data: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = data.split_first()?;
    let (&first, mut rest) = rest.split_first()?;
    let length = if first < 0x80 {
        usize::from(first)
    } else {
        let count = usize::from(first & 0x7F);
        if count == 0 || count > 4 || count > rest.len() {
            return None;
        }
        let (bytes, after) = rest.split_at(count);
        rest = after;
        bytes
            .iter()
            .fold(0usize, |all, &b| (all << 8) | usize::from(b))
    };
    if length > rest.len() {
        return None;
    }
    let (content, after) = rest.split_at(length);
    Some((tag, content, after))
}

fn expect(data: &[u8], tag: u8) -> Option<(&[u8], &[u8])> {
    let (found, content, rest) = next(data)?;
    (found == tag).then_some((content, rest))
}

/// `None` when the certificate cannot be read.
pub fn describe(der: &[u8]) -> Option<Certificate> {
    let (certificate, _) = expect(der, SEQUENCE)?;
    let (mut tbs, _) = expect(certificate, SEQUENCE)?;
    // The version is left out of version 1 certificates.
    if let Some((_, rest)) = expect(tbs, VERSION) {
        tbs = rest;
    }
    let (_serial, tbs) = expect(tbs, INTEGER)?;
    let (_algorithm, tbs) = expect(tbs, SEQUENCE)?;
    let (issuer, tbs) = expect(tbs, SEQUENCE)?;
    let (dates, tbs) = expect(tbs, SEQUENCE)?;
    let (tag, from, rest) = next(dates)?;
    let not_before = time(tag, from)?;
    let (tag, until, _) = next(rest)?;
    let not_after = time(tag, until)?;
    let (subject, mut rest) = expect(tbs, SEQUENCE)?;
    // Public key and unique identifiers come before the extensions, which may be absent.
    let mut names = 0;
    while let Some((tag, content, after)) = next(rest) {
        if tag == EXTENSIONS {
            names = alternative_names(content).unwrap_or(0);
            break;
        }
        rest = after;
    }
    Some(Certificate {
        subject: attribute(subject, COMMON_NAME).or_else(|| attribute(subject, ORGANIZATION)),
        issuer: attribute(issuer, ORGANIZATION).or_else(|| attribute(issuer, COMMON_NAME)),
        not_before,
        not_after,
        names,
    })
}

/// The first value of an attribute in a distinguished name (a sequence of sets of pairs).
fn attribute(mut name: &[u8], wanted: &[u8]) -> Option<String> {
    while let Some((set, rest)) = expect(name, SET) {
        name = rest;
        let mut pairs = set;
        while let Some((pair, after)) = expect(pairs, SEQUENCE) {
            pairs = after;
            let (oid, value) = expect(pair, OID)?;
            if oid != wanted {
                continue;
            }
            let (tag, content, _) = next(value)?;
            let text = if tag == BMP_STRING {
                let units: Vec<u16> = content
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_be_bytes(*c))
                    .collect();
                String::from_utf16_lossy(&units)
            } else {
                String::from_utf8_lossy(content).into_owned()
            };
            let text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
            return (!text.is_empty()).then_some(text);
        }
    }
    None
}

fn alternative_names(extensions: &[u8]) -> Option<usize> {
    let (mut list, _) = expect(extensions, SEQUENCE)?;
    while let Some((extension, rest)) = expect(list, SEQUENCE) {
        list = rest;
        let (oid, mut value) = expect(extension, OID)?;
        if oid != SUBJECT_ALT_NAME {
            continue;
        }
        if let Some((_, after)) = expect(value, BOOLEAN) {
            value = after;
        }
        let (octets, _) = expect(value, OCTET_STRING)?;
        let (mut entries, _) = expect(octets, SEQUENCE)?;
        let mut count = 0;
        while let Some((tag, _, after)) = next(entries) {
            entries = after;
            count += usize::from(tag == DNS_NAME || tag == IP_ADDRESS);
        }
        return Some(count);
    }
    Some(0)
}

/// `YYMMDDHHMMSSZ` (UTCTime) or `YYYYMMDDHHMMSSZ` (GeneralizedTime).
fn time(tag: u8, content: &[u8]) -> Option<i64> {
    let digits = content.strip_suffix(b"Z")?;
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let number = |part: &[u8]| {
        part.iter()
            .fold(0i64, |all, &b| all * 10 + i64::from(b - b'0'))
    };
    let (year, rest) = match (tag, digits.len()) {
        (UTC_TIME, 12) => {
            let short = number(&digits[..2]);
            // RFC 5280: 50 and up belongs to the 1900s.
            (short + if short < 50 { 2000 } else { 1900 }, &digits[2..])
        }
        (GENERALIZED_TIME, 14) => (number(&digits[..4]), &digits[4..]),
        _ => return None,
    };
    let [month, day, hour, minute, second] = [0, 2, 4, 6, 8].map(|at| number(&rest[at..at + 2]));
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days_since_epoch(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// Days from 1970-01-01 to a date in the proleptic Gregorian calendar.
fn days_since_epoch(year: i64, month: i64, day: i64) -> i64 {
    // Count years from March, so the leap day is the last day of a year.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month = (month + 9) % 12;
    let day_of_year = (153 * month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Public test certificates only (shared with the platform crate's trust tests).
    const SELF_SIGNED: &[u8] = include_bytes!("../../lethe-platform-macos/fixtures/selfsigned.der");
    const EXPIRED_CERT: &[u8] = include_bytes!("../../lethe-platform-macos/fixtures/expired.der");

    #[test]
    fn dates_convert_across_leap_years_and_both_centuries() {
        assert_eq!(time(UTC_TIME, b"700101000000Z"), Some(0));
        assert_eq!(time(UTC_TIME, b"000301000000Z"), Some(951_868_800));
        assert_eq!(time(UTC_TIME, b"500101000000Z"), Some(-631_152_000));
        assert_eq!(
            time(GENERALIZED_TIME, b"20500101120000Z"),
            Some(2_524_651_200)
        );
        assert_eq!(time(UTC_TIME, b"7001010000Z"), None);
        assert_eq!(time(UTC_TIME, b"701301000000Z"), None);
    }

    #[test]
    fn fixture_certificates_are_described() {
        let certificate = describe(SELF_SIGNED).unwrap();
        assert_eq!(certificate.subject.as_deref(), Some("selfsigned.test"));
        assert!(certificate.issuer.is_some());
        // 2026-06-01 lies inside the self-signed fixture's validity, after the expired one.
        let june_2026 = 1_780_272_000;
        assert!(certificate.not_before <= june_2026 && june_2026 <= certificate.not_after);
        assert!(describe(EXPIRED_CERT).unwrap().not_after < june_2026);
    }

    #[test]
    fn broken_input_gives_nothing() {
        assert_eq!(describe(&[]), None);
        assert_eq!(describe(&[0x30, 0x84, 0xFF, 0xFF, 0xFF, 0xFF]), None);
        assert_eq!(describe(&SELF_SIGNED[..40]), None);
    }
}
