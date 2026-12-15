// The calendar owner is not listed among the guests of their own events (#452): agenda.js finds the owner's
// address in the calendar name (X-WR-CALNAME) or in the iCal URL, and leaves it out. Run: node test/agenda-owner.js
const assert = require("assert");
const { _test: { parseIcs, buildEvents, ownerEmails } } = require("../agenda.js");

const ics = [
  "BEGIN:VCALENDAR",
  "X-WR-CALNAME:Moi.Meme@example.com",
  "BEGIN:VEVENT",
  "UID:1",
  "SUMMARY:Point projet",
  "DTSTART:20261216T090000Z",
  "DTEND:20261216T100000Z",
  "ATTENDEE;CN=moi.meme@example.com:mailto:moi.meme@example.com",
  "ATTENDEE;CN=Alice Martin:mailto:alice@example.com",
  "ATTENDEE;CN=Bob:mailto:bob@example.com",
  "END:VEVENT",
  "END:VCALENDAR",
].join("\r\n");

// from the calendar name, case ignored
assert.deepStrictEqual(ownerEmails(ics, "https://example.com/cal.ics"), ["moi.meme@example.com"]);
// from Google's iCal URL, even when the calendar has another name
const renamed = ics.replace("X-WR-CALNAME:Moi.Meme@example.com", "X-WR-CALNAME:Travail");
const url = "https://calendar.google.com/calendar/ical/moi.meme%40example.com/private-abc123/basic.ics";
assert.deepStrictEqual(ownerEmails(renamed, url), ["moi.meme@example.com"]);
// nothing to find: nobody is left out
assert.deepStrictEqual(ownerEmails(renamed, "https://example.com/cal.ics"), []);

const from = Date.parse("2026-12-15T00:00:00Z"), to = Date.parse("2026-12-31T00:00:00Z");
const [ev] = buildEvents(parseIcs(ics), from, to, ownerEmails(ics, ""));
assert.deepStrictEqual(ev.attendees.map((a) => a.email), ["alice@example.com", "bob@example.com"], "the owner is left out");
const [all] = buildEvents(parseIcs(ics), from, to);
assert.strictEqual(all.attendees.length, 3, "without an owner address, every guest stays");

console.log("agenda-owner: ok");
