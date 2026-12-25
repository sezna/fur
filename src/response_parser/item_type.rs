/// The kind of resource a menu entry points at. See
/// [wiki](https://en.wikipedia.org/wiki/Gopher_(protocol)#Item_types) for details.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemType {
    TextFile,
    GopherMap,
    Nameserver,
    Error,
    MacBinary,
    DosBinary,
    Search,
    Telnet,
    Binary,
    Gif,
    Image,
    Html,
    Information,
    Unknown,
}

impl ItemType {
    pub fn from_code(code: char) -> ItemType {
        match code {
            '0' => ItemType::TextFile,
            '1' => ItemType::GopherMap,
            '2' => ItemType::Nameserver,
            '3' => ItemType::Error,
            '4' => ItemType::MacBinary,
            '5' => ItemType::DosBinary,
            '7' => ItemType::Search,
            '8' => ItemType::Telnet,
            '9' => ItemType::Binary,
            'g' => ItemType::Gif,
            'I' => ItemType::Image,
            'h' => ItemType::Html,
            'i' => ItemType::Information,
            _ => ItemType::Unknown,
        }
    }

    /// A fixed-width label for menu rendering.
    pub fn label(self) -> &'static str {
        match self {
            ItemType::TextFile => "TEXT",
            ItemType::GopherMap => "MENU",
            ItemType::Nameserver => "NAME",
            ItemType::Error => " ERR",
            ItemType::MacBinary => "MBIN",
            ItemType::DosBinary => "DBIN",
            ItemType::Search => "SRCH",
            ItemType::Telnet => "TELN",
            ItemType::Binary => " BIN",
            ItemType::Gif => " GIF",
            ItemType::Image => "IMAG",
            ItemType::Html => "HTML",
            ItemType::Information => "INFO",
            ItemType::Unknown => "UNKN",
        }
    }

    /// Whether a menu entry of this type gets a number the user can pick.
    /// Rendering and selection both use this, so the numbers always agree.
    pub fn is_selectable(self) -> bool {
        !matches!(
            self,
            ItemType::Information | ItemType::Error | ItemType::Unknown
        )
    }

    /// Whether this client can fetch and display the item.
    pub fn is_fetchable(self) -> bool {
        matches!(
            self,
            ItemType::TextFile | ItemType::GopherMap | ItemType::Search | ItemType::Html
        )
    }

    /// Whether the response is a document rather than a menu.
    pub fn is_text(self) -> bool {
        matches!(self, ItemType::TextFile | ItemType::Html)
    }
}
