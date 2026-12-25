use crate::error::FurError;
use crate::response_parser::{GopherMap, GopherResponse, ItemType, MenuItem, TextFile};
use std::fmt;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const DEFAULT_PORT: u16 = 70;
/// Time allowed for one whole request: connect, send, and read to the end.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_RESPONSE_BYTES: u64 = 8 * 1024 * 1024;

/// The address of one gopher resource.
#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub hostname: String,
    pub port: u16,
    /// The selector, without the line ending. For a search this includes the
    /// tab and the query.
    pub selector: String,
    pub item_type: ItemType,
}

impl Location {
    /// Parse `gopher://host[:port][/<type><selector>]`. The scheme may be left
    /// out. With no path, the address is the server's root menu.
    pub fn parse(input: &str) -> Result<Location, FurError> {
        let invalid = || FurError::InvalidUrl(input.to_string());
        let rest = match input.find("://") {
            Some(i) if input[..i].eq_ignore_ascii_case("gopher") => &input[i + 3..],
            Some(_) => return Err(invalid()),
            None => input,
        };
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i + 1..]),
            None => (rest, ""),
        };
        let (hostname, port) = match authority.rfind(':') {
            Some(i) => (
                &authority[..i],
                authority[i + 1..].parse::<u16>().map_err(|_| invalid())?,
            ),
            None => (authority, DEFAULT_PORT),
        };
        if hostname.is_empty() || hostname.contains(char::is_whitespace) {
            return Err(invalid());
        }
        let path = percent_decode(path);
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
        })
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{} {}",
            self.hostname,
            self.port,
            if self.selector.is_empty() {
                "/".to_string()
            } else {
                self.selector.replace('\t', " ? ")
            }
        )
    }
}

fn percent_decode(input: &str) -> String {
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
    String::from_utf8_lossy(&out).into_owned()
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
}

impl Session {
    pub async fn new(location: Location) -> Result<Session, FurError> {
        let page = fetch(&location).await?;
        Ok(Session {
            location,
            history: Vec::new(),
            page,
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
        if item.item_type == ItemType::Html {
            let url = item
                .selector
                .strip_prefix("URL:")
                .or_else(|| item.selector.strip_prefix("/URL:"));
            if let Some(url) = url {
                return Ok(Outcome::External(url.to_string()));
            }
        }
        if !item.item_type.is_fetchable() {
            return Err(FurError::Unsupported(item.item_type));
        }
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
        };
        let page = fetch(&target).await?;
        self.history
            .push(std::mem::replace(&mut self.location, target));
        self.page = page;
        Ok(Outcome::Loaded)
    }

    pub async fn go_back(&mut self) -> Result<(), FurError> {
        let target = self.history.last().ok_or(FurError::NoHistory)?.clone();
        let page = fetch(&target).await?;
        self.history.pop();
        self.location = target;
        self.page = page;
        Ok(())
    }
}

async fn fetch(location: &Location) -> Result<Page, FurError> {
    if location.selector.contains(['\r', '\n']) {
        return Err(FurError::InvalidSelector);
    }
    let bytes = tokio::time::timeout(REQUEST_TIMEOUT, request(location))
        .await
        .map_err(|_| FurError::Timeout)??;
    let body = decode(bytes);
    Ok(if location.item_type.is_text() {
        Page::Text(TextFile::parse(&body))
    } else {
        Page::Menu(GopherMap::parse(&body))
    })
}

async fn request(location: &Location) -> Result<Vec<u8>, FurError> {
    let mut stream = TcpStream::connect((location.hostname.as_str(), location.port)).await?;
    stream
        .write_all(format!("{}\r\n", location.selector).as_bytes())
        .await?;
    // The server closes the connection when it is done, so read to the end.
    let mut buf = Vec::new();
    stream
        .take(MAX_RESPONSE_BYTES + 1)
        .read_to_end(&mut buf)
        .await?;
    if buf.len() as u64 > MAX_RESPONSE_BYTES {
        return Err(FurError::TooLarge);
    }
    Ok(buf)
}

/// Much of gopherspace predates UTF-8, so fall back to Latin-1.
fn decode(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes)
        .unwrap_or_else(|e| e.into_bytes().iter().map(|&byte| byte as char).collect())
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
    fn rejects_bad_addresses() {
        assert!(Location::parse("http://example.org").is_err());
        assert!(Location::parse("gopher://example.org:notaport").is_err());
        assert!(Location::parse("gopher://:70").is_err());
        assert!(Location::parse("").is_err());
        assert!(Location::parse("gopher://example.org/9/file.bin").is_err());
    }

    #[test]
    fn decodes_latin1_when_not_utf8() {
        assert_eq!(decode(vec![b'c', b'a', b'f', 0xe9]), "café");
        assert_eq!(decode("café".as_bytes().to_vec()), "café");
    }
}
