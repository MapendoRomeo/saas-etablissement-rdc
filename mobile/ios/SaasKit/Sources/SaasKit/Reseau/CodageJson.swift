import Foundation

/// Les champs JSON sont en `snake_case` ; les horodatages restent des chaînes RFC 3339
/// lues par `Horodatage`, les dates simples par `JourCalendaire`.
public enum CodageJson {
    public static func encoder<T: Encodable>(_ valeur: T) throws -> Data {
        let encodeur = JSONEncoder()
        encodeur.keyEncodingStrategy = .convertToSnakeCase
        encodeur.outputFormatting = [.sortedKeys]
        encodeur.dateEncodingStrategy = .custom { date, encoder in
            var conteneur = encoder.singleValueContainer()
            try conteneur.encode(Horodatage.texte(date))
        }
        return try encodeur.encode(valeur)
    }

    public static func decoder<T: Decodable>(_ type: T.Type, depuis donnees: Data) throws -> T {
        let decodeur = JSONDecoder()
        decodeur.keyDecodingStrategy = .convertFromSnakeCase
        decodeur.dateDecodingStrategy = .custom { decoder in
            let conteneur = try decoder.singleValueContainer()
            let texte = try conteneur.decode(String.self)
            guard let date = Horodatage.analyser(texte) else {
                throw DecodingError.dataCorruptedError(in: conteneur, debugDescription: "Horodatage illisible.")
            }
            return date
        }
        return try decodeur.decode(type, from: donnees)
    }
}
