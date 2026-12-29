#if os(iOS)
import UIKit
final class CellFixture021: XCTestCase {
  @MainActor func testReuse() throws {
    let card = UIView(frame: CGRect(x:0,y:0,width:320,height:108))
    let first = UIControl()
    let second = UIControl()
    first.accessibilityIdentifier = "first"
    second.accessibilityIdentifier = "second"
    card.addSubview(first)
    card.addSubview(second)
    let list = ListRows(sidebar: true)
    var actions: [UInt32] = []
    list.activate = { actions.append($0.id) }
    let a = ListRows.Item(id:1,generation:1,title:"Harbor",subtitle:"Connected",
      symbol:"link",tint:.systemBlue,marker:.systemGreen,disclosure:false,
      selected:true,height:54,source:first)
    let b = ListRows.Item(id:2,generation:1,title:"Privacy",subtitle:nil,
      symbol:"lock",tint:.systemPurple,marker:nil,disclosure:false,
      selected:false,height:54,source:second)
    let top = IndexPath(item:0, section:0)
    let bottom = IndexPath(item:1, section:0)
    let view = list.collection
    list.update([a,b],in:card)
    view.layoutIfNeeded()
    let cell = try XCTUnwrap(view.cellForItem(at:top) as? UICollectionViewListCell)
    XCTAssertTrue(cell.isSelected)
    XCTAssertEqual(cell.accessories.count,1)
    XCTAssertEqual(cell.accessibilityIdentifier,"first")
    XCTAssertEqual(cell.frame.height,54,accuracy:0.5)
    let lower = try XCTUnwrap(view.cellForItem(at:bottom))
    XCTAssertEqual(lower.frame.minY,cell.frame.maxY,accuracy:0.5)
    XCTAssertEqual(lower.frame.width,cell.frame.width,accuracy:0.5)
    view.delegate?.collectionView?(view,didSelectItemAt:bottom)
    XCTAssertEqual(actions,[2])
    list.update([b],in:card)
    view.layoutIfNeeded()
    let replaced = try XCTUnwrap(view.cellForItem(at:top) as? UICollectionViewListCell)
    XCTAssertEqual(replaced.accessibilityIdentifier,"second")
    XCTAssertEqual(replaced.accessibilityLabel,"Privacy")
    XCTAssertFalse(replaced.isSelected)
    XCTAssertTrue(replaced.accessories.isEmpty)
    XCTAssertNil((replaced.contentConfiguration as? UIListContentConfiguration)?.secondaryText)
    XCTAssertTrue(first.isHidden == false && second.isHidden)
    second.isEnabled = false
    view.delegate?.collectionView?(view,didSelectItemAt:top)
    XCTAssertEqual(actions,[2])
    list.detach()
    XCTAssertNil(view.superview)
    XCTAssertFalse(second.isHidden)
  }
}
#endif
