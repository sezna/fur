pub trait GopherResponse
where
    Self: std::marker::Sized,
{
    /// Parse a string (a response from a Gopher server) into this type.
    fn parse(input: &str) -> Self;
    /// A rendering of the response.
    fn render(&self) -> String;
}
