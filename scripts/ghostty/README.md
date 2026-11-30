# Companion article pane setup

This optional companion supports Ghostty and Rex on macOS with terminal-browser **v0.16.4**.
Install `hn` first with `cargo install --path . --locked`.

## Install the browser once

Download and extract the matching macOS distribution from the
[v0.16.4 release](https://github.com/zenbu-labs/terminal-browser/releases/tag/v0.16.4).
Its root must contain `VERSION`, `bin/`, `cli/`, and `electron/`.

From the hn checkout, run:

```sh
sh scripts/ghostty/install.sh /path/to/terminal-browser
```

The script copies the complete distribution into
`${XDG_DATA_HOME:-$HOME/.local/share}/hn/terminal-browser-v0.16.4` and installs a
launcher at `~/.local/bin/terminal-browser`. It checks the supported version and
bundle hash, then applies the included startup/exit patch to its own copy.
The source distribution, hn settings, and API keys stay unchanged. After
installation, the browser works independently of the download and hn checkout.

Each successful install turns off terminal-browser usage telemetry, including
when setup reuses an existing install. To turn it back on, run
`terminal-browser config set telemetry.usage on`.

If `~/.local/bin` is not on your PATH, add this line to `~/.zshrc` and open a new
shell in Ghostty or Rex:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Check in that shell:

```sh
command -v hn
command -v terminal-browser
terminal-browser --version
```

The last command should print `terminal-browser v0.16.4`. Keep macOS signature
and quarantine checks intact. Only the JavaScript CLI bundle is patched; the
signed Electron app is copied unchanged. Use the supported version until the
pane patch has been checked against a newer release.

Running the installer again reuses a matching installation. To upgrade from
v0.13.4, rerun it with the v0.16.4 download. It
replaces the hn-generated v0.13.4 launcher. You can remove the old
`terminal-browser-v0.13.4` directory manually after upgrading. If another
command already occupies `~/.local/bin/terminal-browser`, move it aside first.

## Configure Cmd+W in Ghostty

If you use Ghostty, add this line to your active Ghostty config. [hn-article.conf](hn-article.conf)

```ini
keybind = hn-article/cmd+w=text:\x11
```

Reload Ghostty configuration once with Cmd+Shift+comma. This defines a named key
table that hn activates only on its browser pane. Other panes retain their
ordinary Cmd+W action. Neither the installer nor hn edits Ghostty configuration.

## Read with the installed app

Run `hn` from any directory inside Ghostty or Rex. Start with at least 110 terminal
columns. Press `o` or Enter in the feed to open the article beside its discussion;
`c` opens the discussion without creating a browser pane. `O` always opens the
external browser. Esc back to the feed closes hn's tab. If other tabs remain,
the next `o` reuses the companion pane. If hn's tab is the only one, Esc closes
the pane. In Rex, Ctrl+Q closes the browser from inside the pane.

Check the native behavior in your terminal.

1. Keep another ordinary pane open. Open a story using `o`.
2. Scroll the article and follow a same-tab link. Return focus to hn and press
   `o` again. The same page and scroll position should remain.
3. Press Esc to return to the feed. The companion pane should close on its own,
   without a “Process exited” screen. The hn pane and unrelated panes must remain
   intact.
4. Open a different story. A fresh companion pane should open, without stacking
   an additional pane.
5. In Ghostty, press Cmd+W in the companion. It should close without confirmation.

## Verify without opening a pane

Run the installer check with Python 3 and a real distribution. You can use the
installed copy, so the original download is no longer needed:

```sh
python3 scripts/ghostty/test-install.py "${XDG_DATA_HOME:-$HOME/.local/share}/hn/terminal-browser-v0.16.4"
```

It uses temporary directories to check fresh installation, rerunning setup,
removal of the source directory, settings preservation, launcher migration, and
launcher conflicts. Socket tests cover owned-tab commands. The main verification
commands exercise the reader and installed settings without opening a pane or
using provider keys. [Reader verification](../../README.md#verify-without-ghostty-or-api-keys)

## Remove the companion

To remove this companion, remove its `~/.local/bin/terminal-browser` launcher and
the installed distribution. If you configured Cmd+W in Ghostty, remove the named
key-table line and reload Ghostty. Summary settings and saved stories remain available.
