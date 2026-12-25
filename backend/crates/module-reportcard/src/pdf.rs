//! Impression du bulletin `RDC-REF-V1`, uniquement depuis son instantané : le
//! même bulletin redonne toujours le même fichier.

use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use edition::{
    Alignement, Bloc as BlocPdf, Cadre, Cellule, Colonne as ColonnePdf, Document, Format, Marges,
    Quadrillage, Style, Tableau,
};
use serde::Deserialize;
use serde_json::Value;
use socle::{Acteur, AppState, ErreurApi, Resultat};
use uuid::Uuid;

use crate::acces::{Acces, bulletin_introuvable, de_sa_famille};
use crate::calcul::{afficher, afficher_court};
use crate::instantane::{Bloc, Case, Colonne, Genre, Instantane, Ligne, empreinte};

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

/// Un fichier pour un ou plusieurs bulletins, chacun avec sa pagination.
pub fn composer(impressions: &[Impression<'_>]) -> Vec<u8> {
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(11.0));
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
        imprimer_bulletin(&mut doc, impression);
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

fn absences(bulletin: &Instantane) -> String {
    let bilan = bulletin.attendance;
    if bilan.calls == 0 {
        return "non suivies".to_owned();
    }
    format!(
        "{}, {}, {}",
        accorder(bilan.justified, "justifiée", "justifiées"),
        accorder(bilan.absent, "non justifiée", "non justifiées"),
        accorder(bilan.late, "retard", "retards"),
    )
}

fn imprimer_bulletin(doc: &mut Document, impression: &Impression<'_>) {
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
    en_tete(doc, bulletin);
    identite(doc, bulletin);
    for bloc in &bulletin.blocks {
        tableau_de_notes(doc, bloc, bulletin.blocks.len() > 1);
    }
    doc.espace(1.0);
    doc.paragraphe(
        "(O) cours optionnel · PTS = total × coefficient · MAX P. = maximum × coefficient · \
         — = aucune note, cours exclu des totaux",
        &Style::mention().taille(7.0),
    );
    doc.espace(2.5);
    if bulletin.annual.is_some() {
        synthese_annuelle(doc, bulletin);
    }
    conclusion(doc, bulletin);
    signatures(doc, bulletin);
}

fn en_tete(doc: &mut Document, bulletin: &Instantane) {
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
    doc.colonnes(6.0, &[gauche, droite]);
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

fn identite(doc: &mut Document, bulletin: &Instantane) {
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
    doc.encadrer(2.0, |doc| {
        doc.champs(
            2,
            &[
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
            ],
            &Style::corps().taille(9.0),
        );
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

fn tableau_de_notes(doc: &mut Document, bloc: &Bloc, titre: bool) {
    const NOTE: f64 = 14.0;
    let maxima: Vec<_> = (0..bloc.columns.len())
        .map(|rang| maximum_commun(bloc, rang))
        .collect();
    let mut colonnes = vec![
        ColonnePdf::part("COURS", 1.0),
        ColonnePdf::fixe("MAX", 11.0).a_droite(),
    ];
    for (colonne, maximum) in bloc.columns.iter().zip(&maxima) {
        colonnes.push(ColonnePdf::fixe(titre_de_colonne(colonne, *maximum), NOTE).a_droite());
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
        .taille(8.0)
        .air(1.2, 0.55)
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

fn titre_de_colonne(colonne: &Colonne, maximum: Option<rust_decimal::Decimal>) -> String {
    let titre = colonne.label.to_uppercase();
    maximum.map_or(titre.clone(), |maximum| {
        format!("{titre}\n/{}", afficher_court(maximum))
    })
}

fn cellules(ligne: &Ligne, maxima: &[Option<rust_decimal::Decimal>]) -> Vec<Cellule> {
    let nom = if ligne.is_optional {
        format!("{} (O)", ligne.name)
    } else {
        ligne.name.clone()
    };
    let resultat = ligne.result.as_ref();
    let valeur = |texte: Option<String>| Cellule::from(texte.unwrap_or_else(|| ABSENT.to_owned()));
    let mut cellules = vec![
        Cellule::from(nom),
        valeur(resultat.map(|r| afficher_court(r.max))),
    ];
    for (case, maximum) in ligne.cells.iter().zip(maxima) {
        cellules.push(match case {
            None => valeur(None),
            Some(Case { score: None, .. }) => valeur(None),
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
        });
    }
    cellules.extend([
        valeur(resultat.map(|r| format!("{}/{}", afficher(r.total, 1), afficher_court(r.max)))),
        valeur(resultat.map(|r| afficher(r.percentage, 1))),
        Cellule::from(afficher_court(ligne.coefficient)),
        valeur(resultat.map(|r| afficher(r.weighted_points, 1))),
        valeur(resultat.map(|r| afficher(r.weighted_max, 1))),
    ]);
    cellules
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
    doc.reserver(24.0);
    doc.encadrer(2.0, |doc| {
        doc.paragraphe("SYNTHÈSE ANNUELLE", &Style::sous_titre().taille(9.5));
        doc.champs(
            champs.len().clamp(1, 3),
            &champs,
            &Style::corps().taille(9.0),
        );
        doc.paragraphe(
            &format!("Règle annuelle : {}.", annuel.rule.libelle()),
            &Style::mention(),
        );
    });
    doc.espace(2.5);
}

fn conclusion(doc: &mut Document, bulletin: &Instantane) {
    let annuel = bulletin.genre == Genre::Annual;
    let pourcentage = format!("{} %", afficher(bulletin.result.percentage, 1));
    let place = place(bulletin);
    let absences = absences(bulletin);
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
        ("Absences", absences.as_str()),
    ]);
    doc.reserver(30.0);
    doc.encadrer(2.0, |doc| {
        doc.champs(2, &champs, &Style::corps().taille(9.0));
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

fn signatures(doc: &mut Document, bulletin: &Instantane) {
    const HAUTEUR: f64 = 27.0;
    let nombre = bulletin.signatures.len().max(1) as f64;
    doc.reserver(HAUTEUR);
    let largeur = doc.largeur() / nombre;
    let y = doc.position();
    for (rang, signature) in bulletin.signatures.iter().enumerate() {
        let x = doc.gauche() + rang as f64 * largeur;
        let cadre = Cadre {
            trait_pt: Some(0.4),
            fond: None,
        };
        doc.rectangle(x, y, largeur, HAUTEUR, cadre);
        let interieur = largeur - 4.0;
        let titre = Style::corps().taille(8.5).gras().centre();
        doc.texte_dans(x + 2.0, y + 1.5, interieur, &signature.title, &titre);
        if let Some(nom) = &signature.name {
            let nom_style = Style::corps().taille(8.5).centre();
            doc.texte_dans(x + 2.0, y + HAUTEUR - 6.0, interieur, nom, &nom_style);
        }
    }
    doc.aller_a(y + HAUTEUR);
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
    op.valider().await?;
    let pdf = composer(&[Impression {
        bulletin: &bulletin,
        empreinte: &empreinte,
        etat: etat_bulletin,
    }]);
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
         ORDER BY p.search_name, rc.id LIMIT 500",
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
    op.valider().await?;
    let impressions: Vec<Impression<'_>> = bulletins
        .iter()
        .map(|(bulletin, empreinte, etat)| Impression {
            bulletin,
            empreinte,
            etat: *etat,
        })
        .collect();
    let nom = format!("bulletins-{}", impressions.len());
    Ok(repondre(composer(&impressions), &nom))
}
