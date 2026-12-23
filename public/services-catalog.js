// What the Services page offers (#545): [id, name, description, how]. how:
// login = one click, the service's own page asks for the user's agreement (addresses in services.js);
// email, hook, brevo = something to paste; key = its MCP server with a key; zapier = reached through Zapier; soon = not yet;
// things = nothing to paste (macOS only, added at the end).
window.SERVICE_CATALOG = {
  groups: [
    ["Messages", [["gmail", "Gmail", "Envoyer des e-mails", "email"], ["email", "Autre messagerie", "Outlook, OVH, IONOS, Orange…", "email"], ["slack", "Slack", "Publier dans un canal", "hook"],
      ["teams", "Microsoft Teams", "Publier dans un canal", "hook"], ["discord", "Discord", "Publier dans un canal", "hook"], ["gchat", "Google Chat", "Publier dans un canal", "hook"]]],
    ["Projets et tâches", [["notion", "Notion", "Pages, bases, comptes rendus", "login"], ["linear", "Linear", "Tickets et projets", "login"], ["todoist", "Todoist", "Tâches et projets", "login"],
      ["productboard", "Productboard", "Retours et feuille de route", "login"], ["clickup", "ClickUp", "Tâches et projets", "login"], ["airtable", "Airtable", "Fiches de tes bases", "login"],
      ["monday", "monday.com", "Tâches et projets", "login"], ["zite", "Zite", "Applis et données", "login"]]],
    ["Documents et design", [["miro", "Miro", "Tableaux et ateliers", "login"], ["wix", "Wix", "Sites et pages", "login"], ["jotform", "Jotform", "Formulaires et réponses", "login"], ["webflow", "Webflow", "Sites et pages", "login"]]],
    ["Ventes et clients", [["attio", "Attio", "Contacts et affaires", "login"], ["hubspot", "HubSpot", "Contacts et affaires", "zapier"], ["salesforce", "Salesforce", "Contacts et affaires", "zapier"],
      ["affinity", "Affinity", "Contacts et affaires", "zapier"], ["pipedrive", "Pipedrive", "Contacts et affaires", "zapier"], ["close", "Close", "Contacts et affaires", "login"],
      ["apollo", "Apollo", "Contacts et affaires", "login"], ["brevo", "Brevo", "E-mails et contacts", "brevo"]]],
    ["Données", [["amplitude", "Amplitude", "Graphiques et rapports", "login"], ["thoughtspot", "ThoughtSpot", "Graphiques et rapports", "login"], ["omni", "Omni", "Graphiques et rapports", "soon"],
      ["mixpanel", "Mixpanel", "Graphiques et rapports", "login"], ["stripe", "Stripe", "Clients et facturation", "key"]]],
    ["Développement", [["github", "GitHub", "Code, issues et PR", "key"], ["sentry", "Sentry", "Erreurs et incidents", "login"], ["grafana", "Grafana", "Alertes et journaux", "login"], ["supabase", "Supabase", "Applis et données", "login"],
      ["cloudflare", "Cloudflare", "Applis et données", "login"], ["retool", "Retool", "Applis et données", "login"], ["netlify", "Netlify", "Sites et déploiements", "login"]]],
    ["Recrutement", [["greenhouse", "Greenhouse", "Candidats et étapes", "login"]]],
    ["Automatisation", [["zapier", "Zapier", "Des milliers d'applis", "login"]]],
  ],
  custom: [["webhook", "Webhook", "n8n, Make ou ton propre outil", "hook"], ["mcp", "Outil externe", "Adresse web ou commande (serveur MCP)", "mcp"], ["import", "Récupérer d'une autre appli", "Claude, ChatGPT ou Vibe", "import"]],
  // the MCP form, already filled; Authorization is the only thing to paste
  keys: { github: "https://api.githubcopilot.com/mcp/", stripe: "https://mcp.stripe.com" },
};
// Things has no account to connect: Nemos opens its links, which only exist on macOS
if (/Mac/i.test(navigator.platform)) window.SERVICE_CATALOG.groups.find(([g]) => g === "Projets et tâches")[1].splice(3, 0, ["things", "Things", "Tâches des réunions, sur ce Mac", "things"]);
