# Nemos Homebrew tap

[Nemos Desktop](https://github.com/nemos-suite/nemos-desktop) for macOS 12 or later:

```sh
brew install --cask nemos-suite/tap/nemos-desktop
```

The app is **not notarized by Apple**: macOS blocks it the first time. Open it, click **OK** (or
**Done**), then **System Settings > Privacy & Security > Open Anyway** (macOS 14 or earlier:
right-click the app, then **Open**). Homebrew does not check it for you: it only checks that the
download matches the SHA-256 of the release.

Nemos updates itself; `brew uninstall --cask nemos-desktop` removes it.

The files here are written by the releases of the main repository
([packaging/homebrew](https://github.com/nemos-suite/nemos-desktop/tree/main/packaging/homebrew)):
open issues and pull requests there.
