use crate::response_parser::ItemType;
use std::fmt;

#[derive(Debug)]
pub enum FurError {
    Io(std::io::Error),
    Timeout,
    TooLarge,
    Unsupported(ItemType),
    InvalidUrl(String),
    InvalidSelector,
    InvalidSelection(usize),
    NoHistory,
}

impl fmt::Display for FurError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FurError::Io(e) => write!(f, "Network error: {}", e),
            FurError::Timeout => write!(f, "The server took too long to respond."),
            FurError::TooLarge => write!(f, "The response is too large to display."),
            FurError::Unsupported(item_type) => write!(
                f,
                "Items of type {} are not supported yet.",
                item_type.label().trim()
            ),
            FurError::InvalidUrl(url) => write!(
                f,
                "Not a valid gopher address: {} (expected gopher://host[:port][/path])",
                url
            ),
            FurError::InvalidSelector => write!(f, "That item has an invalid selector."),
            FurError::InvalidSelection(n) => write!(f, "There is no item {} on this page.", n),
            FurError::NoHistory => write!(f, "Cannot go back in empty history."),
        }
    }
}

impl std::error::Error for FurError {}

impl From<std::io::Error> for FurError {
    fn from(e: std::io::Error) -> Self {
        FurError::Io(e)
    }
}
