//! Impression du bulletin `RDC-REF-V1`, uniquement depuis son instantané : le
//! même bulletin redonne toujours le même fichier.

use std::collections::{BTreeSet, HashMap};

use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use edition::{
    Alignement, Bloc as BlocPdf, Cadre, Cellule, Colonne as ColonnePdf, Document, Format, IdImage,
    Image, Marges, Quadrillage, Style, Tableau,
};
use serde::Deserialize;
use serde_json::Value;
use socle::email_verification::url_web_publique;
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::acces::{Acces, bulletin_introuvable, de_sa_famille};
use crate::calcul::{Total, afficher, afficher_court, totaliser};
use crate::instantane::{
    Assiduite, Bloc, Case, Colonne, Genre, Instantane, Ligne, Signature, empreinte,
};
use crate::qr::CodeQr;

const PAYS: &str = "RÉPUBLIQUE DÉMOCRATIQUE DU CONGO";
const ABSENT: &str = "—";

/// Mention imprimée en travers de la page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etat {
    Brouillon,
    Publie,
    /// Remplacé par un avenant : encore consultable, plus valable.
    Remplace,
}

impl Etat {
    pub fn lire(statut: &str) -> Self {
        match statut {
            "published" => Self::Publie,
            "amended" => Self::Remplace,
            _ => Self::Brouillon,
        }
    }
}

/// Bulletin à imprimer, avec son empreinte enregistrée.
pub struct Impression<'a> {
    pub bulletin: &'a Instantane,
    pub empreinte: &'a str,
    pub etat: Etat,
}

impl Impression<'_> {
    fn logo(&self) -> Option<Uuid> {
        self.bulletin.school.logo_image_id
    }

    /// Un brouillon n'est pas signé : seule la publication engage l'école.
    fn signature(&self, signature: &Signature) -> Option<Uuid> {
        signature.image_id.filter(|_| self.etat != Etat::Brouillon)
    }

    /// Code QR de la page publique de vérification.
    fn verification(&self) -> Option<CodeQr> {
        let code = self.bulletin.verification_code?;
        CodeQr::nouveau(&adresse_de_verification(code))
    }
}

/// Le code seul n'apprend rien : la page dit ce qu'il désigne.
fn adresse_de_verification(code: Uuid) -> String {
    format!("{}/verifier/{}", url_web_publique(), code.simple())
}

/// Image citée par un bulletin, avec le rapport de sa largeur à sa hauteur.
pub struct ImageCitee {
    /// Image de l'école, ou élève dont c'est la photo.
    id: Uuid,
    image: Image,
    rapport: f64,
}

/// Lit une seule fois chaque image des bulletins à imprimer, dans un ordre
/// stable : le fichier garde les mêmes octets.
pub async fn charger_images(
    op: &mut Operation<'_>,
    impressions: &[Impression<'_>],
) -> Result<Vec<ImageCitee>, ErreurApi> {
    let citees: BTreeSet<Uuid> = impressions
        .iter()
        .flat_map(|impression| {
            let signatures = impression.bulletin.signatures.iter();
            signatures
                .filter_map(|signature| impression.signature(signature))
                .chain(impression.logo())
        })
        .collect();
    let mut images = Vec::with_capacity(citees.len());
    for id in citees {
        let (contenu, largeur, hauteur): (Vec<u8>, i32, i32) = sqlx::query_as(
            "SELECT content, width, height FROM school_images WHERE tenant_id = $1 AND id = $2",
        )
        .bind(op.acteur.tenant_id())
        .bind(id)
        .fetch_one(&mut **op)
        .await?;
        images.push(ImageCitee {
            id,
            image: Image::lire(&contenu).map_err(|err| ErreurApi::interne(&err))?,
            rapport: f64::from(largeur) / f64::from(hauteur),
        });
    }
    images.extend(charger_photos(op, impressions).await?);
    Ok(images)
}

/// Photos du jour des élèves dont le bulletin en réserve la place. Retirée de la fiche,
/// une photo disparaît donc aussi des réimpressions.
async fn charger_photos(
    op: &mut Operation<'_>,
    impressions: &[Impression<'_>],
) -> Result<Vec<ImageCitee>, ErreurApi> {
    let eleves: Vec<Uuid> = impressions
        .iter()
        .filter(|impression| impression.bulletin.student_photo)
        .map(|impression| impression.bulletin.student.id)
        .collect();
    if eleves.is_empty() {
        return Ok(Vec::new());
    }
    let photos: Vec<(Uuid, Vec<u8>)> = sqlx::query_as(
        "SELECT student_id, content FROM student_photos
         WHERE tenant_id = $1 AND student_id = ANY($2) ORDER BY student_id",
    )
    .bind(op.acteur.tenant_id())
    .bind(&eleves)
    .fetch_all(&mut **op)
    .await?;
    Ok(photos
        .into_iter()
        .filter_map(|(id, contenu)| match Image::lire(&contenu) {
            // Le module Élèves n'en accepte que de carrées.
            Ok(image) => Some(ImageCitee {
                id,
                image,
                rapport: 1.0,
            }),
            // Une photo illisible ne prive personne de son bulletin.
            Err(erreur) => {
                tracing::warn!(student = %id, %erreur, "photo_eleve_illisible");
                None
            }
        })
        .collect())
}

type Images = HashMap<Uuid, (IdImage, f64)>;

/// Un fichier pour un ou plusieurs bulletins, chacun avec sa pagination. Le papier n'a
/// qu'un sens par fichier : le paysage exige que tous les bulletins le demandent.
pub fn composer(impressions: &[Impression<'_>], images: Vec<ImageCitee>) -> Vec<u8> {
    let paysage = !impressions.is_empty()
        && impressions
            .iter()
            .all(|impression| impression.bulletin.orientation.is_some());
    let format = if paysage {
        Format::A4Paysage
    } else {
        Format::A4Portrait
    };
    let mut doc = Document::nouveau(format, Marges::toutes(11.0));
    let images: Images = images
        .into_iter()
        .map(|citee| (citee.id, (doc.ajouter_image(citee.image), citee.rapport)))
        .collect();
    if let [impression] = impressions {
        let bulletin = impression.bulletin;
        doc.titre(format!("Bulletin {}", bulletin.number));
        doc.propriete("Reference", bulletin.number.as_str());
        doc.propriete("Revision", bulletin.revision.to_string());
        doc.propriete("Empreinte", impression.empreinte);
    } else {
        doc.titre("Bulletins");
    }
    if let Some(premier) = impressions.first() {
        let bulletin = premier.bulletin;
        doc.auteur(bulletin.school.name.as_str())
            .sujet(bulletin.format_code.as_str());
        let date = bulletin
            .publication
            .as_ref()
            .map_or(bulletin.generated_at, |p| p.published_at);
        doc.cree_le(date);
    }
    for impression in impressions {
        imprimer_bulletin(&mut doc, impression, &images, paysage);
    }
    doc.terminer()
}

fn date(jour: NaiveDate) -> String {
    jour.format("%d/%m/%Y").to_string()
}

fn ou_tiret(valeur: Option<&str>) -> &str {
    valeur
        .filter(|valeur| !valeur.trim().is_empty())
        .unwrap_or(ABSENT)
}

fn joindre(parties: &[Option<&str>]) -> String {
    parties
        .iter()
        .flatten()
        .filter(|partie| !partie.trim().is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// « Semestre 1 » ou « Synthèse annuelle ».
pub fn intitule(bulletin: &Instantane) -> &str {
    bulletin
        .period
        .as_ref()
        .map_or("Synthèse annuelle", |periode| periode.name.as_str())
}

fn place(bulletin: &Instantane) -> String {
    let Some(rang) = bulletin.result.rank else {
        return ABSENT.to_owned();
    };
    let ordinal = match (rang, bulletin.student.gender.as_deref()) {
        (1, Some("F")) => "1re".to_owned(),
        (1, _) => "1er".to_owned(),
        _ => format!("{rang}e"),
    };
    if bulletin.result.ranked_count == bulletin.class_size {
        format!("{ordinal} / {}", bulletin.class_size)
    } else {
        format!(
            "{ordinal} / {} classés (effectif {})",
            bulletin.result.ranked_count, bulletin.class_size
        )
    }
}

fn accorder(nombre: i64, singulier: &str, pluriel: &str) -> String {
    format!("{nombre} {}", if nombre > 1 { pluriel } else { singulier })
}

/// Titre et texte des absences. Un cours manqué n'est pas une journée d'absence :
/// une école qui n'appelle que ses cours lit « Cours manqués », et des journées
/// mêlées de cours disent combien.
fn absences(bilan: Assiduite) -> (&'static str, String) {
    if bilan.calls == 0 {
        return ("Absences", "non suivies".to_owned());
    }
    let cours = bilan.absent_lessons + bilan.justified_lessons;
    let que_des_cours = cours > 0 && cours == bilan.absent + bilan.justified;
    let compter = |qualite: &str, nombre: i64, cours: i64| {
        let genre = if que_des_cours { "" } else { "e" };
        let pluriel = if nombre > 1 { "s" } else { "" };
        let part = if que_des_cours || cours == 0 {
            String::new()
        } else {
            format!(" dont {cours} cours")
        };
        format!("{nombre} {qualite}{genre}{pluriel}{part}")
    };
    let texte = format!(
        "{}, {}, {}",
        compter("justifié", bilan.justified, bilan.justified_lessons),
        compter("non justifié", bilan.absent, bilan.absent_lessons),
        accorder(bilan.late, "retard", "retards"),
    );
    let titre = if que_des_cours {
        "Cours manqués"
    } else {
        "Absences"
    };
    (titre, texte)
}

fn imprimer_bulletin(
    doc: &mut Document,
    impression: &Impression<'_>,
    images: &Images,
    paysage: bool,
) {
    let bulletin = impression.bulletin;
    let court = impression
        .empreinte
        .get(..12)
        .unwrap_or(impression.empreinte);
    doc.nouvelle_section();
    doc.pied(format!(
        "Réf. {} · {} v{} · Édité le {} · Empreinte {court}",
        bulletin.number,
        bulletin.format_code,
        bulletin.template_version,
        date(bulletin.issued_on),
    ));
    doc.rappel(
        bulletin.school.name.as_str(),
        format!(
            "{} · {} · {} (suite)",
            bulletin.student.display_name,
            bulletin.class.display_name,
            intitule(bulletin)
        ),
    );
    match impression.etat {
        Etat::Brouillon => {
            doc.filigrane("BROUILLON");
        }
        Etat::Remplace => {
            doc.filigrane("REMPLACÉ");
        }
        Etat::Publie => {}
    }
    let logo = impression.logo().and_then(|id| images.get(&id));
    en_tete(doc, bulletin, logo.map(|(image, _)| *image));
    let photo = Some(bulletin.student.id).filter(|_| bulletin.student_photo);
    let photo = photo
        .and_then(|id| images.get(&id))
        .map(|(image, _)| *image);
    identite(doc, bulletin, paysage, photo);
    let abrege = paysage && tableau_annuel(doc, bulletin);
    if !paysage {
        for bloc in &bulletin.blocks {
            tableau_de_notes(doc, bloc, bulletin.blocks.len() > 1);
        }
    }
    doc.espace(1.0);
    let legende = legende(bulletin, paysage, abrege);
    doc.paragraphe(&legende, &Style::mention().taille(7.0));
    doc.espace(2.5);
    if bulletin.annual.is_some() && !paysage {
        synthese_annuelle(doc, bulletin);
    }
    conclusion(doc, bulletin, paysage);
    let cases: Vec<_> = bulletin
        .signatures
        .iter()
        .map(|signature| {
            let image = impression.signature(signature);
            (signature, image.and_then(|id| images.get(&id)).copied())
        })
        .collect();
    let emis_le = (impression.etat != Etat::Brouillon).then_some(bulletin.issued_on);
    signatures(doc, &cases, emis_le, impression.verification().as_ref());
}

fn legende(bulletin: &Instantane, paysage: bool, abrege: bool) -> String {
    if !paysage {
        return "(O) cours optionnel · PTS = total × coefficient · MAX P. = maximum × coefficient · \
                — = aucune note, cours exclu des totaux"
            .to_owned();
    }
    let mut reperes: Vec<String> = bulletin
        .blocks
        .iter()
        .enumerate()
        .map(|(rang, bloc)| format!("{} = {}", rang + 1, bloc.period.name))
        .collect();
    for (nom, court, entier) in ABREGES {
        let colonnes = || bulletin.blocks.iter().flat_map(|bloc| &bloc.columns);
        if abrege && colonnes().any(|colonne| colonne.label == nom) {
            reperes.push(format!("{} = {entier}", court.to_uppercase()));
        }
    }
    format!(
        "(O) cours optionnel · {} · totaux pondérés : points × coefficient / maxima × coefficient · \
         — = aucune note, cours exclu des totaux",
        reperes.join(" · ")
    )
}

fn en_tete(doc: &mut Document, bulletin: &Instantane, logo: Option<IdImage>) {
    let ecole = &bulletin.school;
    let adresse = joindre(&[
        ecole.address.as_deref(),
        ecole.commune.as_deref(),
        ecole.phone.as_deref(),
        ecole.email.as_deref(),
    ]);
    let petit = Style::corps().taille(8.0);
    let mut gauche = BlocPdf::nouveau(3.2)
        .ligne(PAYS, Style::corps().taille(9.0).gras())
        .ligne(bulletin.ministry.to_uppercase(), petit)
        .ligne(ecole.name.as_str(), Style::sous_titre().taille(11.5));
    if !adresse.is_empty() {
        gauche = gauche.ligne(adresse, petit.gris(0.25));
    }
    let mut droite = BlocPdf::nouveau(1.4);
    for (libelle, valeur) in [
        ("Province éducationnelle", &ecole.education_province),
        ("Sous-division", &ecole.district),
        ("Code école", &ecole.code),
        ("Agrément", &ecole.approval_number),
    ] {
        if let Some(valeur) = valeur {
            droite = droite.ligne(format!("{libelle} : {valeur}"), petit.droite());
        }
    }
    doc.colonnes_avec_logo(logo, 36.0, 6.0, vec![gauche, droite]);
    doc.espace(2.0);
    doc.filet(0.8);
    doc.espace(2.5);
    doc.paragraphe("BULLETIN DE L'ÉLÈVE", &Style::titre().taille(14.0).centre());
    doc.paragraphe(
        &format!(
            "Année scolaire {} · {}",
            bulletin.year.name,
            intitule(bulletin)
        ),
        &Style::sous_titre().centre(),
    );
    let section = bulletin
        .class
        .section
        .as_ref()
        .map(|section| format!("Section {section}"));
    doc.paragraphe(
        &joindre(&[
            Some(&bulletin.class.level),
            section.as_deref(),
            Some(&bulletin.class.grade),
        ]),
        &Style::corps().taille(9.0).centre(),
    );
    if let Some(avenant) = &bulletin.amendment {
        doc.paragraphe(
            &format!(
                "Version {} · remplace le bulletin {} · Motif : {}",
                bulletin.revision, avenant.supersedes_number, avenant.reason
            ),
            &Style::corps().taille(8.5).italique().centre(),
        );
    }
    doc.espace(2.5);
}

/// Côté de la photo de l'élève ; en paysage, la hauteur se compte.
fn cote_photo(paysage: bool) -> f64 {
    if paysage { 16.0 } else { 22.0 }
}

fn identite(doc: &mut Document, bulletin: &Instantane, paysage: bool, photo: Option<IdImage>) {
    let eleve = &bulletin.student;
    let sexe = match eleve.gender.as_deref() {
        Some("F") => "Féminin",
        Some("M") => "Masculin",
        _ => ABSENT,
    };
    let naissance = match (eleve.birth_date, eleve.birth_place.as_deref()) {
        (Some(jour), Some(lieu)) => format!("{} à {lieu}", date(jour)),
        (Some(jour), None) => date(jour),
        (None, Some(lieu)) => format!("à {lieu}"),
        (None, None) => ABSENT.to_owned(),
    };
    let effectif = bulletin.class_size.to_string();
    let champs: [(&str, &str); 8] = [
        ("Élève", &eleve.display_name),
        ("Matricule", &eleve.matricule),
        ("Sexe", sexe),
        ("Naissance", &naissance),
        ("Classe", &bulletin.class.display_name),
        ("Effectif", &effectif),
        (
            "Titulaire",
            ou_tiret(bulletin.class.homeroom_teacher.as_deref()),
        ),
        ("N° permis", ou_tiret(eleve.permit_number.as_deref())),
    ];
    let colonnes = if paysage { 4 } else { 2 };
    let style = Style::corps().taille(9.0);
    doc.encadrer(2.0, |doc| {
        let Some(photo) = photo else {
            doc.champs(colonnes, &champs, &style);
            return;
        };
        // Une colonne reste vide à droite : la photo ne recouvre aucun texte.
        let places: Vec<(&str, &str)> = champs
            .chunks(colonnes)
            .flat_map(|rangee| rangee.iter().copied().chain([("", "")]))
            .collect();
        let haut = doc.position();
        doc.champs(colonnes + 1, &places, &style);
        let cote = cote_photo(paysage);
        let droite = doc.gauche() + doc.largeur();
        doc.poser_image(photo, droite - cote, haut, cote, cote);
        doc.aller_a(doc.position().max(haut + cote));
    });
    doc.espace(3.5);
}

/// Maximum commun à tous les cours d'une colonne, à écrire dans son titre.
fn maximum_commun(bloc: &Bloc, rang: usize) -> Option<rust_decimal::Decimal> {
    let mut maxima = bloc
        .subjects
        .iter()
        .filter_map(|ligne| ligne.cells.get(rang)?.as_ref());
    let premier = maxima.next()?.max;
    maxima.all(|case| case.max == premier).then_some(premier)
}

/// Corps et marge intérieure du tableau de notes.
const CORPS_NOTES: f64 = 8.0;
const AIR_NOTES: f64 = 1.2;

/// Largeur d'une colonne de notes : le plus long mot de son titre ne se coupe
/// pas (« EXAME / N »), sauf si les noms des cours en manquaient de place.
fn largeur_de_note(titre: &str, plafond: f64) -> f64 {
    let style = Style::corps().taille(CORPS_NOTES).gras();
    let mot = titre
        .split_whitespace()
        .map(|mot| Document::mesurer(mot, &style))
        .fold(0.0, f64::max);
    (mot + 2.0 * AIR_NOTES + 0.2).min(plafond).max(14.0)
}

fn tableau_de_notes(doc: &mut Document, bloc: &Bloc, titre: bool) {
    // Les autres colonnes fixes font 87 mm ; les cours en gardent au moins 40.
    let plafond = (doc.largeur() - 127.0) / bloc.columns.len().max(1) as f64;
    let maxima: Vec<_> = (0..bloc.columns.len())
        .map(|rang| maximum_commun(bloc, rang))
        .collect();
    let mut colonnes = vec![
        ColonnePdf::part("COURS", 1.0),
        ColonnePdf::fixe("MAX", 11.0).a_droite(),
    ];
    for (colonne, maximum) in bloc.columns.iter().zip(&maxima) {
        let titre = titre_de_colonne(colonne, *maximum);
        let largeur = largeur_de_note(&titre, plafond);
        colonnes.push(ColonnePdf::fixe(titre, largeur).a_droite());
    }
    colonnes.extend([
        ColonnePdf::fixe("TOTAL", 18.0).a_droite(),
        ColonnePdf::fixe("%", 12.0).a_droite(),
        ColonnePdf::fixe("COEF.", 12.0).a_droite(),
        ColonnePdf::fixe("PTS", 17.0).a_droite(),
        ColonnePdf::fixe("MAX P.", 17.0).a_droite(),
    ]);
    let mut tableau = Tableau::nouveau(colonnes)
        .quadrillage(Quadrillage::Complet)
        .taille(CORPS_NOTES)
        .air(AIR_NOTES, 0.55)
        .centrer_verticalement();
    for ligne in &bloc.subjects {
        tableau.ligne(cellules(ligne, &maxima));
    }
    let (pourcentage, points, maximum) = bloc.total.as_ref().map_or_else(
        || (ABSENT.to_owned(), ABSENT.to_owned(), ABSENT.to_owned()),
        |total| {
            (
                afficher(total.percentage, 1),
                afficher(total.points, 1),
                afficher(total.max, 1),
            )
        },
    );
    tableau.total([
        Cellule::from("TOTAL PONDÉRÉ")
            .sur(bloc.columns.len() + 3)
            .alignee(Alignement::Droite),
        pourcentage.into(),
        "".into(),
        points.into(),
        maximum.into(),
    ]);
    if titre {
        // Un semestre qui tient sur une page n'est pas coupé en deux.
        let hauteur = 6.0 + 9.0 + 4.6 * (bloc.subjects.len() + 1) as f64;
        doc.reserver(hauteur.min(230.0));
        doc.paragraphe(&bloc.period.name, &Style::sous_titre().taille(9.5));
        doc.espace(0.8);
    }
    doc.tableau(&tableau);
    doc.espace(if titre { 3.0 } else { 0.0 });
}

/// Corps du tableau annuel, plus petit : il porte deux ou trois semestres de front.
const CORPS_ANNUEL: f64 = 7.5;
/// Au-delà, les lignes se resserrent : l'année d'un élève tient sur une feuille.
const COURS_A_L_AISE: usize = 12;

/// Intitulés du bulletin, ceux qui les remplacent quand la place manque, et leur sens.
const ABREGES: [(&str, &str, &str); 2] = [
    ("Examen", "Ex.", "examen"),
    ("Repêch.", "Rep.", "repêchage"),
];

/// Titre et largeur de chaque colonne de notes, un groupe par semestre.
type Titres = Vec<Vec<(String, f64)>>;

/// Ce que l'année laisse aux colonnes de notes, en millimètres.
fn place_des_notes(largeur: f64, parties: usize) -> f64 {
    // Coefficient, puis total et pourcentage de l'année.
    const FIXES: f64 = 11.0 + 21.0 + 12.0;
    // Total et pourcentage d'un semestre.
    const PAR_BLOC: f64 = 15.0 + 10.5;
    const NOMS: f64 = 45.0;
    largeur - FIXES - NOMS - PAR_BLOC * parties as f64
}

/// Titres des notes de l'année. Trois trimestres ne logent pas toujours « EXAMEN 1 » :
/// plutôt que de couper le mot, il s'abrège (`true`), et la légende l'explique.
fn titres_annuels(
    blocs: &[Bloc],
    maxima: &[Vec<Option<rust_decimal::Decimal>>],
    place: f64,
    style: &Style,
) -> (Titres, bool) {
    let composer = |abrege: bool| {
        let mut titres = Titres::with_capacity(blocs.len());
        for (rang, (bloc, maxima)) in blocs.iter().zip(maxima).enumerate() {
            let mut groupe = Vec::with_capacity(maxima.len());
            for (colonne, maximum) in bloc.columns.iter().zip(maxima) {
                let mut colonne = colonne.clone();
                if colonne.kind != "continuous" {
                    let nom = ABREGES
                        .into_iter()
                        .find(|(nom, ..)| abrege && colonne.label == *nom)
                        .map_or(colonne.label.as_str(), |(_, court, _)| court);
                    colonne.label = format!("{nom} {}", rang + 1);
                }
                let titre = titre_de_colonne(&colonne, *maximum);
                let mot = titre
                    .lines()
                    .map(|ligne| Document::mesurer(ligne, style))
                    .fold(0.0, f64::max);
                groupe.push((titre, (mot + 2.0 * AIR_NOTES + 0.2).max(9.0)));
            }
            titres.push(groupe);
        }
        titres
    };
    let largeur = |titres: &Titres| titres.iter().flatten().map(|(_, l)| l).sum::<f64>();
    let entiers = composer(false);
    if largeur(&entiers) <= place {
        return (entiers, false);
    }
    let mut abreges = composer(true);
    if largeur(&abreges) > place {
        let nombre = abreges.iter().map(Vec::len).sum::<usize>().max(1);
        for (_, largeur) in abreges.iter_mut().flatten() {
            *largeur = largeur.min(place / nombre as f64).max(9.0);
        }
    }
    (abreges, true)
}

/// Variante A4 paysage (§ 14.1) : une ligne par cours, les semestres côte à côte, puis
/// l'année. Les travaux journaliers sont déjà numérotés sur l'année ; l'examen, le total
/// et le pourcentage prennent le rang de leur semestre. `true` : des titres sont abrégés.
fn tableau_annuel(doc: &mut Document, bulletin: &Instantane) -> bool {
    let blocs = &bulletin.blocks;
    let cours = blocs.first().map_or(0, |bloc| bloc.subjects.len());
    let (corps, air) = if cours > COURS_A_L_AISE {
        (6.8, 0.2)
    } else {
        (CORPS_ANNUEL, 0.5)
    };
    let maxima: Vec<Vec<_>> = blocs
        .iter()
        .map(|bloc| {
            (0..bloc.columns.len())
                .map(|rang| maximum_commun(bloc, rang))
                .collect()
        })
        .collect();
    let place = place_des_notes(doc.largeur(), blocs.len());
    let style = Style::corps().taille(corps).gras();
    let (titres, abrege) = titres_annuels(blocs, &maxima, place, &style);
    let mut colonnes = vec![
        ColonnePdf::part("COURS", 1.0),
        ColonnePdf::fixe("COEF.", 11.0).a_droite(),
    ];
    for (rang, titres) in titres.into_iter().enumerate() {
        let numero = rang + 1;
        for (titre, largeur) in titres {
            colonnes.push(ColonnePdf::fixe(titre, largeur).a_droite());
        }
        colonnes.push(ColonnePdf::fixe(format!("TOTAL {numero}"), 15.0).a_droite());
        colonnes.push(ColonnePdf::fixe(format!("% {numero}"), 10.5).a_droite());
    }
    colonnes.push(ColonnePdf::fixe("TOTAL\nANNÉE", 21.0).a_droite());
    colonnes.push(ColonnePdf::fixe("%\nANNÉE", 12.0).a_droite());
    let mut tableau = Tableau::nouveau(colonnes)
        .quadrillage(Quadrillage::Complet)
        .taille(corps)
        .air(AIR_NOTES, air)
        .centrer_verticalement();
    for rang in 0..cours {
        let lignes: Vec<&Ligne> = blocs
            .iter()
            .filter_map(|bloc| bloc.subjects.get(rang))
            .collect();
        let Some(derniere) = lignes.last() else {
            continue;
        };
        let mut cellules = vec![
            Cellule::from(nom_du_cours(derniere)),
            Cellule::from(afficher_court(derniere.coefficient)),
        ];
        for (ligne, maxima) in lignes.iter().zip(&maxima) {
            cellules.extend(cases(ligne, maxima));
            cellules.extend(total_du_cours(ligne));
        }
        let resultats = || lignes.iter().filter_map(|ligne| ligne.result.as_ref());
        // Les points tels qu'ils se lisent ; le pourcentage, comme la décision, tient
        // compte d'un coefficient qui aurait changé d'un semestre à l'autre.
        let brut = totaliser(resultats().map(|r| (r.total, r.max)));
        let pondere = totaliser(resultats().map(|r| (r.weighted_points, r.weighted_max)));
        cellules.push(ou_absent(brut.map(|t| {
            format!("{}/{}", afficher(t.points, 1), afficher_court(t.max))
        })));
        cellules.push(ou_absent(pondere.map(|t| afficher(t.percentage, 1))));
        tableau.ligne(cellules);
    }
    let points = |total: Option<&Total>| {
        ou_absent(total.map(|t| format!("{} / {}", afficher(t.points, 1), afficher_court(t.max))))
    };
    let mut totaux = vec![Cellule::from("TOTAL PONDÉRÉ / MAXIMA GÉNÉRAUX").sur(2)];
    for bloc in blocs {
        let total = bloc.total.as_ref();
        totaux.push(
            points(total)
                .sur(bloc.columns.len() + 1)
                .alignee(Alignement::Droite),
        );
        totaux.push(ou_absent(total.map(|t| afficher(t.percentage, 1))));
    }
    let resultat = &bulletin.result;
    totaux.push(points(Some(&Total {
        points: resultat.points,
        max: resultat.max,
        percentage: resultat.percentage,
    })));
    totaux.push(Cellule::from(afficher(resultat.percentage, 1)));
    tableau.total(totaux);
    doc.tableau(&tableau);
    abrege
}

fn titre_de_colonne(colonne: &Colonne, maximum: Option<rust_decimal::Decimal>) -> String {
    let titre = colonne.label.to_uppercase();
    maximum.map_or(titre.clone(), |maximum| {
        format!("{titre}\n/{}", afficher_court(maximum))
    })
}

fn ou_absent(texte: Option<String>) -> Cellule {
    Cellule::from(texte.unwrap_or_else(|| ABSENT.to_owned()))
}

fn nom_du_cours(ligne: &Ligne) -> String {
    if ligne.is_optional {
        format!("{} (O)", ligne.name)
    } else {
        ligne.name.clone()
    }
}

/// Une cellule par colonne de notes.
fn cases(ligne: &Ligne, maxima: &[Option<rust_decimal::Decimal>]) -> Vec<Cellule> {
    ligne
        .cells
        .iter()
        .zip(maxima)
        .map(|(case, maximum)| match case {
            None | Some(Case { score: None, .. }) => ou_absent(None),
            Some(Case {
                score: Some(score),
                max,
                counted,
                ..
            }) => {
                let note = afficher(*score, 1);
                let texte = if maximum.is_some() {
                    note
                } else {
                    format!("{note}/{}", afficher_court(*max))
                };
                // Examen remplacé par le repêchage : lisible, mais non compté.
                let cellule = Cellule::from(texte);
                if *counted { cellule } else { cellule.gris(0.5) }
            }
        })
        .collect()
}

/// Total et pourcentage d'un cours.
fn total_du_cours(ligne: &Ligne) -> [Cellule; 2] {
    let resultat = ligne.result.as_ref();
    [
        ou_absent(resultat.map(|r| format!("{}/{}", afficher(r.total, 1), afficher_court(r.max)))),
        ou_absent(resultat.map(|r| afficher(r.percentage, 1))),
    ]
}

fn cellules(ligne: &Ligne, maxima: &[Option<rust_decimal::Decimal>]) -> Vec<Cellule> {
    let resultat = ligne.result.as_ref();
    let mut cellules = vec![
        Cellule::from(nom_du_cours(ligne)),
        ou_absent(resultat.map(|r| afficher_court(r.max))),
    ];
    cellules.extend(cases(ligne, maxima));
    cellules.extend(total_du_cours(ligne));
    cellules.extend([
        Cellule::from(afficher_court(ligne.coefficient)),
        ou_absent(resultat.map(|r| afficher(r.weighted_points, 1))),
        ou_absent(resultat.map(|r| afficher(r.weighted_max, 1))),
    ]);
    cellules
}

/// Maxima généraux et totaux de chaque semestre et de l'année (FR-RCP-010).
fn totaux_annuels(bulletin: &Instantane) -> Tableau {
    let resultat = &bulletin.result;
    let annee = Total {
        points: resultat.points,
        max: resultat.max,
        percentage: resultat.percentage,
    };
    let totaux: Vec<Option<&Total>> = bulletin
        .blocks
        .iter()
        .map(|bloc| bloc.total.as_ref())
        .chain([Some(&annee)])
        .collect();
    let mut colonnes = vec![ColonnePdf::part("", 1.4)];
    colonnes.extend(
        bulletin
            .blocks
            .iter()
            .map(|bloc| bloc.period.name.as_str())
            .chain(["Année"])
            .map(|nom| ColonnePdf::part(nom, 1.0).a_droite()),
    );
    let mut tableau = Tableau::nouveau(colonnes).taille(8.5).air(1.2, 0.5);
    let mut rangee = |libelle: &str, valeur: fn(&Total) -> String| {
        let mut cellules = vec![Cellule::from(libelle)];
        cellules.extend(totaux.iter().map(|total| ou_absent(total.map(valeur))));
        tableau.ligne(cellules);
    };
    rangee("Total des points pondérés", |t| afficher(t.points, 1));
    rangee("Maxima généraux", |t| afficher(t.max, 1));
    rangee("Pourcentage", |t| {
        format!("{} %", afficher(t.percentage, 1))
    });
    tableau
}

fn synthese_annuelle(doc: &mut Document, bulletin: &Instantane) {
    let Some(annuel) = &bulletin.annual else {
        return;
    };
    let semestres: Vec<(String, String)> = annuel
        .semesters
        .iter()
        .map(|semestre| {
            let pourcentage = semestre.percentage.map_or_else(
                || ABSENT.to_owned(),
                |valeur| format!("{} %", afficher(valeur, 1)),
            );
            (semestre.name.clone(), pourcentage)
        })
        .collect();
    let champs: Vec<(&str, &str)> = semestres
        .iter()
        .map(|(nom, valeur)| (nom.as_str(), valeur.as_str()))
        .collect();
    // Un bulletin remis avant ces totaux se réimprime sans eux.
    let totaux = bulletin
        .template_checksum
        .is_some()
        .then(|| totaux_annuels(bulletin));
    doc.reserver(if totaux.is_some() { 36.0 } else { 24.0 });
    doc.encadrer(2.0, |doc| {
        doc.paragraphe("SYNTHÈSE ANNUELLE", &Style::sous_titre().taille(9.5));
        if let Some(totaux) = &totaux {
            doc.espace(0.8);
            doc.tableau(totaux);
            doc.espace(1.0);
        } else {
            doc.champs(
                champs.len().clamp(1, 3),
                &champs,
                &Style::corps().taille(9.0),
            );
        }
        doc.paragraphe(
            &format!("Règle annuelle : {}.", annuel.rule.libelle(champs.len())),
            &Style::mention(),
        );
    });
    doc.espace(2.5);
}

fn conclusion(doc: &mut Document, bulletin: &Instantane, paysage: bool) {
    let annuel = bulletin.genre == Genre::Annual;
    let pourcentage = format!("{} %", afficher(bulletin.result.percentage, 1));
    let place = place(bulletin);
    let (titre_absences, absences) = absences(bulletin.attendance);
    let decision = bulletin
        .decision
        .as_ref()
        .map(|decision| decision.label.as_str());
    let mut champs = vec![(
        if annuel {
            "Pourcentage annuel"
        } else {
            "Pourcentage"
        },
        pourcentage.as_str(),
    )];
    if bulletin.rules.show_rank {
        champs.push(("Place", &place));
    }
    if decision.is_some() || annuel {
        champs.push(("Décision", ou_tiret(decision)));
    }
    if let Some(appreciation) = &bulletin.result.appreciation {
        champs.push(("Appréciation", appreciation));
    }
    champs.extend([
        ("Conduite", ou_tiret(bulletin.conduct.as_deref())),
        ("Application", ou_tiret(bulletin.application.as_deref())),
        (titre_absences, absences.as_str()),
    ]);
    doc.reserver(30.0);
    doc.encadrer(2.0, |doc| {
        let colonnes = if paysage { 4 } else { 2 };
        doc.champs(colonnes, &champs, &Style::corps().taille(9.0));
        if let Some(annuel) = bulletin.annual.as_ref().filter(|_| paysage) {
            doc.paragraphe(
                &format!(
                    "Règle annuelle : {}.",
                    annuel.rule.libelle(annuel.semesters.len())
                ),
                &Style::mention(),
            );
        }
        if bulletin.rules.show_rank {
            doc.paragraphe(
                "Classement au pourcentage pondéré ; à égalité, par ordre alphabétique.",
                &Style::mention(),
            );
        }
        if let Some(note) = &bulletin.footer_note {
            doc.paragraphe(note, &Style::mention());
        }
    });
    doc.espace(3.0);
}

/// Ce qu'un titre de plus de deux lignes et un nom de plus d'une ligne ajoutent
/// à la hauteur d'une case.
fn debords(signature: &Signature, largeur: f64) -> (f64, f64) {
    let style = Style::corps().taille(8.5);
    let au_dela = |texte: &str, style: Style, admis: &str| {
        let hauteur = |texte: &str| Document::hauteur(texte, &style, largeur);
        (hauteur(texte) - hauteur(admis)).max(0.0)
    };
    let nom = signature.name.as_deref().unwrap_or_default();
    (
        au_dela(&signature.title, style.gras(), "\n"),
        au_dela(nom, style, ""),
    )
}

/// Côté de la case du code QR, sa marge blanche comprise.
const COTE_QR: f64 = 26.0;
/// Hauteur de la ligne « Date », ajoutée aux cases qui en portent une.
const LIGNE_DATE: f64 = 4.0;

/// Une case par signataire, avec sa signature imprimée s'il y en a une et le
/// rapport de sa largeur à sa hauteur, puis le code de vérification. Une signature
/// enregistrée est apposée à la publication, `emis_le` ; à la main, la date s'écrit.
fn signatures(
    doc: &mut Document,
    cases: &[(&Signature, Option<(IdImage, f64)>)],
    emis_le: Option<NaiveDate>,
    verification: Option<&CodeQr>,
) {
    let nombre = cases.len().max(1) as f64;
    let reserve = if verification.is_some() { COTE_QR } else { 0.0 };
    let largeur = (doc.largeur() - reserve) / nombre;
    let interieur = largeur - 4.0;
    // Une signature imprimée ne recouvre aucun texte et un nom long reste dans
    // le cadre, qui grandit. Sans elle, rien ne change : un bulletin déjà remis
    // se réimprime tel quel.
    let imprimee = cases.iter().any(|(_, image)| image.is_some());
    let debords: Vec<(f64, f64)> = cases
        .iter()
        .map(|(signature, _)| {
            if imprimee {
                debords(signature, interieur)
            } else {
                (0.0, 0.0)
            }
        })
        .collect();
    let ajouts = debords.iter().map(|(titre, nom)| titre + nom);
    let datee = cases.iter().any(|(signature, _)| signature.dated);
    let ligne_date = if datee { LIGNE_DATE } else { 0.0 };
    let hauteur_du_cadre = 27.0 + ligne_date + ajouts.fold(0.0, f64::max);
    doc.reserver(hauteur_du_cadre);
    let y = doc.position();
    for (rang, ((signature, image), (_, debord))) in cases.iter().zip(debords).enumerate() {
        let x = doc.gauche() + rang as f64 * largeur;
        let cadre = Cadre {
            trait_pt: Some(0.4),
            fond: None,
        };
        doc.rectangle(x, y, largeur, hauteur_du_cadre, cadre);
        let titre = Style::corps().taille(8.5).gras().centre();
        doc.texte_dans(x + 2.0, y + 1.5, interieur, &signature.title, &titre);
        let haut_du_nom = y + hauteur_du_cadre - 6.0 - ligne_date - debord;
        if signature.dated {
            let texte = match emis_le.filter(|_| image.is_some()) {
                Some(jour) => format!("Date : {}", date(jour)),
                None => format!("Date : {}", ".".repeat(24)),
            };
            let haut = y + hauteur_du_cadre - LIGNE_DATE - 1.0;
            let style = Style::corps().taille(8.0).centre();
            doc.texte_dans(x + 2.0, haut, interieur, &texte, &style);
        }
        if let Some(nom) = &signature.name {
            let nom_style = Style::corps().taille(8.5).centre();
            doc.texte_dans(x + 2.0, haut_du_nom, interieur, nom, &nom_style);
        }
        if let Some((image, rapport)) = *image {
            let hauteur = (interieur / rapport).min(11.0);
            let marge = (largeur - hauteur * rapport) / 2.0;
            let haut = haut_du_nom - 0.5 - hauteur;
            doc.poser_image(image, x + marge, haut, interieur, hauteur);
        }
    }
    if let Some(code) = verification {
        let x = doc.gauche() + doc.largeur() - COTE_QR;
        dessiner_code(doc, code, (x, y), hauteur_du_cadre);
    }
    doc.aller_a(y + hauteur_du_cadre);
}

/// Code QR au bout de la rangée des signatures. La norme demande quatre modules blancs
/// autour ; le trait de la case reste au-delà.
fn dessiner_code(doc: &mut Document, code: &CodeQr, (x, y): (f64, f64), hauteur: f64) {
    const MARGE: usize = 4;
    let trait_fin = Cadre {
        trait_pt: Some(0.4),
        fond: None,
    };
    let noir = Cadre {
        trait_pt: None,
        fond: Some(0.0),
    };
    doc.rectangle(x, y, COTE_QR, hauteur, trait_fin);
    let module = COTE_QR / (code.cote() + 2 * MARGE) as f64;
    for ligne in 0..code.cote() {
        let mut colonne = 0;
        while colonne < code.cote() {
            let fin = (colonne..code.cote())
                .find(|c| !code.noir(ligne, *c))
                .unwrap_or(code.cote());
            if fin > colonne {
                doc.rectangle(
                    x + (colonne + MARGE) as f64 * module,
                    y + (ligne + MARGE) as f64 * module,
                    (fin - colonne) as f64 * module,
                    module,
                    noir,
                );
            }
            colonne = fin + 1;
        }
    }
    let style = Style::corps().taille(6.5).centre();
    // Sous la marge blanche du code ; une case sans date, plus basse, l'y serre un peu.
    let haut = y + COTE_QR.min(hauteur - 2.5);
    doc.texte_dans(x + 0.5, haut, COTE_QR - 1.0, "Vérifier ce bulletin", &style);
}

#[derive(Debug, sqlx::FromRow)]
struct LigneBulletin {
    id: Uuid,
    status: String,
    class_id: Uuid,
    student_id: Uuid,
    snapshot: Value,
    checksum: String,
}

impl LigneBulletin {
    /// Relit l'instantané après avoir vérifié son empreinte : un bulletin
    /// altéré hors de l'application n'est jamais imprimé comme authentique.
    fn verifier(self) -> Result<(Instantane, String, Etat), ErreurApi> {
        if empreinte(&self.snapshot) != self.checksum {
            tracing::error!(report_card = %self.id, "empreinte_bulletin_invalide");
            return Err(ErreurApi::conflit(
                "REPORTCARD_ALTERED",
                "Le contenu de ce bulletin ne correspond plus à son empreinte. Prévenez \
                 l'administrateur de la plateforme.",
            ));
        }
        let etat = Etat::lire(&self.status);
        let bulletin =
            serde_json::from_value(self.snapshot).map_err(|err| ErreurApi::interne(&err))?;
        Ok((bulletin, self.checksum, etat))
    }
}

fn repondre(pdf: Vec<u8>, nom: &str) -> axum::response::Response {
    (
        [
            (header::CONTENT_TYPE, "application/pdf".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{nom}.pdf\""),
            ),
            (header::CACHE_CONTROL, "private, no-store".to_owned()),
        ],
        pdf,
    )
        .into_response()
}

const LECTURE: [&str; 3] = [
    "reportcard.read",
    "reportcard.generate",
    "reportcard.publish",
];

pub async fn imprimer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let acces = Acces::charger(&mut op).await?;
    let ligne: Option<LigneBulletin> = sqlx::query_as(
        "SELECT rc.id, rc.status, rc.class_id, e.student_id, rc.snapshot, rc.checksum
         FROM report_cards rc
         JOIN enrollments e ON e.tenant_id = rc.tenant_id AND e.id = rc.enrollment_id
         WHERE rc.tenant_id = $1 AND rc.id = $2",
    )
    .bind(op.acteur.tenant_id())
    .bind(id)
    .fetch_optional(&mut *op)
    .await?;
    let ligne = match ligne {
        Some(ligne) if acces.voit(&ligne.status, ligne.class_id, ligne.student_id) => ligne,
        Some(ligne)
            if ligne.status == "published" && de_sa_famille(&mut op, ligne.student_id).await? =>
        {
            ligne
        }
        _ if LECTURE.iter().any(|permission| op.peut(permission)) => {
            return Err(bulletin_introuvable());
        }
        _ => return Err(ErreurApi::interdit()),
    };
    let (bulletin, empreinte, etat_bulletin) = ligne.verifier()?;
    // Cette trace dit aussi au portail Famille que le bulletin a été ouvert.
    op.auditer("reportcard.downloaded", "report_card", Some(id), None, None)
        .await?;
    let impressions = [Impression {
        bulletin: &bulletin,
        empreinte: &empreinte,
        etat: etat_bulletin,
    }];
    let images = charger_images(&mut op, &impressions).await?;
    op.valider().await?;
    let pdf = composer(&impressions, images);
    Ok(repondre(pdf, &format!("bulletin-{}", bulletin.number)))
}

#[derive(Debug, Deserialize)]
pub struct Selection {
    class_id: Uuid,
    /// Absente : bulletins annuels.
    period_id: Option<Uuid>,
}

/// Tous les bulletins visibles d'une classe dans un seul fichier, prêt à
/// imprimer (FR-RCP-006).
pub async fn imprimer_classe(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(selection): Query<Selection>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, &LECTURE).await?;
    let acces = Acces::charger(&mut op).await?;
    let lignes: Vec<LigneBulletin> = sqlx::query_as(
        "SELECT rc.id, rc.status, rc.class_id, e.student_id, rc.snapshot, rc.checksum
         FROM report_cards rc
         JOIN enrollments e ON e.tenant_id = rc.tenant_id AND e.id = rc.enrollment_id
         JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE rc.tenant_id = $1 AND rc.class_id = $2 AND rc.period_id IS NOT DISTINCT FROM $3
           AND ($4 OR (rc.status = 'published' AND ($5 OR s.id = ANY($6))))
           AND rc.revision = (
                SELECT max(v.revision) FROM report_cards v
                WHERE v.tenant_id = rc.tenant_id AND v.enrollment_id = rc.enrollment_id
                  AND v.period_id IS NOT DISTINCT FROM rc.period_id
                  AND v.report_card_type = rc.report_card_type
                  AND ($4 OR v.status = 'published'))
         ORDER BY p.search_name, rc.id",
    )
    .bind(op.acteur.tenant_id())
    .bind(selection.class_id)
    .bind(selection.period_id)
    .bind(acces.prepare(selection.class_id))
    .bind(acces.lecture.complet || acces.lecture.classes.contains(&selection.class_id))
    .bind(&acces.lecture.eleves)
    .fetch_all(&mut *op)
    .await?;
    if lignes.is_empty() {
        return Err(bulletin_introuvable());
    }
    let mut bulletins = Vec::with_capacity(lignes.len());
    for ligne in lignes {
        op.auditer(
            "reportcard.downloaded",
            "report_card",
            Some(ligne.id),
            None,
            None,
        )
        .await?;
        bulletins.push(ligne.verifier()?);
    }
    let impressions: Vec<Impression<'_>> = bulletins
        .iter()
        .map(|(bulletin, empreinte, etat)| Impression {
            bulletin,
            empreinte,
            etat: *etat,
        })
        .collect();
    let images = charger_images(&mut op, &impressions).await?;
    op.valider().await?;
    let nom = format!("bulletins-{}", impressions.len());
    Ok(repondre(composer(&impressions, images), &nom))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_nom_long_reste_dans_le_cadre_signe_et_ne_change_rien_sans_signature() {
        // En-tête JPEG seul, 60 × 20 : assez pour placer une image.
        let trame = [
            0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0, 20, 0, 60, 1, 1, 0x11, 0,
        ];
        let hauteur_du_cadre = |nom: &str, imprimee: bool| {
            let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(11.0));
            let image = doc.ajouter_image(Image::lire(&trame).expect("image"));
            let signature = Signature {
                title: "Préfet des études".into(),
                name: Some(nom.into()),
                image_id: None,
                dated: false,
            };
            let debut = doc.position();
            signatures(
                &mut doc,
                &[(&signature, imprimee.then_some((image, 3.0))); 4],
                None,
                None,
            );
            doc.position() - debut
        };
        let long = "Mukendi Kabongo Jean-Baptiste";
        let ligne = Document::hauteur("", &Style::corps().taille(8.5), 40.0);
        for (nom, imprimee, attendue) in [
            ("Joseph Mbuyi", true, 27.0),
            (long, true, 27.0 + ligne),
            (long, false, 27.0),
        ] {
            let hauteur = hauteur_du_cadre(nom, imprimee);
            assert!((hauteur - attendue).abs() < 0.001, "{nom} : {hauteur} mm");
        }
    }

    #[test]
    fn le_titre_d_une_colonne_de_notes_ne_se_coupe_pas() {
        let style = Style::corps().taille(CORPS_NOTES).gras();
        for titre in ["P1\n/20", "EXAMEN\n/40", "INTERROGATION\n/10"] {
            let largeur = largeur_de_note(titre, 40.0);
            let hauteur = Document::hauteur(titre, &style, largeur - 2.0 * AIR_NOTES);
            let deux_lignes = Document::hauteur("A\nB", &style, 40.0);
            assert!(
                (hauteur - deux_lignes).abs() < 0.001,
                "{titre} : {largeur} mm"
            );
        }
        assert!((largeur_de_note("P1", 40.0) - 14.0).abs() < f64::EPSILON);
        assert!((largeur_de_note("INTERROGATION", 18.0) - 18.0).abs() < f64::EPSILON);
    }

    #[test]
    fn trois_trimestres_en_paysage_ne_coupent_aucun_titre() {
        let feuille = Document::nouveau(Format::A4Paysage, Marges::toutes(11.0));
        let place = place_des_notes(feuille.largeur(), 3);
        let sans_repechage = [
            ("continuous", "TJ1"),
            ("continuous", "TJ2"),
            ("exam", "Examen"),
        ];
        let avec = [&sans_repechage[..], &[("remedial", "Repêch.")]].concat();
        for (colonnes, abreges, examen) in [
            (&sans_repechage[..], false, "EXAMEN 2\n/20"),
            (&avec[..], true, "EX. 2\n/20"),
        ] {
            let bloc = Bloc {
                period: crate::instantane::Reference {
                    id: Uuid::nil(),
                    name: "Trimestre".to_owned(),
                },
                columns: colonnes
                    .iter()
                    .map(|(genre, nom)| Colonne {
                        kind: (*genre).to_owned(),
                        label: (*nom).to_owned(),
                        category_id: Uuid::nil(),
                        category: (*nom).to_owned(),
                        period_id: None,
                    })
                    .collect(),
                subjects: Vec::new(),
                total: None,
            };
            let blocs: Vec<Bloc> = std::iter::repeat_n(bloc, 3).collect();
            let maxima = vec![vec![Some(20.into()); colonnes.len()]; 3];
            for corps in [CORPS_ANNUEL, 6.8] {
                let style = Style::corps().taille(corps).gras();
                let (titres, abrege) = titres_annuels(&blocs, &maxima, place, &style);
                assert_eq!(abrege, abreges, "{corps}");
                assert_eq!(titres[1][2].0, examen);
                let total: f64 = titres.iter().flatten().map(|(_, largeur)| largeur).sum();
                assert!(total <= place + 0.001, "{total} mm pour {place}");
                for (titre, largeur) in titres.iter().flatten() {
                    for mot in titre.split_whitespace() {
                        let mesure = Document::mesurer(mot, &style);
                        assert!(
                            mesure <= largeur - 2.0 * AIR_NOTES,
                            "{mot} se coupe : {mesure} mm dans {largeur}"
                        );
                    }
                }
            }
        }
    }
}
