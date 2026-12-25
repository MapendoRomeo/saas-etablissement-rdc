//! Effectifs par classe, sexe, section et niveau (FR-RPT-002).

use chrono::NaiveDate;
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::contexte::{Contexte, Filtres, Portee};
use crate::rapport::{Cellule, Colonne, Ligne, Nature, Rapport, Tableau, colonne};

#[derive(Debug, sqlx::FromRow)]
struct Classe {
    id: Uuid,
    display_name: String,
    annee_etude: String,
    section: Option<String>,
    niveau: String,
    capacite: Option<i32>,
    filles: i64,
    garcons: i64,
    total: i64,
    sorties: i64,
}

#[derive(Debug, Clone, Copy, Default)]
struct Compte {
    filles: i64,
    garcons: i64,
    total: i64,
    classes: i64,
}

impl Compte {
    fn ajouter(&mut self, classe: &Classe) {
        self.filles += classe.filles;
        self.garcons += classe.garcons;
        self.total += classe.total;
        self.classes += 1;
    }

    fn cellules(self) -> [Cellule; 4] {
        [
            Cellule::Entier(self.filles),
            Cellule::Entier(self.garcons),
            Cellule::Entier(self.total - self.filles - self.garcons),
            Cellule::Entier(self.total),
        ]
    }
}

const PAR_SEXE: [Colonne; 4] = [
    colonne("girls", "Filles", Nature::Entier),
    colonne("boys", "Garçons", Nature::Entier),
    colonne("unspecified", "Non renseigné", Nature::Entier),
    colonne("total", "Total", Nature::Entier),
];

fn niveau_fr(code: &str) -> &str {
    match code {
        "maternelle" => "Maternelle",
        "primaire" => "Primaire",
        "secondaire" => "Secondaire",
        autre => autre,
    }
}

/// Regroupe les classes selon `cle`, dans leur ordre d'arrivée.
fn regrouper(classes: &[Classe], cle: impl Fn(&Classe) -> Option<String>) -> Vec<(String, Compte)> {
    let mut groupes: Vec<(String, Compte)> = Vec::new();
    for classe in classes {
        let Some(nom) = cle(classe) else { continue };
        let rang = groupes
            .iter()
            .position(|(existant, _)| *existant == nom)
            .unwrap_or_else(|| {
                groupes.push((nom, Compte::default()));
                groupes.len() - 1
            });
        groupes[rang].1.ajouter(classe);
    }
    groupes
}

fn tableau_groupe(
    code: &'static str,
    titre: &str,
    entete: &'static str,
    groupes: Vec<(String, Compte)>,
) -> Tableau {
    let mut colonnes = vec![
        colonne("name", entete, Nature::Texte),
        colonne("classes", "Classes", Nature::Entier),
    ];
    colonnes.extend(PAR_SEXE);
    let lignes = groupes
        .into_iter()
        .map(|(nom, compte)| {
            let mut cellules = vec![Cellule::Texte(nom), Cellule::Entier(compte.classes)];
            cellules.extend(compte.cellules());
            Ligne::nouvelle(cellules)
        })
        .collect();
    Tableau::nouveau(code, titre, colonnes, lignes)
}

pub async fn construire(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    filtres: &Filtres,
    listes: bool,
    limite: i64,
) -> Result<Rapport, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let portee = Portee::eleves(&op.perimetre("enrollment.read").await?);
    let (portee, nom_classe) = portee.restreindre(op, contexte, filtres.classe).await?;

    let classes: Vec<Classe> = sqlx::query_as(
        "SELECT c.id, c.display_name, g.name AS annee_etude, s.name AS section,
                l.level_code AS niveau, c.capacity AS capacite,
                count(*) FILTER (WHERE e.compte AND p.gender = 'F') AS filles,
                count(*) FILTER (WHERE e.compte AND p.gender = 'M') AS garcons,
                count(*) FILTER (WHERE e.compte) AS total,
                count(*) FILTER (WHERE e.sorti) AS sorties
         FROM classes c
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
         JOIN tenant_education_levels l
           ON l.tenant_id = y.tenant_id AND l.id = y.education_level_id
         LEFT JOIN sections s ON s.tenant_id = c.tenant_id AND s.id = c.section_id
         LEFT JOIN (
             SELECT tenant_id, class_id, student_id, status IN ('active', 'completed') AS compte,
                    status IN ('transferred', 'withdrawn') AS sorti
             FROM enrollments WHERE tenant_id = $1 AND academic_year_id = $2
         ) e ON e.tenant_id = c.tenant_id AND e.class_id = c.id
         LEFT JOIN students st ON st.tenant_id = e.tenant_id AND st.id = e.student_id
         LEFT JOIN persons p ON p.tenant_id = st.tenant_id AND p.id = st.person_id
         WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND ($3 OR c.id = ANY($4))
         GROUP BY c.id, c.display_name, c.status, c.parallel_code, c.capacity, g.name, g.sequence,
                  y.sequence, s.name, l.level_code
         HAVING c.status <> 'archived' OR count(*) FILTER (WHERE e.compte) > 0
         ORDER BY array_position(ARRAY['maternelle', 'primaire', 'secondaire'], l.level_code),
                  y.sequence, g.sequence, s.name NULLS FIRST, c.parallel_code",
    )
    .bind(tenant_id)
    .bind(contexte.annee_id)
    .bind(portee.tout)
    .bind(&portee.classes)
    .fetch_all(&mut **op)
    .await?;

    let mut general = Compte::default();
    classes.iter().for_each(|classe| general.ajouter(classe));
    let sorties: i64 = classes.iter().map(|classe| classe.sorties).sum();
    let capacite: i64 = classes
        .iter()
        .map(|classe| i64::from(classe.capacite.unwrap_or(0)))
        .sum();

    let mut colonnes = vec![
        colonne("class", "Classe", Nature::Texte),
        colonne("grade", "Année d'études", Nature::Texte),
        colonne("section", "Section", Nature::Texte),
    ];
    colonnes.extend(PAR_SEXE);
    colonnes.extend([
        colonne("capacity", "Capacité", Nature::Entier),
        colonne("occupancy", "Occupation", Nature::Pourcentage),
        colonne("exits", "Départs", Nature::Entier),
    ]);
    let lignes = classes
        .iter()
        .map(|classe| {
            let mut compte = Compte::default();
            compte.ajouter(classe);
            let capacite = classe.capacite.map(i64::from);
            let mut cellules = vec![
                Cellule::texte(&classe.display_name),
                Cellule::texte(&classe.annee_etude),
                classe.section.clone().into(),
            ];
            cellules.extend(compte.cellules());
            cellules.extend([
                capacite.map_or(Cellule::Vide, Cellule::Entier),
                Cellule::part(classe.total, capacite.unwrap_or(0)),
                Cellule::Entier(classe.sorties),
            ]);
            Ligne::nouvelle(cellules).avec_lien(format!("/scolarite/classes/{}", classe.id))
        })
        .collect();
    let mut totaux = vec![
        Cellule::texte("Total général"),
        Cellule::Vide,
        Cellule::Vide,
    ];
    totaux.extend(general.cellules());
    totaux.extend([
        if capacite > 0 {
            Cellule::Entier(capacite)
        } else {
            Cellule::Vide
        },
        Cellule::Vide,
        Cellule::Entier(sorties),
    ]);

    let mut tableaux = vec![
        Tableau::nouveau("by_class", "Par classe", colonnes, lignes)
            .avec_totaux(vec![Ligne::nouvelle(totaux)]),
    ];
    if filtres.classe.is_none() {
        tableaux.push(tableau_groupe(
            "by_section",
            "Par section",
            "Section",
            regrouper(&classes, |classe| classe.section.clone()),
        ));
        tableaux.push(tableau_groupe(
            "by_level",
            "Par niveau",
            "Niveau",
            regrouper(&classes, |classe| {
                Some(niveau_fr(&classe.niveau).to_string())
            }),
        ));
        tableaux.retain(|tableau| tableau.code == "by_class" || !tableau.lignes.is_empty());
    }
    let nominatif = op.peut("student.read");
    if listes && nominatif {
        tableaux.push(liste_eleves(op, contexte, &portee, limite).await?);
    }

    Ok(Rapport {
        code: "enrollments",
        titre: "Effectifs",
        filtres: nom_classe
            .map(|nom| format!("Classe : {nom}"))
            .into_iter()
            .collect(),
        tableaux,
        listes: nominatif
            .then_some(("students", "Liste des élèves"))
            .into_iter()
            .collect(),
        definitions: vec![
            (
                "Effectif",
                "Inscriptions actives de l'année, ou terminées si l'année est clôturée. Les \
                 brouillons, transferts et abandons n'y sont pas."
                    .into(),
            ),
            (
                "Départs",
                "Inscriptions closes par un transfert ou un abandon.".into(),
            ),
            (
                "Occupation",
                "Effectif rapporté à la capacité déclarée de la classe.".into(),
            ),
        ],
        avis: Vec::new(),
    })
}

type Eleve = (
    Uuid,
    String,
    String,
    Option<String>,
    Option<NaiveDate>,
    String,
    NaiveDate,
);

async fn liste_eleves(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
    limite: i64,
) -> Result<Tableau, ErreurApi> {
    // Un rôle peut donner les inscriptions sur toute l'école et les dossiers
    // d'élèves sur une partie seulement : la liste nominative suit les deux.
    let dossiers = Portee::eleves(&op.perimetre("student.read").await?);
    let portee = portee.clone().croiser(&dossiers);
    let eleves: Vec<Eleve> = sqlx::query_as(
        "SELECT s.id, s.matricule, concat_ws(' ', p.last_name, p.middle_name, p.first_name),
                p.gender, p.birth_date, c.display_name, e.enrollment_date
         FROM enrollments e
         JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
         JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE e.tenant_id = $1 AND e.academic_year_id = $2
           AND e.status IN ('active', 'completed') AND ($3 OR e.class_id = ANY($4))
         ORDER BY c.display_name, p.search_name, s.id LIMIT $5",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(portee.tout)
    .bind(&portee.classes)
    .bind(limite)
    .fetch_all(&mut **op)
    .await?;
    let lignes = eleves
        .into_iter()
        .map(
            |(id, matricule, nom, sexe, naissance, classe, inscription)| {
                Ligne::nouvelle(vec![
                    Cellule::Texte(classe),
                    Cellule::Texte(matricule),
                    Cellule::Texte(nom),
                    sexe.into(),
                    naissance.into(),
                    Cellule::Jour(inscription),
                ])
                .avec_lien(format!("/eleves/{id}"))
            },
        )
        .collect();
    Ok(Tableau::nouveau(
        "students",
        "Liste des élèves",
        vec![
            colonne("class", "Classe", Nature::Texte),
            colonne("matricule", "Matricule", Nature::Texte),
            colonne("name", "Élève", Nature::Texte),
            colonne("gender", "Sexe", Nature::Texte),
            colonne("birth_date", "Date de naissance", Nature::Date),
            colonne("enrollment_date", "Inscription", Nature::Date),
        ],
        lignes,
    ))
}
