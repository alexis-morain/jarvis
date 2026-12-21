// The services Jarvis connects in one click (services.js, #545): their official MCP server.
// The page only sends the id; the addresses stay here.

pub const SERVICES: &[(&str, &str, &str)] = &[
    ("notion", "Notion", "https://mcp.notion.com/mcp"),
    ("linear", "Linear", "https://mcp.linear.app/mcp"),
    ("todoist", "Todoist", "https://ai.todoist.net/mcp"),
    (
        "productboard",
        "Productboard",
        "https://mcp.productboard.com",
    ),
    ("clickup", "ClickUp", "https://mcp.clickup.com/mcp"),
    ("airtable", "Airtable", "https://mcp.airtable.com/mcp"),
    ("monday", "monday.com", "https://mcp.monday.com/mcp"),
    ("zite", "Zite", "https://mcp.zite.com/mcp"),
    ("miro", "Miro", "https://mcp.miro.com/"),
    ("wix", "Wix", "https://mcp.wix.com/mcp"),
    ("jotform", "Jotform", "https://mcp.jotform.com/"),
    ("webflow", "Webflow", "https://mcp.webflow.com/mcp"),
    ("attio", "Attio", "https://mcp.attio.com/mcp"),
    ("close", "Close", "https://mcp.close.com/mcp"),
    ("apollo", "Apollo", "https://mcp.apollo.io/mcp"),
    ("amplitude", "Amplitude", "https://mcp.amplitude.com/mcp"),
    (
        "thoughtspot",
        "ThoughtSpot",
        "https://agent.thoughtspot.app/mcp",
    ),
    ("omni", "Omni", "https://callbacks.omniapp.co/callback/mcp"),
    ("mixpanel", "Mixpanel", "https://mcp.mixpanel.com/mcp"),
    ("sentry", "Sentry", "https://mcp.sentry.dev/mcp"),
    ("grafana", "Grafana", "https://mcp.grafana.com/mcp"),
    ("supabase", "Supabase", "https://mcp.supabase.com/mcp"),
    ("cloudflare", "Cloudflare", "https://mcp.cloudflare.com/mcp"),
    ("retool", "Retool", "https://mcp.retool.com/mcp"),
    ("netlify", "Netlify", "https://netlify-mcp.netlify.app/mcp"),
    ("greenhouse", "Greenhouse", "https://mcp.greenhouse.io/mcp"),
    ("zapier", "Zapier", "https://mcp.zapier.com/api/mcp/mcp"),
];

/// One service of the catalogue, by its id.
pub fn get(id: &str) -> Option<(&'static str, &'static str, &'static str)> {
    SERVICES.iter().find(|(sid, _, _)| *sid == id).copied()
}

/// The service a server added by hand or imported belongs to, by its address.
pub fn by_url(url: &str) -> &'static str {
    let norm = |u: &str| u.trim_end_matches('/').to_lowercase();
    match SERVICES.iter().find(|(_, _, u)| norm(u) == norm(url)) {
        Some((id, _, _)) => id,
        None => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_id_and_by_url() {
        assert_eq!(get("notion").map(|(id, _, _)| id), Some("notion"));
        assert!(get("nope").is_none());
        assert_eq!(by_url("https://mcp.notion.com/mcp/"), "notion");
        assert_eq!(by_url("https://example.test/mcp"), "");
    }
}
