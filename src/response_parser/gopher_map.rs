use super::{sanitize, GopherResponse, ItemType};

#[derive(Default)]
pub struct GopherMap {
    items: Vec<MenuItem>,
}

impl GopherMap {
    /// Given an option number as shown by [GopherResponse::render], return the
    /// corresponding menu item.
    pub fn select_option(&self, selection: usize) -> Option<&MenuItem> {
        self.items
            .iter()
            .filter(|item| item.item_type.is_selectable())
            .nth(selection)
    }
}

impl GopherResponse for GopherMap {
    /// Parsing is lenient: a line that is not a well-formed menu entry is kept
    /// as plain text instead of failing the whole page.
    fn parse(input: &str) -> Self {
        GopherMap {
            items: input
                .lines()
                .filter(|line| *line != ".")
                .map(parse_line)
                .collect(),
        }
    }

    fn render(&self) -> String {
        let mut output_strings: Vec<String> = Vec::new();
        let mut counter = 0;
        for item in self.items.iter() {
            let label = item.item_type.label();
            let text = sanitize(&item.display_string);
            if item.item_type.is_selectable() {
                output_strings.push(format!("({:02}) {}: {}", counter, label, text));
                counter += 1;
            } else {
                output_strings.push(format!("     {}: {}", label, text));
            }
        }
        format!(
            "===========================================================\n{}",
            output_strings.join("\n")
        )
    }
}

fn parse_line(line: &str) -> MenuItem {
    let mut chars = line.chars();
    let item_type = match chars.next() {
        Some(code) => ItemType::from_code(code),
        None => return MenuItem::text(ItemType::Information, ""),
    };
    let fields: Vec<&str> = chars.as_str().split('\t').collect();
    let port = fields.get(3).and_then(|port| port.trim().parse::<u16>().ok());
    match (item_type, port) {
        // Info and error lines carry no usable address, so placeholder fields
        // are not required.
        (ItemType::Information, _) | (ItemType::Error, _) => MenuItem::text(item_type, fields[0]),
        (_, Some(port)) => MenuItem {
            item_type,
            display_string: fields[0].to_string(),
            selector: fields[1].to_string(),
            hostname: fields[2].to_string(),
            port,
        },
        (_, None) => MenuItem::text(ItemType::Information, line),
    }
}

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub item_type: ItemType,
    pub display_string: String,
    pub selector: String,
    pub hostname: String,
    pub port: u16,
}

impl MenuItem {
    fn text(item_type: ItemType, display_string: &str) -> MenuItem {
        MenuItem {
            item_type,
            display_string: display_string.to_string(),
            selector: String::new(),
            hostname: String::new(),
            port: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_shown_match_items_selected() {
        let menu = GopherMap::parse(concat!(
            "iWelcome\t\terror.host\t1\r\n",
            "7Find things\t/search\texample.org\t70\r\n",
            "3Something broke\t\terror.host\t1\r\n",
            "?Mystery\t/mystery\texample.org\t70\r\n",
            "0A file\t/file.txt\texample.org\t7070\r\n",
            ".\r\n",
        ));
        let rendered = menu.render();
        assert!(rendered.contains("(00) SRCH: Find things"));
        assert!(rendered.contains("(01) TEXT: A file"));
        assert!(rendered.contains("      ERR: Something broke"));
        assert!(rendered.contains("     UNKN: Mystery"));
        assert!(!rendered.contains("(02)"));

        assert_eq!(menu.select_option(0).unwrap().item_type, ItemType::Search);
        let file = menu.select_option(1).unwrap();
        assert_eq!(file.selector, "/file.txt");
        assert_eq!(file.hostname, "example.org");
        assert_eq!(file.port, 7070);
        assert!(menu.select_option(2).is_none());
    }

    #[test]
    fn malformed_lines_become_text() {
        let menu = GopherMap::parse(concat!(
            "\r\n",
            "1. a line that only looks like a menu entry\r\n",
            "0Bad port\t/x\texample.org\tabc\r\n",
            "0Too few fields\t/x\r\n",
            "iNo tabs at all\r\n",
            "3\r\n",
        ));
        assert_eq!(menu.items.len(), 6);
        assert!(menu.select_option(0).is_none());
        let rendered = menu.render();
        assert!(rendered.contains("INFO: 1. a line that only looks like a menu entry"));
        assert!(rendered.contains("INFO: No tabs at all"));
    }

    #[test]
    fn gopher_plus_extra_field_is_ignored() {
        let menu = GopherMap::parse("1Plus\t/plus\texample.org\t70\t+\r\n");
        assert_eq!(menu.select_option(0).unwrap().port, 70);
    }

    #[test]
    fn terminator_is_not_rendered() {
        let menu = GopherMap::parse("iHello\t\tx\t0\r\n.\r\n");
        assert_eq!(menu.items.len(), 1);
    }

    #[test]
    fn control_characters_are_not_rendered() {
        let menu = GopherMap::parse("iHi\x1b[2J there\t\tx\t0\r\n");
        assert!(!menu.render().contains('\x1b'));
    }
}
