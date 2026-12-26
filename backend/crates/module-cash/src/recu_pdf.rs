//! Mise en page A5 du reçu, à partir de son seul instantané. Aucune heure
//! courante : le même reçu redonne les mêmes octets.

use edition::{Bloc, Cellule, Colonne, Document, Format, Image, Marges, Style, Tableau};
use kernel::Devise;
use serde::Deserialize;
use socle::ErreurApi;

use crate::lettres::montant_en_lettres;
use crate::recus::Recu;

#[derive(Debug, Deserialize)]
pub struct Ecole {
    pub name: String,
    approval_number: Option<String>,
    address: Option<String>,
    commune: Option<String>,
    province: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    motto: Option<String>,
    signature: Option<Signataire>,
}

/// Textes réglés par l'école, figés à l'émission.
#[derive(Debug, Default, Deserialize)]
struct Mentions {
    payment_terms: Option<String>,
    bank_details: Option<String>,
    footer: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Signataire {
    name: String,
    title: String,
}

#[derive(Debug, Deserialize)]
pub struct Eleve {
    pub matricule: String,
    pub display_name: String,
}

#[derive(Debug, Deserialize)]
pub struct Mode {
    pub name: String,
}

#[derive(Debug, Deserialize)]
struct Change {
    from_currency: Devise,
    to_currency: Devise,
    rate: String,
    effective_on: String,
}

#[derive(Debug, Deserialize)]
struct Reglement {
    invoice_number: Option<String>,
    invoice_currency: Devise,
    amount_invoice_minor: i64,
    amount_payment_minor: i64,
    balance_after_minor: i64,
}

#[derive(Debug, Deserialize)]
struct Instantane {
    /// La devise de l'école et ses mentions s'impriment à partir de la version 2 :
    /// un reçu plus ancien redonne les mêmes octets.
    version: u32,
    payment_number: String,
    local_date: String,
    /// Absente quand l'argent a été reçu un autre jour que celui de la saisie.
    local_time: Option<String>,
    recorded_on: Option<String>,
    mentions: Option<Mentions>,
    school: Ecole,
    academic_year: String,
    student: Eleve,
    class_name: Option<String>,
    payer_name: String,
    amount_minor: i64,
    currency: Devise,
    base_amount_minor: i64,
    base_currency: Devise,
    exchange_rate: Option<Change>,
    method: Mode,
    reference: Option<String>,
    cash_register: Option<String>,
    cashier: Option<String>,
    allocations: Vec<Reglement>,
    credit_minor: i64,
}

/// « 1 234,50 USD », « 100 000 CDF », espaces insécables.
pub fn montant(mineur: i64, devise: Devise) -> String {
    let diviseur = 10_u64.pow(devise.exposant());
    let absolu = mineur.unsigned_abs();
    let signe = if mineur < 0 { "−" } else { "" };
    let mut texte = format!("{signe}{}", grouper(&(absolu / diviseur).to_string()));
    if devise.exposant() > 0 {
        texte.push_str(&format!(
            ",{:0largeur$}",
            absolu % diviseur,
            largeur = usize::try_from(devise.exposant()).unwrap_or(0)
        ));
    }
    format!("{texte}\u{a0}{devise}")
}

fn grouper(chiffres: &str) -> String {
    let mut sortie = String::new();
    for (rang, chiffre) in chiffres.chars().enumerate() {
        if rang > 0 && (chiffres.len() - rang).is_multiple_of(3) {
            sortie.push('\u{202f}');
        }
        sortie.push(chiffre);
    }
    sortie
}

/// « 2847.55 » → « 2 847,55 ».
fn taux(valeur: &str) -> String {
    match valeur.split_once('.') {
        Some((entier, decimales)) => format!("{},{decimales}", grouper(entier)),
        None => grouper(valeur),
    }
}

pub fn composer(
    recu: &Recu,
    logo: Option<(Image, f64)>,
    signature: Option<(Image, f64)>,
) -> Result<Vec<u8>, ErreurApi> {
    let instantane: Instantane =
        serde_json::from_value(recu.snapshot.clone()).map_err(|err| ErreurApi::interne(&err))?;
    let annule = recu.status == "reversed";
    let titre = format!("Reçu {}", recu.number);
    let mut doc = Document::nouveau(Format::A5Portrait, Marges::toutes(12.0));
    doc.titre(titre.clone())
        .auteur(instantane.school.name.clone())
        .cree_le(recu.issued_at);
    doc.pied(format!(
        "{titre} · Paiement {} · Empreinte {}",
        instantane.payment_number,
        &recu.checksum[..recu.checksum.len().min(12)]
    ));
    if annule {
        doc.filigrane("ANNULÉ");
    }

    let logo = logo.map(|(image, _)| image);
    let quand = match &instantane.local_time {
        Some(heure) => format!("{} à {heure}", instantane.local_date),
        None => instantane.local_date.clone(),
    };
    entete(
        &mut doc,
        &instantane.school,
        &["REÇU", &recu.number, &quand],
        logo,
        instantane.version > 1,
    );
    if annule {
        let date = recu.annule_le.as_deref().unwrap_or_default();
        doc.paragraphe(
            &format!("REÇU ANNULÉ le {date} : ce paiement ne règle plus aucune facture."),
            &Style::sous_titre().centre(),
        );
        doc.espace(3.0);
    }
    identite(&mut doc, &instantane);
    somme(&mut doc, &instantane);
    reglements(&mut doc, &instantane);
    if recu.refunded_minor > 0 {
        doc.espace(3.0);
        doc.paragraphe(
            &format!(
                "Montant remboursé depuis l'émission de ce reçu : {}.",
                montant(recu.refunded_minor, instantane.currency)
            ),
            &Style::corps().gras(),
        );
    }
    let mentions = instantane.mentions.as_ref();
    let textes = mentions.map(|m| [&m.payment_terms, &m.bank_details]);
    for texte in textes.into_iter().flatten().flatten() {
        doc.espace(3.0);
        doc.paragraphe(texte, &Style::mention());
    }
    signatures(&mut doc, &instantane, signature);
    if let Some(bas) = mentions.and_then(|m| m.footer.as_deref()) {
        doc.espace(4.0);
        doc.paragraphe(bas, &Style::mention().centre());
    }
    Ok(doc.terminer())
}

/// En-tête commun aux reçus d'un paiement et d'un remboursement. `droite` : titre,
/// numéro et date.
pub fn entete(
    doc: &mut Document,
    ecole: &Ecole,
    droite: &[&str; 3],
    logo: Option<Image>,
    avec_devise: bool,
) {
    let mut gauche = Bloc::nouveau(3.0).ligne(ecole.name.as_str(), Style::sous_titre());
    let adresse = joindre(&[&ecole.address, &ecole.commune, &ecole.province], ", ");
    let contact = joindre(&[&ecole.phone, &ecole.email], " · ");
    let agrement = ecole
        .approval_number
        .as_ref()
        .map(|numero| format!("Agrément {numero}"))
        .unwrap_or_default();
    for ligne in [adresse, contact, agrement] {
        if !ligne.is_empty() {
            gauche = gauche.ligne(ligne, Style::mention());
        }
    }
    if let Some(devise) = ecole.motto.as_deref().filter(|_| avec_devise)
        && !devise.trim().is_empty()
    {
        gauche = gauche.ligne(devise, Style::mention().italique());
    }
    let [titre, numero, quand] = *droite;
    let droite = Bloc::nouveau(2.0)
        .ligne(titre, Style::titre().droite())
        .ligne(numero, Style::corps().gras().droite())
        .ligne(quand, Style::mention().droite());
    let logo = logo.map(|logo| doc.ajouter_image(logo));
    doc.colonnes_avec_logo(logo, 26.0, 6.0, vec![gauche, droite]);
    doc.espace(3.0);
    doc.filet(0.8);
    doc.espace(4.0);
}

fn joindre(parties: &[&Option<String>], separateur: &str) -> String {
    parties
        .iter()
        .filter_map(|partie| partie.as_deref())
        .filter(|partie| !partie.trim().is_empty())
        .collect::<Vec<_>>()
        .join(separateur)
}

fn identite(doc: &mut Document, recu: &Instantane) {
    let mut champs = vec![
        ("Élève", recu.student.display_name.as_str()),
        ("Matricule", recu.student.matricule.as_str()),
        ("Classe", recu.class_name.as_deref().unwrap_or("—")),
        ("Année", recu.academic_year.as_str()),
        ("Payé par", recu.payer_name.as_str()),
        ("Mode", recu.method.name.as_str()),
    ];
    if let Some(reference) = recu.reference.as_deref() {
        champs.push(("Référence", reference));
    }
    if let Some(caisse) = recu.cash_register.as_deref() {
        champs.push(("Caisse", caisse));
    }
    if let Some(saisie) = recu.recorded_on.as_deref() {
        champs.push(("Argent reçu le", recu.local_date.as_str()));
        champs.push(("Enregistré le", saisie));
    }
    doc.champs(2, &champs, &Style::corps().taille(9.0));
    doc.espace(5.0);
}

fn somme(doc: &mut Document, recu: &Instantane) {
    doc.reserver(34.0);
    doc.encadrer(3.0, |doc| {
        doc.colonnes(
            4.0,
            &[
                Bloc::nouveau(1.0).ligne("Montant reçu", Style::corps().taille(10.0)),
                Bloc::nouveau(2.0).ligne(
                    montant(recu.amount_minor, recu.currency),
                    Style::titre().droite(),
                ),
            ],
        );
        doc.paragraphe(
            &format!(
                "Arrêté à la somme de {}.",
                montant_en_lettres(recu.amount_minor, recu.currency)
            ),
            &Style::corps().taille(8.5).italique(),
        );
        if let Some(change) = &recu.exchange_rate {
            let cours = format!(
                "1 {} = {} {}, taux en vigueur depuis le {}",
                change.from_currency,
                taux(&change.rate),
                change.to_currency,
                change.effective_on
            );
            let texte = if recu.currency == recu.base_currency {
                format!("Conversion : {cours}.")
            } else {
                format!(
                    "Soit {} ({cours}).",
                    montant(recu.base_amount_minor, recu.base_currency)
                )
            };
            doc.espace(1.0);
            doc.paragraphe(&texte, &Style::corps().taille(8.5));
        }
    });
    doc.espace(5.0);
}

fn reglements(doc: &mut Document, recu: &Instantane) {
    let conversion = recu
        .allocations
        .iter()
        .any(|reglement| reglement.invoice_currency != recu.currency);
    let mut colonnes = vec![Colonne::part("Facture réglée", 1.0)];
    if conversion {
        colonnes.push(Colonne::fixe("Part du paiement", 32.0).a_droite());
    }
    colonnes.push(Colonne::fixe("Montant réglé", 32.0).a_droite());
    colonnes.push(Colonne::fixe("Reste à payer", 30.0).a_droite());
    let largeur = colonnes.len();
    let mut tableau = Tableau::nouveau(colonnes).taille(8.5);
    for reglement in &recu.allocations {
        let mut cellules = vec![reglement.invoice_number.clone().unwrap_or_default()];
        if conversion {
            cellules.push(montant(reglement.amount_payment_minor, recu.currency));
        }
        cellules.push(montant(
            reglement.amount_invoice_minor,
            reglement.invoice_currency,
        ));
        cellules.push(montant(
            reglement.balance_after_minor,
            reglement.invoice_currency,
        ));
        tableau.ligne(cellules);
    }
    if recu.credit_minor > 0 {
        let mut cellules = vec![Cellule::nouvelle("Crédit conservé au compte de l'élève")];
        cellules.push(Cellule::nouvelle(montant(recu.credit_minor, recu.currency)));
        while cellules.len() < largeur {
            cellules.push(Cellule::nouvelle(""));
        }
        tableau.ligne(cellules);
    }
    if !recu.allocations.is_empty() || recu.credit_minor > 0 {
        doc.tableau(&tableau);
    }
}

fn signatures(doc: &mut Document, recu: &Instantane, signature: Option<(Image, f64)>) {
    let signature = recu.school.signature.as_ref().zip(signature);
    let nom = Style::corps().taille(8.5);
    let caissier = recu.cashier.as_deref().unwrap_or_default();
    let place = signature.as_ref().map_or(28.0, |(signataire, _)| {
        // Un nom ou un titre qui passe à la ligne descend la signature d'autant.
        let colonne = (doc.largeur() - 10.0) / 3.0;
        let titre = Document::hauteur(&signataire.title, &Style::mention(), colonne);
        let noms = [recu.payer_name.as_str(), signataire.name.as_str(), caissier]
            .map(|qui| Document::hauteur(qui, &nom, colonne));
        8.0 + titre + noms.into_iter().fold(0.0, f64::max) + 15.0
    });
    doc.reserver(place);
    doc.espace(8.0);
    let payeur = Bloc::nouveau(1.0)
        .ligne("Le payeur", Style::mention())
        .ligne(recu.payer_name.as_str(), nom);
    let caisse = Bloc::nouveau(1.0)
        .ligne(
            "Le caissier, signature et cachet",
            Style::mention().droite(),
        )
        .ligne(caissier, nom.droite());
    let Some((signataire, (image, rapport))) = signature else {
        return doc.colonnes(10.0, &[payeur, caisse]);
    };
    let direction = Bloc::nouveau(1.0)
        .ligne(signataire.title.as_str(), Style::mention().centre())
        .ligne(signataire.name.as_str(), nom.centre());
    doc.colonnes(5.0, &[payeur, direction, caisse]);
    // Sous le nom, au milieu : c'est aussi le milieu de la feuille.
    let image = doc.ajouter_image(image);
    let hauteur = (38.0 / rapport).min(14.0);
    let x = doc.gauche() + (doc.largeur() - hauteur * rapport) / 2.0;
    doc.poser_image(image, x, doc.position() + 1.0, 38.0, hauteur);
    doc.espace(hauteur + 1.0);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn une_signature_imprimee_ne_descend_pas_dans_le_pied_de_page() {
        // En-tête JPEG seul, 60 × 20 : assez pour placer une image.
        let trame = [
            0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0, 20, 0, 60, 1, 1, 0x11, 0,
        ];
        let reste_apres = |nom: &str, titre: &str, libre: f64| {
            let recu: Instantane = serde_json::from_value(json!({
                "version": 1,
                "payment_number": "PAI-1", "local_date": "25/12/2026", "local_time": "10:08",
                "school": { "name": "Institut Lumière", "signature": { "name": nom, "title": titre } },
                "academic_year": "2026-2027",
                "student": { "matricule": "E-1", "display_name": "Mbuyi Aline" },
                "payer_name": "Irène Mbuyi", "amount_minor": 1_000, "currency": "USD",
                "base_amount_minor": 1_000, "base_currency": "USD",
                "method": { "name": "Espèces" }, "allocations": [], "credit_minor": 0,
            }))
            .expect("instantané");
            let mut doc = Document::nouveau(Format::A5Portrait, Marges::toutes(12.0));
            doc.pied("Reçu");
            doc.aller_a(doc.position() + doc.reste() - libre);
            let image = Image::lire(&trame).expect("image");
            signatures(&mut doc, &recu, Some((image, 3.0)));
            (doc.nombre_de_pages(), doc.reste())
        };
        assert_eq!(reste_apres("Joseph Mbuyi", "Préfet des études", 31.0).0, 1);
        let (pages, reste) = reste_apres(
            "Mukendi Kabongo Jean-Baptiste",
            "Directeur des études et de la discipline",
            35.0,
        );
        assert!(
            pages == 2 && reste > 0.0,
            "{pages} page(s), reste {reste} mm"
        );
    }

    #[test]
    fn les_montants_suivent_l_usage_francais_et_l_unite_mineure() {
        assert_eq!(montant(123_450, Devise::Usd), "1\u{202f}234,50\u{a0}USD");
        assert_eq!(montant(100_000, Devise::Cdf), "100\u{202f}000\u{a0}CDF");
        assert_eq!(montant(5, Devise::Usd), "0,05\u{a0}USD");
        assert_eq!(montant(-500, Devise::Cdf), "−500\u{a0}CDF");
        assert_eq!(taux("2847.55"), "2\u{202f}847,55");
        assert_eq!(taux("2500"), "2\u{202f}500");
    }
}
