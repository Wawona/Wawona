// iOS/iPadOS/tvOS/visionOS compositor viewport for `local/wawona-present`.
// Mounts a dark session viewport ready for CAMetalLayer + static `libwawona.a`
// attachment once Exact 3 links the local native module slice.
import Foundation
import UIKit
import ExactAppModules

final class WawonaPresentIosModule: ExactModule {
    override class var views: [String: ExactNativeFactory] {
        let factory = ExactNativeFactory(for: WawonaPresentIosModule.self, firstFrame: false) { _, props, _ in
            let surface = WawonaPresentIosInstance()
            try surface.setProps(props)
            return surface
        }
        return [
            "wayland-present": factory,
            "local-s14-wawona-present-wayland-present": factory,
        ]
    }
}

private final class WawonaPresentIosInstance: ExactNativeInstance {
    private let container = UIView()
    private let stack = UIStackView()
    private let badge = UILabel()
    private let titleLabel = UILabel()
    private let detailLabel = UILabel()
    private let metaLabel = UILabel()

    override var view: UIView { container }

    override init() {
        super.init()
        container.backgroundColor = UIColor(red: 0.043, green: 0.051, blue: 0.071, alpha: 1.0)

        badge.text = "  Surface Ready  "
        badge.font = .preferredFont(forTextStyle: .caption1)
        badge.textColor = .white
        badge.backgroundColor = UIColor(red: 0.122, green: 0.161, blue: 0.216, alpha: 1.0)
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

    override func setProps(_ props: [String: Any]) throws {
        let rawId = (props["machineId"] as? String) ?? (props["machine-id"] as? String) ?? ""
        let socket = (props["infoSocket"] as? String) ?? (props["info-socket"] as? String) ?? ""
        let host = (props["host"] as? String) ?? ""
        let touch = (props["touch"] as? String) ?? "multi-touch"
        titleLabel.text = rawId.isEmpty ? "Wayland Session" : rawId
        detailLabel.text = "Metal viewport ready. Link static libwawona.a for live Wayland compositor frames."
        let endpoint = !socket.isEmpty ? socket : (!host.isEmpty ? host : "no endpoint configured")
        metaLabel.text = "session=\(rawId.isEmpty ? "default" : rawId) · touch=\(touch) · \(endpoint)"
    }
}
