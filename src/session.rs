use crate::error::FurError;
use crate::response_parser::{sanitize, GopherMap, GopherResponse, ItemType, MenuItem, TextFile};
use std::fmt;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{timeout_at, Instant};

const DEFAULT_PORT: u16 = 70;
/// Time allowed for one whole request: connect, send, and read to the end.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// How long to wait for more data once the response ends with the "."
/// terminator. Some servers send it and then keep the connection open.
const TERMINATOR_GRACE: Duration = Duration::from_secs(1);
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// The address of one gopher resource.
#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub hostname: String,
    pub port: u16,
    /// The selector, without the line ending. For a search this includes the
    /// tab and the query.
    pub selector: String,
    pub item_type: ItemType,
    /// The selector came from Latin-1 bytes and must be sent back as Latin-1
    /// so the server sees the bytes it advertised.
    pub latin1: bool,
}

impl Location {
    /// Parse `gopher://host[:port][/<type><selector>]`. The scheme may be left
    /// out. With no path, the address is the server's root menu.
    pub fn parse(input: &str) -> Result<Location, FurError> {
        let invalid = || FurError::InvalidUrl(input.to_string());
        // Only a leading run of letters and digits is a scheme; "://" may
        // also appear inside a selector.
        let rest = match input.find("://") {
            Some(i) if i > 0 && input[..i].chars().all(|c| c.is_ascii_alphanumeric()) => {
                if !input[..i].eq_ignore_ascii_case("gopher") {
                    return Err(invalid());
                }
                &input[i + 3..]
            }
            _ => input,
        };
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i + 1..]),
            None => (rest, ""),
        };
        let (hostname, port) = if let Some(bracketed) = authority.strip_prefix('[') {
            // An IPv6 literal: [::1] or [::1]:70
            let end = bracketed.find(']').ok_or_else(invalid)?;
            let port = match &bracketed[end + 1..] {
                "" => None,
                after => Some(after.strip_prefix(':').ok_or_else(invalid)?),
            };
            (&bracketed[..end], port)
        } else {
            match authority.rfind(':') {
                Some(i) => (&authority[..i], Some(&authority[i + 1..])),
                None => (authority, None),
            }
        };
        let port = match port {
            Some(port) => port.parse::<u16>().map_err(|_| invalid())?,
            None => DEFAULT_PORT,
        };
        if hostname.is_empty()
            || hostname.contains(char::is_whitespace)
            || (hostname.contains(':') && !authority.starts_with('['))
        {
            return Err(invalid());
        }
        let (path, latin1) = decode(percent_decode(path));
        let mut chars = path.chars();
        let (item_type, selector) = match chars.next() {
            Some(code) => (ItemType::from_code(code), chars.as_str().to_string()),
            None => (ItemType::GopherMap, String::new()),
        };
        if !item_type.is_fetchable() {
            return Err(FurError::Unsupported(item_type));
        }
        Ok(Location {
            hostname: hostname.to_string(),
            port,
            selector,
            item_type,
            latin1,
        })
    }

    /// If this is a link to something outside gopher (an `h` item whose
    /// selector is `URL:...`), the address it points to, safe to print.
    pub fn external_url(&self) -> Option<String> {
        if self.item_type != ItemType::Html {
            return None;
        }
        self.selector
            .strip_prefix("URL:")
            .or_else(|| self.selector.strip_prefix("/URL:"))
            .map(sanitize)
    }

    /// The bytes to send to the server for this location.
    fn request_bytes(&self) -> Vec<u8> {
        let mut bytes: Vec<u8> = if self.latin1 {
            self.selector
                .chars()
                .map(|c| if (c as u32) <= 0xff { c as u8 } else { b'?' })
                .collect()
        } else {
            self.selector.as_bytes().to_vec()
        };
        bytes.extend_from_slice(b"\r\n");
        bytes
    }
}

/// The hostname and selector come from the server, so they are sanitized
/// before being shown.
impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hostname = sanitize(&self.hostname);
        if hostname.contains(':') {
            write!(f, "[{}]:{} ", hostname, self.port)?;
        } else {
            write!(f, "{}:{} ", hostname, self.port)?;
        }
        if self.selector.is_empty() {
            write!(f, "/")
        } else {
            write!(f, "{}", sanitize(&self.selector).replace('\t', " ? "))
        }
    }
}

fn percent_decode(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = input
                .get(i + 1..i + 3)
                .filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            if let Some(byte) = hex {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

/// Decode bytes as UTF-8, falling back to Latin-1, since much of gopherspace
/// predates UTF-8. Returns the text and whether the fallback was used.
fn decode(bytes: Vec<u8>) -> (String, bool) {
    match String::from_utf8(bytes) {
        Ok(text) => (text, false),
        Err(e) => (e.into_bytes().iter().map(|&byte| byte as char).collect(), true),
    }
}

/// What the browser is currently showing.
pub enum Page {
    Menu(GopherMap),
    Text(TextFile),
}

/// The result of opening a menu item.
pub enum Outcome {
    /// The session now shows a new page.
    Loaded,
    /// The item is a link to something outside gopher; the page is unchanged.
    External(String),
}

/// Represents a browsing session, complete with history.
pub struct Session {
    /// The current location of the browser
    location: Location,
    /// Stack of locations that have been visited
    history: Vec<Location>,
    /// The page at the current location
    page: Page,
    /// Whether the current page was Latin-1, and so are its selectors
    page_latin1: bool,
}

impl Session {
    pub async fn new(location: Location) -> Result<Session, FurError> {
        let (page, page_latin1) = fetch(&location).await?;
        Ok(Session {
            location,
            history: Vec::new(),
            page,
            page_latin1,
        })
    }

    pub fn location(&self) -> &Location {
        &self.location
    }

    pub fn render(&self) -> String {
        match &self.page {
            Page::Menu(menu) => menu.render(),
            Page::Text(text) => text.render(),
        }
    }

    /// The menu item with the given number on the current page.
    pub fn item(&self, selection: usize) -> Result<MenuItem, FurError> {
        match &self.page {
            Page::Menu(menu) => menu.select_option(selection).cloned(),
            Page::Text(_) => None,
        }
        .ok_or(FurError::InvalidSelection(selection))
    }

    /// Browse to a menu item. `query` is the search text for a search item.
    /// If anything fails, the session stays on the current page.
    pub async fn open(
        &mut self,
        item: &MenuItem,
        query: Option<&str>,
    ) -> Result<Outcome, FurError> {
        let mut selector = item.selector.clone();
        if let Some(query) = query {
            selector.push('\t');
            selector.push_str(query);
        }
        let target = Location {
            hostname: item.hostname.clone(),
            port: item.port,
            selector,
            item_type: item.item_type,
            latin1: self.page_latin1,
        };
        if let Some(url) = target.external_url() {
            return Ok(Outcome::External(url));
        }
        if !target.item_type.is_fetchable() {
            return Err(FurError::Unsupported(target.item_type));
        }
        let (page, page_latin1) = fetch(&target).await?;
        self.history
            .push(std::mem::replace(&mut self.location, target));
        self.page = page;
        self.page_latin1 = page_latin1;
        Ok(Outcome::Loaded)
    }

    pub async fn go_back(&mut self) -> Result<(), FurError> {
        let target = self.history.last().ok_or(FurError::NoHistory)?.clone();
        let (page, page_latin1) = fetch(&target).await?;
        self.history.pop();
        self.location = target;
        self.page = page;
        self.page_latin1 = page_latin1;
        Ok(())
    }
}

/// Fetch and parse a location. Also returns whether the page was Latin-1.
async fn fetch(location: &Location) -> Result<(Page, bool), FurError> {
    if location.selector.contains(['\r', '\n']) {
        return Err(FurError::InvalidSelector);
    }
    let (body, latin1) = decode(request(location).await?);
    let page = if location.item_type.is_text() {
        Page::Text(TextFile::parse(&body))
    } else {
        Page::Menu(GopherMap::parse(&body))
    };
    Ok((page, latin1))
}

async fn request(location: &Location) -> Result<Vec<u8>, FurError> {
    let deadline = Instant::now() + REQUEST_TIMEOUT;
    let mut stream = timeout_at(deadline, async {
        let mut stream = TcpStream::connect((location.hostname.as_str(), location.port)).await?;
        stream.write_all(&location.request_bytes()).await?;
        Ok::<_, FurError>(stream)
    })
    .await
    .map_err(|_| FurError::Timeout)??;

    // The server normally closes the connection when it is done. If it stalls
    // or the connection breaks after some data arrived, show what we have.
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let wait_until = if ends_with_terminator(&buf) {
            deadline.min(Instant::now() + TERMINATOR_GRACE)
        } else {
            deadline
        };
        match timeout_at(wait_until, stream.read(&mut chunk)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.len() > MAX_RESPONSE_BYTES {
                    return Err(FurError::TooLarge);
                }
            }
            Ok(Err(e)) if buf.is_empty() => return Err(e.into()),
            Err(_) if buf.is_empty() => return Err(FurError::Timeout),
            Ok(Err(_)) | Err(_) => break,
        }
    }
    Ok(buf)
}

/// Whether the response so far ends with a line holding only ".".
fn ends_with_terminator(buf: &[u8]) -> bool {
    buf == b".\r\n" || buf == b".\n" || buf.ends_with(b"\n.\r\n") || buf.ends_with(b"\n.\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bare_host_as_root_menu() {
        let location = Location::parse("gopher.example.org").unwrap();
        assert_eq!(location.hostname, "gopher.example.org");
        assert_eq!(location.port, 70);
        assert_eq!(location.selector, "");
        assert_eq!(location.item_type, ItemType::GopherMap);
    }

    #[test]
    fn parses_full_url() {
        let location = Location::parse("gopher://example.org:7070/0/docs/read%20me.txt").unwrap();
        assert_eq!(location.hostname, "example.org");
        assert_eq!(location.port, 7070);
        assert_eq!(location.selector, "/docs/read me.txt");
        assert_eq!(location.item_type, ItemType::TextFile);
        assert!(!location.latin1);
    }

    #[test]
    fn parses_root_with_trailing_slash() {
        let location = Location::parse("gopher://example.org/").unwrap();
        assert_eq!(location.selector, "");
        assert_eq!(location.item_type, ItemType::GopherMap);
    }

    #[test]
    fn parses_search_url_with_query() {
        let location = Location::parse("gopher://example.org/7/search%09rust").unwrap();
        assert_eq!(location.selector, "/search\trust");
        assert_eq!(location.item_type, ItemType::Search);
    }

    #[test]
    fn parses_ipv6_literals() {
        let location = Location::parse("gopher://[::1]/").unwrap();
        assert_eq!(location.hostname, "::1");
        assert_eq!(location.port, 70);
        let location = Location::parse("[2001:db8::1]:7070/0/a").unwrap();
        assert_eq!(location.hostname, "2001:db8::1");
        assert_eq!(location.port, 7070);
        assert_eq!(location.selector, "/a");
        assert_eq!(location.to_string(), "[2001:db8::1]:7070 /a");
    }

    #[test]
    fn scheme_marker_inside_a_selector_is_not_a_scheme() {
        let location = Location::parse("example.org:7070/1/a://b").unwrap();
        assert_eq!(location.hostname, "example.org");
        assert_eq!(location.selector, "/a://b");
        let location = Location::parse("example.org/hURL:http://example.com/").unwrap();
        assert_eq!(
            location.external_url().as_deref(),
            Some("http://example.com/")
        );
    }

    #[test]
    fn rejects_bad_addresses() {
        assert!(Location::parse("http://example.org").is_err());
        assert!(Location::parse("gopher://example.org:notaport").is_err());
        assert!(Location::parse("gopher://:70").is_err());
        assert!(Location::parse("").is_err());
        assert!(Location::parse("gopher://example.org/9/file.bin").is_err());
        assert!(Location::parse("::1").is_err());
        assert!(Location::parse("gopher://[::1").is_err());
        assert!(Location::parse("gopher://[::1]70").is_err());
    }

    #[test]
    fn decodes_latin1_when_not_utf8() {
        assert_eq!(
            decode(vec![b'c', b'a', b'f', 0xe9]),
            ("café".to_string(), true)
        );
        assert_eq!(
            decode("café".as_bytes().to_vec()),
            ("café".to_string(), false)
        );
    }

    #[test]
    fn latin1_selectors_are_sent_back_as_the_same_bytes() {
        let location = Location::parse("gopher://example.org/1/caf%E9").unwrap();
        assert_eq!(location.selector, "/café");
        assert!(location.latin1);
        assert_eq!(location.request_bytes(), b"/caf\xe9\r\n");

        let location = Location::parse("gopher://example.org/1/caf%C3%A9").unwrap();
        assert_eq!(location.selector, "/café");
        assert_eq!(location.request_bytes(), b"/caf\xc3\xa9\r\n");
    }

    #[test]
    fn display_and_external_url_drop_control_characters() {
        let location = Location {
            hostname: "example.org\x1b[2J".to_string(),
            port: 70,
            selector: "/a\x1b]0;title\x07b".to_string(),
            item_type: ItemType::GopherMap,
            latin1: false,
        };
        assert_eq!(location.to_string(), "example.org[2J:70 /a]0;titleb");

        let link = Location {
            selector: "URL:http://example.com/\x1b[2Jx".to_string(),
            item_type: ItemType::Html,
            ..location
        };
        assert_eq!(
            link.external_url().as_deref(),
            Some("http://example.com/[2Jx")
        );
    }

    #[test]
    fn external_url_only_applies_to_html_items() {
        let location = Location::parse("gopher://example.org/0URL:http://example.com/").unwrap();
        assert_eq!(location.external_url(), None);
    }

    #[test]
    fn detects_terminator() {
        assert!(ends_with_terminator(b"iHi\t\tx\t0\r\n.\r\n"));
        assert!(ends_with_terminator(b"text\n.\n"));
        assert!(ends_with_terminator(b".\r\n"));
        assert!(!ends_with_terminator(b""));
        assert!(!ends_with_terminator(b"ends with a dot.\r\n"));
        assert!(!ends_with_terminator(b"line\r\n."));
    }
}
