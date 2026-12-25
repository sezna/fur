mod error;
mod response_parser;
mod session;
use error::FurError;
use response_parser::ItemType;
use session::{Location, Outcome, Session};
use std::io::{BufRead, Write};

const DEFAULT_URL: &str = "gopher://gopher.quux.org";
const USAGE: &str = "\
fur: a gopher client and browser

Usage: fur [URL]

URL is gopher://host[:port][/path]; the scheme may be left out.
With no URL, fur opens gopher://gopher.quux.org.

While browsing, enter an item's number to open it, \"back\" to return to
the previous page, or \"quit\" to exit.";

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let arg = std::env::args().nth(1);
    if let Some("-h") | Some("--help") = arg.as_deref() {
        println!("{}", USAGE);
        return;
    }
    let mut location = match Location::parse(arg.as_deref().unwrap_or(DEFAULT_URL)) {
        Ok(location) => location,
        Err(e) => {
            eprintln!("fur: {}", e);
            std::process::exit(2);
        }
    };
    if let Some(url) = location.external_url() {
        println!("This is a link outside gopher: {}", url);
        return;
    }
    // A search address without a query needs one before it can be fetched.
    if location.item_type == ItemType::Search && !location.selector.contains('\t') {
        match prompt("Search for > ") {
            Some(query) if !query.is_empty() => {
                location.selector.push('\t');
                location.selector.push_str(&query);
            }
            _ => return,
        }
    }
    println!("Connecting to {}:{}", location.hostname, location.port);
    let mut session = match Session::new(location).await {
        Ok(session) => session,
        Err(e) => {
            eprintln!("fur: {}", e);
            std::process::exit(1);
        }
    };

    let mut redraw = true;
    loop {
        if redraw {
            println!("{}", session.render());
            redraw = false;
        }
        let prompt_text = format!("[{}] number, back, or quit > ", session.location());
        // End of input (ctrl-D, or the end of a pipe) quits.
        let input = match prompt(&prompt_text) {
            Some(input) => input,
            None => break,
        };
        match input.as_str() {
            "" => {}
            "quit" | "q" | "exit" => break,
            "back" | "b" => match session.go_back().await {
                Ok(()) => redraw = true,
                Err(e) => println!("{}", e),
            },
            other => match other.parse::<usize>() {
                Ok(selection) => match select(&mut session, selection).await {
                    Ok(changed) => redraw = changed,
                    Err(e) => println!("{}", e),
                },
                Err(_) => println!("Invalid entry. Enter an item number, \"back\", or \"quit\"."),
            },
        }
    }
}

/// Open the numbered item. Returns whether the session moved to a new page.
async fn select(session: &mut Session, selection: usize) -> Result<bool, FurError> {
    let item = session.item(selection)?;
    let query = if item.item_type == ItemType::Search {
        match prompt("Search for > ") {
            Some(query) if !query.is_empty() => Some(query),
            _ => return Ok(false),
        }
    } else {
        None
    };
    match session.open(&item, query.as_deref()).await? {
        Outcome::Loaded => Ok(true),
        Outcome::External(url) => {
            println!("This is a link outside gopher: {}", url);
            Ok(false)
        }
    }
}

/// Ask the user for a line of input. Returns `None` at end of input.
fn prompt(text: &str) -> Option<String> {
    print!("{}", text);
    std::io::stdout().flush().ok()?;
    // Read bytes rather than a String so input that is not valid UTF-8 is an
    // invalid entry, not an error that ends the session.
    let mut buffer = Vec::new();
    match std::io::stdin().lock().read_until(b'\n', &mut buffer) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(String::from_utf8_lossy(&buffer).trim().to_string()),
    }
}
