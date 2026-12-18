# Live feed, replies and Saved. Run with vhs scripts/readme/demo.tape after a release build.
Output docs/screenshots/demo.gif

Set Shell "bash"
Set FontFamily "JetBrains Mono"
Set FontSize 15
Set Columns 170
Set Rows 53
Set Padding 20
Set Framerate 12
Set TypingSpeed 0
Set CursorBlink false
Set Theme { "name": "hn-dark", "background": "#151425", "foreground": "#e1e5e5", "cursor": "#e1e5e5", "selection": "#25322f", "black": "#151425", "red": "#ee8a8a", "green": "#8fd1ae", "yellow": "#f3b77b", "blue": "#80c9d5", "purple": "#c3a6e0", "cyan": "#80c9d5", "white": "#e1e5e5", "brightBlack": "#353d40", "brightRed": "#ee8a8a", "brightGreen": "#8fd1ae", "brightYellow": "#f3b77b", "brightBlue": "#80c9d5", "brightPurple": "#c3a6e0", "brightCyan": "#80c9d5", "brightWhite": "#ffffff" }

Hide
Type "d=$(mktemp -d) && unset OPENROUTER_API_KEY ANTHROPIC_API_KEY MISTRAL_API_KEY && XDG_CONFIG_HOME=$d XDG_DATA_HOME=$d XDG_STATE_HOME=$d HN_THEME=dark ./target/release/hn" Enter
Wait+Screen@20s /DISCUSSION PREVIEW/
Sleep 1s
Show
Sleep 1.8s
Type "j"
Sleep 1.4s
Type "k"
Sleep 1.2s
Type "s"
Sleep 800ms
Type "c"
Wait+Screen@15s /COMMENTS  [1-9]/
Sleep 2s
Enter
Sleep 1.4s
Type "j"
Sleep 2s
Escape
Sleep 1s
Type "4"
Sleep 1.8s
Type "1"
Sleep 1.2s
Hide
Type "q"
