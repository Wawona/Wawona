#if os(macOS)
  import AppKit
  import ExactAppModules

  struct SidebarSnapshot: Codable {
    struct Tag: Codable {
      let id, name, color: String
      var ink: NSColor { tagInk(color) }
    }
    struct Machine: Codable {
      let id, name, kind, icon: String
      let pinned: Bool
      let tags: [String]
    }
    static let names = ["Red", "Orange", "Yellow", "Green", "Blue", "Purple", "Gray"]
    static let colors: [String: NSColor] = [
      "Red": .systemRed, "Orange": .systemOrange, "Yellow": .systemYellow,
      "Green": .systemGreen, "Blue": .systemBlue, "Purple": .systemPurple, "Gray": .systemGray,
    ]
    var machines: [Machine] = []
    var tags: [Tag] = []
    var pins = 0
    var filter = ""
    var sorted = false
    var searching = false

    enum CodingKeys: String, CodingKey {
      case machines, tags, pins, filter, sorted, searching
    }

    init() {}

    init(from decoder: Decoder) throws {
      let c = try decoder.container(keyedBy: CodingKeys.self)
      machines = try c.decodeIfPresent([Machine].self, forKey: .machines) ?? []
      tags = try c.decodeIfPresent([Tag].self, forKey: .tags) ?? []
      pins = try c.decodeIfPresent(Int.self, forKey: .pins) ?? machines.filter(\.pinned).count
      filter = try c.decodeIfPresent(String.self, forKey: .filter) ?? ""
      sorted = try c.decodeIfPresent(Bool.self, forKey: .sorted) ?? false
      searching = try c.decodeIfPresent(Bool.self, forKey: .searching) ?? false
    }
  }

  private func tagInk(_ color: String) -> NSColor {
    if let c = SidebarSnapshot.colors[color] { return c }
    guard color.count == 7, color.first == "#", let rgb = Int(color.dropFirst(), radix: 16) else {
      return .secondaryLabelColor
    }
    return NSColor(
      srgbRed: CGFloat(rgb >> 16) / 255, green: CGFloat((rgb >> 8) & 255) / 255,
      blue: CGFloat(rgb & 255) / 255, alpha: 1)
  }

  private final class QuickColor: NSButton {
    var hint: ((Bool) -> Void)?
    override func updateTrackingAreas() {
      super.updateTrackingAreas()
      trackingAreas.filter { $0.owner as? QuickColor === self }.forEach(removeTrackingArea)
      addTrackingArea(
        NSTrackingArea(
          rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: self
        ))
    }
    override func mouseEntered(with event: NSEvent) { hint?(true) }
    override func mouseExited(with event: NSEvent) { hint?(false) }
  }

  private func swatch(
    _ ink: NSColor, checked: Bool = false, hover: Bool = false, diameter: CGFloat = 12.5,
    ring: Bool = false
  ) -> NSImage {
    NSImage(size: NSSize(width: 20, height: 20), flipped: false) { _ in
      let size: CGFloat = hover ? 20 : diameter
      let circle = NSBezierPath(
        ovalIn: NSRect(x: 10 - size / 2, y: 10 - size / 2, width: size, height: size))
      ink.setFill()
      circle.fill()
      if ring && !hover {
        NSColor.white.withAlphaComponent(0.75).setStroke()
        circle.lineWidth = 1.0
        circle.stroke()
      }
      if hover {
        let sign = NSBezierPath()
        sign.move(to: .init(x: 5.5, y: 10))
        sign.line(to: .init(x: 14.5, y: 10))
        if !checked {
          sign.move(to: .init(x: 10, y: 5.5))
          sign.line(to: .init(x: 10, y: 14.5))
        }
        sign.lineWidth = 1.4
        NSColor.white.setStroke()
        sign.stroke()
      } else if checked {
        let tick = NSBezierPath()
        tick.move(to: NSPoint(x: 6.5, y: 10))
        tick.line(to: NSPoint(x: 9, y: 7.5))
        tick.line(to: NSPoint(x: 13.5, y: 12.5))
        tick.lineWidth = 1.6
        NSColor.white.setStroke()
        tick.stroke()
      }
      return true
    }
  }

  private final class SectionToggle: NSButton {
    override func updateTrackingAreas() {
      super.updateTrackingAreas()
      trackingAreas.filter { $0.owner as? SectionToggle === self }.forEach(removeTrackingArea)
      addTrackingArea(
        NSTrackingArea(
          rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect],
          owner: self))
      imagePosition =
        window.map { bounds.contains(convert($0.mouseLocationOutsideOfEventStream, from: nil)) }
          == true ? .imageTrailing : .noImage
    }
    override func mouseEntered(with e: NSEvent) { imagePosition = .imageTrailing }
    override func mouseExited(with e: NSEvent) { imagePosition = .noImage }
  }

  @MainActor
  private final class SidebarCommand: NSMenuItem {
    var run: @MainActor () -> Void = {}
    init(_ title: String, _ action: @escaping @MainActor () -> Void) {
      super.init(title: title, action: #selector(fire), keyEquivalent: "")
      target = self
      if #available(macOS 27, *) { preferredImageVisibility = .visible }
      run = action
    }
    required init(coder: NSCoder) { fatalError() }
    @objc func fire() { DispatchQueue.main.async { [weak self] in self?.run() } }
  }

  private final class TagPicker: NSViewController, NSTextFieldDelegate, NSPopoverDelegate {
    let field = NSTextField()
    let palette = NSPopUpButton()
    let well = NSColorWell()
    var color = "Blue"
    var browsing = false
    var filter: ((String) -> Void)?
    @objc func preset() {
      color = palette.titleOfSelectedItem ?? "Blue"
      well.color = tagInk(color)
    }
    @objc func custom() {
      guard let c = well.color.usingColorSpace(.sRGB) else { return }
      color = String(
        format: "#%02X%02X%02X",
        arguments: [c.redComponent, c.greenComponent, c.blueComponent].map {
          Int(($0 * 255).rounded())
        })
      palette.selectItem(withTitle: "Custom")
    }
    let list = NSStackView()
    let results = NSScrollView()
    lazy var pop = NSPopover()
    var tags = [SidebarSnapshot.Tag]()
    var assigned = Set<String>()
    var commit: ((String, String, String) -> Void)?
    var editing = false
    var machine = ""
    func open(_ anchor: NSView) {
      view = NSView(frame: NSRect(x: 0, y: 0, width: 268, height: 264))
      let title = NSTextField(
        labelWithString: browsing
          ? "All Tags" : editing ? "Edit Tag" : "Assign tags to “\(machine)”")
      title.font = .systemFont(ofSize: 12, weight: .medium)
      title.textColor = .secondaryLabelColor
      title.alignment = .center
      title.lineBreakMode = .byTruncatingTail
      title.frame = NSRect(x: 10, y: 237, width: 248, height: 18)
      view.addSubview(title)
      field.bezelStyle = .roundedBezel
      field.controlSize = .large
      let h = field.intrinsicContentSize.height
      field.frame = NSRect(x: 10, y: 215 - h / 2, width: 248, height: h)
      field.placeholderString = editing ? "Tag name" : "Find or create a tag"
      field.setAccessibilityLabel("Tag name")
      field.delegate = self
      field.target = self
      field.action = #selector(accept)
      view.addSubview(field)
      let scroll = results
      scroll.frame = NSRect(x: 10, y: 54, width: 248, height: 125)
      scroll.drawsBackground = false
      scroll.hasVerticalScroller = true
      scroll.autohidesScrollers = true
      list.orientation = .vertical
      list.alignment = .leading
      list.spacing = 1
      scroll.documentView = list
      view.addSubview(scroll)
      palette.frame = NSRect(x: 10, y: 13, width: 112, height: 30)
      palette.setAccessibilityLabel("Tag color")
      palette.addItems(withTitles: SidebarSnapshot.names)
      for item in palette.itemArray {
        item.image = swatch(SidebarSnapshot.colors[item.title] ?? .gray)
      }
      palette.addItem(withTitle: "Custom")
      palette.lastItem?.isEnabled = false
      palette.autoenablesItems = false
      palette.selectItem(withTitle: SidebarSnapshot.colors[color] == nil ? "Custom" : color)
      palette.target = self
      palette.action = #selector(preset)
      well.frame = NSRect(x: 126, y: 15, width: 30, height: 26)
      well.color = tagInk(color)
      well.target = self
      well.action = #selector(custom)
      well.setAccessibilityLabel("Custom tag color")
      well.toolTip = "Choose a custom color"
      view.addSubview(well)
      view.addSubview(palette)
      let done = NSButton(title: editing ? "Save" : "Add", target: self, action: #selector(accept))
      done.frame = NSRect(x: 163, y: 13, width: 94, height: 30)
      done.keyEquivalent = "\r"
      view.addSubview(done)
      reload()
      if editing {
        scroll.isHidden = true
        title.frame.origin.y -= 137
        field.frame.origin.y -= 137
        view.frame.size.height -= 137
      }
      pop.behavior = .semitransient
      pop.delegate = self
      pop.contentViewController = self
      anchor.window?.makeFirstResponder(nil)
      pop.show(relativeTo: anchor.bounds, of: anchor, preferredEdge: .maxX)
      focusName()
    }
    func popoverDidShow(_ notification: Notification) {
      focusName()
    }
    private func focusName() {
      guard let window = view.window else { return }
      if let panel = window as? NSPanel { panel.worksWhenModal = true }
      window.makeKey()
      window.makeFirstResponder(field)
    }
    func popoverDidClose(_ notification: Notification) {
      well.deactivate()
      pop.contentViewController = nil
    }
    func controlTextDidChange(_ obj: Notification) { reload() }
    func reload() {
      list.arrangedSubviews.forEach { $0.removeFromSuperview() }
      let shown = tags.filter {
        field.stringValue.isEmpty || $0.name.localizedCaseInsensitiveContains(field.stringValue)
          || $0.color.localizedCaseInsensitiveContains(field.stringValue)
      }
      list.frame = NSRect(x: 0, y: 0, width: 228, height: max(125, shown.count * 25))
      list.distribution = .gravityAreas
      if editing { return }
      for t in shown {
        let b = NSButton(
          title: " " + t.name, image: swatch(t.ink, checked: assigned.contains(t.id)), target: self,
          action: #selector(toggle(_:)))
        b.identifier = .init(t.id)
        b.isBordered = false
        b.alignment = .left
        b.imagePosition = .imageLeading
        b.setAccessibilityLabel(
          (browsing ? "Filter by " : assigned.contains(t.id) ? "Remove " : "Add ") + t.name)
        b.heightAnchor.constraint(equalToConstant: 24).isActive = true
        b.widthAnchor.constraint(equalToConstant: 224).isActive = true
        list.addArrangedSubview(b)
      }
      if shown.isEmpty {
        let hint = NSTextField(
          wrappingLabelWithString: "Choose a color and click Add to create this tag.")
        hint.textColor = .secondaryLabelColor
        hint.widthAnchor.constraint(equalToConstant: 216).isActive = true
        list.addArrangedSubview(hint)
      }
      list.layoutSubtreeIfNeeded()
      if let first = list.arrangedSubviews.first { first.scrollToVisible(first.bounds) }
    }
    @objc func toggle(_ b: NSButton) {
      guard let id = b.identifier?.rawValue else { return }
      if browsing {
        filter?(id)
        pop.performClose(nil)
        return
      }
      if !assigned.insert(id).inserted { assigned.remove(id) }
      commit?(id, "", "")
      reload()
    }
    @objc func accept() {
      let name = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
      guard !name.isEmpty, !name.contains(","), !name.contains("|"), !name.contains("\n") else {
        NSSound.beep()
        return
      }
      if editing && tags.contains(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame }) {
        field.selectText(nil)
        NSSound.beep()
        return
      }
      if !editing,
        let t = tags.first(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame })
      {
        if browsing { filter?(t.id) } else if !assigned.contains(t.id) { commit?(t.id, "", "") }
      } else {
        commit?("", name, color)
      }
      pop.performClose(nil)
    }
  }

  final class OrganizationTable: NSTableView, NSTableViewDelegate, NSTableViewDataSource {
    typealias Machine = SidebarSnapshot.Machine
    typealias Tag = SidebarSnapshot.Tag
    enum Row {
      case header(String)
      case machine(Machine)
      case tag(Tag)
      case empty, allTags, clearFilter
    }
    var rows = [Row]()
    var snapshot = SidebarSnapshot()
    var chosen = ""
    var send: (String) -> Void = { _ in }
    var running: () -> Bool = { false }
    private var picker: TagPicker?
    private var refreshing = false
    private let dragType = NSPasteboard.PasteboardType("io.wawona.machine-row")
    override init(frame: NSRect) {
      super.init(frame: frame)
      headerView = nil
      style = .sourceList
      backgroundColor = .clear
      floatsGroupRows = false
      columnAutoresizingStyle = .lastColumnOnlyAutoresizingStyle
      let column = NSTableColumn(identifier: .init("Machine"))
      column.resizingMask = .autoresizingMask
      addTableColumn(column)
      delegate = self
      dataSource = self
      registerForDraggedTypes([dragType])
      setDraggingSourceOperationMask(.move, forLocal: true)
      setAccessibilityLabel("Machines")
      NotificationCenter.default.addObserver(
        self, selector: #selector(supplySearch(_:)), name: .init("ExactSidebarSearchCommands"),
        object: nil)
    }
    private var didClaimInitialFocus = false
    final class EmphasizedRowView: NSTableRowView {
      override var isEmphasized: Bool {
        get { window?.isKeyWindow ?? true }
        set {}
      }
    }
    func tableView(_ tv: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
      EmphasizedRowView()
    }
    override func viewDidMoveToWindow() {
      super.viewDidMoveToWindow()
      guard !didClaimInitialFocus, let window else { return }
      didClaimInitialFocus = true
      DispatchQueue.main.async { [weak self, weak window] in
        guard let self, let window, !self.isHiddenOrHasHiddenAncestor else { return }
        if window.firstResponder === window || window.firstResponder?.className == "SessionView" {
          window.makeFirstResponder(self)
        }
      }
    }
    required init?(coder: NSCoder) { nil }
    private func icon(_ m: Machine) -> NSImage {
      let symbol = m.icon.replacingOccurrences(of: "symbol:", with: "").replacingOccurrences(
        of: "sf/", with: "")
      return NSImage(systemSymbolName: symbol, accessibilityDescription: nil) ?? NSImage(
        systemSymbolName: "desktopcomputer", accessibilityDescription: nil)!
    }
    private var history: [String] {
      UserDefaults.standard.stringArray(forKey: "Machines.recentIDs") ?? []
    }
    private func choose(_ id: String) {
      UserDefaults.standard.set(
        [id] + history.filter { $0 != id }.prefix(7), forKey: "Machines.recentIDs")
      send("select|" + id)
    }
    @objc private func supplySearch(_ note: Notification) {
      guard let owner = note.object as? NSWindow, owner === window, !isHiddenOrHasHiddenAncestor,
        let menu = note.userInfo?["menu"] as? NSMenu
      else { return }
      let recent = history.compactMap { id in snapshot.machines.first { $0.id == id } }
      let suggestions = Array(
        (snapshot.machines.filter { $0.pinned } + snapshot.machines.filter { !$0.pinned }).prefix(4)
      )
      for (title, group) in [("Suggestions", suggestions), ("Recents", recent)] where !group.isEmpty
      {
        menu.addItem(.sectionHeader(title: title))
        for m in group {
          let item = SidebarCommand(m.name) { [weak self] in self?.choose(m.id) }
          let symbol =
            icon(m).withSymbolConfiguration(
              .init(pointSize: 13, weight: .medium).applying(.init(paletteColors: [.white])))
            ?? icon(m)
          item.image = NSImage(size: NSSize(width: 24, height: 24), flipped: false) { _ in
            NSColor.systemTeal.setFill()
            NSBezierPath(
              roundedRect: NSRect(x: 1, y: 1, width: 22, height: 22), xRadius: 6, yRadius: 6
            ).fill()
            let size = symbol.size
            symbol.draw(
              at: NSPoint(x: 12 - size.width / 2, y: 12 - size.height / 2), from: .zero,
              operation: .sourceOver, fraction: 1)
            return true
          }
          menu.addItem(item)
        }
      }
    }
    func expanded(_ s: String) -> Bool {
      !UserDefaults.standard.bool(forKey: "Machines.collapsed." + s)
    }
    func rebuild() {
      refreshing = true
      defer { refreshing = false }
      rows = []
      let all = snapshot.searching || !snapshot.filter.isEmpty
      if !snapshot.filter.isEmpty { rows.append(.clearFilter) }
      if !all { rows.append(.header("Pinned")) }
      if expanded("Pinned") && !all {
        rows += snapshot.machines.filter { $0.pinned }.map(Row.machine)
      }
      rows.append(.header("Machines"))
      if expanded("Machines") || all {
        rows += snapshot.machines.filter { all || !expanded("Pinned") || !$0.pinned }.map(
          Row.machine)
        if snapshot.machines.isEmpty { rows.append(.empty) }
      }
      rows.append(.header("Tags"))
      if expanded("Tags") {
        rows += snapshot.tags.map(Row.tag)
        rows.append(.allTags)
      }
      reloadData()
      let selected = rows.firstIndex { r in
        switch r {
        case .machine(let m): return m.id == chosen
        case .tag(let t):
          return t.id == snapshot.filter && !snapshot.machines.contains { $0.id == chosen }
        default: return false
        }
      }
      selectRowIndexes(
        selected.map { IndexSet(integer: $0) } ?? IndexSet(), byExtendingSelection: false)
    }
    func numberOfRows(in tableView: NSTableView) -> Int { rows.count }
    func tableView(_ tv: NSTableView, heightOfRow row: Int) -> CGFloat {
      switch rows[row] {
      case .header: return 25
      case .machine: return 36
      default: return 32
      }
    }
    func tableView(_ tv: NSTableView, shouldSelectRow row: Int) -> Bool {
      switch rows[row] {
      case .empty, .header, .allTags, .clearFilter: return false
      default: return true
      }
    }
    func tableViewSelectionDidChange(_ n: Notification) {
      guard !refreshing, rows.indices.contains(selectedRow) else { return }
      switch rows[selectedRow] {
      case .machine(let m): choose(m.id)
      case .tag(let t): send("filter|" + t.id)
      default: break
      }
    }
    override func mouseDown(with event: NSEvent) {
      let i = row(at: convert(event.locationInWindow, from: nil))
      if event.modifierFlags.contains(.control) {
        rightMouseDown(with: event)
        return
      }
      if i >= 0, case .tag(let t) = rows[i], t.id == snapshot.filter {
        send("filter|" + t.id)
        return
      }
      super.mouseDown(with: event)
    }
    @objc private func clearFilter() { send("filter|" + snapshot.filter) }
    @objc private func filterColor(_ b: NSButton) {
      if let color = b.identifier?.rawValue { send("filter|color:" + color) }
    }
    @objc func collapse(_ b: NSButton) {
      let key = b.title
      UserDefaults.standard.set(expanded(key), forKey: "Machines.collapsed." + key)
      rebuild()
    }
    func tableView(_ tv: NSTableView, viewFor col: NSTableColumn?, row i: Int) -> NSView? {
      let cell = NSTableCellView()
      var items = [NSView]()
      switch rows[i] {
      case .header(let s):
        let b = SectionToggle(title: s, target: self, action: #selector(collapse(_:)))
        b.isBordered = false
        b.setButtonType(.momentaryPushIn)
        b.alignment = .left
        b.font = .systemFont(ofSize: 11, weight: .semibold)
        b.contentTintColor = .secondaryLabelColor
        b.image = NSImage(
          systemSymbolName: expanded(s) ? "chevron.down" : "chevron.right",
          accessibilityDescription: nil)
        b.imagePosition = .noImage
        b.setAccessibilityLabel(s)
        b.setAccessibilityValue(expanded(s) ? "Expanded" : "Collapsed")
        items = [b]
      case .machine(let m):
        let image = NSImageView(image: icon(m))
        image.symbolConfiguration = .init(pointSize: 15, weight: .regular)
        let name = NSTextField(labelWithString: m.name)
        name.lineBreakMode = .byTruncatingTail
        name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let sub = NSTextField(labelWithString: m.kind == "PORT" ? "Local" : "Remote")
        sub.font = .systemFont(ofSize: 10)
        sub.textColor = .secondaryLabelColor
        let text = NSStackView(views: [name, sub])
        text.orientation = .vertical
        text.alignment = .leading
        text.spacing = 0
        items = [image, text, NSView()]
        let dots = NSStackView()
        dots.spacing = -10
        for t in snapshot.tags.filter({ m.tags.contains($0.id) }).prefix(3) {
          let dot = NSImageView(image: swatch(t.ink, diameter: 10, ring: true))
          dot.setAccessibilityLabel(t.name)
          dots.addArrangedSubview(dot)
        }
        if !dots.arrangedSubviews.isEmpty { items.append(dots) }
        cell.setAccessibilityIdentifier("wwn.machines.row." + m.id)
      case .tag(let t):
        let label = NSTextField(labelWithString: t.name)
        label.lineBreakMode = .byTruncatingTail
        let dot = NSButton(image: swatch(t.ink), target: self, action: #selector(filterColor(_:)))
        dot.isBordered = false
        dot.identifier = .init(t.color)
        dot.toolTip = "Filter by color: " + t.color
        dot.setAccessibilityLabel(dot.toolTip!)
        dot.widthAnchor.constraint(equalToConstant: 20).isActive = true
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        items = [dot, label, NSView()]
        if t.id == snapshot.filter || snapshot.filter == "color:" + t.color {
          items.append(
            NSImageView(
              image: NSImage(systemSymbolName: "checkmark", accessibilityDescription: "Filtering")!)
          )
        }
      case .clearFilter:
        let filter =
          snapshot.tags.first { $0.id == snapshot.filter }?.name
          ?? snapshot.filter.replacingOccurrences(of: "color:", with: "Color: ")
        let b = NSButton(
          title: " " + filter,
          image: NSImage(systemSymbolName: "xmark.circle.fill", accessibilityDescription: nil)!,
          target: self, action: #selector(clearFilter))
        b.isBordered = false
        b.imagePosition = .imageLeading
        b.alignment = .left
        b.contentTintColor = .controlAccentColor
        b.setAccessibilityLabel("Clear filter: " + filter)
        b.toolTip = "Clear filter: " + filter
        items = [b]
      case .allTags:
        let rings = NSImage(size: .init(width: 20, height: 18), flipped: false) { _ in
          NSColor.secondaryLabelColor.setStroke()
          for x in [1.5, 6.5] {
            let ring = NSBezierPath(ovalIn: .init(x: x, y: 3, width: 11.5, height: 11.5))
            ring.lineWidth = 1.3
            ring.stroke()
          }
          return true
        }
        let b = NSButton(
          title: " All Tags…", image: rings, target: self, action: #selector(allTags(_:)))
        b.imagePosition = .imageLeading
        b.alignment = .left
        b.isBordered = false
        items = [b]
      case .empty: items = [NSTextField(labelWithString: "No matching machines")]
      }
      let stack = NSStackView(views: items)
      stack.distribution = .fill
      stack.spacing = 7
      if case .tag = rows[i] { stack.spacing = 6 }
      stack.translatesAutoresizingMaskIntoConstraints = false
      cell.addSubview(stack)
      NSLayoutConstraint.activate([
        stack.leadingAnchor.constraint(equalTo: cell.leadingAnchor, constant: 6),
        stack.trailingAnchor.constraint(equalTo: cell.trailingAnchor, constant: -6),
        stack.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
      ])
      return cell
    }
    @objc private func allTags(_ b: NSButton) {
      let p = TagPicker()
      picker = p
      p.browsing = true
      p.tags = snapshot.tags
      p.assigned = [snapshot.filter]
      p.filter = { [weak self] id in self?.send("filter|" + id) }
      p.commit = { [weak self] _, name, color in self?.send("rename||" + name + "|" + color) }
      p.open(b)
    }
    override func rightMouseDown(with event: NSEvent) {
      if let m = menu(for: event) { NSMenu.popUpContextMenu(m, with: event, for: self) }
    }
    override func menu(for event: NSEvent) -> NSMenu? {
      let i = row(at: convert(event.locationInWindow, from: nil))
      guard rows.indices.contains(i), let cell = view(atColumn: 0, row: i, makeIfNecessary: false)
      else { return nil }
      let menu = NSMenu()
      menu.autoenablesItems = false
      let dispatch = send
      func item(_ title: String, _ event: String, _ enabled: Bool = true) {
        let command = SidebarCommand(title) { dispatch(event) }
        let icons = [
          "Focus": "macwindow", "Stop": "stop.fill", "Start": "play.fill",
          "Edit Machine…": "pencil", "Pin": "pin", "Unpin": "pin.slash", "Sort by Tag": "tag",
          "Use Original Order": "arrow.uturn.backward", "Move Up": "arrow.up",
          "Move Down": "arrow.down",
        ]
        command.image = NSImage(
          systemSymbolName: icons[title] ?? "line.3.horizontal.decrease",
          accessibilityDescription: nil)
        command.isEnabled = enabled
        menu.addItem(command)
      }
      switch rows[i] {
      case .machine(let m):
        let local = m.kind == "PORT"
        if local && running() {
          item("Focus", "start|" + m.id)
          item("Stop", "stop|" + m.id)
        } else {
          item("Start", "start|" + m.id, local)
        }
        menu.addItem(.separator())
        item("Edit Machine…", "edit|" + m.id)
        item(
          m.pinned ? "Unpin" : "Pin", (m.pinned ? "unpin|" : "pin|") + m.id,
          m.pinned || snapshot.pins < 6)
        menu.addItem(.separator())
        let strip = NSStackView()
        strip.frame = NSRect(x: 0, y: 0, width: 238, height: 34)
        strip.edgeInsets = .init(top: 3, left: 11, bottom: 3, right: 59)
        strip.distribution = .fillEqually
        strip.spacing = 3
        let tags = SidebarCommand("Tags…") {}
        for name in SidebarSnapshot.names {
          let t =
            snapshot.tags.first { $0.color == name && m.tags.contains($0.id) }
            ?? snapshot.tags.first { $0.color == name }
          let selected = t.map { m.tags.contains($0.id) } ?? false
          let b = QuickColor(
            image: swatch(SidebarSnapshot.colors[name]!, checked: selected, diameter: 14),
            target: self, action: #selector(quick(_:)))
          b.isBordered = false
          b.toolTip = (selected ? "Remove " : "Add ") + (t?.name ?? name)
          b.setAccessibilityLabel(b.toolTip!)
          b.identifier = .init(
            t.map { "toggle|" + m.id + "|" + $0.id } ?? "create|" + m.id + "|" + name + "|" + name)
          b.hint = { [weak b, weak tags] inside in
            b?.image = swatch(tagInk(name), checked: selected, hover: inside, diameter: 14)
            tags?.title =
              inside ? (selected ? "Remove " : "Add ") + "“" + (t?.name ?? name) + "”" : "Tags…"
          }
          strip.addArrangedSubview(b)
        }
        let quick = NSMenuItem()
        quick.view = strip
        menu.addItem(quick)
        tags.run = { [weak self, weak cell] in
          guard let self, let cell else { return }
          let p = TagPicker()
          self.picker = p
          p.tags = self.snapshot.tags
          p.machine = m.name
          p.assigned = Set(m.tags)
          p.commit = { id, name, color in
            dispatch(
              id.isEmpty ? "create|" + m.id + "|" + name + "|" + color : "toggle|" + m.id + "|" + id
            )
          }
          p.open(cell)
        }
        tags.image = NSImage(systemSymbolName: "tag", accessibilityDescription: nil)
        menu.addItem(tags)
        menu.addItem(.separator())
        item(snapshot.sorted ? "Use Original Order" : "Sort by Tag", "sort|")
      case .tag(let t):
        menu.addItem(
          SidebarCommand("Edit Tag…") { [weak self, weak cell] in
            guard let self, let cell else { return }
            let p = TagPicker()
            self.picker = p
            p.editing = true
            p.tags = self.snapshot.tags.filter { $0.id != t.id }
            p.color = t.color
            p.field.stringValue = t.name
            p.commit = { _, name, color in dispatch("rename|" + t.id + "|" + name + "|" + color) }
            p.open(cell)

          })
        item("Filter by " + t.color, "filter|color:" + t.color)
        item("Move Up", "up|" + t.id, t.id != snapshot.tags.first?.id)
        item("Move Down", "down|" + t.id, t.id != snapshot.tags.last?.id)
        menu.addItem(.separator())
        menu.addItem(
          SidebarCommand("Delete Tag…") {
            let alert = NSAlert()
            alert.messageText = "Delete “" + t.name + "” everywhere?"
            alert.informativeText = "All machines will be kept."
            alert.addButton(withTitle: "Delete")
            alert.addButton(withTitle: "Cancel")
            if alert.runModal() == .alertFirstButtonReturn { dispatch("delete|" + t.id) }
          })
      default: return nil
      }
      return menu
    }
    @objc func quick(_ b: NSButton) {
      guard let action = b.identifier?.rawValue else { return }
      b.enclosingMenuItem?.menu?.cancelTracking()
      send(action)
    }
    func tableView(_ tv: NSTableView, pasteboardWriterForRow i: Int) -> NSPasteboardWriting? {
      let p = NSPasteboardItem()
      switch rows[i] {
      case .machine(let m): p.setString("assign|" + m.id, forType: dragType)
      case .tag(let t): p.setString("move|" + t.id, forType: dragType)
      default: return nil
      }
      return p
    }
    func tableView(
      _ tv: NSTableView, validateDrop info: NSDraggingInfo, proposedRow i: Int,
      proposedDropOperation op: NSTableView.DropOperation
    ) -> NSDragOperation {
      guard info.draggingSource as? NSTableView === self, rows.indices.contains(i),
        case .tag = rows[i]
      else { return [] }
      setDropRow(i, dropOperation: .on)
      return .move
    }
    func tableView(
      _ tv: NSTableView, acceptDrop info: NSDraggingInfo, row i: Int,
      dropOperation op: NSTableView.DropOperation
    ) -> Bool {
      guard info.draggingSource as? NSTableView === self, rows.indices.contains(i),
        case .tag(let t) = rows[i], let value = info.draggingPasteboard.string(forType: dragType)
      else { return false }
      send(value + "|" + t.id)
      return true
    }
  }

  private final class ProfilePanel: NSView, NSComboBoxDelegate {
    var send: (String) -> Void = { _ in }
    private var picker: TagPicker?
    private var catalog = SidebarSnapshot()
    private var labels = [String]()
    private var custom = [String: String]()
    private var editing = false
    private var id = ""
    private var preview = NSImageView()
    private static var cached: NSImage?
    private let bridgeState = NSTextField(labelWithString: "")
    @objc private func listen() {
      let configured = last["info-socket"] ?? ""
      let path =
        ProcessInfo.processInfo.environment["WWN_BRIDGE_CONTROL"] ?? "/tmp/wawona-bridge.sock"
      guard configured.isEmpty || configured == path else {
        bridgeState.stringValue = "Host listens on " + path
        return
      }
      guard CompositorHostInProcess.preparePort(forceSSD: last["force-ssd"] == "true") != nil else {
        bridgeState.stringValue = "Could not start the compositor"
        return
      }
      bridgeState.stringValue = "Starting bridge…"
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in
        self?.bridgeState.stringValue =
          FileManager.default.fileExists(atPath: path)
          ? "Listening on " + path : "Bridge unavailable"
      }
    }
    private var actions = [String]()
    private let stack = NSStackView()
    private func button(_ name: String, _ symbol: String, _ action: String) -> NSButton {
      let b = NSButton(
        title: name, image: NSImage(systemSymbolName: symbol, accessibilityDescription: nil)!,
        target: self, action: #selector(performAction(_:)))
      b.imagePosition = .imageLeading
      b.tag = actions.count
      actions.append(action)
      b.setAccessibilityLabel(name)
      return b
    }
    private func publish() {
      guard let data = try? JSONEncoder().encode(custom),
        let colors = String(data: data, encoding: .utf8)
      else { return }
      send(labels.joined(separator: ", ") + "|" + colors)
    }
    @objc private func performAction(_ b: NSButton) {
      let action = actions[b.tag]
      if action == "tags" {
        let p = TagPicker()
        picker = p
        p.tags = catalog.tags
        p.machine = title
        p.assigned = Set(p.tags.filter { labels.contains($0.name) }.map(\.id))
        p.commit = { [weak self] key, name, color in
          guard let self else { return }
          self.send(
            key.isEmpty
              ? "create|" + self.id + "|" + name + "|" + color : "toggle|" + self.id + "|" + key)
        }
        p.open(b)
      } else if action.hasPrefix("remove:") {
        labels.removeAll { $0 == String(action.dropFirst(7)) }
        publish()
      } else {
        send(action)
      }
    }
    private var title = ""
    private func text(_ title: String, _ secondary: Bool = false) -> NSTextField {
      let t = NSTextField(labelWithString: title)
      t.lineBreakMode = .byTruncatingTail
      t.toolTip = title
      t.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
      if secondary { t.textColor = .secondaryLabelColor }
      return t
    }
    private func line(_ views: [NSView], _ height: CGFloat) -> NSStackView {
      let row = NSStackView(views: views)
      row.alignment = .centerY
      row.spacing = 8
      row.heightAnchor.constraint(equalToConstant: height).isActive = true
      return row
    }
    private func group(_ title: String, _ entries: [(String, String, String)]) {
      let heading = text(title)
      heading.font = .systemFont(ofSize: 13, weight: .semibold)
      stack.addArrangedSubview(line([heading, NSView()], 18))
      let box = NSStackView()
      box.orientation = .vertical
      box.spacing = 0
      box.edgeInsets = .init(top: 0, left: 0, bottom: 2, right: 0)
      for (i, entry) in entries.enumerated() {
        if i > 0 {
          let rule = NSBox()
          rule.boxType = .separator
          box.addArrangedSubview(rule)
        }
        let symbol = NSImageView(
          image: NSImage(systemSymbolName: entry.0, accessibilityDescription: nil)!)
        symbol.contentTintColor = .secondaryLabelColor
        symbol.widthAnchor.constraint(equalToConstant: 19).isActive = true
        let label = text(entry.1)
        label.setContentCompressionResistancePriority(.required, for: .horizontal)
        let value = text(entry.2, true)
        value.isSelectable = true
        value.alignment = .right
        box.addArrangedSubview(line([symbol, label, NSView(), value], 36))
      }
      stack.addArrangedSubview(box)
    }
    private let entry = NSComboBox()
    private let colorWell = NSColorWell()
    private func matchingTag(_ value: String) -> SidebarSnapshot.Tag? {
      catalog.tags.first { $0.name.caseInsensitiveCompare(value) == .orderedSame }
    }
    func comboBoxSelectionDidChange(_ notification: Notification) {
      guard entry.indexOfSelectedItem >= 0, let name = entry.objectValueOfSelectedItem as? String,
        let t = matchingTag(name)
      else { return }
      colorWell.color = t.ink
    }
    @objc private func insertTag() {
      let raw = entry.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
      guard !raw.isEmpty, !raw.contains(","), !raw.contains("|"),
        !raw.contains(where: { $0.isNewline })
      else {
        entry.selectText(nil)
        NSSound.beep()
        return
      }
      let name = matchingTag(raw)?.name ?? raw
      guard !labels.contains(name) else {
        entry.selectText(nil)
        return
      }
      if matchingTag(name) == nil, let c = colorWell.color.usingColorSpace(.sRGB) {
        custom[name] = String(
          format: "#%02X%02X%02X",
          arguments: [c.redComponent, c.greenComponent, c.blueComponent].map {
            Int(($0 * 255).rounded())
          })
      }
      labels.append(name)
      entry.stringValue = ""
      colorWell.deactivate()
      publish()
    }
    private func tagRow() {
      let list = NSStackView()
      list.spacing = 5
      for name in labels {
        let ink = catalog.tags.first { $0.name == name }?.ink ?? tagInk(custom[name] ?? "Blue")
        list.addArrangedSubview(NSImageView(image: swatch(ink, diameter: 10)))
        list.addArrangedSubview(text(name))
        if editing {
          let remove = button("Remove " + name, "xmark.circle.fill", "remove:" + name)
          remove.isBordered = false
          remove.imagePosition = .imageOnly
          remove.toolTip = "Remove " + name
          list.addArrangedSubview(remove)
        }
      }
      if labels.isEmpty { list.addArrangedSubview(text("No tags", true)) }
      let scroll = NSScrollView()
      scroll.drawsBackground = false
      scroll.hasHorizontalScroller = true
      scroll.autohidesScrollers = true
      list.frame = NSRect(origin: .zero, size: NSSize(width: list.fittingSize.width, height: 31))
      scroll.documentView = list
      if editing {
        entry.removeAllItems()
        entry.addItems(withObjectValues: catalog.tags.map(\.name).filter { !labels.contains($0) })
        entry.completes = true
        entry.delegate = self
        entry.placeholderString = "Choose a tag or type a new name"
        entry.setAccessibilityLabel("Find or create a tag")
        entry.target = self
        entry.action = #selector(insertTag)
        entry.cell?.sendsActionOnEndEditing = false
        entry.setContentHuggingPriority(.defaultLow, for: .horizontal)
        colorWell.color = .systemBlue
        colorWell.setAccessibilityLabel("New tag color")
        colorWell.toolTip = "Choose a color for a new tag"
        colorWell.widthAnchor.constraint(equalToConstant: 32).isActive = true
        let add = NSButton(
          title: "Add", image: NSImage(systemSymbolName: "plus", accessibilityDescription: nil)!,
          target: self, action: #selector(insertTag))
        add.imagePosition = .imageLeading
        add.setAccessibilityLabel("Add tag")
        stack.addArrangedSubview(line([text("Tags"), entry, colorWell, add], 30))
        stack.addArrangedSubview(line([scroll], 34))
      } else {
        stack.addArrangedSubview(line([scroll, button("Tags…", "tag", "tags")], 34))
      }
    }
    override init(frame: NSRect) {
      super.init(frame: frame)
      stack.orientation = .vertical
      stack.spacing = 9
      stack.translatesAutoresizingMaskIntoConstraints = false
      addSubview(stack)
      NSLayoutConstraint.activate([
        stack.topAnchor.constraint(equalTo: topAnchor, constant: 6),
        stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8),
        stack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
      ])
      NotificationCenter.default.addObserver(
        self, selector: #selector(frameReady(_:)), name: .init("WWNMachineFrame"), object: nil)
    }
    required init?(coder: NSCoder) { nil }
    private let controls = PortControls(frame: .zero)
    private var enabled = false
    @objc private func frameReady(_ n: Notification) {
      guard enabled, let source = n.object as? NSWindow, source === PortSession.shared.surface,
        let image = n.userInfo?["image"] as? NSImage
      else { return }
      Self.cached = image
      preview.image = image
      preview.imageScaling = .scaleProportionallyUpOrDown
      preview.setAccessibilityLabel("GTK Hello session preview")
    }
    private var last = [String: String]()
    private var lastCompactHeader: Bool?
    override func layout() {
      super.layout()
      let isCompact = bounds.width > 10 && bounds.width < 460
      if isCompact != lastCompactHeader && !last.isEmpty && !editing {
        let saved = last
        last = [:]
        configure(saved)
      }
    }
    func configure(_ props: [String: String]) {
      if last == props { return }
      if !last.isEmpty, props["machine-id"] == "inspector",
        last.filter({ $0.key != "port-command" && $0.key != "snapshot" })
          == props.filter({ $0.key != "port-command" && $0.key != "snapshot" }),
        props["snapshot"] == last["snapshot"]
      {
        last = props
        if props["info-kind"] == "PORT" { controls.configure(props) }
        return
      }
      last = props
      let v: (String) -> String = { props["info-" + $0] ?? "" }
      catalog =
        (try? JSONDecoder().decode(SidebarSnapshot.self, from: Data((props["snapshot"] ?? "").utf8)))
        ?? SidebarSnapshot()
      editing = props["machine-id"] == "draft-tags"
      title = props["client-key"] ?? ""
      id = props["selection"] ?? ""
      labels = (editing ? id : v("labels")).split(separator: ",").map {
        $0.trimmingCharacters(in: .whitespaces)
      }
      actions = []
      stack.arrangedSubviews.forEach { $0.removeFromSuperview() }
      if editing {
        custom = (try? JSONDecoder().decode([String: String].self, from: Data(title.utf8))) ?? [:]
        tagRow()
        return
      }
      let local = v("kind") == "PORT" || v("labels").split(separator: ",").contains { $0.trimmingCharacters(in: .whitespaces).caseInsensitiveCompare("Local") == .orderedSame }
      let isPort = v("kind") == "PORT"
      enabled = isPort && v("preview") == "yes" && id == "ports-gtk"
      if isPort {
        RootlessPresentRouter.shared.wantsThumbnail = { [weak self] source in
          self?.enabled == true && source === PortSession.shared.surface
        }
      }
      let pinned = v("pinned") == "yes"
      let kindCaption = isPort ? "Local application" : (local ? "Local container" : "Remote machine")
      let name = text(title)
      name.font = .systemFont(ofSize: 22, weight: .semibold)
      name.lineBreakMode = .byTruncatingTail
      name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
      let details = NSStackView(views: [
        name, text(kindCaption, true),
      ])
      details.orientation = .vertical
      details.alignment = .leading
      details.spacing = 3
      preview = NSImageView(
        image: NSImage(
          systemSymbolName: isPort ? "macwindow" : (local ? "shippingbox" : "desktopcomputer"),
          accessibilityDescription: kindCaption)!)
      preview.symbolConfiguration = .init(pointSize: 36, weight: .light)
      preview.contentTintColor = .controlAccentColor
      if local && !enabled { Self.cached = nil }
      if enabled, let cached = Self.cached {
        preview.image = cached
        preview.imageScaling = .scaleProportionallyUpOrDown
      }
      preview.widthAnchor.constraint(equalToConstant: 72).isActive = true
      preview.heightAnchor.constraint(equalToConstant: 56).isActive = true
      let compactHeader = bounds.width > 10 && bounds.width < 460
      lastCompactHeader = compactHeader
      let pin = button(
        pinned ? "Unpin" : "Pin", pinned ? "pin.slash" : "pin", (pinned ? "unpin|" : "pin|") + id)
      pin.isEnabled = pinned || catalog.pins < 6
      pin.setContentCompressionResistancePriority(.required, for: .horizontal)
      let editBtn = button("Edit…", "pencil", "edit|" + id)
      editBtn.setContentCompressionResistancePriority(.required, for: .horizontal)
      if compactHeader {
        stack.addArrangedSubview(line([preview, details, NSView()], 64))
        stack.addArrangedSubview(line([pin, editBtn, NSView()], 30))
      } else {
        stack.addArrangedSubview(
          line([preview, details, NSView(), pin, editBtn], 68))
      }
      if isPort {
        controls.configure(props)
        stack.addArrangedSubview(line([controls, NSView()], 36))
      } else {
        bridgeState.stringValue = "Guest must connect to this Mac"
        bridgeState.textColor = .secondaryLabelColor
        bridgeState.lineBreakMode = .byTruncatingTail
        bridgeState.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let start = NSButton(
          title: "Start Bridge",
          image: NSImage(systemSymbolName: "play.fill", accessibilityDescription: nil)!,
          target: self, action: #selector(listen))
        start.imagePosition = .imageLeading
        start.bezelStyle = .push
        if #available(macOS 26.0, *) { start.borderShape = .capsule }
        start.bezelColor = .controlAccentColor
        start.controlSize = .large
        start.setContentCompressionResistancePriority(.required, for: .horizontal)
        stack.addArrangedSubview(line([start, bridgeState, NSView()], 36))
      }
      tagRow()
      let endpoint =
        v("scope") == "SSH" && !v("endpoint").isEmpty
        ? v("endpoint")
        : v("scope") == "BRIDGE" && !v("socket").isEmpty ? v("socket") : v("subtitle")
      group(
        "Connection",
        [
          ("network", isPort ? "Executable" : "Endpoint", isPort ? v("subtitle") : endpoint),
          (
            "square.stack.3d.up", isPort ? "Source" : "Method",
            isPort ? "Wawona Ports" : v("scope").capitalized
          ),
        ])
      let inherit = v("launch") == "inherit"
      let launch = inherit ? v("behavior") : v("launch")
      let useDefault = v("decoration") == "inherit"
      let server = (useDefault ? v("ssd") : v("decoration")) == "true"
      var sessionRows: [(String, String, String)] = []
      if isPort && id == "ports-gtk" {
        let choice = ["tab": "New Tab", "window": "New Window", "ask": "Ask"][launch] ?? "Auto"
        sessionRows.append(("macwindow", "Open in", (inherit ? "Default · " : "") + choice))
      }
      sessionRows.append((
        "rectangle.topthird.inset.filled", "Decorations",
        (useDefault ? "Default · " : "") + (server ? "Server" : "Client")
      ))
      group("Session", sessionRows)
      let caption = text("Notes")
      caption.font = .systemFont(ofSize: 13, weight: .semibold)
      stack.addArrangedSubview(line([caption, NSView()], 18))
      let notes = NSTextView(frame: NSRect(x: 0, y: 0, width: 320, height: 52))
      notes.isEditable = false
      notes.isSelectable = true
      notes.drawsBackground = false
      notes.font = .systemFont(ofSize: 13)
      notes.textColor = .secondaryLabelColor
      notes.string = v("summary").isEmpty ? "No notes" : v("summary")
      notes.textContainer?.lineFragmentPadding = 0
      notes.textContainer?.widthTracksTextView = true
      notes.isVerticallyResizable = true
      let scroll = NSScrollView()
      scroll.drawsBackground = false
      scroll.hasVerticalScroller = true
      scroll.autohidesScrollers = true
      scroll.heightAnchor.constraint(equalToConstant: 52).isActive = true
      notes.autoresizingMask = [.width]
      notes.setAccessibilityLabel("Notes")
      scroll.documentView = notes
      stack.addArrangedSubview(scroll)
    }
  }

  final class ProfilePresentation: ExactNativeInstance {
    private let panel = MainActor.assumeIsolated { ProfilePanel(frame: .zero) }
    override var view: ExactNativeView { panel }
    override init(events: ExactNativeEvents) {
      super.init(events: events)
      MainActor.assumeIsolated { panel.send = { events.change($0) } }
    }
    override func setProps(_ props: [String: String]) throws {
      MainActor.assumeIsolated { panel.configure(props) }
    }
  }
#endif
