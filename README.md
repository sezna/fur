# fur

A [Gopher](https://en.wikipedia.org/wiki/Gopher_(protocol)) client and browser for the terminal.

## Install

```bash
cargo install fur
```

## Usage

```bash
fur [URL]
```

`URL` is `gopher://host[:port][/path]`. The scheme may be left out, so `fur gopher.floodgap.com` works. With no URL, fur opens `gopher://gopher.quux.org`.

```
(00) TEXT: About This Server
(01) MENU: Archives
(02) SRCH: Search this server
     INFO: Feel free to download and enjoy.
[gopher.example.org:70 /] number, back, or quit >
```

At the prompt:

| Input | Action |
| --- | --- |
| a number | Open that item. Search items ask for a query first. |
| `back` or `b` | Return to the previous page. |
| `quit`, `q`, `exit` or Ctrl-D | Exit. |

## What it supports

- Menus, text files and search servers
- Links to the web (`h` items) are shown so you can open them elsewhere
- Pages in UTF-8 or Latin-1
- IPv6 addresses, written `gopher://[::1]:70/`

Binary downloads, images, telnet and CSO phonebook items are listed in menus but cannot be opened yet.

## Development

```bash
cargo test
```

## License

GPL-3.0-only
