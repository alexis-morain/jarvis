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
3. The site is then at `https://<owner>.github.io/jarvis/` (all links are relative, so it works under that sub-path).

A custom domain is optional: **Settings > Pages > Custom domain**, plus a DNS record. Nothing in the repository depends on it.

## Before going public: fill in the placeholders

Yellow `[...]` markers in the HTML are placeholders for the publisher's personal data; none is invented. Search `class="todo"` in `site/`:

- `site/mentions-legales.html`: name, status, address, e-mail, registration number, publication director (French law requires these for a public site).
- `site/confidentialite.html` and `site/contact.html`: contact e-mail and controller name.
- Support link: the **Soutenir / Support** button (nav bar and bottom of the home page) points to `#soutenir-placeholder`; replace it with the donation page (issue #69).

Edit the HTML files directly (each text has a `data-l="fr"` and a `data-l="en"` version).

## Should the repository move to a GitHub organization?

Not required to publish the site. Trade-offs:

**For**
- A neutral address (`<org>.github.io/jarvis`, `github.com/<org>/jarvis`) instead of a personal account, more credible for a public tool and for SignPath/Microsoft Store listings.
- Several maintainers, finer permissions, and the project survives a change of owner.
- Pages, Sponsors and Actions settings are managed in one place.

**Against**
- Manual work and a short disruption: GitHub redirects the old repository URL, but the hard-coded links (README badges, `releases/latest/download/...`, the updater's releases API URL in `server.js`, the SignPath project and Store submission settings, the site) should be updated.
- Existing installs check the old repository for updates: the redirect covers this for a while, but do not delete or reuse the old name.
- Secrets, variables and environments must be checked after the transfer.

**Manual steps if you decide to move**
1. Create the organization (**github.com/organizations/plan**), free plan.
2. In the repository: **Settings > General > Danger Zone > Transfer ownership** to the organization.
3. Re-check **Settings > Pages**, Actions secrets/variables, branch protection and the SignPath / Microsoft Store configuration.
4. Search the repository for `vianmora/jarvis` and update the links in a PR (README, `site/`, `docs/`, `rust/`, docs), then update the legal pages if the publisher changes.

Recommendation: do it before the first public announcement, when few installs depend on the old URL.
