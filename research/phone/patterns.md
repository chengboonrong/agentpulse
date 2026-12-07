# Phone app: design references (2026-12-07)

Source: public App Store screenshots (iTunes lookup API, US store). Images are not kept
in the repo (they are the apps' own artwork); re-fetch with the track ids below.

| App | Track id | Why it's a reference |
|---|---|---|
| Finch: Self-Care Pet | 1528595748 | A character whose state follows your activity |
| Apple Fitness (Summary) | 1208224953 | Glanceable daily stats in tiles |
| Copilot Money | 1447330651 | One hero money figure, review list under it |
| Opal: Screen Time | 1497465230 | One hero number with "usual vs now", mascot on a pedestal |

## What they do that AgentPulse doesn't

1. **The character lives in a scene, not a grey box.** Finch puts the bird in a full-bleed
   landscape (sky, grass, city) and changes the scene with the activity; Opal's gem sits
   on a lit pedestal. AgentPulse's cat sits on a flat grey rectangle.
2. **The character talks.** Finch uses speech bubbles ("Nourish what matters to you").
   AgentPulse could say "agentpulse needs you" from the cat.
3. **One hero number per screen.** Copilot "$2,272 left", Opal "1h 23m". AgentPulse's
   today cost ($6.40) is below the fold in a settings-style row.
4. **Stats are tiles with coloured figures, not list rows.** Fitness: 2-column tiles, label
   on top, big coloured number, small chart. Opal: small-caps label over a big number
   (SCORE / SCREEN TIME / CULPRITS). AgentPulse: "Needs you ……… 1" table rows.
5. **Colour carries meaning and is generous.** Each Fitness metric has its own colour;
   Finch tints every card. AgentPulse uses colour only in tiny status capsules.
6. **Bold rounded type for figures.** Finch and Fitness use heavy rounded numerals.
   The Mac app already does (SF Pro Rounded, extra-bold); the phone app uses default
   SF / Roboto at regular weight.
7. **The thing that needs action is promoted.** Copilot's "To review" card sits right under
   the hero. AgentPulse's needs-you session is just the first row of four equal rows.

## Data limits to design around

The phone only has the widget payload (`widget.json` v1): counts, at most five live
sessions (project, status, model, tokens, cost, start time), today's tokens/cost/output
rate, and one cat sprite. No history, so no sparklines or "usual vs today" without
payload changes.
