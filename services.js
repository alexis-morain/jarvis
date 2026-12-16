// The services Jarvis connects in one click (#545): their official MCP server, reached with OAuth (mcp-oauth.js).
// Each one accepted Jarvis's automatic registration with a loopback return address on 2026-12-16. The page only sends
// the id: the addresses stay here. Names, descriptions and logos are in public/services-catalog.js.
const SERVICES = {
  notion: ["Notion", "https://mcp.notion.com/mcp"],
  linear: ["Linear", "https://mcp.linear.app/mcp"],
  todoist: ["Todoist", "https://ai.todoist.net/mcp"],
  productboard: ["Productboard", "https://mcp.productboard.com"],
  clickup: ["ClickUp", "https://mcp.clickup.com/mcp"],
  airtable: ["Airtable", "https://mcp.airtable.com/mcp"],
  monday: ["monday.com", "https://mcp.monday.com/mcp"],
  zite: ["Zite", "https://mcp.zite.com/mcp"],
  miro: ["Miro", "https://mcp.miro.com/"],
  wix: ["Wix", "https://mcp.wix.com/mcp"],
  jotform: ["Jotform", "https://mcp.jotform.com/"],
  webflow: ["Webflow", "https://mcp.webflow.com/mcp"],
  attio: ["Attio", "https://mcp.attio.com/mcp"],
  close: ["Close", "https://mcp.close.com/mcp"],
  apollo: ["Apollo", "https://mcp.apollo.io/mcp"],
  amplitude: ["Amplitude", "https://mcp.amplitude.com/mcp"],
  thoughtspot: ["ThoughtSpot", "https://agent.thoughtspot.app/mcp"],
  omni: ["Omni", "https://callbacks.omniapp.co/callback/mcp"],
  mixpanel: ["Mixpanel", "https://mcp.mixpanel.com/mcp"],
  sentry: ["Sentry", "https://mcp.sentry.dev/mcp"],
  grafana: ["Grafana", "https://mcp.grafana.com/mcp"],
  supabase: ["Supabase", "https://mcp.supabase.com/mcp"],
  cloudflare: ["Cloudflare", "https://mcp.cloudflare.com/mcp"],
  retool: ["Retool", "https://mcp.retool.com/mcp"],
  netlify: ["Netlify", "https://netlify-mcp.netlify.app/mcp"],
  greenhouse: ["Greenhouse", "https://mcp.greenhouse.io/mcp"],
  zapier: ["Zapier", "https://mcp.zapier.com/api/mcp/mcp"],
};
const get = (id) => (Object.prototype.hasOwnProperty.call(SERVICES, id) ? { id, name: SERVICES[id][0], url: SERVICES[id][1] } : null);
const all = () => Object.keys(SERVICES).map(get);
// the service a server added by hand or imported belongs to, by its address
const byUrl = (url) => { const n = (u) => String(u || "").replace(/\/+$/, "").toLowerCase(); const f = all().find((s) => n(s.url) === n(url)); return f ? f.id : ""; };
module.exports = { get, all, byUrl };
