# Windows Machines detail proof

Host: Windows Server 2022, scale 1, 1008x689 client at the default launch size.
Exact: `88a1b205b` on `cursor/windows-exact-ui-machines`. The notes selection fix is `f523e89e7`.
Build: `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-native`, exit 0.
Fixture: `docs/windows-gui/evidence/fixture-round2.json` copied to `C:\tmp\wawona-gui-fixture\round2.json`.

## What the slice shows

The Machines detail pane uses system BUTTON, COMBOBOX, and multiline EDIT controls with the Windows message font. Add, Pin or Unpin, Edit, Start unavailable, Focus, Stop, and Manage tags are native buttons. Start unavailable, Focus, and Stop stay disabled. Open in and Decorations are native drop-down lists. Notes is a multiline edit. The painted copies stay in the layout at opacity 0. At 740 the detail pane shows a native scrollbar and the controls stay inside the window.

## Interaction

Notes set to `Lab shell notes edited.` wrote that string into the machines store. Decorations set to Server-side wrote `ssd`. Relaunch without replacing the fixture kept Lab shell selected and showed the edited notes. Selecting Build box showed `Fixture SSH notes.` and left the Lab shell notes unchanged.

MSAA on the native children: buttons role 43 with names Add, Unpin, Edit, Start unavailable, Focus, Stop, Manage tags. Start unavailable, Focus, and Stop report unavailable. Combos role 46 with values Window and Default. Notes edit role 42. Combo accessible names were empty. UIA FromHandle was not rechecked in this pass.

## Limits

Dark mode paints the page dark. System buttons, combos, and the notes edit stay light on Server 2022. High contrast follows the system colors. No acrylic or DWM backdrop. Start stays unavailable. No session adapter.
