use crate::ParseError::{self, InvalidField, MissingField, UnsupportedDigitalLink};
use core::fmt;

const MAX_DOMAIN: usize = 253;
const GTIN_LEN: usize = 14;
const MAX_QUALIFIER: usize = 20;
const EXPIRY_LEN: usize = 6;
// A qualifier byte can expand to a three-byte percent escape.
const MAX_URI_LEN: usize = "https://".len()
    + MAX_DOMAIN
    + "/01/".len()
    + GTIN_LEN
    + 2 * ("/10/".len() + 3 * MAX_QUALIFIER)
    + "?17=".len()
    + EXPIRY_LEN;

/// A retail subset of [GS1 Digital Link URI Syntax 1.7](https://ref.gs1.org/standards/digital-link/uri-syntax/1.7.0/).
///
/// Supports uncompressed HTTPS links with a DNS host, GTIN (01), optional
/// lot (10), serial (21) and expiry (17). Checks syntax locally without
/// resolving the link or establishing product ownership. Use the URI as
/// ordinary QR text, without a first-position FNC1.
///
/// ```
/// use qrcode_parse::gs1::DigitalLink;
/// let link = DigitalLink::new("example.com", "09520123456788", Some("A/B"), None, Some("271231"))?;
/// let uri = link.to_string();
/// assert_eq!(uri, "https://example.com/01/09520123456788/10/A%2FB?17=271231");
/// assert_eq!(DigitalLink::parse(&uri)?, link);
/// # Ok::<(), qrcode_parse::ParseError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigitalLink<'a> {
    domain: &'a str,
    gtin: &'a str,
    lot: Option<Qualifier>,
    serial: Option<Qualifier>,
    expiry: Option<&'a str>,
}

impl<'a> DigitalLink<'a> {
    /// Builds a link from the host name and unescaped field values.
    /// Use `to_string()` to emit the URI with escaped path components.
    ///
    /// # Errors
    ///
    /// Returns a field error for an invalid domain, GTIN, qualifier or date.
    pub fn new(
        domain: &'a str,
        gtin: &'a str,
        lot: Option<&str>,
        serial: Option<&str>,
        expiry: Option<&'a str>,
    ) -> Result<Self, ParseError> {
        let lot = lot.map(|s| Qualifier::new("10", s, false)).transpose()?;
        let serial = serial.map(|s| Qualifier::new("21", s, false)).transpose()?;
        Self { domain, gtin, lot, serial, expiry }.checked()
    }

    /// Parses a retail link, decoding each path value exactly once.
    /// The domain, GTIN and date are borrowed. Both qualifiers fit inline,
    /// so parsing needs no heap allocation even for percent-escaped values.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError::UnsupportedDigitalLink`] for unsupported forms
    /// or fields. Rejects duplicate, out-of-order or invalid field values.
    pub fn parse(uri: &'a str) -> Result<Self, ParseError> {
        if uri.len() > MAX_URI_LEN {
            return Err(UnsupportedDigitalLink);
        }
        let rest = uri.strip_prefix("https://").ok_or(UnsupportedDigitalLink)?;
        if rest.contains('#') {
            return Err(UnsupportedDigitalLink);
        }
        let (path, query) = rest.split_once('?').map_or((rest, None), |(path, query)| (path, Some(query)));
        let (domain, path) = path.split_once('/').ok_or(MissingField("01"))?;
        let mut parts = path.split('/');
        match parts.next() {
            Some("01") => {}
            Some("" | "10" | "21" | "17") | None => return Err(MissingField("01")),
            _ => return Err(UnsupportedDigitalLink),
        }
        let gtin = parts.next().ok_or(MissingField("01"))?;
        let mut lot = None;
        let mut serial = None;
        while let Some(ai) = parts.next() {
            let (field, slot) = match ai {
                "10" if lot.is_none() && serial.is_some() => {
                    return Err(InvalidField { field: "10", reason: "must precede 21" });
                }
                "10" => ("10", &mut lot),
                "21" => ("21", &mut serial),
                "01" => return Err(InvalidField { field: "01", reason: "duplicate key" }),
                "17" => return Err(InvalidField { field: "17", reason: "expected a query parameter" }),
                _ => return Err(UnsupportedDigitalLink),
            };
            if slot.is_some() {
                return Err(InvalidField { field, reason: "duplicate qualifier" });
            }
            *slot = Some(Qualifier::new(field, parts.next().ok_or(MissingField(field))?, true)?);
        }
        let mut expiry = None;
        if let Some(query) = query {
            for pair in query.split('&') {
                let Some(value) = pair.strip_prefix("17=") else {
                    let field = match pair.split('=').next() {
                        Some("01") => "01",
                        Some("10") => "10",
                        Some("21") => "21",
                        Some("17") => return Err(InvalidField { field: "17", reason: "expected a value" }),
                        _ => return Err(UnsupportedDigitalLink),
                    };
                    return Err(InvalidField { field, reason: "expected a path segment" });
                };
                if expiry.replace(value).is_some() {
                    return Err(InvalidField { field: "17", reason: "duplicate expiry" });
                }
            }
        }
        Self { domain, gtin, lot, serial, expiry }.checked()
    }

    fn checked(self) -> Result<Self, ParseError> {
        if self.domain.len() > MAX_DOMAIN
            || self.domain.split('.').any(|label| {
                !(1..=63).contains(&label.len())
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
        {
            return Err(InvalidField { field: "domain", reason: "expected an ASCII DNS host" });
        }
        if self.gtin.len() != GTIN_LEN || !self.gtin.bytes().all(|c| c.is_ascii_digit()) {
            return Err(InvalidField { field: "01", reason: "expected 14 GTIN digits" });
        }
        let sum: u16 =
            self.gtin.bytes().enumerate().map(|(i, c)| u16::from(c - b'0') * if i % 2 == 0 { 3 } else { 1 }).sum();
        if !sum.is_multiple_of(10) {
            return Err(InvalidField { field: "01", reason: "incorrect GTIN check digit" });
        }
        if let Some(date) = self.expiry
            && !valid_expiry(date.as_bytes())
        {
            return Err(InvalidField { field: "17", reason: "expected a YYMMDD date (day 00 allowed)" });
        }
        Ok(self)
    }

    /// DNS host without scheme or path.
    #[must_use]
    pub fn domain(&self) -> &str {
        self.domain
    }

    /// Fourteen-digit GTIN, including leading zeros.
    #[must_use]
    pub fn gtin(&self) -> &str {
        self.gtin
    }

    /// Unescaped batch or lot number.
    #[must_use]
    pub fn lot(&self) -> Option<&str> {
        self.lot.as_ref().map(Qualifier::as_str)
    }

    /// Unescaped serial number.
    #[must_use]
    pub fn serial(&self) -> Option<&str> {
        self.serial.as_ref().map(Qualifier::as_str)
    }

    /// Six-digit expiry date as supplied, including a possible day of 00.
    #[must_use]
    pub fn expiry(&self) -> Option<&str> {
        self.expiry
    }
}

fn valid_expiry(date: &[u8]) -> bool {
    if date.len() != EXPIRY_LEN || !date.iter().all(u8::is_ascii_digit) {
        return false;
    }
    let pair = |i: usize| (date[i] - b'0') * 10 + (date[i + 1] - b'0');
    let days = match pair(2) {
        2 if pair(0).is_multiple_of(4) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return false,
    };
    pair(4) <= days
}

fn literal(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.' | b'_')
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Qualifier {
    bytes: [u8; MAX_QUALIFIER],
    len: u8,
}

impl Qualifier {
    fn new(field: &'static str, value: &str, escaped: bool) -> Result<Self, ParseError> {
        let invalid = InvalidField { field, reason: "expected 1 to 20 GS1 X characters" };
        if value.is_empty() || value.len() > 3 * MAX_QUALIFIER {
            return Err(invalid);
        }
        let mut bytes = [0; MAX_QUALIFIER];
        let mut len = 0;
        let mut input = value.bytes();
        while let Some(mut c) = input.next() {
            if len == MAX_QUALIFIER {
                return Err(invalid);
            }
            if !literal(c) {
                if escaped {
                    if c != b'%' {
                        return Err(InvalidField { field, reason: "invalid URI path character" });
                    }
                    let mut hex = || {
                        input
                            .next()
                            .and_then(|b| char::from(b).to_digit(16))
                            .ok_or(InvalidField { field, reason: "invalid percent escape" })
                    };
                    c = (hex()? * 16 + hex()?) as u8;
                }
                if !(c.is_ascii_alphanumeric() || b"!\"%&'()*+,-./:;<=>?_".contains(&c)) {
                    return Err(invalid);
                }
            }
            bytes[len] = c;
            len += 1;
        }
        // URL consumers normalize these segments away, even if escaped.
        if matches!(&bytes[..len], b"." | b"..") {
            return Err(UnsupportedDigitalLink);
        }
        Ok(Self { bytes, len: len as u8 })
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len as usize]).expect("GS1 X is ASCII")
    }
}

impl fmt::Display for DigitalLink<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // One write lets String size its allocation for the complete URI.
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let mut out = [0; MAX_URI_LEN];
        let mut len = 0;
        let mut append = |bytes: &[u8]| {
            out[len..len + bytes.len()].copy_from_slice(bytes);
            len += bytes.len();
        };
        append(b"https://");
        append(self.domain.as_bytes());
        append(b"/01/");
        append(self.gtin.as_bytes());
        for (prefix, value) in [(b"/10/", &self.lot), (b"/21/", &self.serial)] {
            if let Some(value) = value {
                append(prefix);
                for &c in &value.bytes[..value.len as usize] {
                    if literal(c) {
                        append(&[c]);
                    } else {
                        append(&[b'%', HEX[(c >> 4) as usize], HEX[(c & 15) as usize]]);
                    }
                }
            }
        }
        if let Some(date) = self.expiry {
            append(b"?17=");
            append(date.as_bytes());
        }
        f.write_str(core::str::from_utf8(&out[..len]).map_err(|_| fmt::Error)?)
    }
}
