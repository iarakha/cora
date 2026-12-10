//! Reads a server certificate: why it failed (FR-SEC-05, docs/03 §5.5a), and what Site info lists
//! about the page's certificate (FR-SEC-01). It only reports facts and never changes what WebKit
//! trusts: every check runs on a new `SecTrust` built from the connection's certificates, with
//! network fetching off (NFR-SEC-02).

use crate::cert_error::{CertDateProblem, CertReport};
use objc2::rc::Retained;
use objc2_core_foundation::{CFArray, CFDate, CFError, CFRetained, CFString, CFType};
use objc2_foundation::{NSError, NSURLErrorFailingURLPeerTrustErrorKey};
use objc2_security::{SecCertificate, SecPolicy, SecTrust};
use std::ptr::NonNull;

// Security framework result codes (`SecBase.h`).
const OK: isize = 0;
const NOT_TRUSTED: isize = -67843;
const HOST_NAME_MISMATCH: isize = -67602;
const EXPIRED: isize = -67818;
const NOT_VALID_YET: isize = -67819;

/// The report for a failed navigation, when its error carries the server's certificates.
pub(crate) fn report_from_error(error: &NSError, host: &str) -> Option<CertReport> {
    let info = error.userInfo();
    // SAFETY: reading a Foundation string constant.
    let key = unsafe { NSURLErrorFailingURLPeerTrustErrorKey };
    let value = info.objectForKey(key)?;
    // SAFETY: every object in `userInfo` is a valid CF-bridged object that `value` keeps alive;
    // `downcast_ref` then checks the CF type id before it is used as a `SecTrust`.
    let object: &CFType = unsafe { &*Retained::as_ptr(&value).cast::<CFType>() };
    let trust = object.downcast_ref::<SecTrust>()?;
    // SAFETY: `trust` is a valid, already evaluated trust object.
    let chain = unsafe { trust.certificate_chain() }?;
    // SAFETY: `SecTrustCopyCertificateChain` returns an array of `SecCertificate`.
    let chain: CFRetained<CFArray<SecCertificate>> = unsafe { CFRetained::cast_unchecked(chain) };
    let certificates: Vec<_> = (0..chain.len()).filter_map(|i| chain.get(i)).collect();
    inspect(&certificates, host, None)
}

/// What Site info shows about the certificate of the page being displayed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageCertificate {
    pub details: lethe_core::x509::Certificate,
    /// SHA-256 of the certificate, as colon-separated hex.
    pub fingerprint: String,
}

/// The server's own certificate (the first of the chain) in `trust`.
pub(crate) fn leaf_certificate(trust: &SecTrust) -> Option<PageCertificate> {
    // SAFETY: `trust` is the valid trust object of a loaded page.
    let chain = unsafe { trust.certificate_chain() }?;
    // SAFETY: `SecTrustCopyCertificateChain` returns an array of `SecCertificate`.
    let chain: CFRetained<CFArray<SecCertificate>> = unsafe { CFRetained::cast_unchecked(chain) };
    // SAFETY: a valid certificate reference.
    let der = unsafe { chain.get(0)?.data() };
    from_der(&der.to_vec())
}

fn from_der(der: &[u8]) -> Option<PageCertificate> {
    unsafe extern "C" {
        // CommonCrypto, part of libSystem.
        fn CC_SHA256(data: *const u8, len: u32, digest: *mut u8) -> *mut u8;
    }
    let details = lethe_core::x509::describe(der)?;
    let length = u32::try_from(der.len()).ok()?;
    let mut digest = [0u8; 32];
    // SAFETY: `der` holds `length` bytes and `digest` has the 32 bytes SHA-256 writes.
    unsafe { CC_SHA256(der.as_ptr(), length, digest.as_mut_ptr()) };
    let fingerprint = digest
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(":");
    Some(PageCertificate {
        details,
        fingerprint,
    })
}

/// `certificates` is the server's chain, leaf first. `at` fixes the evaluation date (tests).
fn inspect(
    certificates: &[CFRetained<SecCertificate>],
    host: &str,
    at: Option<&CFDate>,
) -> Option<CertReport> {
    let leaf = certificates.first()?;
    let anchor = certificates.last()?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let array = CFArray::from_retained_objects(certificates);

    // SAFETY: both policy constructors take no pointers other than a valid CFString.
    let basic = unsafe { SecPolicy::new_basic_x509() };
    // SAFETY: as above.
    let tls = unsafe { SecPolicy::new_ssl(true, Some(&CFString::from_str(host))) };

    // Against the Mac's own roots: is the issuer trusted?
    let issuer_trusted = match evaluate(&array, &basic, None, at) {
        Some(OK) => Some(true),
        Some(NOT_TRUSTED) => Some(false),
        _ => None,
    };
    // With the chain's own last certificate as anchor, trust is settled, so the next failure
    // reported is the date (basic policy) or the host name (TLS policy).
    let date = match evaluate(&array, &basic, Some(anchor), at) {
        Some(EXPIRED) => Some(CertDateProblem::Expired),
        Some(NOT_VALID_YET) => Some(CertDateProblem::NotValidYet),
        _ => None,
    };
    let name_mismatch = evaluate(&array, &tls, Some(anchor), at) == Some(HOST_NAME_MISMATCH);

    Some(CertReport {
        issuer_trusted,
        issuer: certificates.get(1).and_then(|c| summary(c)),
        name: summary(leaf),
        name_mismatch,
        date,
    })
}

fn summary(certificate: &SecCertificate) -> Option<String> {
    // SAFETY: `certificate` is a valid certificate reference.
    unsafe { certificate.subject_summary() }.map(|s| s.to_string())
}

/// Evaluate a fresh trust object; `Some(0)` is success, `None` means it could not be set up.
fn evaluate(
    certificates: &CFArray<SecCertificate>,
    policy: &SecPolicy,
    anchor: Option<&CFRetained<SecCertificate>>,
    at: Option<&CFDate>,
) -> Option<isize> {
    let mut raw: *mut SecTrust = std::ptr::null_mut();
    // SAFETY: the arguments are a certificate array and a policy, as the API expects, and `raw`
    // is a valid out pointer.
    let status = unsafe {
        SecTrust::create_with_certificates(
            certificates.as_ref(),
            Some(policy.as_ref()),
            NonNull::from(&mut raw),
        )
    };
    if status != 0 {
        return None;
    }
    // SAFETY: on success the call returned a retained trust object that we now own.
    let trust: CFRetained<SecTrust> = unsafe { CFRetained::from_raw(NonNull::new(raw)?) };
    // SAFETY: plain setters on a trust object we own.
    if unsafe { trust.set_network_fetch_allowed(false) } != 0 {
        return None;
    }
    if let Some(anchor) = anchor {
        let anchors = CFArray::from_retained_objects(std::slice::from_ref(anchor));
        // SAFETY: an array of certificates, which is what the API expects.
        let set = unsafe { trust.set_anchor_certificates(Some(anchors.as_opaque())) };
        // SAFETY: plain setter.
        let only = unsafe { trust.set_anchor_certificates_only(true) };
        if set != 0 || only != 0 {
            return None;
        }
    }
    if let Some(at) = at {
        // SAFETY: plain setter with a valid CFDate.
        if unsafe { trust.set_verify_date(at) } != 0 {
            return None;
        }
    }
    let mut error: *mut CFError = std::ptr::null_mut();
    // SAFETY: `error` is a valid out pointer.
    if unsafe { trust.evaluate_with_error(&mut error) } {
        return Some(OK);
    }
    // SAFETY: on failure the call returned a retained CFError that we now own.
    let error: CFRetained<CFError> = unsafe { CFRetained::from_raw(NonNull::new(error)?) };
    Some(error.code())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use objc2_core_foundation::CFData;

    // Public test certificates only; their private keys were never stored.
    const SELF_SIGNED: &[u8] = include_bytes!("../fixtures/selfsigned.der");
    const EXPIRED_CERT: &[u8] = include_bytes!("../fixtures/expired.der");

    fn chain(der: &[u8]) -> Vec<CFRetained<SecCertificate>> {
        let data = CFData::from_bytes(der);
        // SAFETY: valid CFData and the default allocator.
        vec![unsafe { SecCertificate::with_data(None, &data) }.unwrap()]
    }

    /// 2026-06-01, inside the self-signed fixture's validity, as CFAbsoluteTime.
    fn within_validity() -> CFRetained<CFDate> {
        CFDate::new(None, 801_964_800.0).unwrap()
    }

    #[test]
    fn self_signed_for_the_right_host_only_fails_on_the_issuer() {
        let at = within_validity();
        let report = inspect(&chain(SELF_SIGNED), "selfsigned.test", Some(&at)).unwrap();
        assert_eq!(report.issuer_trusted, Some(false));
        assert!(!report.name_mismatch);
        assert_eq!(report.date, None);
        assert_eq!(report.name.as_deref(), Some("selfsigned.test"));
        assert_eq!(report.issuer, None);
    }

    #[test]
    fn another_host_is_reported_as_a_name_mismatch() {
        let at = within_validity();
        let report = inspect(&chain(SELF_SIGNED), "example.com", Some(&at)).unwrap();
        assert!(report.name_mismatch);
        assert_eq!(report.issuer_trusted, Some(false));
    }

    #[test]
    fn an_old_certificate_is_reported_as_expired() {
        let at = within_validity();
        let report = inspect(&chain(EXPIRED_CERT), "expired.test", Some(&at)).unwrap();
        assert_eq!(report.date, Some(CertDateProblem::Expired));
    }

    #[test]
    fn site_info_facts_and_fingerprint() {
        let certificate = from_der(SELF_SIGNED).unwrap();
        assert_eq!(
            certificate.details.subject.as_deref(),
            Some("selfsigned.test")
        );
        assert_eq!(
            certificate.details.issuer.as_deref(),
            Some("selfsigned.test")
        );
        assert_eq!(certificate.details.names, 1);
        // `openssl x509 -fingerprint -sha256` for the same file.
        assert_eq!(
            certificate.fingerprint,
            "94:C0:6E:44:0B:35:26:91:75:51:0F:17:6D:C9:C5:FB:F7:6F:2F:B3:B8:A1:CC:1B:05:E2:06:03:C8:B0:C0:DB"
        );
        assert_eq!(from_der(b"not a certificate"), None);
    }

    #[test]
    fn no_certificates_give_no_report() {
        assert_eq!(inspect(&[], "example.com", None), None);
    }
}
