# Supporting Nemos / Soutenir Nemos

Nemos is free and open source. Donations are optional and pay-what-you-want, through a Stripe Payment Link. No secret or API key is needed in the repository: a Payment Link is just a public URL.

## Create the Payment Link (Stripe)

1. In the Stripe Dashboard, open **Payment Links** > **New**.
2. Choose **Customers choose what they pay** (pay what you want). Optionally set a suggested amount and a minimum.
3. Name the product "Soutenir Nemos" / "Support Nemos", pick the currency, and leave it as a one-time payment.
4. Create the link and copy the URL (`https://buy.stripe.com/...`).

Never commit API keys (`sk_...`) or webhook secrets. Only the public `buy.stripe.com` link goes in the repo.

## Where to paste it

Paste the same URL in each place:

1. **In the app**: the `DONATION_URL` constant in `public/app.js`. While it is empty, the "Soutenir Nemos" link in Settings (About) stays hidden.
2. **GitHub**: `.github/FUNDING.yml`, uncomment the `custom:` line and replace the placeholder. GitHub then shows a Sponsor button on the repo.
3. **README**: `README.md` and `README.fr.md`, "Support Nemos" / "Soutenir Nemos" sections. They link to this page; once the link exists, you can put the Stripe URL directly in the sentence.
4. **Landing page**: the donation link in `site/`, same URL.

Translations of the in-app wording live in `public/i18n*.js` (keys: "Soutenir Nemos ♥" and the sentence next to it).

## Optional alternatives

GitHub Sponsors or Liberapay can be added as extra entries in `.github/FUNDING.yml` (`github: [vianmora]`, `liberapay: <name>`).
