# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

## What is signed

`Nemos-Desktop-Setup.exe`, the Windows installer attached to each [GitHub release](https://github.com/nemos-suite/nemos-desktop/releases).
It is built from this repository by the [Release workflow](../.github/workflows/release.yml) on GitHub-hosted runners, then signed through SignPath.
Nothing built outside that workflow is signed.

## Team roles

| Role | Members |
|---|---|
| Committers and reviewers | [vianmora](https://github.com/vianmora) |
| Approvers | [vianmora](https://github.com/vianmora) |

Every change from someone outside the team is reviewed before it is merged. Every signing request is approved by hand.
All team members use multi-factor authentication on GitHub and SignPath.

## Privacy policy

Nemos keeps your notes, transcripts, settings and keys on your computer. It has no account, no server of its own and no analytics.
It only connects to other systems for features you set up yourself:

- **The AI provider you choose** (Gemini by default, or OpenAI, Anthropic, Mistral, OpenRouter, or Ollama on your own computer):
  your questions and the text to summarise go to it with your own key. Meeting audio goes to Gemini for transcription, one minute at a time, and is deleted from your computer once transcribed.
- **Chrome's speech recognition**, which goes through Google, when you talk to the voice assistant.
- **Your calendar's secret iCal link**, if you add one.
- **Notion, Slack, Teams, Discord, Google Chat, Brevo or webhooks**, only when you connect them and confirm a share or an action.
- **GitHub**, twice a day, to check whether a new version of Nemos exists. No personal data is sent. You can turn this off in the settings.

With a free Gemini key, Google may use the data it receives to improve its products. Each provider's own privacy policy applies to what it receives.
Nemos installs for the current user only and can be removed from Windows' *Installed apps*. The uninstaller then asks whether to delete your data too; where that data lives is listed in [CONTRIBUTING.md](../CONTRIBUTING.md#where-data-lives).
