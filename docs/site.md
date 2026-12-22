# Public website (GitHub Pages)

The site lives in `site/`: plain HTML and CSS, a few lines of JavaScript for the French/English toggle, no build step.
Pages: home, legal notice, privacy policy, license, contact. Screenshots in `site/img/` are copies of `docs/screenshots/`.
For machines: `llms.txt` summarizes the product for LLMs and is linked from every footer, `sitemap.xml` lists the pages and `robots.txt` points to it.

## Keeping the cost table honest

The "What does it cost?" section (home page and both READMEs) shows amounts checked on the providers' public pricing pages in December 2026, with its assumptions
written under the table. Re-check the prices on the linked pages at every release that touches a provider or a default model, and update the date.

## Enable it (once, manual)

1. On GitHub: **Settings > Pages > Build and deployment > Source: GitHub Actions**.
2. Merge to `main`. The [Pages workflow](../.github/workflows/pages.yml) runs on every push to `main` that touches `site/**`, or by hand from the **Actions** tab (**Run workflow**).
3. **Settings > Pages > Custom domain**: `nemos-suite.com`, with the DNS records GitHub asks for, then **Enforce HTTPS**. All links are relative, so the site also works under `<owner>.github.io/nemos-desktop/`.

## Before going public: fill in the placeholders

Yellow `[...]` markers in the HTML are placeholders for the publisher's personal data; none is invented. Search `class="todo"` in `site/`:

- `site/mentions-legales.html`: name, status, address, e-mail, registration number, publication director (French law requires these for a public site).
- `site/confidentialite.html` and `site/contact.html`: contact e-mail and controller name.
- Support link: the **Soutenir / Support** button (nav bar and bottom of the home page) points to `#soutenir-placeholder`; replace it with the donation page (issue #69).

Edit the HTML files directly (each text has a `data-l="fr"` and a `data-l="en"` version).

## Address and organization

The site is at **https://nemos-suite.com**, the code at **github.com/nemos-suite/nemos-desktop** (before: `jarvis-la-suite/jarvis`, and `vianmora/jarvis` at the start).

- GitHub redirects the old addresses as long as nobody takes the old names again: keep them.
- The app asks for updates by the repository's number (`RELEASES_API` in [updater.rs](../rust/crates/jarvis-core/src/updater.rs)), so a rename never cuts it off. The addresses it accepts for a download are listed next to it.
- Every release also publishes its files under their former names (`Jarvis-Setup.exe`…), for the versions up to 1.63 and the old links ([publish-release.sh](../.github/scripts/publish-release.sh)).
- After a rename, check **Settings > Pages** (custom domain), the Actions secrets and variables, the branch protection, and the SignPath and Microsoft Store configuration.
