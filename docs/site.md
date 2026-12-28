# Public website

The site is managed in Webstudio, outside this repository. The documentation site has its own repository, [docs](https://github.com/nemos-suite/docs).

## Keeping the cost table honest

The "What does it cost?" section (both READMEs and the website) shows amounts checked on the providers' public pricing pages in December 2026, with its assumptions
written under the table. Re-check the prices on the linked pages at every release that touches a provider or a default model, and update the date.

## Address and organization

The site is at **https://nemos-suite.com**, the code at **github.com/nemos-suite/nemos-desktop**.

- GitHub redirects the old addresses as long as nobody takes the old names again: keep them.
- The app asks for updates by the repository's number (`RELEASES_API` in [updater.rs](../rust/crates/nemos-core/src/updater.rs)), so a rename never cuts it off. The addresses it accepts for a download are listed next to it.
- After a rename, check the Actions secrets and variables, the branch protection, and the SignPath and Microsoft Store configuration.
