import SwiftUI
import UIKit
import XCTest
@testable import SaasEtablissement

final class DesignTokensTests: XCTestCase {
    func testCouleurHexEstOpaque() {
        let color = Color(hex: 0x0F5C6E)
        let components = UIColor(color).cgColor.components ?? []
        XCTAssertEqual(components.count, 4)
        XCTAssertEqual(components[0], 0x0F / 255.0, accuracy: 0.001)
        XCTAssertEqual(components[1], 0x5C / 255.0, accuracy: 0.001)
        XCTAssertEqual(components[2], 0x6E / 255.0, accuracy: 0.001)
        XCTAssertEqual(components[3], 1.0, accuracy: 0.001)
    }
}
