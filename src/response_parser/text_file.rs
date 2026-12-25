use super::{sanitize, GopherResponse};

pub struct TextFile {
    lines: Vec<String>,
}

impl GopherResponse for TextFile {
    fn parse(input: &str) -> Self {
        let mut lines: Vec<&str> = input.lines().collect();
        // Servers end a text response with a lone "." line, but not all of
        // them do, so only a final one is treated as the terminator.
        let terminated = lines.last() == Some(&".");
        if terminated {
            lines.pop();
        }
        TextFile {
            lines: lines
                .into_iter()
                // A real line starting with "." is sent with the dot doubled,
                // but many servers send files as they are. Take the
                // terminator as the sign that the server follows the
                // protocol's framing, and leave other files untouched.
                .map(|line| {
                    if terminated && line.starts_with("..") {
                        &line[1..]
                    } else {
                        line
                    }
                })
                .map(sanitize)
                .collect(),
        }
    }

    fn render(&self) -> String {
        self.lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_terminator_and_line_endings() {
        let file = TextFile::parse("one\r\n\r\ntwo\r\n.\r\n");
        assert_eq!(file.render(), "one\n\ntwo");
    }

    #[test]
    fn keeps_a_dot_line_in_the_middle() {
        let file = TextFile::parse("one\r\n.\r\ntwo\r\n");
        assert_eq!(file.render(), "one\n.\ntwo");
    }

    #[test]
    fn undoubles_leading_dots() {
        let file = TextFile::parse("..hidden\r\n.\r\n");
        assert_eq!(file.render(), ".hidden");
    }

    #[test]
    fn leaves_leading_dots_alone_without_a_terminator() {
        let file = TextFile::parse("...and then\r\n..\r\nplain\r\n");
        assert_eq!(file.render(), "...and then\n..\nplain");
    }

    #[test]
    fn lines_that_look_like_menu_entries_are_fine() {
        let file = TextFile::parse("1. first\n\n0 tabs here\n");
        assert_eq!(file.render(), "1. first\n\n0 tabs here");
    }
}
