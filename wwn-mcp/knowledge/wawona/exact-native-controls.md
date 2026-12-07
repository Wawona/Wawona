# Exact native controls

Hard gate: every Machines/Settings UI element is platform-native via Exact host
adapters. Shared Contract semantics; no web look-alikes or one-skin chrome.

- `switch` → NSSwitch, UISwitch, Material switch (`PrefSwitch` pattern)
- Compact `tablist` → UITabBar / system tab bar; wide hidden Library tablist
- Primary client tabs → Safari-class bar on macOS (UnifiedTabBar/NSTabBar), not
  NSButton strips
- Wide Settings/Machines → navigationSplit + sourceList promote only

Forbidden: WKWebView/CSS/React product chrome, fake toggles/tabs, double sidebar.

Rule: `wawona-exact-native-controls`. Contract: `exact/apps/wawona/app.contract`.