import UIKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(_ application: UIApplication,
                     configurationForConnecting session: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let config = UISceneConfiguration(name: nil, sessionRole: session.role)
        config.delegateClass = ReferenceScene.self
        return config
    }
}

final class ReferenceScene: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession,
               options: UIScene.ConnectionOptions) {
        guard let windowScene = scene as? UIWindowScene else { return }
        let win = UIWindow(windowScene: windowScene)
        let split = UISplitViewController(style: .doubleColumn)
        split.preferredDisplayMode = .oneBesideSecondary
        split.preferredSplitBehavior = .tile

        let sidebar = SidebarViewController()
        let detail = DetailViewController()
        let primaryNav = UINavigationController(rootViewController: sidebar)
        primaryNav.navigationBar.prefersLargeTitles = true
        let detailNav = UINavigationController(rootViewController: detail)

        split.setViewController(primaryNav, for: .primary)
        split.setViewController(detailNav, for: .secondary)
        split.preferredDisplayMode = .oneBesideSecondary
        split.show(.primary)

        win.rootViewController = split
        win.makeKeyAndVisible()
        window = win
    }
}

final class SidebarViewController: UICollectionViewController, UISearchResultsUpdating {
    enum Section: Int, CaseIterable {
        case pinned, machines, tags
        var title: String {
            switch self {
            case .pinned: return "Pinned"
            case .machines: return "Machines"
            case .tags: return "Tags"
            }
        }
    }

    struct Item: Hashable {
        let title: String
        let subtitle: String?
        let symbol: String
        let tint: UIColor
    }

    private let items: [Section: [Item]] = [
        .pinned: [
            Item(title: "Desktop Linux", subtitle: "Remote", symbol: "desktopcomputer", tint: .systemBlue),
        ],
        .machines: [
            Item(title: "Travel laptop", subtitle: "Remote", symbol: "laptopcomputer", tint: .systemGreen),
            Item(title: "Lab box", subtitle: "Remote", symbol: "link", tint: .systemPurple),
        ],
        .tags: [
            Item(title: "Local", subtitle: nil, symbol: "circle.fill", tint: .systemBlue),
            Item(title: "Home", subtitle: nil, symbol: "circle.fill", tint: .systemGreen),
            Item(title: "Work", subtitle: nil, symbol: "circle.fill", tint: .systemOrange),
            Item(title: "Remote", subtitle: nil, symbol: "circle.fill", tint: .systemPurple),
            Item(title: "All Tags...", subtitle: nil, symbol: "circlebadge.2", tint: .secondaryLabel),
        ],
    ]

    enum Row: Hashable {
        case header(String)
        case item(Item)
    }

    private var dataSource: UICollectionViewDiffableDataSource<Section, Row>!

    init() {
        var config = UICollectionLayoutListConfiguration(appearance: .sidebar)
        config.headerMode = .firstItemInSection
        super.init(collectionViewLayout: UICollectionViewCompositionalLayout.list(using: config))
    }

    required init?(coder: NSCoder) { fatalError() }

    override func viewDidLoad() {
        super.viewDidLoad()
        title = "Wawona"
        navigationItem.largeTitleDisplayMode = .automatic
        navigationItem.rightBarButtonItems = [
            UIBarButtonItem(image: UIImage(systemName: "plus"), style: .plain, target: nil, action: nil),
            UIBarButtonItem(image: UIImage(systemName: "gearshape"), style: .plain, target: nil, action: nil),
        ]

        let search = UISearchController(searchResultsController: nil)
        search.searchResultsUpdater = self
        search.obscuresBackgroundDuringPresentation = false
        search.searchBar.placeholder = "Search"
        navigationItem.searchController = search
        navigationItem.hidesSearchBarWhenScrolling = false

        let headerReg = UICollectionView.CellRegistration<UICollectionViewListCell, String> { cell, _, title in
            var content = cell.defaultContentConfiguration()
            content.text = title
            cell.contentConfiguration = content
            cell.accessories = [.outlineDisclosure()]
        }

        let cellReg = UICollectionView.CellRegistration<UICollectionViewListCell, Item> { cell, _, item in
            var content = cell.defaultContentConfiguration()
            content.text = item.title
            content.secondaryText = item.subtitle
            content.secondaryTextProperties.color = .secondaryLabel
            content.image = UIImage(systemName: item.symbol)
            content.imageProperties.tintColor = item.tint
            cell.contentConfiguration = content
        }

        let ds = UICollectionViewDiffableDataSource<Section, Row>(collectionView: collectionView) { cv, ip, row in
            switch row {
            case .header(let title):
                return cv.dequeueConfiguredReusableCell(using: headerReg, for: ip, item: title)
            case .item(let item):
                return cv.dequeueConfiguredReusableCell(using: cellReg, for: ip, item: item)
            }
        }
        self.dataSource = ds
        var snap = NSDiffableDataSourceSnapshot<Section, Row>()
        snap.appendSections(Section.allCases)
        ds.apply(snap, animatingDifferences: false)
        for sec in Section.allCases {
            var sectionSnap = NSDiffableDataSourceSectionSnapshot<Row>()
            let h = Row.header(sec.title)
            sectionSnap.append([h])
            sectionSnap.append((items[sec] ?? []).map(Row.item), to: h)
            sectionSnap.expand([h])
            ds.apply(sectionSnap, to: sec, animatingDifferences: false)
        }
        collectionView.selectItem(at: IndexPath(item: 1, section: 0), animated: false, scrollPosition: [])
    }

    func updateSearchResults(for searchController: UISearchController) {}
}

final class DetailViewController: UIViewController {
    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        title = "Desktop Linux"
        navigationItem.largeTitleDisplayMode = .never
        let label = UILabel()
        label.text = "Stock UIKit UISplitViewController Reference Lab\nUICollectionLayoutListConfiguration(.sidebar) · UISearchController · prefersLargeTitles"
        label.numberOfLines = 0
        label.textAlignment = .center
        label.textColor = .secondaryLabel
        label.font = .preferredFont(forTextStyle: .footnote)
        label.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(label)
        NSLayoutConstraint.activate([
            label.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            label.centerYAnchor.constraint(equalTo: view.centerYAnchor),
            label.leadingAnchor.constraint(greaterThanOrEqualTo: view.leadingAnchor, constant: 24),
            label.trailingAnchor.constraint(lessThanOrEqualTo: view.trailingAnchor, constant: -24),
        ])
    }
}
