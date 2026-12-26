//! Détection des doubles réservations par balayage d'intervalles.
//!
//! Un cours planifié occupe sa classe, son enseignant et, le cas échéant, sa
//! salle. Les occupations sont triées par ressource, jour et heure de début ;
//! un seul passage suffit ensuite, chaque occupation n'étant confrontée qu'à
//! celles encore en cours sur la même ressource. Coût : O(n log n + k) pour n
//! cours et k conflits, au lieu de n² en comparant toutes les paires. Les
//! intervalles étant des heures réelles, deux niveaux aux horaires différents
//! se comparent sans cas particulier.
//!
//! Deux cours de la même heure ne se gênent que si leurs emplois du temps
//! peuvent être en vigueur le même jour : le [`Calendrier`] de l'année le dit.

use std::collections::{BTreeSet, HashMap, HashSet};

use chrono::{Datelike, Days, NaiveDate, NaiveTime};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::commun::{Cours, avec_libelles, heure, nom_jour, reference, requete_seances};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Ressource {
    Classe(Uuid),
    Enseignant(Uuid),
    Salle(Uuid),
}

/// Occupation d'une ressource sur l'intervalle [début, fin[ d'un jour.
#[derive(Debug, Clone, Copy)]
pub struct Occupation {
    pub ressource: Ressource,
    pub jour: i16,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    /// Rang du cours dans la liste analysée.
    pub cours: usize,
}

/// Paires de cours qui se disputent une même ressource. Deux créneaux qui se
/// touchent (08:50 – 08:50) ne se chevauchent pas.
pub fn chevauchements(mut occupations: Vec<Occupation>) -> Vec<(Ressource, usize, usize)> {
    occupations.sort_unstable_by_key(|o| (o.ressource, o.jour, o.debut));
    let mut en_cours: Vec<Occupation> = Vec::new();
    let mut paires = Vec::new();
    for occupation in occupations {
        en_cours.retain(|autre| {
            autre.ressource == occupation.ressource
                && autre.jour == occupation.jour
                && autre.fin > occupation.debut
        });
        paires.extend(
            en_cours
                .iter()
                .map(|autre| (occupation.ressource, autre.cours, occupation.cours)),
        );
        en_cours.push(occupation);
    }
    paires
}

/// Ce que couvre un emploi du temps : une classe, pour une période ou, sans
/// elle, pour toute l'année.
#[derive(Debug, Clone, Copy)]
pub struct Portee {
    pub annee: Uuid,
    pub classe: Uuid,
    pub periode: Option<Uuid>,
}

impl Portee {
    pub fn du_cours(cours: &Cours) -> Self {
        Self {
            annee: cours.academic_year_id,
            classe: cours.class_id,
            periode: cours.period_id,
        }
    }
}

#[derive(Debug, Clone)]
struct PeriodeDatee {
    parente: Option<Uuid>,
    debut: NaiveDate,
    fin: NaiveDate,
    /// Close et finie : on ne s'y dispute plus personne. Une période close pour
    /// les bulletins garde ses cours jusqu'à son dernier jour.
    close: bool,
    /// Classes qui ont publié leur propre emploi du temps pour cette période.
    classes: HashSet<Uuid>,
}

impl PeriodeDatee {
    fn contient(&self, jour: NaiveDate) -> bool {
        self.debut <= jour && jour <= self.fin
    }
}

/// Dates des années et de leurs périodes. Même règle que la fonction SQL
/// `emplois_en_vigueur`, étendue à un brouillon qu'on s'apprête à publier.
#[derive(Debug, Default)]
pub struct Calendrier {
    annees: HashMap<Uuid, (NaiveDate, NaiveDate)>,
    periodes: HashMap<Uuid, PeriodeDatee>,
}

type LigneCalendrier = (
    Uuid,
    NaiveDate,
    NaiveDate,
    Option<Uuid>,
    Option<Uuid>,
    Option<NaiveDate>,
    Option<NaiveDate>,
    Option<bool>,
    Vec<Uuid>,
);

impl Calendrier {
    pub async fn charger(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        annees: &[Uuid],
    ) -> Result<Self, sqlx::Error> {
        let lignes: Vec<LigneCalendrier> = sqlx::query_as(
            "SELECT y.id, y.start_date, y.end_date, p.id, p.parent_period_id, p.start_date,
                    p.end_date,
                    p.status IN ('closed', 'locked')
                        AND p.end_date < (SELECT (now() AT TIME ZONE timezone)::date
                                          FROM tenant_courant()),
                    array(SELECT t.class_id FROM timetables t
                          WHERE t.tenant_id = p.tenant_id AND t.academic_year_id = y.id
                            AND t.academic_period_id = p.id AND t.status = 'published')
             FROM academic_years y
             LEFT JOIN academic_periods p
               ON p.tenant_id = y.tenant_id AND p.academic_year_id = y.id
             WHERE y.tenant_id = $1 AND y.id = ANY($2)",
        )
        .bind(tenant_id)
        .bind(annees)
        .fetch_all(conn)
        .await?;
        let mut calendrier = Self::default();
        for (annee, debut_annee, fin_annee, periode, parente, debut, fin, close, classes) in lignes
        {
            calendrier.annees.insert(annee, (debut_annee, fin_annee));
            if let (Some(periode), Some(debut), Some(fin)) = (periode, debut, fin) {
                calendrier.periodes.insert(
                    periode,
                    PeriodeDatee {
                        parente,
                        debut,
                        fin,
                        close: close == Some(true),
                        classes: classes.into_iter().collect(),
                    },
                );
            }
        }
        Ok(calendrier)
    }

    /// L'emploi du temps s'applique un jour de sa période où la classe n'en a
    /// pas publié un autre pour une période plus courte.
    fn en_vigueur(&self, portee: Portee, jour: NaiveDate) -> bool {
        let dans_sa_periode = portee
            .periode
            .is_none_or(|id| self.periodes.get(&id).is_some_and(|p| p.contient(jour)));
        dans_sa_periode
            && !self.periodes.values().any(|p| {
                (portee.periode.is_none() || p.parente == portee.periode)
                    && p.classes.contains(&portee.classe)
                    && p.contient(jour)
            })
    }

    /// Les deux emplois du temps peuvent-ils être en vigueur un même `jour` de
    /// la semaine ? Un dimanche entre deux semestres ne rapproche pas deux
    /// cours du lundi.
    pub fn meme_jour(&self, a: Portee, b: Portee, jour: i16) -> bool {
        let Some((debut, fin)) = self.annees.get(&a.annee) else {
            return true;
        };
        let ecart = (i64::from(jour) - i64::from(debut.weekday().number_from_monday()))
            .rem_euclid(7)
            .unsigned_abs();
        (*debut + Days::new(ecart))
            .iter_weeks()
            .take_while(|date| date <= fin)
            .filter(|date| !self.periodes.values().any(|p| p.close && p.contient(*date)))
            .any(|date| self.en_vigueur(a, date) && self.en_vigueur(b, date))
    }
}

/// Double réservation d'une ressource par `cours`, déjà prise par `autre`.
#[derive(Debug, Clone)]
pub struct Conflit {
    pub ressource: Ressource,
    pub cours: Cours,
    pub autre: Cours,
}

impl Conflit {
    /// Un cours seulement prévu dans le brouillon d'une autre classe se confirme :
    /// ce brouillon peut encore changer. La première classe publiée garde la
    /// place, et l'autre ne se publie plus.
    pub fn bloquant(&self) -> bool {
        self.autre.timetable_status == "published"
            || self.autre.timetable_id == self.cours.timetable_id
    }

    /// Les deux cours sont en vigueur : les familles et les enseignants les suivent.
    pub fn entre_publies(&self) -> bool {
        self.cours.timetable_status == "published" && self.autre.timetable_status == "published"
    }

    /// Le même conflit, vu de l'autre cours : le message nomme toujours `autre`.
    fn retourne(self) -> Self {
        Self {
            ressource: self.ressource,
            cours: self.autre,
            autre: self.cours,
        }
    }

    pub fn concerne(&self, cours: Uuid) -> bool {
        self.cours.id == cours || self.autre.id == cours
    }

    pub fn message(&self) -> String {
        let autre = &self.autre;
        // La période n'est citée que si l'un des deux emplois du temps en a une.
        let moment = match (&self.cours.period_name, &autre.period_name) {
            (None, None) => autre.moment(),
            (_, Some(periode)) => format!("{}, {periode}", autre.moment()),
            (Some(_), None) => format!("{}, grille de l'année", autre.moment()),
        };
        let lieu = format!("{} ({})", autre.class_name, autre.subject_name);
        match (self.ressource, self.bloquant()) {
            (Ressource::Classe(_), _) => format!(
                "Deux cours de la classe se chevauchent {} : {} ({} – {}) et {} ({} – {}).",
                nom_jour(autre.day_of_week),
                autre.subject_name,
                heure(autre.start_time),
                heure(autre.end_time),
                self.cours.subject_name,
                heure(self.cours.start_time),
                heure(self.cours.end_time),
            ),
            (Ressource::Enseignant(_), true) => {
                format!("{} a déjà cours en {lieu}, {moment}.", autre.enseignant())
            }
            (Ressource::Enseignant(_), false) => format!(
                "{} figure aussi dans le brouillon de {lieu}, {moment}.",
                autre.enseignant()
            ),
            (Ressource::Salle(_), true) => format!(
                "{} accueille déjà {lieu}, {moment}.",
                autre.room_name.as_deref().unwrap_or("Cette salle")
            ),
            (Ressource::Salle(_), false) => format!(
                "{} figure aussi dans le brouillon de {lieu}, {moment}.",
                autre.room_name.as_deref().unwrap_or("Cette salle")
            ),
        }
    }

    pub fn json(&self) -> Value {
        let (type_conflit, enseignant, salle) = match self.ressource {
            Ressource::Classe(_) => ("class", None, None),
            Ressource::Enseignant(id) => (
                "teacher",
                Some(reference(id, &self.autre.enseignant())),
                None,
            ),
            Ressource::Salle(id) => (
                "room",
                None,
                Some(json!({ "id": id, "name": self.autre.room_name })),
            ),
        };
        json!({
            "type": type_conflit,
            "blocking": self.bloquant(),
            "message": self.message(),
            "entry_id": self.cours.id,
            "slot_id": self.cours.slot_id,
            "day_of_week": self.cours.day_of_week,
            // Plage réellement partagée par les deux cours.
            "start_time": heure(self.cours.start_time.max(self.autre.start_time)),
            "end_time": heure(self.cours.end_time.min(self.autre.end_time)),
            "teacher": enseignant,
            "room": salle,
            "with": {
                "entry_id": self.autre.id,
                "class": reference(self.autre.class_id, &self.autre.class_name),
                "subject": { "id": self.autre.subject_id, "name": self.autre.subject_name },
                "start_time": heure(self.autre.start_time),
                "end_time": heure(self.autre.end_time),
                "timetable_status": self.autre.timetable_status,
                "period": self.autre.period_id.map(|id| json!({
                    "id": id, "name": self.autre.period_name,
                })),
            },
        })
    }
}

fn occupation(ressource: Ressource, cours: &Cours, rang: usize) -> Occupation {
    Occupation {
        ressource,
        jour: cours.day_of_week,
        debut: cours.start_time,
        fin: cours.end_time,
        cours: rang,
    }
}

/// Conflits d'un ensemble de cours. Une version publiée et le brouillon qui la
/// remplacera ne se gênent pas, ni deux années différentes, ni deux emplois du
/// temps jamais en vigueur le même jour. Quand un brouillon est en cause, c'est
/// lui que `Conflit::cours` désigne.
pub fn analyser(liste: &[Cours], calendrier: &Calendrier) -> Vec<Conflit> {
    let mut occupations = Vec::with_capacity(liste.len() * 3);
    for (rang, cours) in liste.iter().enumerate() {
        occupations.push(occupation(Ressource::Classe(cours.class_id), cours, rang));
        occupations.push(occupation(
            Ressource::Enseignant(cours.teacher_id),
            cours,
            rang,
        ));
        if let Some(salle) = cours.room_id {
            occupations.push(occupation(Ressource::Salle(salle), cours, rang));
        }
    }
    chevauchements(occupations)
        .into_iter()
        .filter_map(|(ressource, premier, second)| {
            let (premier, second) = (&liste[premier], &liste[second]);
            let retenu = if matches!(ressource, Ressource::Classe(_)) {
                premier.timetable_id == second.timetable_id
            } else {
                // Dans une même classe, le conflit de classe dit déjà tout.
                premier.class_id != second.class_id
                    && premier.academic_year_id == second.academic_year_id
                    && calendrier.meme_jour(
                        Portee::du_cours(premier),
                        Portee::du_cours(second),
                        premier.day_of_week,
                    )
            };
            let (cours, autre) = if premier.timetable_status == "draft" {
                (premier, second)
            } else {
                (second, premier)
            };
            retenu.then(|| Conflit {
                ressource,
                cours: cours.clone(),
                autre: autre.clone(),
            })
        })
        .collect()
}

/// Conflits du brouillon d'une classe avec les autres classes de l'année et
/// entre ses propres cours. Seuls les cours des enseignants et des salles en
/// cause sont lus.
pub async fn du_brouillon(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    brouillon: &[Cours],
) -> Result<Vec<Conflit>, sqlx::Error> {
    let Some(premier) = brouillon.first() else {
        return Ok(Vec::new());
    };
    let enseignants: BTreeSet<Uuid> = brouillon.iter().map(|c| c.teacher_id).collect();
    let salles: BTreeSet<Uuid> = brouillon.iter().filter_map(|c| c.room_id).collect();
    let autres = sqlx::query_as(requete_seances!(
        "t.academic_year_id = $2 AND t.class_id <> $3 AND t.status IN ('published', 'draft')
         AND (CASE WHEN t.status = 'draft' THEN coalesce(a.teacher_id, e.teacher_id)
                   ELSE e.teacher_id END = ANY($4) OR e.room_id = ANY($5))"
    ))
    .bind(tenant_id)
    .bind(premier.academic_year_id)
    .bind(premier.class_id)
    .bind(enseignants.into_iter().collect::<Vec<_>>())
    .bind(salles.into_iter().collect::<Vec<_>>())
    .fetch_all(&mut *conn)
    .await?;
    let autres = avec_libelles(conn, tenant_id, autres).await?;
    let calendrier = Calendrier::charger(conn, tenant_id, &[premier.academic_year_id]).await?;

    let classe = premier.class_id;
    let mut liste = brouillon.to_vec();
    liste.extend(autres);
    let mut conflits: Vec<Conflit> = analyser(&liste, &calendrier)
        .into_iter()
        // Deux autres classes entre elles : ce n'est pas l'affaire de celle-ci.
        .filter(|c| c.cours.class_id == classe || c.autre.class_id == classe)
        .map(|c| {
            if c.cours.class_id == classe {
                c
            } else {
                c.retourne()
            }
        })
        .collect();
    // Le brouillon d'une autre classe reprend souvent sa version publiée : le
    // conflit bloquant suffit alors à l'expliquer.
    let bloques: HashSet<(Ressource, Uuid, Uuid)> = conflits
        .iter()
        .filter(|c| c.bloquant())
        .map(|c| (c.ressource, c.cours.id, c.autre.class_id))
        .collect();
    conflits.retain(|c| {
        c.bloquant() || !bloques.contains(&(c.ressource, c.cours.id, c.autre.class_id))
    });
    conflits.sort_by_key(|c| (!c.bloquant(), c.cours.day_of_week, c.cours.start_time));
    Ok(conflits)
}

/// Conflits qui impliquent un créneau après modification de ses horaires, entre
/// emplois du temps publiés ou en préparation. Un brouillon qui reprend le conflit
/// de sa version publiée ne le redit pas.
pub async fn du_creneau(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    creneau: Uuid,
) -> Result<Vec<Conflit>, sqlx::Error> {
    let liste = sqlx::query_as(requete_seances!(
        "t.status IN ('published', 'draft')
         AND s.day_of_week = (SELECT day_of_week FROM time_slots
                               WHERE tenant_id = $1 AND id = $2)
         AND (t.class_id IN (SELECT t2.class_id FROM timetable_entries e2
                             JOIN timetables t2
                               ON t2.tenant_id = e2.tenant_id AND t2.id = e2.timetable_id
                            WHERE e2.tenant_id = $1 AND e2.time_slot_id = $2
                              AND t2.status IN ('published', 'draft'))
              OR CASE WHEN t.status = 'draft' THEN coalesce(a.teacher_id, e.teacher_id)
                      ELSE e.teacher_id END IN (
                  SELECT coalesce(a3.teacher_id, e3.teacher_id)
                  FROM timetable_entries e3
                  JOIN timetables t3
                    ON t3.tenant_id = e3.tenant_id AND t3.id = e3.timetable_id
                  LEFT JOIN teaching_assignments a3
                    ON a3.tenant_id = e3.tenant_id AND a3.status = 'active'
                   AND a3.class_subject_id = e3.class_subject_id AND t3.status = 'draft'
                  WHERE e3.tenant_id = $1 AND e3.time_slot_id = $2)
              OR e.room_id IN (SELECT room_id FROM timetable_entries
                                WHERE tenant_id = $1 AND time_slot_id = $2))"
    ))
    .bind(tenant_id)
    .bind(creneau)
    .fetch_all(&mut *conn)
    .await?;
    let liste = avec_libelles(conn, tenant_id, liste).await?;
    let annees: BTreeSet<Uuid> = liste.iter().map(|c| c.academic_year_id).collect();
    let annees: Vec<Uuid> = annees.into_iter().collect();
    let calendrier = Calendrier::charger(conn, tenant_id, &annees).await?;
    let mut conflits: Vec<Conflit> = analyser(&liste, &calendrier)
        .into_iter()
        .filter(|c| c.cours.slot_id == creneau || c.autre.slot_id == creneau)
        // La personne sait quel créneau elle déplace : lui nommer l'autre cours.
        .map(|c| {
            if c.cours.slot_id == creneau {
                c
            } else {
                c.retourne()
            }
        })
        .collect();
    let paire = |c: &Conflit| {
        let place = |cours: &Cours| (cours.class_id, cours.slot_id, cours.period_id);
        let (cours, autre) = (place(&c.cours), place(&c.autre));
        (c.ressource, cours.min(autre), cours.max(autre))
    };
    conflits.sort_by_key(|c| (!c.entre_publies(), c.autre.start_time));
    let mut vues = HashSet::new();
    conflits.retain(|c| vues.insert(paire(c)));
    Ok(conflits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(heures: u32, minutes: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(heures, minutes, 0).expect("heure valide")
    }

    fn cours(
        statut: &str,
        classe: u128,
        enseignant: u128,
        debut: NaiveTime,
        fin: NaiveTime,
    ) -> Cours {
        Cours {
            id: Uuid::now_v7(),
            timetable_id: Uuid::from_u128(classe * 10 + u128::from(statut == "draft")),
            timetable_status: statut.to_string(),
            academic_year_id: Uuid::from_u128(1),
            period_id: None,
            period_name: None,
            class_id: Uuid::from_u128(classe),
            class_name: format!("Classe {classe}"),
            education_level_id: Uuid::from_u128(2),
            class_subject_id: Uuid::now_v7(),
            course_active: true,
            subject_id: Uuid::from_u128(3),
            subject_name: "Français".to_string(),
            teacher_id: Uuid::from_u128(enseignant),
            last_name: "Kalala".to_string(),
            middle_name: None,
            first_name: "Grâce".to_string(),
            assigned: true,
            teacher_current: true,
            room_id: None,
            room_name: None,
            room_active: None,
            slot_id: Uuid::now_v7(),
            slot_label: "1re heure".to_string(),
            slot_active: true,
            day_of_week: 1,
            start_time: debut,
            end_time: fin,
            remplacement: None,
        }
    }

    #[test]
    fn des_horaires_decales_se_chevauchent_mais_pas_deux_creneaux_contigus() {
        // Primaire 08:00 – 08:45, secondaire 08:30 – 09:20.
        let decales = [
            cours("draft", 1, 7, a(8, 0), a(8, 45)),
            cours("published", 2, 7, a(8, 30), a(9, 20)),
        ];
        let conflits = analyser(&decales, &Calendrier::default());
        assert_eq!(conflits.len(), 1);
        assert!(conflits[0].bloquant());
        assert_eq!(
            conflits[0].message(),
            "Kalala Grâce a déjà cours en Classe 2 (Français), lundi de 08:30 à 09:20."
        );
        let json = conflits[0].json();
        assert_eq!(
            (&json["start_time"], &json["end_time"]),
            (&json!("08:30"), &json!("08:45"))
        );

        let contigus = [
            cours("draft", 1, 7, a(8, 0), a(8, 50)),
            cours("published", 2, 7, a(8, 50), a(9, 40)),
        ];
        assert!(analyser(&contigus, &Calendrier::default()).is_empty());
    }

    #[test]
    fn le_brouillon_d_une_classe_ne_gene_pas_sa_version_publiee() {
        let liste = [
            cours("draft", 1, 7, a(8, 0), a(8, 50)),
            cours("published", 1, 7, a(8, 0), a(8, 50)),
        ];
        assert!(analyser(&liste, &Calendrier::default()).is_empty());
    }

    /// Année du 7 septembre au 2 juillet, en deux semestres séparés d'un
    /// dimanche ; le premier contient une période.
    fn calendrier(propres: &[(u128, u128)]) -> Calendrier {
        let date = |texte: &str| texte.parse::<NaiveDate>().expect("date");
        let mut calendrier = Calendrier::default();
        calendrier
            .annees
            .insert(Uuid::from_u128(1), (date("2026-09-07"), date("2027-07-02")));
        for (id, parente, debut, fin) in [
            (S1, None, "2026-09-07", "2027-01-30"),
            (P1, Some(S1), "2026-09-07", "2026-11-07"),
            (S2, None, "2027-02-01", "2027-07-02"),
        ] {
            calendrier.periodes.insert(
                Uuid::from_u128(id),
                PeriodeDatee {
                    parente: parente.map(Uuid::from_u128),
                    debut: date(debut),
                    fin: date(fin),
                    close: false,
                    classes: propres
                        .iter()
                        .filter(|(_, periode)| *periode == id)
                        .map(|(classe, _)| Uuid::from_u128(*classe))
                        .collect(),
                },
            );
        }
        calendrier
    }
    const S1: u128 = 101;
    const P1: u128 = 102;
    const S2: u128 = 103;

    #[test]
    fn deux_emplois_du_temps_ne_se_genent_que_s_ils_ont_un_jour_commun() {
        let portee = |classe: u128, periode: Option<u128>| Portee {
            annee: Uuid::from_u128(1),
            classe: Uuid::from_u128(classe),
            periode: periode.map(Uuid::from_u128),
        };
        let genent = |propres: &[(u128, u128)], a: Option<u128>, b: Option<u128>| {
            let calendrier = calendrier(propres);
            let (a, b) = (portee(1, a), portee(2, b));
            let lundi = calendrier.meme_jour(a, b, 1);
            assert_eq!(lundi, calendrier.meme_jour(b, a, 1), "symétrique");
            lundi
        };
        // Même période, ou année et période.
        assert!(genent(&[], None, None));
        assert!(genent(&[], Some(S2), Some(S2)));
        assert!(genent(&[], None, Some(S2)));
        // Un semestre et l'une de ses périodes.
        assert!(genent(&[], Some(S1), Some(P1)));
        // Deux périodes sans jour commun.
        assert!(!genent(&[], Some(S1), Some(S2)));
        assert!(!genent(&[], Some(P1), Some(S2)));
        // La classe de l'emploi « année » a le sien pour cette période.
        assert!(!genent(&[(1, S2)], None, Some(S2)));
        assert!(genent(&[(1, S2)], None, Some(S1)));
        // Celui d'une période ne remplace pas celui de tout son semestre.
        assert!(genent(&[(1, P1)], None, Some(S1)));
        assert!(!genent(&[(1, P1)], None, Some(P1)));
        assert!(!genent(&[(1, P1)], Some(S1), Some(P1)));
        // Les deux semestres couverts : il ne reste à l'année qu'un dimanche.
        let couverte = calendrier(&[(1, S1), (1, S2)]);
        let (annee, autre) = (portee(1, None), portee(2, None));
        assert!(!couverte.meme_jour(annee, autre, 1));
        assert!(couverte.meme_jour(annee, autre, 7));
        // Un semestre clos ne bloque plus une grille de l'année.
        let mut entamee = calendrier(&[(1, S2)]);
        assert!(entamee.meme_jour(annee, autre, 1));
        entamee
            .periodes
            .get_mut(&Uuid::from_u128(S1))
            .expect("semestre")
            .close = true;
        assert!(!entamee.meme_jour(annee, autre, 1));
    }

    #[test]
    fn un_conflit_entre_periodes_cite_la_grille_en_cause() {
        let mut liste = [
            cours("draft", 1, 7, a(8, 0), a(8, 50)),
            cours("published", 2, 7, a(8, 0), a(8, 50)),
        ];
        liste[0].period_id = Some(Uuid::from_u128(S2));
        liste[0].period_name = Some("Semestre 2".to_string());
        let conflits = analyser(&liste, &calendrier(&[]));
        assert_eq!(
            conflits[0].message(),
            "Kalala Grâce a déjà cours en Classe 2 (Français), lundi de 08:00 à 08:50, grille de \
             l'année."
        );
        assert!(analyser(&liste, &calendrier(&[(2, S2)])).is_empty());
    }

    #[test]
    fn deux_brouillons_en_concurrence_sont_signales_sans_bloquer() {
        let liste = [
            cours("draft", 1, 7, a(8, 0), a(8, 50)),
            cours("draft", 2, 7, a(8, 0), a(8, 50)),
        ];
        let conflits = analyser(&liste, &Calendrier::default());
        assert_eq!(conflits.len(), 1);
        assert!(!conflits[0].bloquant());
        assert!(conflits[0].message().contains("brouillon"));
    }

    #[test]
    fn deux_creneaux_qui_se_recouvrent_dans_une_classe_font_un_seul_conflit() {
        let liste = [
            cours("draft", 1, 7, a(8, 0), a(8, 50)),
            cours("draft", 1, 7, a(8, 30), a(9, 20)),
        ];
        let conflits = analyser(&liste, &Calendrier::default());
        assert_eq!(conflits.len(), 1);
        assert!(matches!(conflits[0].ressource, Ressource::Classe(_)));
        assert!(conflits[0].bloquant());
    }

    #[test]
    fn un_long_cours_est_confronte_a_tous_ceux_qu_il_recouvre() {
        let liste = [
            cours("published", 1, 7, a(8, 0), a(12, 0)),
            cours("published", 2, 7, a(8, 0), a(8, 50)),
            cours("published", 3, 7, a(9, 0), a(9, 50)),
            cours("published", 4, 7, a(12, 0), a(12, 50)),
        ];
        assert_eq!(analyser(&liste, &Calendrier::default()).len(), 2);
    }

    /// Le balayage doit trouver exactement les paires de la comparaison
    /// exhaustive, sur des horaires quelconques.
    #[test]
    fn le_balayage_equivaut_a_la_comparaison_de_toutes_les_paires() {
        // Générateur congruentiel : des tirages variés, mais reproductibles.
        let mut graine: u64 = 20_261_224;
        let mut tirer = |borne: u64| {
            graine = graine
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (graine >> 33) % borne
        };
        for _ in 0..40 {
            let occupations: Vec<Occupation> = (0..160)
                .map(|cours| {
                    let debut = u32::try_from(tirer(600)).expect("minutes");
                    let duree = u32::try_from(1 + tirer(120)).expect("minutes");
                    let instant = |m: u32| a(7 + m / 60, m % 60);
                    let ressource = Uuid::from_u128(u128::from(tirer(6)));
                    Occupation {
                        ressource: if tirer(2) == 0 {
                            Ressource::Enseignant(ressource)
                        } else {
                            Ressource::Salle(ressource)
                        },
                        jour: i16::try_from(1 + tirer(3)).expect("jour"),
                        debut: instant(debut),
                        fin: instant(debut + duree),
                        cours,
                    }
                })
                .collect();
            let mut attendues = BTreeSet::new();
            for (rang, x) in occupations.iter().enumerate() {
                for y in &occupations[rang + 1..] {
                    if x.ressource == y.ressource
                        && x.jour == y.jour
                        && x.debut < y.fin
                        && y.debut < x.fin
                    {
                        attendues.insert((x.cours, y.cours));
                    }
                }
            }
            let trouvees: Vec<(usize, usize)> = chevauchements(occupations)
                .into_iter()
                .map(|(_, x, y)| (x.min(y), x.max(y)))
                .collect();
            let distinctes: BTreeSet<_> = trouvees.iter().copied().collect();
            assert_eq!(distinctes.len(), trouvees.len(), "aucune paire en double");
            assert_eq!(distinctes, attendues);
        }
    }
}
