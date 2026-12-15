# hn 0.5.0

Skim the first few comments while you browse the feed. Open a story in Ghostty on macOS to read the discussion beside the original page. Press `o` to focus the page, `w` to zoom the focused pane and Esc to return. In a narrow window, `o` gives the page the whole window.

## Summaries are on demand by default

Adding a key lets you press `S` to summarize a story. If you want summaries when you open a story, turn on automatic summaries in `M`. Upgrading from 0.4.0 preserves your saved mode, including automatic summaries saved by the old default. To avoid automatic charges, press `M` in the feed before opening a story and choose **On demand**. Browsing previews and refreshing comments never request an AI summary.

## Reading and navigation

- Use `1` through `4` or Tab to switch feeds. Press `w` in the feed to toggle the preview. Choose your launch feed, spacing and landscape in `,` (reader settings).
- The reader remembers your place in each feed across launches. Reopen the same story during a session to resume the discussion. The embedded browser keeps its page until you open another story or quit.
- Press a number from `1` to `9` to read a cited comment. When live text has changed, the reader identifies the saved excerpt.
- Refresh with `r`. If a discussion refresh fails, you can keep reading and retry.

## Upgrade

Run `brew upgrade hn`, install with `cargo install hn-reader --locked`, or download an archive for macOS (signed and notarized) or Linux below. The optional article pane still uses terminal-browser v0.16.4. See the [setup guide](https://github.com/Shaance/hn/blob/tui-v0.5.0/scripts/ghostty/README.md). Rex keeps the separate companion pane. Use `O` for your default browser.
