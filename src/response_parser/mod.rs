mod gopher_map;
mod gopher_response;
mod item_type;
mod text_file;
pub use gopher_map::{GopherMap, MenuItem};
pub use gopher_response::GopherResponse;
pub use item_type::ItemType;
pub use text_file::TextFile;

/// Drop control characters from server-supplied text so a page cannot send
/// escape sequences to the terminal.
pub fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|c| *c == '\t' || !c.is_control())
        .collect()
}
