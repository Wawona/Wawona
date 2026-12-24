# Native Settings accessibility on Windows Server 2022

UI Automation `AutomationElement.FromHandle` on the Settings `SysTreeView32`, checkbox `BUTTON`, and `COMBOBOX` returned `ControlType.Pane`, no patterns, and 0 children.

MSAA `AccessibleObjectFromWindow` on those same windows returned the native roles.

```
SysTreeView32 role=35 children=9
  item Display role=36 selected
  item Input role=36
  item Graphics role=36
  item Env Vars role=36
  item Permissions role=36
  item Bridge role=36
  item SSH role=36
  item About role=36
  item Dependencies role=36
Button role=44 name=Color Operations / HDR check=1
Button role=44 name=Force Server-Side Decorations check=0
Button role=44 name=Respect Safe Area check=1
Button role=44 name=Nested Compositors check=1
Button role=44 name=Multiple Clients check=1
ComboBox role=46 value=Wayland children=3
```

Keyboard after the same launch:

```
start SysTreeView32 Settings
tab1 Button Color Operations / HDR
tab2 Button Force Server-Side Decorations
tab3 Button Respect Safe Area
tab4 Button Nested Compositors
tab5 Button Multiple Clients
tab6 ComboBox
tab7 SysTreeView32 Settings
```
