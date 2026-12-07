# Overnight UI task graph (graph-engineering)

```
plan ──┬─ rm Platform Targets + sidebar Library dupe ─┐
       ├─ Sessions page structure ─────────────────────┼─→ verify Exact agent ─→ merge
       ├─ Images + Runtimes pages ─────────────────────┤
       └─ Settings: every section + kill All Settings ─┘
```

Stop rule: one writer (`app.contract`). Verify = separate Exact `check both` + screenshots per node.
Human gate: morning review (user asleep). Max loops: 3 per surface.

## Dedup decisions

| Was | Keep | Kill |
|---|---|---|
| Titlebar Library segment | yes (primary) | sidebar Library section |
| Root tablist display:none | keep hook | never paint |
| Gear → General | yes | All Settings / hub as primary |
| Platform Targets | — | entire section |
| Product footnotes in Images/Runtimes | — | kill |
