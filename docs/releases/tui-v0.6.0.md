# hn 0.6.0

Summarize Hacker News stories and discussions with Mistral 5 Nano and Mistral 5 Flash, either directly through Mistral or through OpenRouter.

## Mistral provider and Mistral 5 models

- **Mistral provider**: Open summary settings (`M`), choose **Mistral**, and add a Mistral Studio or Vibe API key, or set `MISTRAL_API_KEY`. Fast uses `mistral-5-nano` and Thorough uses `mistral-5-flash`.
- **Mistral 5 on OpenRouter**: When using OpenRouter, switch between **Claude** (`Haiku 5.5` / `Sonnet 5.5`) and **Mistral 5** (`Mistral 5 Nano` / `Mistral 5 Flash`) in summary settings.
- **Shared settings with desktop**: Summary provider, model family, and API key settings are shared with [HN desktop 1.4.0](https://github.com/Shaance/hn/releases/tag/desktop-v1.4.0) in `~/.config/hn/summary.json`. Upgrade both apps together if you use the Mistral provider or OpenRouter Mistral 5 models.

## Upgrade

Run `brew upgrade hn`, install with `cargo install hn-reader --locked`, or download an archive for macOS (signed and notarized) or Linux below. The optional article pane still uses terminal-browser v0.16.4. See the [setup guide](https://github.com/Shaance/hn/blob/tui-v0.6.0/scripts/ghostty/README.md).
