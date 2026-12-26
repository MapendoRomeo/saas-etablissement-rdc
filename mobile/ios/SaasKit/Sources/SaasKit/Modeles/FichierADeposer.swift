import Foundation

/// Fichier prêt à partir. Il ne se construit qu'à partir d'octets reconnus, et d'une photo débarrassée du lieu et de
/// l'appareil de la prise de vue : rien d'autre ne peut être envoyé.
public struct FichierADeposer: Equatable, Sendable {
    /// Une image choisie, quelle qu'elle soit, part en JPEG : c'est l'application qui la convertit.
    public enum Genre: String, Sendable {
        case pdf = "application/pdf"
        case jpeg = "image/jpeg"

        var suffixe: String { self == .pdf ? "pdf" : "jpg" }
    }

    public enum Refus: Error, Equatable, Sendable {
        case vide
        case genre
        case abime
        case tropLourd(Int, maximum: Int)

        public var message: String {
            switch self {
            case .vide: return "Ce fichier est vide. Choisissez-en un autre."
            case .genre: return "Ce fichier n’est ni un PDF, ni une image. Choisissez-en un autre."
            case .abime: return "Ce fichier est abîmé ou incomplet. Reprenez la photo, ou choisissez-en un autre."
            case .tropLourd(let taille, let maximum):
                return "Ce fichier pèse \(FormatTaille.texte(taille)) : \(FormatTaille.texte(maximum)) au plus."
            }
        }
    }

    public let donnees: Data
    public let genre: Genre
    /// Nom d'origine, sans son extension ; `nil` pour une photo, qui n'en a pas.
    public let nom: String?

    /// - Parameter maximum: taille admise par le serveur (`GET /documents/settings`).
    public init(_ brut: Data, nom: String? = nil, maximum: Int) throws {
        guard !brut.isEmpty else { throw Refus.vide }
        if brut.starts(with: Data("%PDF-".utf8)) {
            (donnees, genre) = (brut, .pdf)
        } else if brut.starts(with: [0xFF, 0xD8, 0xFF]) {
            guard let propre = Self.sansMetadonnees(brut) else { throw Refus.abime }
            (donnees, genre) = (propre, .jpeg)
        } else {
            throw Refus.genre
        }
        guard donnees.count <= maximum else { throw Refus.tropLourd(donnees.count, maximum: maximum) }
        // Un PDF reçu à moitié n'a pas de fin : le serveur le refuserait (`pdf_complet`), mais après l'envoi.
        if genre == .pdf, donnees.suffix(2_048).range(of: Data("%%EOF".utf8)) == nil { throw Refus.abime }
        self.nom = nom.map(Self.sansExtension).flatMap { $0.isEmpty ? nil : $0 }
    }

    private static func sansExtension(_ nom: String) -> String {
        let base = nom.lastIndex(of: ".").map { String(nom[..<$0]) } ?? nom
        return base.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Nom de téléchargement : celui du document, que le serveur coupe à une barre oblique.
    func nomDeFichier(titre: String) -> String {
        let base = titre.map { "/\\".contains($0) ? "-" : $0 }.prefix(120)
        return String(base) + "." + genre.suffixe
    }

    /// Recopie un JPEG sans décoder l'image, comme le serveur (`kernel::jpeg`) : restent les tables, les pixels, JFIF,
    /// les couleurs et Adobe. Exif, XMP, les commentaires et ce que chaque fabricant range à sa façon portent le lieu et
    /// l'appareil : ils disparaissent, comme tout ce qui suit la fin de l'image. `nil` : fichier endommagé ou coupé.
    static func sansMetadonnees(_ contenu: Data) -> Data? {
        let octets = [UInt8](contenu)
        guard octets.starts(with: [0xFF, 0xD8]) else { return nil }
        var sortie = Data([0xFF, 0xD8])
        sortie.reserveCapacity(octets.count)
        var position = 2
        var aDesPixels = false
        while position + 1 < octets.count, octets[position] == 0xFF {
            let marque = octets[position + 1]
            switch marque {
            case 0xFF:
                // Octet de bourrage, admis avant une marque.
                position += 1
                continue
            case 0xD9:
                sortie.append(contentsOf: [0xFF, 0xD9])
                return aDesPixels ? sortie : nil
            case 0x00, 0x01, 0xD0...0xD8:
                return nil
            default:
                break
            }
            guard position + 3 < octets.count else { return nil }
            let taille = Int(octets[position + 2]) << 8 | Int(octets[position + 3])
            var fin = position + 2 + taille
            guard taille >= 2, fin <= octets.count else { return nil }
            if marque == 0xDA {
                aDesPixels = true
                // Dans les pixels, FF est suivi de 00, d'une marque de reprise ou d'un bourrage.
                while fin + 1 < octets.count, octets[fin] != 0xFF || Self.estDansLesPixels(octets[fin + 1]) { fin += 1 }
                guard fin + 1 < octets.count else { return nil }
            }
            if !Self.estUneMetadonnee(marque) { sortie.append(contentsOf: octets[position..<fin]) }
            position = fin
        }
        return nil
    }

    private static func estDansLesPixels(_ suivant: UInt8) -> Bool {
        suivant == 0x00 || suivant == 0xFF || (0xD0...0xD7).contains(suivant)
    }

    private static func estUneMetadonnee(_ marque: UInt8) -> Bool {
        switch marque {
        case 0xE1, 0xE3...0xED, 0xEF, 0xFE: return true
        default: return false
        }
    }
}
