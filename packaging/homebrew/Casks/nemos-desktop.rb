cask "nemos-desktop" do
  version "{{VERSION}}"
  sha256 "{{SHA256_MACOS}}"

  url "https://github.com/nemos-suite/nemos-desktop/releases/download/v#{version}/Nemos-Desktop-macOS.dmg"
  name "Nemos Desktop"
  desc "Personal AI assistant: dictation, meeting notes, agenda and focus mode"
  homepage "https://github.com/nemos-suite/nemos-desktop"

  livecheck do
    url :url
    strategy :github_latest
  end

  auto_updates true
  depends_on macos: :monterey

  app "Nemos Desktop.app"

  uninstall quit: "com.nemos-suite.desktop"

  # Kept on purpose: meeting notes, and the code tools' folders in data/harnais (~/.claude may link there).
  zap trash: [
        "~/Library/Application Support/Nemos/data/*.{json,log,txt}",
        "~/Library/Application Support/Nemos/data/navigateur-pilote",
        "~/Library/Application Support/Nemos/data/sauvegardes",
        "~/Library/Application Support/Nemos/data/whisper",
        "~/Library/Caches/com.nemos-suite.desktop",
        "~/Library/HTTPStorages/com.nemos-suite.desktop",
        "~/Library/Preferences/com.nemos-suite.desktop.plist",
        "~/Library/Saved Application State/com.nemos-suite.desktop.savedState",
        "~/Library/WebKit/com.nemos-suite.desktop",
      ],
      rmdir: [
        "~/Library/Application Support/Nemos/data",
        "~/Library/Application Support/Nemos",
      ]

  caveats <<~EOS
    Nemos Desktop is not notarized by Apple, so macOS blocks it the first time.
    Open it once, click OK (or Done), then System Settings > Privacy & Security > Open Anyway
    (macOS 14 or earlier: right-click Nemos Desktop, then Open).

    "brew uninstall --zap" removes settings and keys. Meeting notes and data/harnais stay in
    ~/Library/Application Support/Nemos/data
  EOS
end
