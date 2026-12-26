// iOS/iPadOS/tvOS/visionOS compositor viewport for `local/wawona-present`.
// Mounts a dark session viewport ready for CAMetalLayer + static `libwawona.a`
// attachment once the platform compositor slice is linked.
import Foundation
import UIKit
import ExactAppModules

@MainActor
final class WawonaPresentModule: ExactModule {
    override class var views: [String: ExactNativeFactory] {
        let factory = LocalWawonaPresent_WaylandPresent.factory { _, events in
            WawonaPresentIosInstance(events: events)
        }
        return [
            "wayland-present": factory,
            "local-s14-wawona-present-wayland-present": factory,
        ]
    }
}

@MainActor
private final class WawonaPresentIosInstance: LocalWawonaPresent_WaylandPresent {
    private let container = UIView()
    private let stack = UIStackView()
    private let badge = UILabel()
    private let titleLabel = UILabel()
    private let detailLabel = UILabel()
    private let metaLabel = UILabel()

    override var view: UIView { container }

    override init(events: ExactNativeEvents) {
        super.init(events: events)
        container.backgroundColor = UIColor(red: 0.043, green: 0.051, blue: 0.071, alpha: 1.0)

        badge.text = "  Not Mounted  "
        badge.font = .preferredFont(forTextStyle: .caption1)
        badge.textColor = UIColor(white: 0.85, alpha: 1.0)
        badge.backgroundColor = UIColor(red: 0.16, green: 0.18, blue: 0.22, alpha: 1.0)
        badge.layer.cornerRadius = 12
        badge.layer.masksToBounds = true
        badge.adjustsFontForContentSizeCategory = true

        titleLabel.font = .preferredFont(forTextStyle: .headline)
        titleLabel.textColor = .white
        titleLabel.textAlignment = .center
        titleLabel.adjustsFontForContentSizeCategory = true

        detailLabel.font = .preferredFont(forTextStyle: .footnote)
        detailLabel.textColor = UIColor(white: 0.72, alpha: 1.0)
        detailLabel.textAlignment = .center
        detailLabel.numberOfLines = 0
        detailLabel.adjustsFontForContentSizeCategory = true

        metaLabel.font = .monospacedSystemFont(ofSize: 11, weight: .regular)
        metaLabel.textColor = UIColor(white: 0.56, alpha: 1.0)
        metaLabel.textAlignment = .center
        metaLabel.numberOfLines = 0

        stack.axis = .vertical
        stack.alignment = .center
        stack.spacing = 10
        stack.translatesAutoresizingMaskIntoConstraints = false
        [badge, titleLabel, detailLabel, metaLabel].forEach { stack.addArrangedSubview($0) }
        container.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: container.leadingAnchor, constant: 24),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: container.trailingAnchor, constant: -24),
            stack.centerXAnchor.constraint(equalTo: container.centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: container.centerYAnchor),
        ])
    }

    override func update(_ props: Props) throws {
        let rawId = props.machineId
        let socket = props.infoSocket ?? ""
        let host = props.host ?? ""
        let touch = props.touch ?? "multi-touch"
        titleLabel.text = rawId.isEmpty ? "Wayland Session" : rawId
        detailLabel.text = "Compositor surface not yet mounted. Link static libwawona.a iOS slice for live Wayland frames."
        let endpoint = !socket.isEmpty ? socket : (!host.isEmpty ? host : "no endpoint configured")
        metaLabel.text = "session=\(rawId.isEmpty ? "default" : rawId) · touch=\(touch) · \(endpoint)"
    }
}
