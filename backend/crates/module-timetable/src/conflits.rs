//! Détection des doubles réservations par balayage d'intervalles.
//!
//! Un cours planifié occupe sa classe, son enseignant et, le cas échéant, sa
//! salle. Les occupations sont triées par ressource, jour et heure de début ;
//! un seul passage suffit ensuite, chaque occupation n'étant confrontée qu'à
//! celles encore en cours sur la même ressource. Coût : O(n log n + k) pour n
//! cours et k conflits, au lieu de n² en comparant toutes les paires. Les
//! intervalles étant des heures réelles, deux niveaux aux horaires différents
//! se comparent sans cas particulier.

use std::collections::{BTreeSet, HashSet};

use chrono::NaiveTime;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::commun::{Cours, heure, nom_jour, reference, requete_cours};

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

/// Double réservation d'une ressource par `cours`, déjà prise par `autre`.
#[derive(Debug, Clone)]
pub struct Conflit {
    pub ressource: Ressource,
    pub cours: Cours,
    pub autre: Cours,
}

impl Conflit {
    /// Un cours seulement prévu dans le brouillon d'une autre classe est
    /// signalé sans bloquer : ce brouillon peut encore changer.
    pub fn bloquant(&self) -> bool {
        self.autre.timetable_status == "published"
            || self.autre.timetable_id == self.cours.timetable_id
    }

    pub fn concerne(&self, cours: Uuid) -> bool {
        self.cours.id == cours || self.autre.id == cours
    }

    pub fn message(&self) -> String {
        let (autre, moment) = (&self.autre, self.autre.moment());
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
/// remplacera ne se gênent pas, ni deux années différentes. Quand un brouillon
/// est en cause, c'est lui que `Conflit::cours` désigne.
pub fn analyser(liste: &[Cours]) -> Vec<Conflit> {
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
    let autres: Vec<Cours> = sqlx::query_as(requete_cours!(
        "t.academic_year_id = $2 AND t.class_id <> $3 AND t.status IN ('published', 'draft')
         AND (pr.id = ANY($4) OR e.room_id = ANY($5))"
    ))
    .bind(tenant_id)
    .bind(premier.academic_year_id)
    .bind(premier.class_id)
    .bind(enseignants.into_iter().collect::<Vec<_>>())
    .bind(salles.into_iter().collect::<Vec<_>>())
    .fetch_all(conn)
    .await?;

    let classe = premier.class_id;
    let mut liste = brouillon.to_vec();
    liste.extend(autres);
    let mut conflits: Vec<Conflit> = analyser(&liste)
        .into_iter()
        // Deux autres classes entre elles : ce n'est pas l'affaire de celle-ci.
        .filter(|c| c.cours.class_id == classe || c.autre.class_id == classe)
        .map(|c| {
            if c.cours.class_id == classe {
                c
            } else {
                Conflit {
                    ressource: c.ressource,
                    cours: c.autre,
                    autre: c.cours,
                }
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

/// Conflits entre versions publiées qui impliquent un créneau, après
/// modification de ses horaires.
pub async fn du_creneau(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    creneau: Uuid,
) -> Result<Vec<Conflit>, sqlx::Error> {
    let liste: Vec<Cours> = sqlx::query_as(requete_cours!(
        "t.status = 'published'
         AND s.day_of_week = (SELECT day_of_week FROM time_slots
                               WHERE tenant_id = $1 AND id = $2)
         AND (t.class_id IN (SELECT t2.class_id FROM timetable_entries e2
                             JOIN timetables t2
                               ON t2.tenant_id = e2.tenant_id AND t2.id = e2.timetable_id
                            WHERE e2.tenant_id = $1 AND e2.time_slot_id = $2
                              AND t2.status = 'published')
              OR e.teacher_id IN (SELECT teacher_id FROM timetable_entries
                                   WHERE tenant_id = $1 AND time_slot_id = $2)
              OR e.room_id IN (SELECT room_id FROM timetable_entries
                                WHERE tenant_id = $1 AND time_slot_id = $2))"
    ))
    .bind(tenant_id)
    .bind(creneau)
    .fetch_all(conn)
    .await?;
    Ok(analyser(&liste)
        .into_iter()
        .filter(|c| c.cours.slot_id == creneau || c.autre.slot_id == creneau)
        .collect())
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
        }
    }

    #[test]
    fn des_horaires_decales_se_chevauchent_mais_pas_deux_creneaux_contigus() {
        // Primaire 08:00 – 08:45, secondaire 08:30 – 09:20.
        let decales = [
            cours("draft", 1, 7, a(8, 0), a(8, 45)),
            cours("published", 2, 7, a(8, 30), a(9, 20)),
        ];
        let conflits = analyser(&decales);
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
        assert!(analyser(&contigus).is_empty());
    }

    #[test]
    fn le_brouillon_d_une_classe_ne_gene_pas_sa_version_publiee() {
        let liste = [
            cours("draft", 1, 7, a(8, 0), a(8, 50)),
            cours("published", 1, 7, a(8, 0), a(8, 50)),
        ];
        assert!(analyser(&liste).is_empty());
    }

    #[test]
    fn deux_brouillons_en_concurrence_sont_signales_sans_bloquer() {
        let liste = [
            cours("draft", 1, 7, a(8, 0), a(8, 50)),
            cours("draft", 2, 7, a(8, 0), a(8, 50)),
        ];
        let conflits = analyser(&liste);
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
        let conflits = analyser(&liste);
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
        assert_eq!(analyser(&liste).len(), 2);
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
