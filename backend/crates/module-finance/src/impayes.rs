//! Impayés élève par élève (FR-FIN-016) : filtrés par niveau, classe, élève et
//! période d'échéance, à l'écran et dans un fichier. USD et CDF restent séparés.

use axum::Json;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use edition::{
    Bloc, Classeur, Colonne, Document, Entete, Format, Marges, Style, TYPE_CLASSEUR, Tableau,
    Valeur,
};
use kernel::Devise;
use kernel::texte::{champ_csv, normaliser};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Pagination, Perimetre, Resultat, page};
use uuid::Uuid;

use crate::commun::{Annee, annee, aujourdhui, nom_personne};
use crate::facture_pdf::{Ecole, date, ecole, montant};

pub const NIVEAUX: [&str; 3] = ["maternelle", "primaire", "secondaire"];
const LIGNES_MAX: usize = 20_000;
/// Au-delà, un PDF ne se lit plus : le tableur prend le relais.
const LIGNES_MAX_PDF: usize = 2_000;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Filtres {
    year_id: Option<Uuid>,
    class_id: Option<Uuid>,
    level: Option<String>,
    student_id: Option<Uuid>,
    #[serde(default)]
    overdue: bool,
    /// Bornes de la date d'échéance, incluses.
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    q: Option<String>,
    sort: Option<String>,
}

impl Filtres {
    fn verifier(&self) -> Result<(), ErreurApi> {
        let mut erreurs = Vec::new();
        if self
            .level
            .as_deref()
            .is_some_and(|niveau| !niveau.is_empty() && !NIVEAUX.contains(&niveau))
        {
            erreurs.push("level : niveau inconnu.".to_string());
        }
        if self.from.zip(self.to).is_some_and(|(du, au)| du > au) {
            erreurs.push("to : la fin de la période précède son début.".to_string());
        }
        if erreurs.is_empty() {
            Ok(())
        } else {
            Err(ErreurApi::validation(erreurs))
        }
    }

    fn niveau(&self) -> Option<&str> {
        self.level.as_deref().filter(|niveau| !niveau.is_empty())
    }
}

/// Ce qu'un élève doit encore, échéances de la période seulement s'il y en a
/// une. `$1` établissement, `$2` jour, `$3` année, `$4` à `$6` périmètre,
/// `$7` et `$8` période, `$9` classe, `$10` niveau, `$11` recherche, `$12`
/// élève, `$13` en retard seulement.
macro_rules! impayes {
    ($suite:expr) => {
        concat!(
            "WITH dues AS (
                 SELECT i.id, i.student_id, i.currency, i.total_minor, i.paid_minor,
                        i.credited_minor, coalesce(r.solde, 0)::bigint AS solde,
                        coalesce(r.retard, 0)::bigint AS retard, r.plus_ancienne
                 FROM invoices i
                 JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
                 LEFT JOIN LATERAL (
                     SELECT sum(x.amount_minor - x.paid_minor) AS solde,
                            sum(x.amount_minor - x.paid_minor) FILTER (WHERE x.due_date < $2)
                                AS retard,
                            min(x.due_date) FILTER (WHERE x.due_date < $2) AS plus_ancienne
                     FROM echeances_en_vigueur x
                     WHERE i.status IN ('issued', 'partially_paid') AND x.tenant_id = i.tenant_id
                       AND x.invoice_id = i.id AND x.paid_minor < x.amount_minor
                       AND ($7::date IS NULL OR x.due_date >= $7)
                       AND ($8::date IS NULL OR x.due_date <= $8)) r ON true
                 WHERE i.tenant_id = $1 AND i.academic_year_id = $3
                   AND i.status NOT IN ('draft', 'void')
                   AND ($4 OR e.class_id = ANY($5) OR i.student_id = ANY($6))
                   AND ($12::uuid IS NULL OR i.student_id = $12)),
             par_devise AS (
                 SELECT student_id, currency, sum(total_minor)::bigint AS facture,
                        sum(credited_minor)::bigint AS avoir, sum(paid_minor)::bigint AS paye,
                        sum(solde)::bigint AS solde, sum(retard)::bigint AS retard,
                        min(plus_ancienne) AS plus_ancienne
                 FROM dues GROUP BY student_id, currency),
             par_eleve AS (
                 SELECT student_id, min(plus_ancienne) AS plus_ancienne,
                        jsonb_agg(jsonb_build_object('currency', currency,
                            'invoiced_minor', facture, 'credited_minor', avoir,
                            'paid_minor', paye, 'balance_minor', solde, 'overdue_minor', retard)
                            ORDER BY currency DESC) AS totaux
                 FROM par_devise GROUP BY student_id
                 HAVING sum(solde) > 0 AND (NOT $13 OR sum(retard) > 0)),
             relances AS (
                 SELECT d.student_id, max(m.sent_at) AS derniere
                 FROM invoice_reminders m JOIN dues d ON d.id = m.invoice_id
                 WHERE m.tenant_id = $1 AND d.solde > 0 GROUP BY d.student_id),
             retenus AS (
                 SELECT t.student_id, s.matricule, ",
            nom_personne!(),
            " AS eleve, p.search_name, c.id AS classe_id, c.display_name AS classe,
                        l.level_code AS niveau, t.plus_ancienne, t.totaux, m.derniere AS relance,
                        (m.derniere AT TIME ZONE (SELECT timezone FROM tenant_courant()))::date
                            AS relance_le
                 FROM par_eleve t
                 JOIN students s ON s.tenant_id = $1 AND s.id = t.student_id
                 JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
                 LEFT JOIN enrollments a ON a.tenant_id = $1 AND a.student_id = t.student_id
                      AND a.academic_year_id = $3 AND a.status = 'active'
                 LEFT JOIN classes c ON c.tenant_id = a.tenant_id AND c.id = a.class_id
                 LEFT JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
                 LEFT JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
                 LEFT JOIN tenant_education_levels l
                   ON l.tenant_id = y.tenant_id AND l.id = y.education_level_id
                 LEFT JOIN relances m ON m.student_id = t.student_id
                 WHERE ($9::uuid IS NULL OR c.id = $9)
                   AND ($10::text IS NULL OR l.level_code = $10)
                   AND ($11::text IS NULL OR strpos(p.search_name, $11) > 0
                        OR strpos(lower(s.matricule), $11) > 0)) ",
            $suite
        )
    };
}

/// `$14` tri, `$15` et `$16` limite et décalage.
const LISTE: &str = impayes!(
    "SELECT student_id, matricule, eleve, classe_id, classe, niveau, plus_ancienne, totaux,
            relance, relance_le, count(*) OVER () AS total
     FROM retenus
     ORDER BY CASE WHEN $14 = '-oldest' THEN plus_ancienne END DESC NULLS LAST,
              CASE WHEN $14 = 'student' THEN search_name END ASC,
              CASE WHEN $14 = '-student' THEN search_name END DESC,
              CASE WHEN $14 = 'class' THEN classe END ASC NULLS LAST,
              CASE WHEN $14 = '-class' THEN classe END DESC NULLS LAST,
              plus_ancienne NULLS LAST, search_name, student_id
     LIMIT $15 OFFSET $16"
);

const TOTAUX: &str = impayes!(
    "SELECT d.currency, sum(d.solde)::bigint AS balance_minor, sum(d.retard)::bigint AS overdue_minor
     FROM par_devise d JOIN retenus t ON t.student_id = d.student_id
     GROUP BY d.currency HAVING sum(d.solde) > 0 ORDER BY d.currency DESC"
);

#[derive(Debug, sqlx::FromRow)]
struct Impaye {
    student_id: Uuid,
    matricule: String,
    eleve: String,
    classe_id: Option<Uuid>,
    classe: Option<String>,
    niveau: Option<String>,
    plus_ancienne: Option<NaiveDate>,
    totaux: Value,
    relance: Option<DateTime<Utc>>,
    /// Même date, dans le fuseau de l'école.
    relance_le: Option<NaiveDate>,
    total: i64,
}

impl Impaye {
    fn json(&self) -> Value {
        json!({
            "student": {
                "id": self.student_id, "matricule": self.matricule, "display_name": self.eleve,
            },
            "class": self.classe_id.map(|id| json!({ "id": id, "display_name": self.classe })),
            "level": self.niveau,
            "oldest_due_date": self.plus_ancienne,
            "last_reminder_at": self.relance,
            "currency_totals": self.totaux,
        })
    }

    /// Montant d'une devise, en unité mineure ; zéro si l'élève n'y doit rien.
    fn somme(&self, devise: &str, champ: &str) -> i64 {
        self.totaux
            .as_array()
            .into_iter()
            .flatten()
            .find(|total| total["currency"] == devise)
            .and_then(|total| total[champ].as_i64())
            .unwrap_or_default()
    }
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct Total {
    currency: String,
    balance_minor: i64,
    overdue_minor: i64,
}

/// Ce que l'acteur demande, dans ce qu'il a le droit de voir.
struct Demande<'a> {
    filtres: &'a Filtres,
    perimetre: Perimetre,
    annee: Annee,
    jour: NaiveDate,
}

macro_rules! lier {
    ($requete:expr, $tenant:expr, $demande:expr, $classes:expr, $recherche:expr) => {
        $requete
            .bind($tenant)
            .bind($demande.jour)
            .bind($demande.annee.id)
            .bind($demande.perimetre.complet)
            .bind($classes)
            .bind(&$demande.perimetre.eleves)
            .bind($demande.filtres.from)
            .bind($demande.filtres.to)
            .bind($demande.filtres.class_id)
            .bind($demande.filtres.niveau())
            .bind($recherche)
            .bind($demande.filtres.student_id)
            .bind($demande.filtres.overdue)
    };
}

impl Demande<'_> {
    async fn lire(
        &self,
        op: &mut Operation<'_>,
        limite: i64,
        decalage: i64,
    ) -> Result<(Vec<Impaye>, Vec<Total>), ErreurApi> {
        let tenant_id = op.acteur.tenant_id();
        let classes = self.perimetre.classes_visibles();
        let recherche = self
            .filtres
            .q
            .as_deref()
            .map(normaliser)
            .filter(|texte| !texte.is_empty());
        let lignes = lier!(
            sqlx::query_as::<_, Impaye>(LISTE),
            tenant_id,
            self,
            &classes,
            &recherche
        )
        .bind(self.filtres.sort.as_deref().unwrap_or("oldest"))
        .bind(limite)
        .bind(decalage)
        .fetch_all(&mut **op)
        .await?;
        let totaux = lier!(
            sqlx::query_as::<_, Total>(TOTAUX),
            tenant_id,
            self,
            &classes,
            &recherche
        )
        .fetch_all(&mut **op)
        .await?;
        Ok((lignes, totaux))
    }

    /// Filtres appliqués, écrits en haut du fichier.
    fn rappel(&self, premiere: Option<&Impaye>) -> String {
        let mut parties = vec![format!("Année {}", self.annee.nom)];
        if let Some(niveau) = self.filtres.niveau() {
            parties.push(format!("Niveau : {niveau}"));
        }
        if self.filtres.class_id.is_some() {
            let classe = premiere.and_then(|ligne| ligne.classe.as_deref());
            parties.push(format!("Classe : {}", classe.unwrap_or("choisie")));
        }
        match (self.filtres.from, self.filtres.to) {
            (Some(du), Some(au)) => {
                parties.push(format!("Échéances du {} au {}", date(du), date(au)));
            }
            (Some(du), None) => parties.push(format!("Échéances depuis le {}", date(du))),
            (None, Some(au)) => parties.push(format!("Échéances jusqu'au {}", date(au))),
            (None, None) => {}
        }
        if self.filtres.overdue {
            parties.push("En retard seulement".to_string());
        }
        parties.push(format!("Situation au {}", date(self.jour)));
        parties.join(" · ")
    }
}

/// Élèves qui doivent encore quelque chose, les plus en retard d'abord.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    filtres.verifier()?;
    let mut op = acteur.ouvrir(&etat, "invoice.read").await?;
    let demande = Demande {
        perimetre: op.perimetre("invoice.read").await?,
        annee: annee(&mut op, filtres.year_id).await?,
        jour: aujourdhui(&mut op).await?,
        filtres: &filtres,
    };
    let (lignes, totaux) = demande
        .lire(&mut op, pagination.limite(), pagination.decalage())
        .await?;
    op.valider().await?;
    let total = lignes.first().map_or(0, |ligne| ligne.total);
    let items = lignes.iter().map(Impaye::json).collect::<Vec<Value>>();
    let mut corps = page(items, total, &pagination);
    corps["totals"] = json!(totaux);
    Ok(Json(corps).into_response())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fichier {
    Csv,
    Pdf,
    Excel,
}

impl Fichier {
    fn lire(code: Option<&str>) -> Result<Self, ErreurApi> {
        match code {
            None | Some("csv") => Ok(Self::Csv),
            Some("pdf") => Ok(Self::Pdf),
            Some("xlsx") => Ok(Self::Excel),
            Some(_) => Err(ErreurApi::validation(vec![
                "format : choisissez csv, xlsx ou pdf.".into(),
            ])),
        }
    }

    const fn code(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Pdf => "pdf",
            Self::Excel => "xlsx",
        }
    }

    const fn type_mime(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Pdf => "application/pdf",
            Self::Excel => TYPE_CLASSEUR,
        }
    }

    const fn plafond(self) -> usize {
        match self {
            Self::Pdf => LIGNES_MAX_PDF,
            Self::Csv | Self::Excel => LIGNES_MAX,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Choix {
    format: Option<String>,
}

/// Le même tableau que l'écran, en entier. L'export demande `report.export` en
/// plus du droit de lire les factures.
pub async fn exporter(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(choix): Query<Choix>,
) -> Resultat {
    filtres.verifier()?;
    let fichier = Fichier::lire(choix.format.as_deref())?;
    let mut op = acteur.ouvrir(&etat, "invoice.read").await?;
    op.exiger("report.export")?;
    let demande = Demande {
        perimetre: op.perimetre("invoice.read").await?,
        annee: annee(&mut op, filtres.year_id).await?,
        jour: aujourdhui(&mut op).await?,
        filtres: &filtres,
    };
    let plafond = fichier.plafond();
    let limite = i64::try_from(plafond + 1).unwrap_or(i64::MAX);
    let (lignes, totaux) = demande.lire(&mut op, limite, 0).await?;
    if lignes.is_empty() {
        return Err(ErreurApi::regle(
            "REPORT_EMPTY",
            "Il n'y a rien à exporter avec ces filtres.",
        ));
    }
    if lignes.len() > plafond {
        return Err(ErreurApi::regle(
            "EXPORT_TOO_LARGE",
            "Cette liste est trop longue pour ce fichier. Choisissez une classe, ou un tableur.",
        )
        .avec_donnees(json!({ "max_rows": plafond })));
    }
    let ecole = ecole(&mut op).await?;
    let rappel = demande.rappel(lignes.first());
    let octets = match fichier {
        Fichier::Csv => en_csv(&lignes).into_bytes(),
        Fichier::Excel => en_classeur(&ecole, &rappel, &lignes),
        Fichier::Pdf => en_pdf(&ecole, &rappel, &lignes, &totaux)?,
    };
    op.auditer(
        "balances.exported",
        "invoice",
        None,
        None,
        Some(&json!({
            "format": fichier.code(), "rows": lignes.len(), "year": demande.annee.nom,
            "filters": rappel,
        })),
    )
    .await?;
    op.valider().await?;
    Ok((
        [
            (header::CONTENT_TYPE, fichier.type_mime().to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"impayes-{}.{}\"",
                    demande.jour,
                    fichier.code()
                ),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        octets,
    )
        .into_response())
}

const COLONNES: [&str; 10] = [
    "Élève",
    "Matricule",
    "Niveau",
    "Classe",
    "En retard depuis",
    "En retard (USD)",
    "Reste à payer (USD)",
    "En retard (CDF)",
    "Reste à payer (CDF)",
    "Dernière relance",
];

fn nommer_niveau(code: Option<&str>) -> &'static str {
    match code {
        Some("maternelle") => "Maternelle",
        Some("primaire") => "Primaire",
        Some("secondaire") => "Secondaire",
        _ => "",
    }
}

fn unites(mineur: i64, devise: Devise) -> Decimal {
    Decimal::new(mineur, devise.exposant())
}

/// UTF-8 avec BOM, points-virgules et virgule décimale, comme les rapports : Excel
/// en français l'ouvre tel quel.
fn en_csv(lignes: &[Impaye]) -> String {
    const SEPARATEUR: char = ';';
    let nombre = |mineur, devise: Devise| unites(mineur, devise).to_string().replace('.', ",");
    let mut sortie = String::from('\u{FEFF}');
    sortie.push_str(&COLONNES.join(";"));
    sortie.push_str("\r\n");
    for ligne in lignes {
        let champs = [
            champ_csv(&ligne.eleve, SEPARATEUR),
            champ_csv(&ligne.matricule, SEPARATEUR),
            nommer_niveau(ligne.niveau.as_deref()).to_string(),
            champ_csv(ligne.classe.as_deref().unwrap_or_default(), SEPARATEUR),
            ligne.plus_ancienne.map(date).unwrap_or_default(),
            nombre(ligne.somme("USD", "overdue_minor"), Devise::Usd),
            nombre(ligne.somme("USD", "balance_minor"), Devise::Usd),
            nombre(ligne.somme("CDF", "overdue_minor"), Devise::Cdf),
            nombre(ligne.somme("CDF", "balance_minor"), Devise::Cdf),
            ligne.relance_le.map(date).unwrap_or_default(),
        ];
        sortie.push_str(&champs.join(";"));
        sortie.push_str("\r\n");
    }
    sortie
}

fn en_classeur(ecole: &Ecole, rappel: &str, lignes: &[Impaye]) -> Vec<u8> {
    let mut classeur = Classeur::nouveau();
    let somme = |ligne: &Impaye, devise: Devise, champ: &str| {
        Valeur::Nombre(
            unites(ligne.somme(devise.code(), champ), devise),
            devise.exposant(),
        )
    };
    classeur.feuille(
        "Impayés",
        &Entete {
            titre: &format!("{} · Impayés", ecole.nom),
            rappel,
            colonnes: &COLONNES.map(String::from),
        },
        lignes.iter().map(|ligne| {
            vec![
                Valeur::texte(&ligne.eleve),
                Valeur::texte(&ligne.matricule),
                Valeur::texte(nommer_niveau(ligne.niveau.as_deref())),
                Valeur::texte(ligne.classe.as_deref().unwrap_or_default()),
                ligne.plus_ancienne.map_or(Valeur::Vide, Valeur::Jour),
                somme(ligne, Devise::Usd, "overdue_minor"),
                somme(ligne, Devise::Usd, "balance_minor"),
                somme(ligne, Devise::Cdf, "overdue_minor"),
                somme(ligne, Devise::Cdf, "balance_minor"),
                ligne.relance_le.map_or(Valeur::Vide, Valeur::Jour),
            ]
        }),
        &[],
    );
    classeur.terminer()
}

fn en_pdf(
    ecole: &Ecole,
    rappel: &str,
    lignes: &[Impaye],
    totaux: &[Total],
) -> Result<Vec<u8>, ErreurApi> {
    let mut doc = Document::nouveau(Format::A4Paysage, Marges::toutes(14.0));
    doc.titre("Impayés").auteur(ecole.nom.clone());
    doc.pied(format!("{} · Impayés", ecole.nom));
    doc.rappel(ecole.nom.clone(), "Impayés");
    ecole.en_tete(
        &mut doc,
        Bloc::nouveau(2.0)
            .ligne("IMPAYÉS", Style::titre().droite())
            .ligne(rappel, Style::mention().droite()),
    );
    doc.espace(5.0);
    // Une école qui n'encaisse qu'une devise n'a pas à lire l'autre.
    let devises = totaux
        .iter()
        .map(|total| crate::commun::devise(&total.currency))
        .collect::<Result<Vec<_>, _>>()?;
    let mut colonnes = vec![
        Colonne::part("Élève", 1.6),
        Colonne::part("Classe", 1.0),
        Colonne::fixe("En retard depuis", 28.0),
    ];
    for devise in &devises {
        colonnes.push(Colonne::fixe(format!("En retard ({devise})"), 34.0).a_droite());
        colonnes.push(Colonne::fixe(format!("Reste à payer ({devise})"), 38.0).a_droite());
    }
    let mut tableau = Tableau::nouveau(colonnes).taille(8.5);
    let ou_tiret = |mineur: i64, devise: Devise| {
        if mineur > 0 {
            montant(mineur, devise)
        } else {
            "—".to_string()
        }
    };
    for ligne in lignes {
        let mut cellules = vec![
            ligne.eleve.clone(),
            ligne.classe.clone().unwrap_or_else(|| "Sans classe".into()),
            ligne.plus_ancienne.map_or_else(|| "—".into(), date),
        ];
        for devise in &devises {
            cellules.push(ou_tiret(
                ligne.somme(devise.code(), "overdue_minor"),
                *devise,
            ));
            cellules.push(ou_tiret(
                ligne.somme(devise.code(), "balance_minor"),
                *devise,
            ));
        }
        tableau.ligne(cellules);
    }
    let nombre = lignes.len();
    let mut total = vec![
        format!("{nombre} élève{}", if nombre > 1 { "s" } else { "" }),
        String::new(),
        String::new(),
    ];
    for (somme, devise) in totaux.iter().zip(&devises) {
        total.push(ou_tiret(somme.overdue_minor, *devise));
        total.push(ou_tiret(somme.balance_minor, *devise));
    }
    tableau.total(total);
    doc.tableau(&tableau);
    Ok(doc.terminer())
}
