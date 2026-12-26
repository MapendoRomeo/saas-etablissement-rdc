import XCTest
@testable import SaasKit

final class FormatsTests: XCTestCase {
    // MARK: Montants

    func testUnMontantEstAfficheSelonLExposantDeSaDevise() {
        // USD en centimes, CDF en francs entiers (contrats-modules § 2).
        XCTAssertEqual(Montant(unitesMineures: 120_000, devise: "USD").texte, "1\u{00A0}200,00\u{00A0}USD")
        XCTAssertEqual(Montant(unitesMineures: 1_710_000, devise: "CDF").texte, "1\u{00A0}710\u{00A0}000\u{00A0}CDF")
        XCTAssertEqual(Montant(unitesMineures: 125_000, devise: "cdf").texte, "125\u{00A0}000\u{00A0}CDF")
    }

    func testLesCentimesNeSontJamaisPerdusNiArrondis() {
        XCTAssertEqual(Montant(unitesMineures: 5, devise: "USD").texte, "0,05\u{00A0}USD")
        XCTAssertEqual(Montant(unitesMineures: 0, devise: "USD").texte, "0,00\u{00A0}USD")
        XCTAssertEqual(Montant(unitesMineures: 99_999, devise: "USD").texte, "999,99\u{00A0}USD")
        // Au-delà de 2^53, une conversion en virgule flottante fausserait les centimes.
        XCTAssertEqual(
            Montant(unitesMineures: 9_007_199_254_740_993, devise: "USD").texte,
            "90\u{00A0}071\u{00A0}992\u{00A0}547\u{00A0}409,93\u{00A0}USD"
        )
    }

    func testUnMontantNegatifGardeSonSigneMemeSousUneUnite() {
        XCTAssertEqual(Montant(unitesMineures: -5_050, devise: "USD").texte, "−50,50\u{00A0}USD")
        XCTAssertEqual(Montant(unitesMineures: -5, devise: "USD").texte, "−0,05\u{00A0}USD")
        XCTAssertEqual(Montant(unitesMineures: -300, devise: "CDF").texte, "−300\u{00A0}CDF")
        XCTAssertTrue(Montant(unitesMineures: .min, devise: "USD").texte.hasSuffix("758,08\u{00A0}USD"))
    }

    func testLaDeviseEstLueEnToutesLettresParVoiceOver() {
        XCTAssertEqual(Montant(unitesMineures: 60_000, devise: "usd").texteAccessible, "600,00 dollars américains")
        XCTAssertEqual(Montant(unitesMineures: 100, devise: "CDF").texteAccessible, "100 francs congolais")
    }

    // MARK: Dates

    func testUneDateSimpleEstAfficheeAuFormatFrancais() throws {
        let jour = try XCTUnwrap(JourCalendaire("2026-10-17"))
        XCTAssertEqual(jour.court, "17/10/2026")
        XCTAssertEqual(jour.long, "17 octobre 2026")
        XCTAssertEqual(jour.longAvecJour, "samedi 17 octobre 2026")
        XCTAssertEqual(jour.iso, "2026-10-17")
        XCTAssertEqual(JourCalendaire("2026-05-01")?.long, "1er mai 2026")
    }

    func testUneDateImpossibleEstRefusee() {
        for texte in ["2026-02-29", "2026-13-01", "2026-00-10", "17/10/2026", "2026-1-2", "", "abcd-ef-gh"] {
            XCTAssertNil(JourCalendaire(texte), texte)
        }
        XCTAssertNotNil(JourCalendaire("2028-02-29"))
    }

    func testLeJourDeLaSemaineSuitLaNormeIso() {
        XCTAssertEqual(JourCalendaire("2026-12-21")?.jourDeSemaine, 1)
        XCTAssertEqual(JourCalendaire("2026-12-27")?.jourDeSemaine, 7)
    }

    func testLAjoutDeJoursTraverseLesMoisEtLesAnnees() {
        XCTAssertEqual(JourCalendaire("2026-12-31")?.ajoutant(jours: 1).iso, "2027-01-01")
        XCTAssertEqual(JourCalendaire("2028-03-01")?.ajoutant(jours: -1).iso, "2028-02-29")
    }

    func testLesHorodatagesSontAffichesAKinshasa() throws {
        // 23 h 30 UTC : le lendemain à 00 h 30 à Kinshasa (UTC+1, sans heure d'été).
        let hiver = try XCTUnwrap(Horodatage.analyser("2026-12-24T23:30:00Z"))
        XCTAssertEqual(FormatDate.courtAvecHeure(hiver), "25/12/2026 à 00:30")
        let ete = try XCTUnwrap(Horodatage.analyser("2026-07-01T07:42:00Z"))
        XCTAssertEqual(FormatDate.heure(ete), "08:42")
    }

    func testLesVariantesDHorodatageSontToutesLues() throws {
        let attendu = try XCTUnwrap(Horodatage.analyser("2026-10-17T08:42:00Z"))
        for texte in [
            "2026-10-17T08:42:00.000Z", "2026-10-17T09:42:00+01:00", "2026-10-17 08:42:00+00",
            "2026-10-17T03:12:00-05:30", "2026-10-17T08:42:00",
        ] {
            XCTAssertEqual(Horodatage.analyser(texte), attendu, texte)
        }
        let fraction = try XCTUnwrap(Horodatage.analyser("2026-10-17T08:42:00.250Z"))
        XCTAssertEqual(fraction.timeIntervalSince(attendu), 0.25, accuracy: 0.001)
        for texte in ["", "2026-10-17", "2026-10-17T25:00:00Z", "2026-10-17T08:42:00Zz", "2026-10-17T08:42:00.Z"] {
            XCTAssertNil(Horodatage.analyser(texte), texte)
        }
        XCTAssertEqual(Horodatage.texte(attendu), "2026-10-17T08:42:00Z")
    }

    func testUneDateRecenteEstExprimeeRelativement() throws {
        let maintenant = try XCTUnwrap(Horodatage.analyser("2026-10-17T12:00:00Z"))
        XCTAssertEqual(FormatDate.proche(maintenant.addingTimeInterval(-3_600), maintenant: maintenant), "aujourd’hui à 12:00")
        XCTAssertEqual(FormatDate.proche(maintenant.addingTimeInterval(-86_400), maintenant: maintenant), "hier à 13:00")
        XCTAssertEqual(FormatDate.proche(maintenant.addingTimeInterval(-5 * 86_400), maintenant: maintenant), "12/10/2026 à 13:00")
    }

    func testLesHeuresDeCreneauAcceptentLesSecondes() {
        XCTAssertEqual(HeureLocale("08:00:00")?.texte, "08:00")
        XCTAssertEqual(HeureLocale("7:05")?.texte, "07:05")
        XCTAssertNil(HeureLocale("24:00"))
        XCTAssertNil(HeureLocale("08h00"))
    }

    // MARK: Notes et pourcentages

    func testLaVirguleEtLePointSontAcceptesALaSaisie() {
        XCTAssertEqual(FormatNote.analyser("14,5"), Decimal(string: "14.5"))
        XCTAssertEqual(FormatNote.analyser(" 14.50 "), Decimal(string: "14.5"))
        XCTAssertEqual(FormatNote.analyser("9,"), 9)
        XCTAssertEqual(FormatNote.analyser("0"), 0)
        for saisie in ["", ",5", "-1", "1,2,3", "12a", "1e3", "٣", "1234567890123"] {
            XCTAssertNil(FormatNote.analyser(saisie), saisie)
        }
    }

    func testLesNotesEtPourcentagesSontAffichesEnFrancais() throws {
        XCTAssertEqual(FormatNote.texte(try XCTUnwrap(Decimal(string: "14.5")), sur: 20), "14,5\u{00A0}/\u{00A0}20")
        XCTAssertEqual(FormatPourcentage.texte(try XCTUnwrap(Decimal(string: "70.5"))), "70,5\u{00A0}%")
        XCTAssertEqual(FormatPourcentage.texte(70), "70,0\u{00A0}%")
        XCTAssertEqual(FormatPourcentage.texte(try XCTUnwrap(Decimal(string: "66.666"))), "66,7\u{00A0}%")
    }

    func testLesCompteursSAccordent() {
        XCTAssertEqual(Pluriel.texte(0, "élève"), "0 élève")
        XCTAssertEqual(Pluriel.texte(1, "élève"), "1 élève")
        XCTAssertEqual(Pluriel.texte(2, "élève"), "2 élèves")
        XCTAssertEqual(Pluriel.texte(3, "bulletin publié", "bulletins publiés"), "3 bulletins publiés")
    }
}
