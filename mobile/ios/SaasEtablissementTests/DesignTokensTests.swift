import SwiftUI
import UIKit
import XCTest
@testable import SaasEtablissement

/// Contrastes de docs/ux/direction-artistique.md § 2.2 (formule WCAG 2).
final class DesignTokensTests: XCTestCase {
    private func composantes(_ couleur: UIColor, _ style: UIUserInterfaceStyle) -> (CGFloat, CGFloat, CGFloat) {
        let resolue = couleur.resolvedColor(with: UITraitCollection(userInterfaceStyle: style))
        var rouge: CGFloat = 0, vert: CGFloat = 0, bleu: CGFloat = 0, alpha: CGFloat = 0
        XCTAssertTrue(resolue.getRed(&rouge, green: &vert, blue: &bleu, alpha: &alpha))
        XCTAssertEqual(alpha, 1, accuracy: 0.001)
        return (rouge, vert, bleu)
    }

    private func luminance(_ couleur: UIColor, _ style: UIUserInterfaceStyle) -> CGFloat {
        let (rouge, vert, bleu) = composantes(couleur, style)
        func lineaire(_ valeur: CGFloat) -> CGFloat {
            valeur <= 0.04045 ? valeur / 12.92 : pow((valeur + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * lineaire(rouge) + 0.7152 * lineaire(vert) + 0.0722 * lineaire(bleu)
    }

    private func contraste(_ a: UIColor, _ b: UIColor, _ style: UIUserInterfaceStyle) -> CGFloat {
        let (claire, sombre) = (max(luminance(a, style), luminance(b, style)), min(luminance(a, style), luminance(b, style)))
        return (claire + 0.05) / (sombre + 0.05)
    }

    func testUneCouleurSuitLApparenceDuSysteme() {
        let bouton = UIColor(Couleurs.bouton)
        let (rouge, vert, bleu) = composantes(bouton, .light)
        XCTAssertEqual(rouge, 0x0F / 255, accuracy: 0.002)
        XCTAssertEqual(vert, 0x5C / 255, accuracy: 0.002)
        XCTAssertEqual(bleu, 0x6E / 255, accuracy: 0.002)
        XCTAssertEqual(composantes(bouton, .dark).0, 0x1B / 255, accuracy: 0.002)
    }

    func testLeTexteDesBoutonsResteLisible() {
        for style in [UIUserInterfaceStyle.light, .dark] {
            XCTAssertGreaterThanOrEqual(contraste(UIColor(Couleurs.bouton), .white, style), 4.5)
            XCTAssertGreaterThanOrEqual(contraste(UIColor(Couleurs.boutonDanger), .white, style), 4.5)
        }
    }

    func testLeTexteDesAplatsResteLisible() {
        for aplat in Aplat.allCases {
            for style in [UIUserInterfaceStyle.light, .dark] {
                XCTAssertGreaterThanOrEqual(contraste(UIColor(aplat.encre), UIColor(aplat.fond), style), 7, "\(aplat)")
            }
        }
    }

    func testLeContourDUnChampSeVoit() {
        for style in [UIUserInterfaceStyle.light, .dark] {
            XCTAssertGreaterThanOrEqual(contraste(UIColor(Couleurs.contourDeChamp), .systemBackground, style), 3)
            XCTAssertGreaterThanOrEqual(contraste(UIColor(TonStatut.danger.texte), .systemBackground, style), 3)
        }
    }

    func testLesStatutsSontLisiblesSurLeurFondEtSurLEcran() {
        for ton in TonStatut.allCases where ton != .neutre {
            for style in [UIUserInterfaceStyle.light, .dark] {
                XCTAssertGreaterThanOrEqual(contraste(UIColor(ton.texte), UIColor(ton.fond), style), 4.5, "\(ton)")
                XCTAssertGreaterThanOrEqual(contraste(UIColor(ton.texte), .systemBackground, style), 4.5, "\(ton)")
            }
        }
    }
}
