# GUI-005 UI Automation

Exact `9afdac4784f3aa7cfd8098f2436f61bafcbfed93`. Window 1024x728. Lab shell selected.

## Live tree

```
ControlType.Button	name=Toggle sidebar	id=	enabled=True	focus=False	rect=36x36	patterns=InvokePatternIdentifiers.Pattern
ControlType.Text	name=Machines	id=	enabled=True	focus=False	rect=816x26	patterns=
ControlType.Button	name=Settings	id=	enabled=True	focus=False	rect=36x36	patterns=InvokePatternIdentifiers.Pattern
ControlType.Button	name=Add machine	id=	enabled=True	focus=False	rect=96x38	patterns=InvokePatternIdentifiers.Pattern
ControlType.Edit	name=Search machines	id=	enabled=True	focus=False	rect=202x36	patterns=ValuePatternIdentifiers.Pattern,TextPatternIdentifiers.Pattern
ControlType.Button	name=Focus search	id=	enabled=True	focus=False	rect=36x36	patterns=InvokePatternIdentifiers.Pattern
ControlType.Button	name=Pinned	id=	enabled=True	focus=False	rect=244x27	patterns=ExpandCollapsePatternIdentifiers.Pattern expand=Expanded
ControlType.ListItem	name=Lab shell	id=	enabled=True	focus=True	rect=244x57	patterns=SelectionItemPatternIdentifiers.Pattern selected=True
ControlType.Button	name=Machines	id=	enabled=True	focus=False	rect=244x27	patterns=ExpandCollapsePatternIdentifiers.Pattern expand=Expanded
ControlType.ListItem	name=Build box	id=	enabled=True	focus=False	rect=244x57	patterns=SelectionItemPatternIdentifiers.Pattern selected=False
ControlType.ListItem	name=Very long virtual machine name for wrap and clip checks	id=	enabled=True	focus=False	rect=244x57	patterns=SelectionItemPatternIdentifiers.Pattern selected=False
ControlType.Button	name=Tags	id=	enabled=True	focus=False	rect=244x27	patterns=ExpandCollapsePatternIdentifiers.Pattern expand=Expanded
ControlType.ListItem	name=All Tags	id=	enabled=True	focus=False	rect=244x30	patterns=SelectionItemPatternIdentifiers.Pattern selected=True
ControlType.ListItem	name=Work	id=	enabled=True	focus=False	rect=244x30	patterns=SelectionItemPatternIdentifiers.Pattern selected=False
ControlType.ListItem	name=Personal	id=	enabled=True	focus=False	rect=244x30	patterns=SelectionItemPatternIdentifiers.Pattern selected=False
ControlType.ListItem	name=Production	id=	enabled=True	focus=False	rect=244x30	patterns=SelectionItemPatternIdentifiers.Pattern selected=False
ControlType.Separator	name=Resize sidebar	id=	enabled=True	focus=False	rect=6x651	patterns=RangeValuePatternIdentifiers.Pattern range=262.079986572266/180-282.239990234375
ControlType.Text	name=Lab shell	id=	enabled=True	focus=False	rect=64x22	patterns=
ControlType.Button	name=Start unavailable	id=	enabled=False	focus=False	rect=67x38	patterns=
ControlType.Edit	name=Notes	id=	enabled=True	focus=False	rect=707x36	patterns=ValuePatternIdentifiers.Pattern,TextPatternIdentifiers.Pattern
```

## Invocations

- SelectionItem.Select on Lab shell: selected=True
- SelectionItem.Select on Build box: selected=True
- ExpandCollapse.Collapse on Machines hid Build box. Expand restored it.
- Resize sidebar focused. Right arrow changed RangeValue from 262.08 to 270.08. Left arrow returned 262.08.
- Start unavailable: enabled=False, Invoke unsupported
- Ctrl+F focused Search machines
- Narrow rows: Lab shell and Build box both 184x57

## Host test

```
cargo test -p exact-windows --lib uia_selects_invokes_collapses_and_reads_the_splitter -- --ignored
uia_test_exit=0
Save Invoke, Lab selected, Build Select, Machines Collapse, splitter 200 then ArrowRight
```

```
cargo check -p exact-painted
painted_check_exit=0
bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-005b
windows_build_exit=0
contract_exit=0
notells_exit=0
```

`cargo test -p exact-painted --lib` did not run. rustc reported out of memory while compiling the painted test binary.
