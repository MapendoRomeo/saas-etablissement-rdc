//! Assiduité par classe, par mois et par élève (FR-RPT-003). Même règle que le
//! module des présences : seuls les appels validés comptent, et une journée ne se
//! compte qu'une fois (`appels_comptes`).

use std::collections::BTreeMap;

use chrono::NaiveDate;
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::contexte::{Contexte, Filtres, Portee, date_fr};
use crate::rapport::{Cellule, Colonne, Ligne, Nature, Rapport, Tableau, colonne};

#[derive(Debug, Clone, Copy, Default)]
struct Bilan {
    present: i64,
    absent: i64,
    justifie: i64,
    retard: i64,
}

impl Bilan {
    fn cumuler(&mut self, autre: Self) {
        self.present += autre.present;
        self.absent += autre.absent;
        self.justifie += autre.justifie;
        self.retard += autre.retard;
    }

    fn cellules(self) -> [Cellule; 6] {
        let total = self.present + self.absent + self.justifie + self.retard;
        [
            Cellule::Entier(total),
            Cellule::Entier(self.present),
            Cellule::Entier(self.absent),
            Cellule::Entier(self.justifie),
            Cellule::Entier(self.retard),
            Cellule::part(self.present + self.retard, total),
        ]
    }
}

const COMPTAGES: [Colonne; 6] = [
    colonne("records", "Pointages", Nature::Entier),
    colonne("present", "Présents", Nature::Entier),
    colonne("absent", "Absents", Nature::Entier),
    colonne("justified", "Justifiés", Nature::Entier),
    colonne("late", "Retards", Nature::Entier),
    colonne("rate", "Présence", Nature::Pourcentage),
];

/// Classe, nom, mois, appels, puis présents, absents, justifiés, retards.
type LigneMois = (Uuid, String, NaiveDate, i64, i64, i64, i64, i64);

pub async fn construire(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    filtres: &Filtres,
    listes: bool,
    limite: i64,
) -> Result<Rapport, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let portee = Portee::eleves(&op.perimetre("attendance.read").await?);
    let (portee, nom_classe) = portee.restreindre(op, contexte, filtres.classe).await?;
    let (du, au) = contexte.intervalle(filtres);

    // Une ligne par classe et par mois : les deux tableaux s'en déduisent, donc
    // leurs totaux sont égaux par construction.
    let mois: Vec<LigneMois> = sqlx::query_as(
        "SELECT c.id, c.display_name, x.mois, x.appels, x.present, x.absent, x.justifie, x.retard
         FROM (
             SELECT s.class_id, s.mois, count(*) AS appels, sum(s.present)::bigint AS present,
                    sum(s.absent)::bigint AS absent, sum(s.justifie)::bigint AS justifie,
                    sum(s.retard)::bigint AS retard
             FROM (
                 SELECT f.class_id, date_trunc('month', f.session_date)::date AS mois,
                        count(*) FILTER (WHERE r.status = 'present') AS present,
                        count(*) FILTER (WHERE r.status = 'absent') AS absent,
                        count(*) FILTER (WHERE r.status = 'absent_justified') AS justifie,
                        count(*) FILTER (WHERE r.status = 'late') AS retard
                 FROM appels_comptes($1) f
                 JOIN attendance_records r ON r.tenant_id = f.tenant_id AND r.session_id = f.id
                 WHERE f.academic_year_id = $2 AND f.session_date BETWEEN $3 AND $4
                   AND ($5 OR f.class_id = ANY($6))
                 GROUP BY f.id, f.class_id, f.session_date
             ) s
             GROUP BY s.class_id, s.mois
         ) x
         JOIN classes c ON c.tenant_id = $1 AND c.id = x.class_id
         ORDER BY c.display_name, x.mois",
    )
    .bind(tenant_id)
    .bind(contexte.annee_id)
    .bind(du)
    .bind(au)
    .bind(portee.tout)
    .bind(&portee.classes)
    .fetch_all(&mut **op)
    .await?;

    let mut par_classe: Vec<(Uuid, String, i64, Bilan)> = Vec::new();
    let mut par_mois: BTreeMap<NaiveDate, (i64, Bilan)> = BTreeMap::new();
    let mut general = (0, Bilan::default());
    for (classe, nom, mois, appels, present, absent, justifie, retard) in mois {
        let bilan = Bilan {
            present,
            absent,
            justifie,
            retard,
        };
        match par_classe.last_mut() {
            Some((derniere, _, total, cumul)) if *derniere == classe => {
                *total += appels;
                cumul.cumuler(bilan);
            }
            _ => par_classe.push((classe, nom, appels, bilan)),
        }
        let mensuel = par_mois.entry(mois).or_default();
        mensuel.0 += appels;
        mensuel.1.cumuler(bilan);
        general.0 += appels;
        general.1.cumuler(bilan);
    }

    let entete = |premiere: Colonne| {
        let mut colonnes = vec![premiere, colonne("sessions", "Appels", Nature::Entier)];
        colonnes.extend(COMPTAGES);
        colonnes
    };
    let ligne = |premiere: Cellule, appels: i64, bilan: Bilan| {
        let mut cellules = vec![premiere, Cellule::Entier(appels)];
        cellules.extend(bilan.cellules());
        Ligne::nouvelle(cellules)
    };
    let total = || vec![ligne(Cellule::texte("Total général"), general.0, general.1)];

    let mut tableaux = vec![
        Tableau::nouveau(
            "by_month",
            "Par mois",
            entete(colonne("month", "Mois", Nature::Mois)),
            par_mois
                .into_iter()
                .map(|(mois, (appels, bilan))| ligne(Cellule::Jour(mois), appels, bilan))
                .collect(),
        )
        .avec_totaux(total())
        .avec_graphique("month", "rate"),
        Tableau::nouveau(
            "by_class",
            "Par classe",
            entete(colonne("class", "Classe", Nature::Texte)),
            par_classe
                .into_iter()
                .map(|(id, nom, appels, bilan)| {
                    ligne(Cellule::Texte(nom), appels, bilan).avec_lien(
                        contexte.lien_web(&format!("/rapports?rapport=attendance&class_id={id}")),
                    )
                })
                .collect(),
        )
        .avec_totaux(total()),
    ];
    if listes || filtres.classe.is_some() {
        let une_classe = filtres.classe.is_some();
        tableaux.push(par_eleve(op, contexte, &portee, (du, au), une_classe, limite).await?);
    }

    let mut lisibles = vec![format!("Du {} au {}", date_fr(du), date_fr(au))];
    lisibles.extend(nom_classe.map(|nom| format!("Classe : {nom}")));
    Ok(Rapport {
        code: "attendance",
        titre: "Assiduité",
        filtres: lisibles,
        tableaux,
        listes: filtres
            .classe
            .is_none()
            .then_some(("by_student", "Assiduité par élève"))
            .into_iter()
            .collect(),
        definitions: vec![
            (
                "Appels",
                "Feuilles d'appel validées dans l'intervalle ; un appel seulement commencé \
                 n'est pas compté. Une journée ne se compte qu'une fois par classe : l'appel \
                 de la journée, sinon ceux des demi-journées, sinon ceux des cours."
                    .into(),
            ),
            (
                "Pointage",
                "Un élève sur une feuille d'appel validée. Dans une classe appelée à chaque \
                 cours, un pointage est un cours : six cours manqués le même jour font six \
                 absents, pas six jours."
                    .into(),
            ),
            (
                "Présence",
                "(présents + retards) ÷ pointages. Une absence justifiée reste une absence.".into(),
            ),
        ],
        avis: Vec::new(),
    })
}

type LigneEleve = (
    Uuid,
    String,
    String,
    Option<String>,
    i64,
    i64,
    i64,
    i64,
    i64,
);

async fn par_eleve(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
    (du, au): (NaiveDate, NaiveDate),
    une_classe: bool,
    limite: i64,
) -> Result<Tableau, ErreurApi> {
    let eleves: Vec<LigneEleve> = sqlx::query_as(
        "SELECT s.id, s.matricule, concat_ws(' ', p.last_name, p.middle_name, p.first_name),
                c.display_name, x.present, x.absent, x.justifie, x.retard, x.minutes
         FROM (
             SELECT r.enrollment_id,
                    count(*) FILTER (WHERE r.status = 'present') AS present,
                    count(*) FILTER (WHERE r.status = 'absent') AS absent,
                    count(*) FILTER (WHERE r.status = 'absent_justified') AS justifie,
                    count(*) FILTER (WHERE r.status = 'late') AS retard,
                    coalesce(sum(r.minutes_late), 0) AS minutes
             FROM appels_comptes($1) f
             JOIN attendance_records r ON r.tenant_id = f.tenant_id AND r.session_id = f.id
             WHERE f.academic_year_id = $2 AND f.session_date BETWEEN $3 AND $4
               AND ($5 OR f.class_id = ANY($6))
             GROUP BY r.enrollment_id
         ) x
         JOIN enrollments e ON e.tenant_id = $1 AND e.id = x.enrollment_id
         JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
         JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         ORDER BY CASE WHEN $7 THEN 0 ELSE x.absent END DESC, p.search_name, s.id
         LIMIT $8",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(du)
    .bind(au)
    .bind(portee.tout)
    .bind(&portee.classes)
    .bind(une_classe)
    .bind(limite)
    .fetch_all(&mut **op)
    .await?;
    let mut colonnes = vec![
        colonne("name", "Élève", Nature::Texte),
        colonne("matricule", "Matricule", Nature::Texte),
        colonne("class", "Classe", Nature::Texte),
    ];
    colonnes.extend(COMPTAGES);
    colonnes.push(colonne("minutes_late", "Minutes de retard", Nature::Entier));
    let lignes = eleves
        .into_iter()
        .map(
            |(id, matricule, nom, classe, present, absent, justifie, retard, minutes)| {
                let bilan = Bilan {
                    present,
                    absent,
                    justifie,
                    retard,
                };
                let mut cellules = vec![
                    Cellule::Texte(nom),
                    Cellule::Texte(matricule),
                    classe.into(),
                ];
                cellules.extend(bilan.cellules());
                cellules.push(Cellule::Entier(minutes));
                Ligne::nouvelle(cellules).avec_lien(format!("/eleves/{id}"))
            },
        )
        .collect();
    Ok(Tableau::nouveau(
        "by_student",
        if une_classe {
            "Par élève"
        } else {
            "Par élève, du plus au moins absent"
        },
        colonnes,
        lignes,
    ))
}
