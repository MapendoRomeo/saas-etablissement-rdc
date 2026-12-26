import XCTest
@testable import SaasKit

final class SaisieEcranTests: XCTestCase {
    private func feuille(_ statuts: [StatutPresence?], version: Int? = nil) -> [FeuilleAppel.Ligne] {
        statuts.enumerated().map { rang, statut in
            FeuilleAppel.Ligne(
                enrollmentId: Appel.inscription(rang + 1),
                student: ReferenceEleve(id: UUID(), matricule: nil, displayName: "Élève \(rang + 1)"),
                status: statut, minutesLate: nil, note: nil, version: version
            )
        }
    }

    // MARK: Appel

    func testRienNEstPreselectionneEtToutPresentEstReversible() {
        var appel = AppelEnCours(seance: Appel.seance, feuille: feuille([nil, nil, nil]), file: EtatFile())
        XCTAssertEqual(appel.compteurs.sansStatut, 3)
        XCTAssertTrue(appel.aEnregistrer().isEmpty)

        appel.definir(.absent, pour: Appel.inscription(2))
        appel.marquerLesAutresPresents()
        XCTAssertEqual(appel.compteurs, AppelEnCours.Compteurs(presents: 2, absents: 1))
        XCTAssertTrue(appel.compteurs.estComplet)
        XCTAssertTrue(appel.peutAnnulerRemplissage)

        appel.annulerRemplissage()
        XCTAssertEqual(appel.compteurs, AppelEnCours.Compteurs(absents: 1, sansStatut: 2))
        XCTAssertFalse(appel.peutAnnulerRemplissage)
    }

    func testSeulesLesLignesModifieesSontEnregistrees() {
        var appel = AppelEnCours(seance: Appel.seance, feuille: feuille([.present, .absent, nil], version: 2), file: EtatFile())
        XCTAssertFalse(appel.estModifie)
        appel.definir(.present, pour: Appel.inscription(1))
        XCTAssertFalse(appel.estModifie, "Redonner la même valeur n'est pas une modification.")
        appel.definir(.retard, pour: Appel.inscription(2))
        appel.definirRetard(minutes: 15, pour: Appel.inscription(2))
        let saisies = appel.aEnregistrer()
        XCTAssertEqual(saisies.count, 1)
        XCTAssertEqual(saisies[0].contenu.texte, "Retard de 15 min")
        XCTAssertEqual(saisies[0].versionDeBase, 2)
    }

    func testLaDureeDuRetardRespecteLesBornesEtDisparaitAvecLeRetard() {
        var appel = AppelEnCours(seance: Appel.seance, feuille: feuille([.retard]), file: EtatFile())
        let id = Appel.inscription(1)
        appel.definirRetard(minutes: 9_999, pour: id)
        XCTAssertEqual(appel.lignes[0].valeur.minutesRetard, 480)
        appel.definirRetard(minutes: 0, pour: id)
        XCTAssertNil(appel.lignes[0].valeur.minutesRetard)
        appel.definirRetard(minutes: 5, pour: id)
        appel.definir(.present, pour: id)
        XCTAssertNil(appel.lignes[0].valeur.minutesRetard)
        appel.definirRetard(minutes: 5, pour: id)
        XCTAssertNil(appel.lignes[0].valeur.minutesRetard)
    }

    func testLesSaisiesLocalesRecouvrentLaFeuilleDuServeur() async throws {
        let file = FileSaisies(stockage: StockageMemoire(), proprietaire: Appel.proprietaire)
        try await file.enregistrer([Appel.presence(1, .absent)], sujet: "1re A")
        let etat = await file.courant
        var appel = AppelEnCours(seance: Appel.seance, feuille: feuille([.present, nil]), file: etat)
        XCTAssertEqual(appel.lignes[0].valeur.statut, .absent)
        XCTAssertEqual(appel.lignes[0].suivi, .enAttente)
        XCTAssertEqual(appel.lignes[1].suivi, .aucun)

        // Un geste en cours n'est pas écrasé par une mise à jour de la file.
        appel.definir(.justifie, pour: Appel.inscription(1))
        appel.actualiser(etat)
        XCTAssertEqual(appel.lignes[0].valeur.statut, .justifie)
        XCTAssertTrue(appel.estModifie)
    }

    func testUneAutreSeanceNePartagePasSesSaisies() async throws {
        let file = FileSaisies(stockage: StockageMemoire(), proprietaire: Appel.proprietaire)
        try await file.enregistrer([Appel.presence(1, .absent)], sujet: "1re A")
        let lendemain = SeanceAppel.journaliere(classe: Appel.classe, date: Appel.seance.date.ajoutant(jours: 1))
        let appel = await AppelEnCours(seance: lendemain, feuille: feuille([nil]), file: file.courant)
        XCTAssertNil(appel.lignes[0].valeur.statut)
    }

    // MARK: Notes

    private func grille(_ notes: [String?], maximum: String = "20.00", commentaire: String? = nil) throws -> GrilleNotes {
        let lignes = notes.enumerated().map { rang, note in
            #"{"enrollment_id":"\#(Appel.inscription(rang + 1).texteApi)","student":{"id":"\#(UUID().texteApi)","matricule":"ELV-1","display_name":"Élève \#(rang + 1)"},"mark_id":null,"score":\#(note.map { "\"\($0)\"" } ?? "null"),"is_absent":false,"comment":\#(note == nil ? "null" : commentaire.map { "\"\($0)\"" } ?? "null"),"status":"draft","version":\#(note == nil ? "null" : "1")}"#
        }
        return try CodageJson.decoder(GrilleNotes.self, depuis: Data("""
        {"evaluation":{"id":"\(Appel.evaluation.texteApi)","title":"Examen 1","class_subject_id":"\(UUID().texteApi)",
          "class":{"id":"\(Appel.classe.texteApi)","display_name":"1re A"},"subject":{"id":"\(UUID().texteApi)","name":"Mathématiques"},
          "period":{"id":"\(UUID().texteApi)","name":"Période 1","status":"open"},"category":{"id":"\(UUID().texteApi)","name":"Examen","kind":"exam"},
          "evaluation_date":"2026-10-12","max_score":"\(maximum)","weight":"1.00","status":"open","entered_count":1,"student_count":\(notes.count),"version":1},
         "editable":true,"marks":[\(lignes.joined(separator: ","))]}
        """.utf8))
    }

    func testUneNoteHorsBaremeEstSignaleeSansEtreEffaceeNiEnvoyee() throws {
        var notes = NotesEnCours(grille: try grille([nil, nil]), file: EtatFile())
        notes.definir("21", pour: Appel.inscription(1))
        notes.definir("14,5", pour: Appel.inscription(2))
        XCTAssertEqual(notes.controle(notes.lignes[0]), .invalide("La note doit être comprise entre 0 et 20."))
        XCTAssertEqual(notes.lignes[0].texte, "21")
        XCTAssertEqual(notes.nombreInvalides, 1)
        XCTAssertEqual(notes.premiereInvalide?.id, Appel.inscription(1))
        XCTAssertTrue(notes.estModifiee)
        XCTAssertEqual(notes.aEnregistrer.map(\.contenu.texte), ["14,5"])
    }

    func testLesBornesSuiventLeMaximumDeLEvaluation() throws {
        var notes = NotesEnCours(grille: try grille([nil], maximum: "12.50"), file: EtatFile())
        let id = Appel.inscription(1)
        for (saisie, attendu) in [
            ("12,5", NotesEnCours.Controle.valide(Decimal(string: "12.5")!)),
            ("0", .valide(0)),
            ("12,51", .invalide("La note doit être comprise entre 0 et 12,5.")),
            ("9,755", .invalide("Deux décimales au maximum.")),
            ("abc", .invalide("Saisissez un nombre, par exemple 14,5.")),
            ("  ", .manquante),
        ] {
            notes.definir(saisie, pour: id)
            XCTAssertEqual(notes.controle(notes.lignes[0]), attendu, saisie)
        }
    }

    func testEffacerUneNoteEnvoieUneValeurVide() throws {
        var notes = NotesEnCours(grille: try grille(["14.50"]), file: EtatFile())
        XCTAssertEqual(notes.lignes[0].texte, "14,5")
        XCTAssertFalse(notes.estModifiee)
        notes.definir("14,50", pour: Appel.inscription(1))
        XCTAssertTrue(notes.aEnregistrer.isEmpty, "14,5 et 14,50 sont la même note.")
        notes.definir("", pour: Appel.inscription(1))
        XCTAssertEqual(notes.aEnregistrer.map(\.contenu.texte), ["Note effacée"])
        XCTAssertEqual(notes.aEnregistrer.first?.versionDeBase, 1)
    }

    /// FR-NOT-001 : le commentaire s'enregistre avec la grille, même si la note ne change pas.
    func testLeCommentaireDUneNoteSEnregistreSeul() throws {
        var notes = NotesEnCours(grille: try grille(["14.50", nil], commentaire: "Bon début"), file: EtatFile())
        let id = Appel.inscription(1)
        XCTAssertEqual(notes.lignes.map(\.commentaire), ["Bon début", nil])
        XCTAssertFalse(notes.estModifiee)
        notes.definirCommentaire("  Bon début ", pour: id)
        XCTAssertFalse(notes.estModifiee, "Les espaces autour ne changent rien.")

        notes.definirCommentaire("À revoir : les fractions", pour: id)
        XCTAssertTrue(notes.estModifiee)
        let saisie = try XCTUnwrap(notes.aEnregistrer.first)
        XCTAssertEqual(notes.aEnregistrer.count, 1)
        XCTAssertEqual(saisie.contenu.commentaire, "À revoir : les fractions")
        XCTAssertEqual(saisie.contenu.texte, "14,5", "La note part avec lui, inchangée.")

        notes.definirCommentaire(" \n", pour: id)
        XCTAssertNil(notes.aEnregistrer.first?.contenu.commentaire, "Effacé, il ne reste rien à lire.")
        notes.definirCommentaire(String(repeating: "é", count: 600), pour: id)
        XCTAssertEqual(notes.lignes[0].commentaire?.count, 500)
    }

    func testUnCommentaireEnAttenteResteALEcranSansLaNote() async throws {
        let file = FileSaisies(stockage: StockageMemoire(), proprietaire: Appel.proprietaire)
        var notes = NotesEnCours(grille: try grille([nil]), file: EtatFile())
        notes.definirCommentaire("Absent, certificat attendu", pour: Appel.inscription(1))
        try await file.enregistrer(notes.aEnregistrer, sujet: "Maths")
        let etat = await file.courant
        let relues = NotesEnCours(grille: try grille([nil]), file: etat)
        XCTAssertEqual(relues.lignes[0].commentaire, "Absent, certificat attendu")
        XCTAssertEqual(relues.lignes[0].suivi, .enAttente)
        XCTAssertEqual(relues.nombreManquantes, 1, "Un commentaire n'est pas une note.")
    }

    func testUnAbsentNAPasDeNote() throws {
        var notes = NotesEnCours(grille: try grille(["14.50", nil]), file: EtatFile())
        notes.definirAbsent(true, pour: Appel.inscription(1))
        XCTAssertEqual(notes.lignes[0].texte, "")
        XCTAssertEqual(notes.aEnregistrer.map(\.contenu.texte), ["Absent"])
        XCTAssertEqual(notes.nombreSaisies, 1)
        XCTAssertEqual(notes.nombreManquantes, 1)
        notes.definir("8", pour: Appel.inscription(1))
        XCTAssertFalse(notes.lignes[0].estAbsent)
    }
}
