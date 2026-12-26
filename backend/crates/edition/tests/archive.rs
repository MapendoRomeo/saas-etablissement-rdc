//! Archive écrite au fil de l'eau : ce qu'un poste ordinaire doit savoir ouvrir.

use std::fmt::Write as _;

use edition::Archive;

fn nombre(octets: &[u8]) -> usize {
    octets
        .iter()
        .rev()
        .fold(0, |somme, octet| somme << 8 | usize::from(*octet))
}

/// Fichiers relus par le répertoire central, somme de contrôle vérifiée.
fn relire(octets: &[u8]) -> Vec<(String, Vec<u8>)> {
    let fin = octets.len() - 22;
    assert_eq!(&octets[fin..fin + 4], b"PK\x05\x06");
    let mut position = nombre(&octets[fin + 16..fin + 20]);
    let mut fichiers = Vec::new();
    for _ in 0..nombre(&octets[fin + 10..fin + 12]) {
        let entree = &octets[position..];
        assert_eq!(&entree[..4], b"PK\x01\x02");
        let nom = nombre(&entree[28..30]);
        let local = nombre(&entree[42..46]);
        // L'en-tête local et le répertoire disent la même chose : méthode, somme, tailles.
        assert_eq!(octets[local + 4..local + 28], entree[6..30]);
        let debut = local + 30 + nom;
        let range = &octets[debut..debut + nombre(&entree[20..24])];
        let contenu = match nombre(&entree[10..12]) {
            0 => range.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec(range).expect("DEFLATE"),
            autre => panic!("méthode {autre}"),
        };
        assert_eq!(contenu.len(), nombre(&entree[24..28]));
        assert_eq!(crc32fast::hash(&contenu) as usize, nombre(&entree[16..20]));
        fichiers.push((
            String::from_utf8(entree[46..46 + nom].to_vec()).expect("nom UTF-8"),
            contenu,
        ));
        position += 46 + nom;
    }
    assert_eq!(position, fin);
    fichiers
}

#[test]
fn des_fichiers_ecrits_par_morceaux_ou_joints_tels_quels_se_relisent() {
    let mut archive = Archive::nouvelle();
    assert_eq!((archive.taille(), archive.fichiers()), (0, 0));
    archive.ecrire("sans fichier ouvert, rien ne s'écrit");
    archive.ouvrir("1-ecole/élèves.csv");
    let mut attendu = String::new();
    for rang in 0..20_000 {
        let ligne = format!("{rang};Kabila;1re A\r\n");
        archive.ecrire(&ligne);
        attendu.push_str(&ligne);
    }
    // Joindre, ouvrir ou finir ferme le fichier en cours.
    let photo: Vec<u8> = (0..=255).cycle().take(100_000).collect();
    archive.joindre("photos/m-1.jpg", &photo);
    archive.fichier("LISEZ-MOI.txt", |texte| write!(texte, "{} lignes", 20_000));
    archive.ouvrir("vide.csv");
    assert_eq!(archive.fichiers(), 3);
    assert!(archive.taille() > photo.len());
    let octets = archive.terminer();
    assert!(octets.len() < attendu.len(), "le texte est compressé");
    assert_eq!(
        relire(&octets),
        [
            ("1-ecole/élèves.csv".to_string(), attendu.into_bytes()),
            ("photos/m-1.jpg".to_string(), photo),
            ("LISEZ-MOI.txt".to_string(), b"20000 lignes".to_vec()),
            ("vide.csv".to_string(), Vec::new()),
        ]
    );
}
