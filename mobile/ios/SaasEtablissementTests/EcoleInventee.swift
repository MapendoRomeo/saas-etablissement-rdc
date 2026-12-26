import XCTest
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import SaasKit
@testable import SaasEtablissement

/// Une école inventée et ses réponses, à la forme du serveur (docs/architecture/contrats-modules.md) : de
/// quoi ouvrir chaque écran comme une personne le voit. Tout suit le jour et l'heure de l'essai, sinon
/// « aujourd'hui » et « en ce moment » resteraient vides.
enum EcoleInventee {
    typealias Objet = [String: Any]

    enum Compte { case parent, eleve, enseignant, direction, comptable }

    static let ecoles = [
        Etablissement(membershipId: uuid(1), tenantId: uuid(2), tenantName: "École Lumière"),
        Etablissement(membershipId: uuid(3), tenantId: uuid(4), tenantName: "École Les Horizons"),
    ]
    static let aujourdhui = JourCalendaire(date: Date())
    /// L'enfant affiché d'abord, et sa classe : celle dont l'appel reste à faire.
    static let enfant = uuid(101)
    static let classeSansAppel = uuid(10)

    static func adresse(_ compte: Compte) -> String { "\(compte)@exemple.test" }

    // MARK: Valeurs simples

    private static func id(_ rang: Int) -> String { "01900000-0000-7000-8000-" + String(format: "%012d", rang) }
    private static func uuid(_ rang: Int) -> UUID { UUID(uuidString: id(rang))! }

    /// Une valeur absente n'est pas envoyée, comme un champ facultatif.
    private static func objet(_ champs: [String: Any?]) -> Objet { champs.compactMapValues { $0 } }

    private static func liste(_ elements: [Objet]) -> Objet { ["items": elements] }

    private static func page(_ elements: [Objet], total: Int? = nil) -> Objet {
        ["items": elements, "page": 1, "page_size": 25, "total": total ?? elements.count]
    }

    private static func jour(_ decalage: Int) -> String { aujourdhui.ajoutant(jours: decalage).iso }

    private static func instant(ilYA heures: Double) -> String { Horodatage.texte(Date().addingTimeInterval(-heures * 3_600)) }

    // MARK: Personnes et lieux

    private static let eleves = [
        "Banza Kitenge Samuel", "Ilunga Mbuyi Grâce", "Kalala Mutombo Patrick", "Kasongo Numbi Héritier", "Lukusa Ntumba Divine",
        "Mbuyi Tshibangu Daniel", "Mukendi Kabeya Jean-Baptiste", "Mwamba Kalonji Josué", "Ngoy Kasongo Ruth", "Nsimba Luzolo Esther",
        "Tshala Bilonda Merveille", "Yamba Lokwa Naomie",
    ]
    private static let enseignants = ["Nzuzi Matondo Albert", "Kapinga Mbombo Florence", "Lokwa Ekila Simon"]
    private static let classes: [(nom: String, effectif: Int)] = [
        ("7e EB A", 12), ("8e EB B", 28), ("1re Électronique A", 31), ("2e Commerciale et gestion", 35), ("3e Pédagogie générale", 30),
        ("4e Mécanique automobile", 26),
    ]
    private static let matieres = ["Mathématiques", "Français", "Physique", "Anglais", "Histoire", "Chimie", "Éducation physique"]
    private static let salles = ["Salle 4", "Salle 12", "Laboratoire"]

    private static func eleve(_ rang: Int) -> Objet {
        ["id": id(100 + rang), "matricule": String(format: "ELV-2026-%05d", rang + 1), "display_name": eleves[rang]]
    }

    private static func classe(_ rang: Int) -> Objet { ["id": id(10 + rang), "display_name": classes[rang].nom] }
    private static func matiere(_ rang: Int) -> Objet { ["id": id(30 + rang), "name": matieres[rang]] }
    private static func salle(_ rang: Int) -> Objet { ["id": id(50 + rang), "name": salles[rang]] }
    private static func enseignant(_ rang: Int) -> Objet { ["id": id(60 + rang), "display_name": enseignants[rang]] }

    private static func periode(_ rang: Int) -> Objet {
        objet([
            "id": id(90 + rang), "name": ["1er semestre", "Période 1", "Période 2"][rang], "status": rang == 1 ? "closed" : "open",
            "parent_period_id": rang == 0 ? nil : id(90),
        ])
    }

    private static func ecole(_ rang: Int) -> Objet {
        [
            "membership_id": ecoles[rang].membershipId.texteApi, "tenant_id": ecoles[rang].tenantId.texteApi,
            "tenant_name": ecoles[rang].tenantName,
        ]
    }

    // MARK: Compte

    /// Droits réels des rôles fournis (docs/security/matrice-permissions.md, § 5), limités à ceux que lit le téléphone.
    private static func profil(_ compte: Compte) -> Objet {
        let dossier = ["student.read", "attendance.read", "grade.read", "reportcard.read", "timetable.read", "document.read"]
        let enseignement = dossier + ["academic.class.read", "attendance.create", "attendance.update", "grade.create", "grade.update"]
        let (code, role, personne, droits): (String, String, String, [String])
        switch compte {
        case .parent:
            (code, role, personne, droits) = ("PARENT", "Parent", "Ilunga Kabongo Marie-Claire", dossier + ["invoice.read", "payment.read"])
        case .eleve:
            (code, role, personne, droits) = ("ELEVE", "Élève", eleves[1], dossier + ["academic.class.read"])
        case .enseignant:
            (code, role, personne, droits) = ("ENSEIGNANT", "Enseignant", enseignants[0], enseignement + ["document.upload"])
        case .direction:
            let siens = ["attendance.justify", "document.upload", "student.update", "employee.read", "contract.read"]
            (code, role, personne, droits) = ("DIRECTEUR", "Directeur", "Mbala Nsenga Thérèse", enseignement + siens)
        case .comptable:
            (code, role, personne, droits) = (
                "COMPTABLE", "Comptable", "Tshibola Kanku Rachel",
                ["academic.class.read", "student.read", "employee.read", "contract.read", "document.read", "document.upload"]
            )
        }
        let employe = compte != .parent && compte != .eleve
        let liens: [String: Any?] = [
            "teacher_id": compte == .enseignant ? id(60) : nil, "student_id": compte == .eleve ? id(101) : nil,
            "guardian_id": compte == .parent ? id(8) : nil, "employee_id": employe ? id(9) : nil,
        ]
        let modules = ["school", "people", "staff", "timetable", "attendance", "assessment", "finance", "payroll", "family", "documents"]
        return [
            "user": ["id": id(5), "email": adresse(compte)], "tenant": ["id": id(2), "name": ecoles[0].tenantName, "base_currency": "USD"],
            "is_owner": false, "roles": [["kind": "system", "code": code, "name": role]], "permissions": droits, "modules": modules,
            "person": ["id": id(6), "display_name": personne], "profiles": objet(liens),
            "current_year": ["id": id(7), "name": "2026-2027", "status": "active"], "periods": (0...2).map(periode),
        ]
    }

    private static var appareils: Objet {
        func appareil(_ rang: Int, _ nom: String, _ adresse: String, ilYA heures: Double) -> Objet {
            [
                "id": id(20 + rang), "current": rang == 0, "device": nom, "ip_address": adresse, "created_at": instant(ilYA: 24 * 30),
                "last_activity_at": instant(ilYA: heures), "tenant": ecole(0),
            ]
        }
        return ["sessions": [
            appareil(0, "Application · iOS", "192.0.2.14", ilYA: 0),
            appareil(1, "Chrome · Windows", "192.0.2.61", ilYA: 5),
            appareil(2, "Firefox · Android", "198.51.100.7", ilYA: 24 * 9),
        ]]
    }

    private static var fichesDePaie: Objet {
        func fiche(_ rang: Int, _ mois: String, _ debut: String, net: Int, versee: String?) -> Objet {
            objet([
                "id": id(500 + rang), "number": String(format: "PAI-2026-%05d", 40 - rang), "period_label": mois, "period_start": debut,
                "currency": "USD", "net_minor": net, "payment_status": versee == nil ? "pending" : "paid", "payment_date": versee,
            ])
        }
        return liste([
            fiche(0, "Décembre 2026", "2026-12-01", net: 41_250, versee: nil),
            fiche(1, "Novembre 2026", "2026-11-01", net: 41_250, versee: "2026-11-28"),
            fiche(2, "Octobre 2026", "2026-10-01", net: 38_975, versee: "2026-10-30"),
            fiche(3, "Décembre 2025", "2025-12-01", net: 36_500, versee: "2025-12-29"),
        ])
    }

    // MARK: Notifications

    private static func notifications(_ compte: Compte) -> Objet {
        func message(_ rang: Int, _ type: String, _ titre: String, _ corps: String, lien: String?, ilYA heures: Double, lue: Bool) -> Objet {
            objet([
                "id": id(600 + rang), "notification_type": type, "title": titre, "body": corps, "link": lien, "data": Objet(),
                "read_at": lue ? instant(ilYA: heures / 2) : nil, "created_at": instant(ilYA: heures),
            ])
        }
        let annonce = message(
            0, "announcement.published", "Réunion de rentrée du second semestre",
            "La réunion se tient dans la cour principale. Les retardataires passent par le secrétariat.", lien: nil, ilYA: 70, lue: true
        )
        let dossier = "/famille/" + id(101)
        guard compte == .parent || compte == .eleve else {
            return page([
                message(1, "attendance.justification_submitted", "Justificatif à traiter", "Une absence de Mbuyi Tshibangu Daniel attend une décision.",
                        lien: "/scolarite/presences?onglet=justificatifs", ilYA: 2, lue: false),
                message(2, "payroll.payslip_available", "Fiche de paie disponible", "Votre fiche de paie de novembre 2026 est disponible.",
                        lien: "/compte/fiches-de-paie", ilYA: 30, lue: true),
                annonce,
            ])
        }
        return page([
            message(1, "attendance.absence", "Absence signalée", "Ilunga Mbuyi Grâce était absente aujourd’hui à l’appel du matin.",
                    lien: dossier + "?onglet=presences", ilYA: 1, lue: false),
            message(2, "reportcard.published", "Nouveau bulletin", "Le bulletin du 1er semestre de Ilunga Mbuyi Grâce est disponible.",
                    lien: dossier + "?onglet=bulletins", ilYA: 26, lue: false),
            message(3, "invoice.issued", "Nouvelle facture", "La facture FAC-2026-00058 est disponible.",
                    lien: dossier + "?onglet=paiements", ilYA: 50, lue: true),
            annonce,
        ], total: 31)
    }

    private static var reglages: Objet {
        func reglage(_ type: String, _ categorie: String, _ libelle: String, _ description: String, impose: [String] = [], recu: Bool = true) -> Objet {
            [
                "notification_type": type, "label": libelle, "description": description, "category": categorie, "locked_channels": impose,
                "in_app": recu, "email": recu && !impose.isEmpty, "push": recu,
            ]
        }
        return [
            "items": [
                reglage("account.security", "account", "Sécurité du compte", "Connexion inhabituelle, mot de passe ou double authentification modifiés.",
                        impose: ["in_app", "email"]),
                reglage("announcement.published", "school", "Annonces de l'établissement", "Messages adressés par la direction à une classe ou à un groupe.",
                        impose: ["in_app"]),
                reglage("attendance.absence", "attendance", "Absence d'un élève", "Une absence est enregistrée à l'appel."),
                reglage("attendance.late", "attendance", "Retard d'un élève", "Un retard est enregistré à l'appel.", recu: false),
                reglage("evaluation.published", "grades", "Notes publiées", "Les notes d'une évaluation sont disponibles."),
                reglage("invoice.issued", "finance", "Nouvelle facture", "Une facture a été émise pour votre enfant."),
            ],
            "categories": [
                ["code": "account", "label": "Compte et sécurité"], ["code": "school", "label": "Vie de l'établissement"],
                ["code": "attendance", "label": "Présences"], ["code": "grades", "label": "Notes et bulletins"], ["code": "finance", "label": "Finances"],
            ],
            "channels": ["in_app": true, "email": true, "push": true], "push_platforms": ["android", "ios"],
        ]
    }

    // MARK: Emplois du temps

    private static let heureActuelle = HeureLocale(date: Date()).minutesDepuisMinuit / 60

    /// Cinq heures de cours, dont l'une a lieu pendant l'essai.
    private static let premiereHeure = min(max(heureActuelle - 2, 0), 19)
    private static let creneauActuel = heureActuelle - premiereHeure

    static let debutDuCoursActuel = HeureLocale(debut(creneauActuel))!

    private static func debut(_ creneau: Int) -> String { String(format: "%02d:00", premiereHeure + creneau) }
    private static func fin(_ creneau: Int) -> String { premiereHeure + creneau == 23 ? "23:59" : debut(creneau + 1) }

    private static func semaine(_ cours: (_ jour: Int, _ creneau: Int) -> (matiere: Int, classe: Int, enseignant: Int)) -> Objet {
        let jours = Set(1...6).union([aujourdhui.jourDeSemaine]).sorted()
        let entrees = jours.flatMap { jour in
            (0..<5).map { creneau -> Objet in
                let un = cours(jour, creneau)
                return [
                    "id": id(1_000 + 10 * jour + creneau), "slot_id": id(70 + creneau), "day_of_week": jour, "start_time": debut(creneau),
                    "end_time": fin(creneau), "subject": matiere(un.matiere), "class": classe(un.classe), "teacher": enseignant(un.enseignant),
                    "room": salle(creneau % salles.count),
                ]
            }
        }
        return ["status": "published", "entries": entrees]
    }

    private static let semaineDUneClasse = semaine { jour, creneau in
        ((jour + creneau) % matieres.count, 0, (jour + creneau) % enseignants.count)
    }

    /// Ce que le premier enseignant donne : une matière et une classe.
    private static let enseignements: [(matiere: Int, classe: Int)] = [(0, 0), (0, 1), (2, 2)]

    /// Le cours en train d'avoir lieu est celui de la classe dont l'appel reste à faire.
    private static func enseignement(_ creneau: Int) -> Int { (creneau - creneauActuel + 6) % enseignements.count }

    private static let semaineDeLEnseignant = semaine { _, creneau in
        let un = enseignements[enseignement(creneau)]
        return (un.matiere, un.classe, 0)
    }

    // MARK: Présences

    private static func feuille(
        _ rang: Int, type: String = "daily", demiJournee: String? = nil, creneau: Int? = nil, presents: Int, absents: Int, retards: Int
    ) -> Objet {
        objet([
            "id": id(700 + rang), "status": "submitted", "session_type": type, "half_day": demiJournee, "slot_id": creneau.map { id(70 + $0) },
            "slot_label": creneau.map(heureDeCours), "start_time": creneau.map(debut), "subject_name": creneau == nil ? nil : matieres[0],
            "present": presents, "absent": absents, "late": retards, "submitted_at": instant(ilYA: 1),
        ])
    }

    private static func heureDeCours(_ creneau: Int) -> String { creneau == 0 ? "1re heure" : "\(creneau + 1)e heure" }

    private static func appelsDuJour(_ nombre: Int) -> Objet {
        let feuilles: [[Objet]] = [
            [], [feuille(1, presents: 25, absents: 2, retards: 1)],
            [feuille(2, type: "half_day", demiJournee: "morning", presents: 30, absents: 1, retards: 0)],
            [feuille(3, presents: 35, absents: 0, retards: 0)], [],
            [feuille(5, type: "course", creneau: 0, presents: 26, absents: 0, retards: 0),
             feuille(6, type: "course", creneau: 1, presents: 24, absents: 1, retards: 1)],
        ]
        return ["date": aujourdhui.iso, "classes": (0..<nombre).map { rang in
            objet([
                "class": classe(rang), "student_count": classes[rang].effectif, "can_record": true, "sessions": feuilles[rang],
                "session": feuilles[rang].first { $0["session_type"] as? String == "daily" },
            ])
        }]
    }

    private static var coursDuJour: Objet {
        func cours(_ creneau: Int, _ matiere: Int, _ numero: Int, _ professeur: Int) -> Objet {
            objet([
                "class": classe(numero), "subject": Self.matiere(matiere), "room": salle(creneau % salles.count), "teacher": enseignant(professeur),
                "slot": ["id": id(70 + creneau), "label": heureDeCours(creneau), "start_time": debut(creneau), "end_time": fin(creneau)] as Objet,
                "mine": professeur == 0, "student_count": classes[numero].effectif, "can_record": true,
                "session": creneau < creneauActuel ? feuille(20 + creneau, type: "course", creneau: creneau, presents: 11, absents: 1, retards: 0) : nil,
            ])
        }
        let siens = (0..<5).map { creneau -> Objet in
            let un = enseignements[enseignement(creneau)]
            return cours(creneau, un.matiere, un.classe, 0)
        }
        return ["date": aujourdhui.iso, "items": siens + [cours(1, 1, 0, 1), cours(3, 3, 0, 2)], "classes_without_timetable": [Objet]()]
    }

    /// Un appel commencé : tous les statuts, un motif, et deux élèves encore à noter.
    private static var appelCommence: Objet {
        let particuliers: [Int: Objet] = [
            1: ["status": "late", "minutes_late": 10, "note": "Transport"], 3: ["status": "absent"],
            5: ["status": "absent_justified", "note": "Certificat médical reçu"], 10: [:], 11: [:],
        ]
        return [
            "id": id(700), "class": classe(0), "date": aujourdhui.iso, "session_type": "daily", "status": "open", "editable": true,
            "records": eleves.indices.map { rang -> Objet in
                let commun: Objet = ["enrollment_id": id(200 + rang), "student": eleve(rang), "version": 1]
                return commun.merging(particuliers[rang] ?? ["status": "present"]) { _, propre in propre }
            },
        ]
    }

    private static func assiduite(pourLEquipe: Bool) -> Objet {
        func evenement(_ jours: Int, _ statut: String, minutes: Int? = nil, demiJournee: String? = nil, creneau: Int? = nil, note: String? = nil) -> Objet {
            objet([
                "date": jour(-jours), "session_type": creneau != nil ? "course" : demiJournee != nil ? "half_day" : "daily", "half_day": demiJournee,
                "slot_label": creneau.map(heureDeCours), "start_time": creneau.map(debut), "subject_name": creneau == nil ? nil : matieres[0],
                "status": statut, "minutes_late": minutes, "note": pourLEquipe ? note : nil, "counted": true,
            ])
        }
        return [
            "summary": ["present": 71, "absent": 2, "justified": 3, "late": 4, "rate": "93.42"] as Objet,
            "records": [
                evenement(0, "late", minutes: 10, note: "Transport"), evenement(2, "absent", demiJournee: "morning"),
                evenement(9, "absent_justified", note: "Certificat médical reçu"), evenement(16, "absent", creneau: 1),
                evenement(23, "late", minutes: 25), evenement(24, "present"),
            ],
        ]
    }

    private static var justificatifs: Objet {
        func demande(_ rang: Int, _ numero: Int, du debut: Int, au fin: Int, _ motif: String, piece: Bool, absences: Int) -> Objet {
            objet([
                "id": id(720 + rang), "student": eleve(rang), "class": classe(numero), "start_date": jour(debut), "end_date": jour(fin),
                "reason": motif, "document_id": piece ? id(730) : nil, "submitted_by": ["user_id": id(9), "label": "Secrétariat"],
                "created_at": instant(ilYA: 20), "unjustified_count": absences,
            ])
        }
        return page([
            demande(5, 0, du: -3, au: -2, "Rendez-vous médical à l’hôpital", piece: true, absences: 2),
            demande(8, 2, du: -1, au: -1, "Deuil dans la famille", piece: false, absences: 1),
            demande(10, 1, du: 0, au: 2, "Voyage avec ses parents", piece: false, absences: 0),
        ])
    }

    // MARK: Notes

    private static let evaluations: [(titre: String, cours: Int, nature: String, ilYA: Int, sur: String, periode: Int, manquantes: Int)] = [
        ("Interrogation 2 : équations", 0, "Interrogation", 2, "20", 2, 3), ("Devoir : mouvement rectiligne", 2, "Devoir", 5, "10", 2, 4),
        ("Travail pratique : périmètres", 0, "Travail pratique", 12, "10", 2, 0), ("Interrogation 1 : fractions", 0, "Interrogation", 40, "20", 1, 0),
    ]

    private static func evaluation(_ rang: Int) -> Objet {
        let une = evaluations[rang]
        let enseignement = enseignements[une.cours]
        let effectif = classes[enseignement.classe].effectif
        return [
            "id": id(300 + rang), "title": une.titre, "class_subject_id": id(80 + une.cours), "class": classe(enseignement.classe),
            "subject": matiere(enseignement.matiere), "period": periode(une.periode), "category": une.nature, "evaluation_date": jour(-une.ilYA),
            "max_score": une.sur, "status": une.manquantes > 0 ? "open" : "published", "entered_count": effectif - une.manquantes,
            "student_count": effectif, "missing_count": une.manquantes, "editable": une.manquantes > 0, "version": 2,
        ]
    }

    private static var coursEnseignes: Objet {
        page(enseignements.enumerated().map { rang, un in
            ["class_subject_id": id(80 + rang), "class": classe(un.classe), "subject": matiere(un.matiere), "coefficient": "4"]
        })
    }

    /// Des notes, une absence, un commentaire et trois notes encore attendues.
    private static var lignesDeNotes: [Objet] {
        let notes = ["14.50", "17", "9.75", nil, "12", "16.25", "18.50", "11", nil, "15", nil, nil]
        return eleves.indices.map { rang in
            objet([
                "enrollment_id": id(200 + rang), "student": eleve(rang), "score": notes[rang], "is_absent": rang == 3,
                "comment": rang == 2 ? "Bonne démarche, calculs à relire." : nil, "status": "draft", "version": notes[rang] == nil && rang != 3 ? nil : 1,
            ])
        }
    }

    /// Un collègue a changé la première valeur entre-temps : elle est en conflit, les autres passent.
    private static func resultats(_ requete: URLRequest) -> Objet {
        let corps = requete.httpBody.flatMap { try? JSONSerialization.jsonObject(with: $0) } as? Objet
        let envois = corps?["mutations"] as? [Objet] ?? []
        return ["results": envois.enumerated().map { rang, envoi -> Objet in
            let commun: Objet = ["client_mutation_id": envoi["client_mutation_id"] ?? "", "version": 4]
            guard rang == 0 else { return commun.merging(["status": "applied"]) { _, propre in propre } }
            let valeur: Objet = [
                "score": "12.50", "is_absent": false, "status": "draft", "version": 4, "updated_by": enseignant(1), "updated_at": instant(ilYA: 2),
            ]
            return commun.merging(["status": "conflict", "code": "VERSION_CONFLICT", "server": valeur]) { _, propre in propre }
        }]
    }

    /// Classes, élèves, évaluations et notes gardés pour travailler sans réseau.
    private static var copieHorsLigne: Objet {
        let cours = enseignements.enumerated().map { rang, un -> Objet in ["class_subject_id": id(80 + rang), "subject": matiere(un.matiere)] }
        return [
            "cursor": "1", "has_more": false, "revoked": false,
            "classes": (0..<3).map { rang in classe(rang).merging(["status": "active", "courses": [cours[rang]]]) { _, propre in propre } },
            "students": eleves.indices.map { rang -> Objet in
                ["enrollment_id": id(200 + rang), "class_id": id(10), "student": eleve(rang), "active": true]
            },
            "evaluations": evaluations.indices.map(evaluation), "sessions": [Objet](), "attendance": [Objet](),
            "marks": lignesDeNotes.map { $0.merging(["evaluation_id": id(300)]) { _, propre in propre } }, "deleted": [Objet](),
        ]
    }

    // MARK: Famille

    private static var bulletins: [Objet] {
        [
            ["id": id(400), "number": "BUL-2026-00031", "type": "semester", "period": periode(0), "percentage": "72.50", "rank": 3,
             "class_size": 12, "decision": "Satisfaction", "published_at": instant(ilYA: 26)],
            ["id": id(401), "number": "BUL-2026-00007", "type": "period", "period": periode(1), "percentage": "68.25", "rank": 5,
             "class_size": 12, "published_at": instant(ilYA: 24 * 40)],
        ]
    }

    private static func enfants(_ compte: Compte) -> Objet {
        let estParent = compte == .parent
        let alertes: [String: Any?] = [
            "absences_30d": 2, "late_30d": 2, "unread_report_cards": 1, "overdue_invoices": estParent ? 1 : nil,
        ]
        let soldes: [Objet] = [["currency": "USD", "balance_minor": 30_000, "overdue_minor": 10_000]]
        let premier = objet([
            "student": eleve(1), "class": classe(0), "relationship_type": estParent ? "mother" : "self",
            "year": ["id": id(7), "name": "2026-2027"], "alerts": objet(alertes), "latest_report_card": bulletins[0],
            "balances": estParent ? soldes : nil,
        ])
        guard estParent else { return liste([premier]) }
        let second: Objet = [
            "student": eleve(5), "class": classe(2), "relationship_type": "mother", "year": ["id": id(7), "name": "2026-2027"],
            "alerts": ["absences_30d": 0, "late_30d": 0, "unread_report_cards": 0, "overdue_invoices": 0], "balances": [Objet](),
        ]
        return liste([premier, second])
    }

    private static var notesPubliees: Objet {
        func note(_ rang: Int, _ titre: String, _ nature: String, _ jours: Int, _ valeur: String?, sur: String, commentaire: String? = nil) -> Objet {
            objet([
                "id": id(420 + rang), "title": titre, "category": nature, "date": jour(-jours), "score": valeur, "max_score": sur,
                "is_absent": valeur == nil, "comment": commentaire,
            ])
        }
        func resultats(_ rang: Int, _ coefficient: String, _ notes: [Objet]) -> Objet {
            ["subject": matiere(rang), "coefficient": coefficient, "teacher": enseignant(rang % enseignants.count), "evaluations": notes]
        }
        return ["periods": [periode(1), periode(2)], "subjects": [
            resultats(0, "4", [
                note(0, "Travail pratique : périmètres", "Travail pratique", 12, "8.50", sur: "10"),
                note(1, "Interrogation 1 : fractions", "Interrogation", 40, "17", sur: "20", commentaire: "Très bon travail, à poursuivre."),
            ]),
            resultats(1, "3", [note(2, "Dictée et questions", "Interrogation", 8, "13.75", sur: "20"), note(3, "Rédaction", "Devoir", 21, nil, sur: "20")]),
            resultats(5, "2", [note(4, "Les états de la matière", "Interrogation", 15, "11", sur: "20")]),
        ]]
    }

    /// Une facture à échéancier accordé et en retard, une autre aux échéances ordinaires, une payée.
    private static var finances: Objet {
        func echeance(_ rang: Int, _ jours: Int, _ montant: Int, payee: Int, enRetard: Bool = false) -> Objet {
            [
                "sequence": rang, "label": "Échéance \(rang)", "due_date": jour(jours), "amount_minor": montant, "paid_minor": payee, "overdue": enRetard,
            ]
        }
        func facture(_ rang: Int, _ numero: String, _ devise: String, total: Int, paye: Int, _ etat: String, _ propre: Objet) -> Objet {
            let commun: Objet = [
                "id": id(440 + rang), "number": numero, "currency": devise, "issue_date": jour(-90), "due_date": jour(60), "total_minor": total,
                "paid_minor": paye, "credited_minor": 0, "balance_minor": total - paye, "status": etat, "overdue": false,
            ]
            return commun.merging(propre) { _, propre in propre }
        }
        func total(_ devise: String, _ facture: Int, _ paye: Int, enRetard: Int) -> Objet {
            ["currency": devise, "invoiced_minor": facture, "paid_minor": paye, "balance_minor": facture - paye, "overdue_minor": enRetard]
        }
        func paiement(_ rang: Int, _ montant: Int, _ devise: String, _ moyen: String, _ jours: Double) -> Objet {
            [
                "id": id(460 + rang), "number": String(format: "PAY-2026-%05d", rang + 31), "paid_at": instant(ilYA: 24 * jours),
                "amount_minor": montant, "currency": devise, "method": moyen, "receipt_id": id(470 + rang),
                "receipt_number": String(format: "REC-2026-%05d", rang + 31),
            ]
        }
        let accord: Objet = ["amount_minor": 30_000, "reason": "Deux enfants inscrits : paiement en trois fois", "granted_at": instant(ilYA: 24 * 80)]
        return [
            "currency_totals": [total("USD", 45_000, 15_000, enRetard: 10_000), total("CDF", 85_000, 85_000, enRetard: 0)],
            "invoices": [
                facture(0, "FAC-2026-00012", "USD", total: 30_000, paye: 10_000, "partially_paid", [
                    "discount_minor": 7_500, "overdue": true, "payment_plan": accord, "installments": [
                        echeance(1, -60, 10_000, payee: 10_000), echeance(2, -10, 10_000, payee: 0, enRetard: true), echeance(3, 60, 10_000, payee: 0),
                    ],
                ]),
                facture(1, "FAC-2026-00045", "USD", total: 15_000, paye: 5_000, "partially_paid", [
                    "next_due_date": jour(20), "installments": [
                        echeance(1, -30, 5_000, payee: 5_000), echeance(2, 20, 5_000, payee: 0), echeance(3, 60, 5_000, payee: 0),
                    ],
                ]),
                facture(2, "FAC-2026-00058", "CDF", total: 85_000, paye: 85_000, "paid", [:]),
            ],
            "payments": [
                paiement(2, 85_000, "CDF", "Banque", 3), paiement(1, 5_000, "USD", "Mobile money", 31), paiement(0, 10_000, "USD", "Espèces", 61),
            ],
        ]
    }

    private static var remises: Objet {
        let annee: Objet = ["id": id(7), "name": "2026-2027"]
        return liste([
            ["id": id(480), "year": annee, "fee": ["id": id(490), "name": "Minerval"], "percentage": "20", "reason": "Deuxième enfant inscrit",
             "applied": [["currency": "USD", "amount_minor": 7_500] as Objet], "status": "approved", "decided_at": instant(ilYA: 24 * 85),
             "decision_note": "Accordée pour toute l’année."],
            ["id": id(481), "year": annee, "amount_minor": 5_000, "currency": "USD", "applied": [Objet](), "reason": "Frais de transport",
             "status": "rejected", "decided_at": instant(ilYA: 24 * 40)],
        ])
    }

    private static var documents: Objet {
        func document(_ rang: Int, _ titre: String, _ jours: Double) -> Objet {
            ["id": id(520 + rang), "title": titre, "can_download": true, "created_at": instant(ilYA: 24 * jours)]
        }
        return liste([
            document(0, "Attestation de fréquentation 2026-2027", 12), document(1, "Règlement intérieur", 95),
            document(2, "Autorisation de sortie signée", 40),
        ])
    }

    // MARK: Documents du personnel et photos

    /// Chaque état d'analyse, une pièce réservée, et ce qu'un document peut accompagner.
    static var documentsDeLEquipe: Objet {
        func document(
            _ rang: Int, _ titre: String, _ type: String, _ poids: Int, _ jours: Double, proprietaire: Objet, etat: String = "clean",
            message: String = "Fichier contrôlé, prêt à être téléchargé.", sensible: Bool = false
        ) -> Objet {
            [
                "id": id(540 + rang), "title": titre, "category_label": type, "original_filename": "document.pdf", "size_bytes": poids,
                "access_level": sensible ? "restricted" : "staff", "sensitive": sensible, "scan": ["state": etat, "message": message],
                "owner": proprietaire, "created_at": instant(ilYA: 24 * jours), "can_download": etat == "clean", "can_rescan": etat == "failed",
            ]
        }
        func appartient(_ type: String, _ rang: Int, _ nom: String) -> Objet { ["type": type, "id": id(rang), "label": nom] }
        return page([
            document(0, "Pièce d'identité - \(eleves[1])", "Pièce d'identité", 812_000, 0, proprietaire: appartient("student", 101, eleves[1]),
                     etat: "pending", message: "Analyse antivirus en cours.", sensible: true),
            document(1, "Bulletin de l'école précédente", "Dossier scolaire", 1_468_006, 1, proprietaire: appartient("student", 106, eleves[6])),
            document(2, "Diplôme d'État", "Diplôme ou titre", 640_000, 3, proprietaire: appartient("employee", 60, enseignants[0])),
            document(3, "Photo de l'attestation", "Attestation ou certificat", 96_000, 4, proprietaire: appartient("student", 103, eleves[3]),
                     etat: "rejected", message: "Fichier refusé : il est endommagé ou incomplet."),
            document(4, "Liste des manuels", "Support de cours", 210_000, 12, proprietaire: appartient("class", 10, classes[0].nom)),
            document(5, "Règlement intérieur", "Règlement ou circulaire", 330_000, 95, proprietaire: ["type": "school"]),
        ], total: 48)
    }

    private static var reglagesDesDocuments: Objet {
        func type(_ code: String, _ libelle: String, _ entites: [String], sensible: Bool = false) -> Objet {
            ["code": code, "label": libelle, "owner_types": entites, "sensitive": sensible]
        }
        return [
            "max_size_bytes": 20_971_520, "storage_available": true, "scanner_available": true, "categories": [
                type("identity", "Pièce d'identité", ["student", "employee"], sensible: true),
                type("school_record", "Dossier scolaire", ["student"]),
                type("certificate", "Attestation ou certificat", ["student", "employee", "school"]),
                type("regulation", "Règlement ou circulaire", ["school", "class"]), type("other", "Autre document", []),
            ],
        ]
    }

    /// Trois élèves sur douze ont une photo, comme dans une école qui commence.
    private static let versionsDesPhotos = [1: "a1", 4: "b1", 6: "a1"]

    private static var photosDeLaClasse: Objet {
        liste(versionsDesPhotos.sorted { $0.key < $1.key }.map { ["student_id": id(100 + $0.key), "photo_version": $0.value] })
    }

    /// Portraits dessinés, de personne.
    static func portrait(_ chemin: String) -> Data? {
        let version = versionsDesPhotos.first { chemin.hasSuffix("/students/\(id(100 + $0.key))/photo") }?.value
        return version.flatMap { Data(base64Encoded: $0 == "b1" ? portraitB : portraitA, options: .ignoreUnknownCharacters) }
    }

    private static let portraitA = """
    /9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAA4KCw0LCQ4NDA0QDw4RFiQXFhQUFiwgIRokNC43NjMuMjI6QVNGOj1OPjIySGJJTlZYXV5dOEVmbWVabFNbXVn/2wBDAQ8QEB
    YTFioXFypZOzI7WVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVn/wAARCABgAGADASIAAhEBAxEB/8QAGwABAAIDAQEAAAAAAAAA
    AAAAAAUGAQMHBAL/xAA3EAABBAEBBAYIBAcAAAAAAAABAAIDBAURBiExQRITUVJhcRQiMkKBkZKxB2KhwSMzQ1PR4fD/xAAZAQACAwEAAAAAAAAAAAAAAAAAAQIDBAX/xA
    AdEQEBAQEBAQEBAQEAAAAAAAABABECAzEyIQQS/9oADAMBAAIRAxEAPwC7IiK2piIiIiLyZDI1MbD1tydsTTwB4u8hxKrFnb+qxxFalNKO894Zr8N6FCYLXJFTa+39ZzgL
    NGaMd5jw/T4blZsdk6eTh62lO2UD2hwc3zHEIEYRL2IiIlERERERERFHZzKxYfHPsyDpO9mNmvtu5Dy7VIrnH4gXHTZiOqCehXjB0/M7eT8tElwpcmtXb96xkbb7NqQySu
    +QHYByC86Iq62LfSuWKFplmrIY5WHcRz8D2jwWhERdewGXjzWObYaAyVp6MsYPsu/weIUmua7BXHQZ019T1dmMgj8zd4P3+a6UrB0qujGIiJ0YiIiIuZ7V1i/a+drx6r2s
    f5jogfcLpiqu2NBpdXyDdz2gwu8Qd4/f5qHf5rPP9VP9Ar9w/UU9Ar9w/UVtsCQwPER0fpuWKwkEDRKdX81l1z7bMN+Wv0Cv3D9RT0Cv3D9RW2wJDA8RHR+m5YrCQQNEp1
    fzRrn2MN+W/Zqt0Nr6bYx6rdZPIdErp6qex9BpnnyDvaDepYOzmT9lbFq8/wA2P0/UREU6uIiIiKM2grmzhp2tGrmASD4f61UmnHjvSTTJjjty5FKZzFPx1ouY0mtIdWO7
    PylRRbv1BIPgsSY43Q5RNLKLAbv1JJPipPC4t+StAEEV2HWR37DxKA1whQNa1bN1zXw0XSGjpSZD8eH6AKVWAAAAAABuAHJZW0MMueuuxEROURERERFFZTOVscTH/Nn/AL
    bTw8zyTBfklD7SM0MdiJ0UzGyRu3FrhuK5zeibDesRMGjGSOaAewFe63tBkLJIbL1DO7Fu/Xiotzi5xc4kuO8kneVD38usMK3w9edRbZVY2W3DG4atfI1p8iV0iCCKtEIo
    I2xxt4NauZglpBBII3gjkpSpn8hWI1m65ndl3/rxS8PLrHSf+j150xr4iicXnq2QIjP8Gc+447neR5qWViJ9qRH5EREpxEXjyt0Y+hJPuLhuYDzceCYbD/KL2hzZqa1Kjt
    JyPXePcHYPH7KnkkkknUniSsve6R7nvcXPcdSTzK+Vq55OSzddf9MREUqMREREVu2dzbrBFS27WX+m8+/4Hx+6qKy1xY4OaS1wOoI4gqPXJ0UuesbqCLw4e8Mhj45jp1g9
    WQDk4f8Aar3LKmfy0jt//9k=
    """
    private static let portraitB = """
    /9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAA4KCw0LCQ4NDA0QDw4RFiQXFhQUFiwgIRokNC43NjMuMjI6QVNGOj1OPjIySGJJTlZYXV5dOEVmbWVabFNbXVn/2wBDAQ8QEB
    YTFioXFypZOzI7WVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVlZWVn/wAARCABgAGADASIAAhEBAxEB/8QAGwABAAMAAwEAAAAAAAAA
    AAAAAAQFBwEDBgL/xAA6EAABAwMABwQIAgsAAAAAAAABAAIEAwURBiEiMUFRYRJxgbETFSMyQlKSoRbBFCQzNENTYnKR0fD/xAAYAQADAQEAAAAAAAAAAAAAAAAAAgMBBP
    /EAB4RAAMBAQEAAgMAAAAAAAAAAAABEQIhMQNBIlFi/9oADAMBAAIRAxEAPwD3SIi4zoCIiACLgkAEk4A3k8FVSdJLPFcW1bhRLhvDMv8ALK2UC2RVEfSWzSXhtO4UQ47g
    /LPMK2BDgCCCDrBG4okA5REWAEREAEREAFEudxj2uE+VKdhjdQA3uPADqpayvS+7uud2fTY7MaMSymBuJ4u8fIJs5rMbh0XvSGbeajhUeaUbOzQYdnx5lU6IuhKEwray3+
    bZqo9C81I+dqg87J7uR6hVKIaoGzWq5x7tBZKjOPZOpzTvY7iCpqyjRS7utN2Z23fq1cinVHAcneB+2Vq659ZjKJ0IiJTQiIgCDepZg2eZJBw6nScW9+4fcrIoVEV5LWPy
    W6y7qtP0yz+F5uM7m5xy7QWb2j97d/YfMKueZbF90id6tjfIfqKerY3yH6iu6UKro1QUTipjUuIYqtjMFc5qcc70lctKxWQ6vVsb5D9RT1bG+R31Fd0oVXRqgonFTGpcQx
    VbGYK5zU453orloRWQpp1BtCS5jchpAIWs6PyzOsUKQ45e6kA49RqPkstvGP0lnPsfmtD0Iz+F42c+8/Hd2in13KZLzTPQIiKQwREQBAvcUzbLNjNGXVKTg3vGsfcLJLfU
    9HMpk6g7ZPitqWVaW2h1qu73MbiNIJqUiNw5t8D9sKmP0K+OkpMqLBlCRSAJ9o0bQ59VILATkEtPMcUjU4XTp9ZxvRfIZg5cS4jdnguibKbGpaj7R3uj80JUG4VdyqB8x+
    NzNn/C1bR6KYVhhUHDD20gXDqdZ81nGi9pdd7uwPBMeiRUrOPEZ1DxP5rWVTfIiC66ERFIYIiIAKFdbZHu0F8WS3ZOtrhvY7gQpqqrrfYtuJp/tpH8tp3d54LVfo1ZeuIz
    i72SfYpHaqNJpZ2JDBsnv5HoV1Urs8DFSmHdQcL0U7SCfMDmGoKVJ2ospjeOp3lVDokR4BdTAPHBIVX5+SHfw7z4RKl2eRinTDTzJyvu1WaffZOaTT2M7dd/ut/2egUhsS
    I3WKYJ/qJKtoN+nwmtY2oKlJuoU3jIA6cQhfygXw716exs9qj2iC2NHBPF7zve7mVPVRar/FuJFM+xkH4HHU7uPFW6k79iPLzxhERYYERQrtOFvt9WQcFw1MB4uO5aalXE
    VWkd8MTMSI7FcjbePgHIdfJeNJJJJJJOskrl73VHue9xc9xySeJXCslDuxhZUCIi0cIiIAbl7DRy+OkkQ5j81v4dQ/H0PXzXj1y1zmODmktc05BG8FY1RN4WlGamigWeeL
    jbqdc49INmoBwcP+yp6icLUcZ//9k=
    """

    // MARK: Réponses

    /// Réponse d'une route, « MÉTHODE /chemin », chaque identifiant du chemin remplacé par `{id}`.
    static func reponses(_ compte: Compte?) -> [String: (URLRequest) -> Objet] {
        let communes: [String: (URLRequest) -> Objet] = [
            "POST /auth/mfa/enroll": { _ in
                ["manual_key": "ABCDABCDABCDABCDABCDABCDABCDABCD", "issuer": "SaaS Établissement", "account_name": "direction@exemple.test",
                 "otpauth_uri": "otpauth://totp/Essai:direction@exemple.test?secret=ABCDABCDABCDABCDABCDABCDABCDABCD&issuer=Essai"]
            },
            "GET /auth/sessions": { _ in appareils },
            "GET /notifications/count": { _ in ["unread": compte == .parent || compte == .eleve ? 2 : 1] },
            "GET /notifications/preferences": { _ in reglages },
            "GET /documents": { _ in documents },
        ]
        guard let compte else { return communes }
        var reponses = communes
        reponses["GET /me"] = { _ in profil(compte) }
        reponses["GET /notifications"] = { _ in notifications(compte) }
        switch compte {
        case .parent, .eleve: ajouterLaFamille(compte, a: &reponses)
        case .enseignant, .direction, .comptable: ajouterLeTravail(compte, a: &reponses)
        }
        return reponses
    }

    private static func ajouterLaFamille(_ compte: Compte, a reponses: inout [String: (URLRequest) -> Objet]) {
        reponses["GET /family/children"] = { _ in enfants(compte) }
        reponses["GET /family/children/{id}/marks"] = { _ in notesPubliees }
        reponses["GET /family/children/{id}/report-cards"] = { _ in liste(bulletins) }
        reponses["GET /family/children/{id}/attendance"] = { _ in assiduite(pourLEquipe: false) }
        reponses["GET /family/children/{id}/timetable"] = { _ in semaineDUneClasse }
        reponses["GET /family/children/{id}/finance"] = { _ in finances }
        reponses["GET /finance/discounts"] = { _ in remises }
    }

    private static func ajouterLeTravail(_ compte: Compte, a reponses: inout [String: (URLRequest) -> Objet]) {
        let nombre = compte == .enseignant ? enseignements.count : classes.count
        reponses["GET /payroll/me/payslips"] = { _ in fichesDePaie }
        reponses["GET /academics/classes"] = { _ in
            liste((0..<nombre).map { rang in
                classe(rang).merging(["student_count": classes[rang].effectif, "homeroom_teacher": enseignant(rang % enseignants.count)]) { _, propre in propre }
            })
        }
        reponses["GET /academics/classes/{id}/students"] = { _ in
            liste(eleves.indices.map { ["enrollment_id": id(200 + $0), "student": eleve($0)] })
        }
        reponses["GET /timetable/me"] = { _ in compte == .enseignant ? semaineDeLEnseignant : ["entries": [Objet]()] }
        reponses["GET /timetable/classes/{id}"] = { _ in semaineDUneClasse }
        reponses["GET /timetable/teachers/{id}"] = { _ in semaineDeLEnseignant }
        reponses["GET /timetable/overview"] = { _ in
            ["teachers": enseignants.indices.map(enseignant), "rooms": salles.indices.map(salle)]
        }
        reponses["GET /attendance/today"] = { _ in appelsDuJour(nombre) }
        reponses["GET /attendance/lessons"] = { _ in coursDuJour }
        reponses["POST /attendance/sessions"] = { _ in appelCommence }
        reponses["GET /attendance/students/{id}/history"] = { _ in assiduite(pourLEquipe: true) }
        reponses["GET /attendance/justifications"] = { _ in justificatifs }
        reponses["GET /students"] = { _ in
            page(eleves.indices.map { rang in
                eleve(rang).merging(objet(["class": classe(rang % 3), "photo_version": versionsDesPhotos[rang]])) { _, propre in propre }
            }, total: 162)
        }
        reponses["GET /students/photos"] = { _ in photosDeLaClasse }
        reponses["GET /staff/employees"] = { _ in
            page(enseignants.indices.map { enseignant($0).merging(["employee_number": "EMP-2026-0000\($0 + 1)"]) { _, propre in propre } })
        }
        reponses["GET /documents"] = { _ in documentsDeLEquipe }
        reponses["GET /documents/settings"] = { _ in reglagesDesDocuments }
        reponses["GET /documents/{id}"] = { requete in
            let documents = documentsDeLEquipe["items"] as? [Objet] ?? []
            return documents.first { requete.url?.lastPathComponent == $0["id"] as? String } ?? [:]
        }
        reponses["GET /assessment/courses"] = { _ in coursEnseignes }
        reponses["GET /assessment/evaluations"] = { requete in
            let cours = parametre("class_subject_id", requete)
            return liste(evaluations.indices.map(evaluation).filter { cours == nil || $0["class_subject_id"] as? String == cours })
        }
        reponses["GET /assessment/evaluations/{id}/marks"] = { _ in ["evaluation": evaluation(0), "editable": true, "marks": lignesDeNotes] }
        reponses["GET /sync/pull"] = { _ in copieHorsLigne }
        reponses["POST /sync/push"] = resultats
    }

    private static func parametre(_ nom: String, _ requete: URLRequest) -> String? {
        requete.url.flatMap { URLComponents(url: $0, resolvingAgainstBaseURL: false) }?.queryItems?.first { $0.name == nom }?.value
    }
}

/// Le serveur de l'école inventée. Il note ce qu'on lui demande, y compris ce qu'il ne connaît pas.
final class ServeurInvente: TransportHttp, @unchecked Sendable {
    enum Panne { case reseauCoupe, erreurDuService }

    private let verrou = NSLock()
    private var reponses: [String: (URLRequest) -> EcoleInventee.Objet]
    private var recues: Set<String> = []
    private var sansReponse: Set<String> = []
    private var panneEnCours: Panne?

    init(_ compte: EcoleInventee.Compte?) { reponses = EcoleInventee.reponses(compte) }

    var panne: Panne? {
        get { verrou.withLock { panneEnCours } }
        set { verrou.withLock { panneEnCours = newValue } }
    }

    /// Routes demandées depuis le dernier `oublier`.
    var demandes: Set<String> { verrou.withLock { recues } }
    /// Routes demandées sans réponse prévue : l'écran montrerait une erreur à la place de son contenu.
    var inconnues: Set<String> { verrou.withLock { sansReponse } }

    func oublier() { verrou.withLock { recues = [] } }

    func remplacer(_ route: String, par reponse: EcoleInventee.Objet) {
        verrou.withLock { reponses[route] = { _ in reponse } }
    }

    private static func route(_ requete: URLRequest) -> String {
        let chemin = (requete.url?.path ?? "").replacingOccurrences(of: "/api/v1", with: "")
        let parties = chemin.split(separator: "/").map { UUID(uuidString: String($0)) == nil ? String($0) : "{id}" }
        return (requete.httpMethod ?? "") + " /" + parties.joined(separator: "/")
    }

    func envoyer(_ requete: URLRequest) async throws -> (Data, HTTPURLResponse) {
        let route = Self.route(requete)
        let (reponse, panne) = verrou.withLock {
            recues.insert(route)
            if reponses[route] == nil, route != "GET /students/{id}/photo" { sansReponse.insert(route) }
            return (reponses[route], panneEnCours)
        }
        var (corps, statut): (EcoleInventee.Objet, Int)
        switch (panne, reponse) {
        case (.reseauCoupe, _): throw URLError(.notConnectedToInternet)
        case (.erreurDuService, _): (corps, statut) = (["code": "INTERNAL_ERROR", "message": "m", "details": [String](), "request_id": "req_4f9c27"], 500)
        case (nil, let reponse?): (corps, statut) = (reponse(requete), 200)
        case (nil, nil): (corps, statut) = (["code": "NOT_FOUND", "message": "m", "details": [String](), "request_id": "r"], 404)
        }
        let url = try XCTUnwrap(requete.url)
        if panne == nil, let portrait = EcoleInventee.portrait(url.path) {
            let image = HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: ["Content-Type": "image/jpeg"])
            return (portrait, try XCTUnwrap(image))
        }
        let http = HTTPURLResponse(url: url, statusCode: statut, httpVersion: "HTTP/1.1", headerFields: ["Content-Type": "application/json"])
        return (try JSONSerialization.data(withJSONObject: corps), try XCTUnwrap(http))
    }
}

/// L'application réelle d'une personne de cette école : seuls le serveur, le coffre du téléphone et l'accord
/// d'iOS sont remplacés.
@MainActor
final class BancDEcole {
    private struct Coffre: CoffreSession {
        func lire() throws -> SessionOuverte? { nil }
        func enregistrer(_ session: SessionOuverte) throws {}
        func effacer() throws {}
    }

    private struct Centre: CentreDeNotifications {
        let accord: AutorisationPush
        func autorisation() async -> AutorisationPush { accord }
        func demander() async {}
        func inscrire() {}
        func desinscrire() {}
        func effacerLesMessages() {}
    }

    struct SansSession: Error {}
    struct TropLong: Error {}

    let application: EtatApplication
    let serveur: ServeurInvente
    private let compte: EcoleInventee.Compte?
    private let suite = "tests.ecole." + UUID().uuidString
    private let dossier: URL

    /// - Parameter compte: `nil` avant la connexion.
    init(_ compte: EcoleInventee.Compte?) throws {
        self.compte = compte
        let dossier = FileManager.default.temporaryDirectory.appendingPathComponent(suite)
        let serveur = ServeurInvente(compte)
        let preferences = Preferences(try XCTUnwrap(UserDefaults(suiteName: suite)))
        preferences.dejaLancee = true
        let configuration = try ConfigurationApi(adresse: "https://api.test", autoriserHttpLocal: false)
        self.dossier = dossier
        self.serveur = serveur
        // Un parent n'a pas encore répondu : la proposition se voit.
        let centre = Centre(accord: compte == .parent ? .aDemander : .accordee)
        application = EtatApplication(push: NotificationsPush(centre: centre, preferences: preferences), preferences: preferences) { surFermeture in
            Services(
                configuration: configuration, transport: serveur, coffre: Coffre(), protecteur: SansProtection(), racine: dossier,
                surFermeture: surFermeture
            )
        }
    }

    func session() throws -> SessionDeTravail {
        guard let session = application.session else { throw SansSession() }
        return session
    }

    /// Ouvre la session au premier plan et attend ce que l'application lit alors d'elle-même.
    func ouvrir() async throws {
        guard let compte else { return await application.demarrer() }
        try await application.ouvrir(SessionOuverte(
            jetonAcces: "acces", jetonRafraichissement: "rafraichissement", accesExpireLe: Date().addingTimeInterval(3_600),
            rafraichissementExpireLe: Date().addingTimeInterval(86_400), userId: UUID(), email: EcoleInventee.adresse(compte),
            etablissement: EcoleInventee.ecoles[0], etablissements: EcoleInventee.ecoles
        ))
        application.changer(.active)
        let session = try session()
        let derniere = compte == .enseignant || compte == .direction ? "GET /sync/pull" : "GET /notifications/count"
        try await attendre { session.profil != nil && self.serveur.demandes.contains(derniere) }
    }

    func attendre(_ condition: () -> Bool) async throws {
        let limite = Date().addingTimeInterval(20)
        while !condition() {
            guard Date() < limite else { throw TropLong() }
            try await Task.sleep(nanoseconds: 10_000_000)
        }
    }

    func fermer() {
        application.session?.arreter()
        try? FileManager.default.removeItem(at: dossier)
        UserDefaults(suiteName: suite)?.removePersistentDomain(forName: suite)
    }
}

/// Une réponse que l'application ne sait pas lire donnerait l'image d'une erreur à la place de l'écran.
@MainActor
final class EcoleInventeeTests: XCTestCase {
    private var bancs: [BancDEcole] = []

    override func tearDown() async throws {
        bancs.forEach { $0.fermer() }
        bancs = []
    }

    private func ouvrir(_ compte: EcoleInventee.Compte, onglets: [Onglet]) async throws -> (serveur: ServeurInvente, session: SessionDeTravail) {
        let banc = try BancDEcole(compte)
        bancs.append(banc)
        try await banc.ouvrir()
        let session = try banc.session()
        XCTAssertEqual(session.onglets, onglets)
        _ = try await session.notifications.page(1, nonLuesSeulement: false).charger()
        _ = try await session.compte.sessions().charger()
        let reglages = try await session.notifications.preferences().charger().valeur
        XCTAssertEqual(reglages.canauxEnService, CanalNotification.allCases)
        return (banc.serveur, session)
    }

    /// À l'heure retenue par l'école inventée : l'essai peut passer à l'heure suivante en cours de route.
    private func coursActuel(_ semaine: EmploiDuTemps) -> EmploiDuTemps.Cours? {
        semaine.coursEnCours(jour: EcoleInventee.aujourdhui, heure: EcoleInventee.debutDuCoursActuel)
    }

    func testUneFamilleLitToutLeDossier() async throws {
        let (serveur, session) = try await ouvrir(.parent, onglets: [.accueil, .enfants, .paiements, .notifications, .profil])
        let famille = session.famille, enfant = EcoleInventee.enfant
        let enfants = try await famille.enfants().charger().valeur
        XCTAssertEqual(enfants.map(\.financesAccessibles), [true, true])
        XCTAssertEqual(enfants.first?.id, enfant)

        let semaine = try await famille.emploiDuTemps(enfant: enfant).charger().valeur
        XCTAssertNotNil(coursActuel(semaine))
        let finances = try await famille.finances(enfant: enfant).charger().valeur
        XCTAssertEqual(finances.invoices.map(\.libelleEtat), ["En retard", "Partiellement payée", "Payée"])
        XCTAssertEqual(finances.invoices.map(\.echeancesAccordees.count), [3, 0, 0])
        XCTAssertEqual(finances.invoices.map(\.echeancesOrdinaires.count), [0, 3, 0])
        let remises = try await famille.remises(enfant: enfant).charger().valeur
        XCTAssertEqual(remises.map(\.status), [.accordee, .refusee])

        _ = try await famille.notes(enfant: enfant, periode: nil).charger()
        _ = try await famille.bulletins(enfant: enfant).charger()
        _ = try await famille.presences(enfant: enfant, du: nil, au: nil).charger()
        _ = try await famille.documents(enfant: enfant).charger()
        XCTAssertEqual(serveur.inconnues, [])

        let eleve = try await ouvrir(.eleve, onglets: [.accueil, .notifications, .profil])
        let lui = try await eleve.session.famille.enfants().charger().valeur
        XCTAssertEqual(lui.map(\.financesAccessibles), [false])
        XCTAssertEqual(eleve.serveur.inconnues, [])
    }

    func testLePersonnelLitToutSonTravail() async throws {
        let personnel: [EcoleInventee.Compte: [Onglet]] = [
            .enseignant: [.accueil, .classes, .presences, .notes, .plus], .direction: [.accueil, .classes, .presences, .notes, .plus],
            .comptable: [.accueil, .notifications, .classes, .profil],
        ]
        for (compte, onglets) in personnel {
            let (serveur, session) = try await ouvrir(compte, onglets: onglets)
            let jour = EcoleInventee.aujourdhui, classe = EcoleInventee.classeSansAppel
            let journee = try await session.presences.journee(jour).charger().valeur
            XCTAssertEqual(journee.classes.first?.id, classe)
            XCTAssertNil(journee.classes.first?.session)
            let cours = try await session.presences.cours(jour).charger().valeur
            XCTAssertTrue(cours.items.contains { $0.session == nil && $0.aLieu(a: EcoleInventee.debutDuCoursActuel) })
            let feuille = try await session.presences.ouvrir(.journaliere(classe: classe, date: jour))
            XCTAssertEqual(Set(feuille.lignes.map(\.status)), [.present, .absent, .retard, .justifie, nil])
            let justificatifs = try await session.presences.justificatifsATraiter().charger().valeur
            XCTAssertEqual(justificatifs.items.count, 3)
            _ = try await session.presences.historique(eleve: EcoleInventee.enfant, du: nil, au: nil).charger()
            let eleves = try await session.presences.eleves(classe: classe).charger().valeur
            XCTAssertEqual(eleves.count, feuille.lignes.count)

            _ = try await session.scolarite.classes().charger()
            _ = try await session.scolarite.eleves(recherche: "").charger()
            let emplois = try await session.scolarite.emploisConsultables().charger().valeur
            _ = try await session.scolarite.emploiDuTemps(enseignant: try XCTUnwrap(emplois.teachers.first).id).charger()
            _ = try await session.scolarite.emploiDuTemps(classe: classe).charger()
            let semaine = try await session.scolarite.monEmploiDuTemps().charger().valeur
            if compte == .enseignant { XCTAssertEqual(coursActuel(semaine)?.classe?.id, classe) }

            let enseignes = try await session.notes.cours().charger().valeur
            let evaluations = try await session.notes.evaluations(cours: try XCTUnwrap(enseignes.first).id).charger().valeur
            XCTAssertEqual(evaluations.count, 3)
            let attendues = try await session.notes.aCompleter().charger().valeur
            XCTAssertEqual(attendues.count, 2)
            let grille = try await session.notes.grille(evaluation: try XCTUnwrap(attendues.first).id).charger().valeur
            XCTAssertEqual(grille.marks.count, feuille.lignes.count)
            _ = try await session.compte.fichesDePaie().charger()

            XCTAssertTrue(session.ecrans.contains(.documents))
            let documents = try await session.documents.page(1, FiltreDocuments())
            XCTAssertEqual(Set(documents.items.map(\.scan.state)), [.enAnalyse, .disponible, .refuse])
            XCTAssertEqual(documents.items.filter(\.estReserve).count, 1)
            _ = try await session.documents.document(try XCTUnwrap(documents.items.first).id)
            let reglages = try await session.documents.reglages()
            XCTAssertFalse(reglages.categories(pour: .eleve).isEmpty)
            _ = try await session.scolarite.sujets(.employe, recherche: "").charger()
            await session.chargerLesPhotos(classe: classe)
            XCTAssertEqual(session.photos.versions.count, 3)
            let portrait = await session.photos.image(EcoleInventee.enfant)
            XCTAssertNotNil(portrait, "La photo d'essai se lit.")
            XCTAssertEqual(serveur.inconnues, [], "\(compte)")
        }
    }

    func testUneSaisieConcurrenteEstEnConflit() async throws {
        let (_, session) = try await ouvrir(.enseignant, onglets: [.accueil, .classes, .presences, .notes, .plus])
        let grille = try await session.notes.grille(evaluation: UUID()).charger().valeur
        var notes = NotesEnCours(grille: grille, file: await session.file.courant)
        notes.definir("16", pour: notes.lignes[0].id)
        try await session.enregistrer(notes.aEnregistrer, sujet: "Notes")
        try await XCTUnwrap(bancs.first).attendre { session.etatFile.nombreATraiter == 1 }
        XCTAssertEqual(session.etatFile.aTraiter.first?.valeurServeur?.auteur, "Kapinga Mbombo Florence")
    }
}
