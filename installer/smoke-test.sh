#!/bin/sh
# Waits for the installed Jarvis to answer, then checks its version, its page and its meeting recorder (ci.yml).
set -eu

URL=http://localhost:47821
WANT=$(sed -n 's/^ *"version": *"\([^"]*\)".*/\1/p' "$(dirname -- "$0")/../package.json" | head -n 1)
# up to 90 s: on GitHub's Linux machines Jarvis takes about 27 s to answer, sometimes more than 30
for _ in $(seq 1 180); do curl -fsS "$URL/api/status" >/dev/null 2>&1 && break; sleep 0.5; done
curl -fsS "$URL/api/status" | grep "\"version\": *\"$WANT\"" >/dev/null
curl -fsS "$URL/" | grep -i "<html" >/dev/null
# the host listens for the recorder's orders a moment after the server answers
for _ in $(seq 1 20); do
  STATE=$(curl -fsS "$URL/api/meeting/current")
  case "$STATE" in *'"recorderReady":true'*) break ;; esac
  sleep 0.5
done
case "$STATE" in *'"recorderReady":true'*) ;; *) echo "No recorder: $STATE"; exit 1 ;; esac
# "Note introuvable": the recorder is there, only the note is missing
curl -sS -X POST -H "Content-Type: application/json" -d '{"id":"x"}' "$URL/api/meeting/start" | grep "Note introuvable" >/dev/null
echo "Jarvis $WANT answers."
