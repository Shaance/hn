# hn v0.4.0

`hn` is a terminal reader for Hacker News. This release moves the optional article pane to terminal-browser v0.16.4 and opens it in Rex as well as Ghostty. The minor version changes because the pane now needs terminal-browser v0.16.4: hn 0.3.0 expects v0.13.4 and cannot open the pane with the newer browser.

## Changes

- The article pane opens in Rex as well as Ghostty, on macOS, in a window at least 110 columns wide. In Rex, Ctrl+Q in the pane closes the browser.
- After Esc, a pane kept open by your own tabs is reused: the next `o` opens the story as a tab there instead of splitting hn again.
- When the article opens in your default browser instead, the notice says why: the window is narrower than 110 columns, the terminal is not Ghostty or Rex on macOS, or terminal-browser is not installed.
- The companion installer pins terminal-browser v0.16.4, replaces the launcher an earlier v0.13.4 install wrote, and turns off terminal-browser usage telemetry. A pane started by the terminal does not inherit hn's `DO_NOT_TRACK`. To turn telemetry back on, run `terminal-browser config set telemetry.usage on`.

## Upgrading the article pane

If you set up the pane for hn 0.3.0, download terminal-browser v0.16.4 and run the installer again from a checkout of this release:

```sh
sh scripts/ghostty/install.sh /path/to/terminal-browser
```

It replaces the hn launcher in `~/.local/bin`. You can then remove `~/.local/share/hn/terminal-browser-v0.13.4`. The Ghostty Cmd+W binding is unchanged. See `scripts/ghostty/README.md` for details.

## Install

With Homebrew:

```sh
brew install shaance/tap/hn
```

Or download the `tar.gz` and matching `.sha256` for your system from the release assets. Verify the archive with `shasum -a 256 -c <archive>.sha256`, extract it, and put `hn` on your PATH.

To build from source with Rust 1.88 and Cargo:

```sh
cargo install hn-reader --locked
```

## Requirements and optional setup

- macOS binaries target macOS 13 or newer on Apple Silicon and Intel. macOS may need network access the first time it checks the notarization ticket.
- Linux binaries are built on Ubuntu 22.04 for x86-64 and ARM64, with glibc 2.35 and OpenSSL 3. Install the OpenSSL 3 runtime if it is missing.
- Browsing and saving stories work without an API key. Summaries need an OpenRouter or Anthropic API key in the `M` settings form, `OPENROUTER_API_KEY`, or `ANTHROPIC_API_KEY`.
- The article pane is optional and needs macOS, Ghostty or Rex, and terminal-browser v0.16.4 installed with `scripts/ghostty/install.sh`.
