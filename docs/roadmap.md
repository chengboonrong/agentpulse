# Roadmap

What is not built yet. Finished work is in the [releases](https://github.com/chengboonrong/agentpulse/releases).

- More agents, and a human-approval signal for Codex ([#59](https://github.com/chengboonrong/agentpulse/issues/59), [#85](https://github.com/chengboonrong/agentpulse/issues/85)). Codex records no approval request today. Its `PermissionRequest` hook is only a hint, as it runs before Codex decides whether to ask a person: show Waiting only once a trusted client confirms that a human prompt is open. The helper must never decide an approval or block a turn.
- CPU and memory history per session, and a process-tree view.
- Trends beyond 30 days, a retention setting, and alerts with thresholds.
- iPhone Live Activity, and push notifications on Android.
- The Mac App Store is not planned: its sandbox hides other processes, so per-agent CPU and memory would be lost.
- GPU use stays whole-Mac only: macOS has no documented per-process GPU figure.
- New screens keep the owner's design rules. Original pixel cats stay central, with no RunCat likeness. The app feels Mac-native: sidebar, system type, system materials, light and dark. It has no generic KPI dashboard look (tile grids, gradients) and is not terminal-dense.
