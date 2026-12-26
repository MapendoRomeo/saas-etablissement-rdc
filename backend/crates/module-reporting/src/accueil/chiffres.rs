//! Mesures du tableau de bord. Chaque chiffre porte sa période, sa définition
//! et le lien vers le rapport qui le détaille avec le même calcul.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use super::{Portees, Vue, compter};
use crate::contexte::{Contexte, Portee, date_fr};
use crate::finances::debut_du_mois;
use crate::rapport::{mois_fr, pourcentage, pourcentage_transmis};
use crate::resultats;

/// Semaines montrées par le graphique des encaissements.
const SEMAINES: u64 = 8;
/// Jours de classe montrés par le graphique des présences.
const JOURS_DE_CLASSE: i64 = 10;

pub struct Appels {
    /// Classes dont un appel est attendu aujourd'hui.
    pub attendus: i64,
    pub valides: i64,
    pub commences: i64,
    pub classes_manquantes: Vec<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct JourDAppel {
    jour: NaiveDate,
    appels: i64,
    /// Élèves pointés et présents, une fois par appel.
    pointages: i64,
    presences: i64,
    /// Élèves distincts : une école qui fait l'appel à chaque heure note le même
    /// absent plusieurs fois.
    absents: i64,
    justifies: i64,
    retards: i64,
}

impl JourDAppel {
    fn taux(&self) -> Option<Decimal> {
        pourcentage(self.presences, self.pointages)
    }
}

pub struct Notes {
    pub attendues: i64,
    pub manquantes: i64,
    /// Évaluations et classes où il manque au moins une note.
    pub evaluations: i64,
    pub classes: i64,
    /// Période ouverte qui se termine la première.
    pub fin_de_periode: Option<(String, NaiveDate)>,
}

pub struct LigneRecouvrement {
    pub devise: String,
    facture: i64,
    avoir: i64,
    regle: i64,
    reste: i64,
    pub retard: i64,
    pub factures_en_retard: i64,
}

pub struct Recouvrement {
    pub devises: Vec<LigneRecouvrement>,
    /// Élèves distincts, toutes devises confondues.
    pub eleves_en_retard: i64,
}

#[derive(Debug, sqlx::FromRow)]
struct Encaissement {
    jour: NaiveDate,
    mode: String,
    devise: String,
    base: String,
    nombre: i64,
    montant: i64,
    equivalent: i64,
}

type Depense = (String, i64, i64);

pub struct Mesures {
    eleves: Option<(i64, i64, i64)>,
    pub appels: Option<Appels>,
    jours: Vec<JourDAppel>,
    pub notes: Option<Notes>,
    resultats: Option<Option<Resultats>>,
    pub recouvrement: Option<Recouvrement>,
    encaissements: Option<Vec<Encaissement>>,
    depenses: Option<Vec<Depense>>,
}

struct Resultats {
    periode: String,
    bulletins: i64,
    moyenne: Decimal,
    reussite: Option<String>,
}

impl Mesures {
    pub async fn charger(
        op: &mut Operation<'_>,
        contexte: &Contexte,
        portees: &Portees,
        vue: Vue,
    ) -> Result<Self, ErreurApi> {
        let pilotage = matches!(vue, Vue::Direction | Vue::Surveillance);
        Ok(Self {
            eleves: if vue == Vue::Direction && !portees.inscriptions.est_vide() {
                Some(eleves(op, contexte, &portees.inscriptions).await?)
            } else {
                None
            },
            appels: if contexte.annee_en_cours()
                && contexte.aujourdhui.weekday() != chrono::Weekday::Sun
                && !portees.presences.est_vide()
            {
                Some(appels(op, contexte, &portees.presences).await?)
            } else {
                None
            },
            jours: if pilotage && !portees.presences.est_vide() {
                // Un seul graphique : celui des encaissements passe devant, et
                // le chiffre de présence ne lit que le dernier jour.
                let nombre = if portees.paiements {
                    1
                } else {
                    JOURS_DE_CLASSE
                };
                jours_de_classe(op, contexte, &portees.presences, nombre).await?
            } else {
                Vec::new()
            },
            notes: if portees.notes.est_vide() && portees.cours.is_empty() {
                None
            } else {
                Some(notes(op, contexte, &portees.notes, &portees.cours).await?)
            },
            resultats: if vue == Vue::Direction && !portees.notes.est_vide() {
                Some(derniers_resultats(op, contexte, &portees.notes).await?)
            } else {
                None
            },
            recouvrement: if portees.factures.est_vide() {
                None
            } else {
                Some(recouvrement(op, contexte, &portees.factures).await?)
            },
            encaissements: if portees.paiements {
                Some(encaissements(op, contexte).await?)
            } else {
                None
            },
            depenses: if vue == Vue::Finances && portees.depenses {
                Some(depenses_du_mois(op, contexte).await?)
            } else {
                None
            },
        })
    }

    pub fn indicateurs(&self, contexte: &Contexte, vue: Vue) -> Vec<Value> {
        let mut liste = Vec::new();
        match vue {
            Vue::Direction => {
                liste.extend(self.chiffre_eleves(contexte));
                liste.extend(self.chiffre_presence(contexte));
                liste.extend(self.chiffre_recouvrement(contexte));
                if self.recouvrement.is_none() {
                    liste.extend(self.chiffre_notes(contexte));
                }
                liste.extend(self.chiffre_resultats(contexte));
            }
            Vue::Finances => {
                liste.extend(self.chiffres_encaissements(contexte));
                liste.extend(self.chiffre_recouvrement(contexte));
                liste.extend(self.chiffre_depenses(contexte));
            }
            Vue::Surveillance => {
                liste.extend(self.chiffre_presence(contexte));
                liste.extend(self.chiffres_absences(contexte));
            }
            Vue::Enseignant | Vue::Famille | Vue::Simple => {}
        }
        liste
    }

    fn chiffre_eleves(&self, contexte: &Contexte) -> Option<Value> {
        let (total, filles, garcons) = self.eleves?;
        Some(json!({
            "code": "students",
            "label": "Élèves inscrits",
            "period": format!("Année {}", contexte.annee_nom),
            "type": "integer",
            "value": total,
            "details": [
                compter(filles, "fille", "filles"),
                compter(garcons, "garçon", "garçons"),
            ],
            "definition": "Inscriptions actives de l'année, ou terminées si l'année est \
                           clôturée. Les transferts et abandons n'y sont pas.",
            "href": lien(contexte, "enrollments"),
        }))
    }

    /// Présence du dernier jour où des appels ont été validés : un taux
    /// « aujourd'hui » serait vide jusqu'à la fin de la matinée.
    fn chiffre_presence(&self, contexte: &Contexte) -> Option<Value> {
        let jour = self.jours.first()?;
        let quand = if jour.jour == contexte.aujourdhui {
            "Aujourd'hui".to_string()
        } else {
            format!("Le {}", date_fr(jour.jour))
        };
        Some(json!({
            "code": "attendance",
            "label": "Présence",
            "period": quand,
            "type": "percent",
            "value": jour.taux().map(pourcentage_transmis),
            "details": [
                compter(jour.absents, "absent", "absents"),
                compter(jour.appels, "appel validé", "appels validés"),
            ],
            "definition": "(présents + retards) ÷ élèves pointés sur les appels validés de la \
                           journée. Une absence justifiée reste une absence.",
            "href": format!("{}&from={}&to={}", lien(contexte, "attendance"), jour.jour, jour.jour),
        }))
    }

    fn chiffres_absences(&self, contexte: &Contexte) -> Vec<Value> {
        let Some(jour) = self.jours.first() else {
            return Vec::new();
        };
        let quand = if jour.jour == contexte.aujourdhui {
            "Aujourd'hui".to_string()
        } else {
            format!("Le {}", date_fr(jour.jour))
        };
        let chiffre = |code: &str, titre: &str, valeur: i64, details: Vec<String>, sens: &str| {
            json!({
                "code": code, "label": titre, "period": quand, "type": "integer",
                "value": valeur, "details": details, "definition": sens,
                "href": "/scolarite/presences",
            })
        };
        vec![
            chiffre(
                "absences",
                "Absences",
                jour.absents,
                vec![compter(jour.justifies, "justifiée", "justifiées")],
                "Élèves notés absents, justifiés ou non, sur les appels validés de la journée. \
                 Un élève compte une fois, même absent à plusieurs cours.",
            ),
            chiffre(
                "late",
                "Retards",
                jour.retards,
                Vec::new(),
                "Élèves notés en retard sur les appels validés de la journée. Un élève compte \
                 une fois.",
            ),
        ]
    }

    fn chiffre_notes(&self, contexte: &Contexte) -> Option<Value> {
        let notes = self.notes.as_ref().filter(|notes| notes.attendues > 0)?;
        Some(json!({
            "code": "marks_entered",
            "label": "Notes saisies",
            "period": notes.fin_de_periode.as_ref().map(|(nom, _)| nom),
            "type": "percent",
            "value": pourcentage(notes.attendues - notes.manquantes, notes.attendues)
                .map(pourcentage_transmis),
            "details": [compter(notes.manquantes, "manquante", "manquantes")],
            "definition": "Notes ou absences saisies ÷ notes attendues, pour les évaluations \
                           passées des périodes ouvertes.",
            "href": contexte.lien_web("/enseignement/evaluations"),
        }))
    }

    fn chiffre_resultats(&self, contexte: &Contexte) -> Option<Value> {
        let resultats = self.resultats.as_ref()?;
        let definition = "Moyenne des pourcentages généraux des bulletins publiés de la dernière \
                          période publiée. La réussite se mesure au seuil configuré.";
        Some(match resultats {
            Some(r) => {
                let mut details =
                    vec![compter(r.bulletins, "bulletin publié", "bulletins publiés")];
                details.splice(0..0, r.reussite.clone());
                json!({
                    "code": "results", "label": "Moyenne générale", "period": r.periode,
                    "type": "percent", "value": pourcentage_transmis(r.moyenne), "details": details,
                    "definition": definition, "href": lien(contexte, "results"),
                })
            }
            None => json!({
                "code": "results", "label": "Moyenne générale",
                "period": format!("Année {}", contexte.annee_nom), "type": "percent",
                "value": null, "details": ["Aucun bulletin publié"],
                "definition": definition, "href": lien(contexte, "results"),
            }),
        })
    }

    fn chiffre_recouvrement(&self, contexte: &Contexte) -> Option<Value> {
        let recouvrement = self.recouvrement.as_ref()?;
        let devises: Vec<Value> = recouvrement
            .devises
            .iter()
            .map(|ligne| {
                json!({
                    "currency": ligne.devise,
                    "amount_minor": ligne.reste,
                    "rate": pourcentage(ligne.regle, ligne.facture - ligne.avoir)
                        .map(pourcentage_transmis),
                    "invoiced_minor": ligne.facture,
                    "credited_minor": ligne.avoir,
                    "paid_minor": ligne.regle,
                    "overdue_minor": ligne.retard,
                })
            })
            .collect();
        Some(json!({
            "code": "outstanding",
            "label": "Reste à recouvrer",
            "period": format!("Année {}", contexte.annee_nom),
            "type": "money",
            "amounts": devises,
            "details": [if recouvrement.eleves_en_retard > 0 {
                format!("{} en retard", compter(recouvrement.eleves_en_retard, "élève", "élèves"))
            } else {
                "Aucun retard".to_string()
            }],
            "definition": "Solde des factures émises de l'année, avoirs déduits, par devise de \
                           facture. Le taux de recouvrement est la part déjà réglée.",
            "href": lien(contexte, "finance"),
        }))
    }

    fn chiffres_encaissements(&self, contexte: &Contexte) -> Vec<Value> {
        let Some(encaissements) = &self.encaissements else {
            return Vec::new();
        };
        let aujourdhui = contexte.aujourdhui;
        let mois = debut_du_mois(aujourdhui);
        let chiffre = |code: &str, titre: &str, periode: String, depuis: NaiveDate| {
            let retenus = || encaissements.iter().filter(|e| e.jour >= depuis);
            let nombre: i64 = retenus().map(|e| e.nombre).sum();
            let mut par_devise: BTreeMap<&str, i64> = BTreeMap::new();
            let mut par_base: BTreeMap<&str, i64> = BTreeMap::new();
            for encaissement in retenus() {
                *par_devise.entry(&encaissement.devise).or_default() += encaissement.montant;
                *par_base.entry(&encaissement.base).or_default() += encaissement.equivalent;
            }
            json!({
                "code": code, "label": titre, "period": periode, "type": "money",
                "amounts": montants(&par_devise, &contexte.devise_base),
                "equivalents": montants(&par_base, &contexte.devise_base),
                "details": [compter(nombre, "paiement", "paiements")],
                "definition": "Paiements validés de l'année, dans la devise remise. L'équivalent \
                               est figé au taux de chaque paiement.",
                "href": format!("{}&from={depuis}&to={aujourdhui}", lien(contexte, "finance")),
            })
        };
        vec![
            chiffre(
                "collected_today",
                "Encaissé aujourd'hui",
                date_fr(aujourdhui),
                aujourdhui,
            ),
            chiffre("collected_month", "Encaissé ce mois", mois_fr(mois), mois),
        ]
    }

    fn chiffre_depenses(&self, contexte: &Contexte) -> Option<Value> {
        let depenses = self.depenses.as_ref()?;
        let mut par_devise: BTreeMap<&str, i64> = BTreeMap::new();
        let mut nombre = 0;
        for (devise, total, compte) in depenses {
            par_devise.insert(devise, *total);
            nombre += compte;
        }
        let mois = debut_du_mois(contexte.aujourdhui);
        Some(json!({
            "code": "expenses_month",
            "label": "Dépenses du mois",
            "period": mois_fr(mois),
            "type": "money",
            "amounts": montants(&par_devise, &contexte.devise_base),
            "details": [compter(nombre, "dépense payée", "dépenses payées")],
            "definition": "Dépenses payées dans le mois, hors salaires versés par la paie.",
            "href": format!(
                "{}&from={mois}&to={}", lien(contexte, "finance"), contexte.aujourdhui
            ),
        }))
    }

    /// Un seul graphique : l'argent pour qui le suit, sinon la présence.
    pub fn graphique(&self, contexte: &Contexte) -> Value {
        if let Some(encaissements) = &self.encaissements {
            return semaines(encaissements, contexte);
        }
        if self.jours.len() < 2 {
            return Value::Null;
        }
        json!({
            "code": "attendance",
            "type": "percent",
            "points": self.jours.iter().rev().map(|jour| json!({
                "from": jour.jour, "to": jour.jour, "value": jour.taux().map(pourcentage_transmis),
            })).collect::<Vec<_>>(),
            "definition": "Taux de présence des derniers jours où des appels ont été validés.",
            "href": lien(contexte, "attendance"),
        })
    }

    /// Détail du jour pour la caisse : par mode, sessions ouvertes, taux.
    pub async fn caisse(
        &self,
        op: &mut Operation<'_>,
        contexte: &Contexte,
    ) -> Result<Value, ErreurApi> {
        type Session = (Uuid, String, String, DateTime<Utc>, bool, Option<String>);
        let sessions: Vec<Session> = sqlx::query_as(
            "SELECT s.id, r.name, r.currency, s.opened_at,
                    (s.opened_at AT TIME ZONE $2)::date < $3, l.label
             FROM cash_sessions s
             JOIN cash_registers r ON r.tenant_id = s.tenant_id AND r.id = s.cash_register_id
             LEFT JOIN LATERAL libelles_comptes(ARRAY[s.cashier_user_id]) l ON true
             WHERE s.tenant_id = $1 AND s.status = 'open' ORDER BY s.opened_at",
        )
        .bind(op.acteur.tenant_id())
        .bind(&contexte.fuseau)
        .bind(contexte.aujourdhui)
        .fetch_all(&mut **op)
        .await?;
        let taux: Option<(Decimal, DateTime<Utc>)> = if op.peut("fee.read") {
            sqlx::query_as(
                "SELECT rate, effective_at FROM exchange_rates
                 WHERE tenant_id = $1 AND from_currency = 'USD' AND to_currency = 'CDF'
                   AND status IN ('validated', 'locked') AND effective_at <= now()
                 ORDER BY effective_at DESC LIMIT 1",
            )
            .bind(op.acteur.tenant_id())
            .fetch_optional(&mut **op)
            .await?
        } else {
            None
        };
        let du_jour: Vec<Value> = self
            .encaissements
            .iter()
            .flatten()
            .filter(|encaissement| encaissement.jour == contexte.aujourdhui)
            .map(|e| {
                json!({
                    "method": e.mode, "currency": e.devise, "count": e.nombre,
                    "amount_minor": e.montant, "base_currency": e.base,
                    "base_amount_minor": e.equivalent,
                })
            })
            .collect();
        Ok(json!({
            "date": contexte.aujourdhui,
            "by_method": du_jour,
            "sessions": sessions.into_iter().map(
                |(id, caisse, devise, ouverte, ancienne, caissier)| json!({
                    "id": id, "register": caisse, "currency": devise, "cashier": caissier,
                    "opened_at": ouverte, "overdue": ancienne,
                })
            ).collect::<Vec<_>>(),
            "exchange_rate": taux.map(|(taux, date)| json!({
                "from": "USD", "to": "CDF", "rate": taux.normalize().to_string(),
                "effective_at": date,
            })),
        }))
    }
}

fn lien(contexte: &Contexte, rapport: &str) -> String {
    contexte.lien_web(&format!("/rapports?rapport={rapport}"))
}

/// Devise de référence d'abord ; zéro dans cette devise si rien n'a bougé.
fn montants(totaux: &BTreeMap<&str, i64>, reference: &str) -> Vec<Value> {
    let mut liste: Vec<(&str, i64)> = totaux
        .iter()
        .map(|(devise, total)| (*devise, *total))
        .collect();
    if liste.is_empty() {
        liste.push((reference, 0));
    }
    liste.sort_by_key(|(devise, _)| *devise != reference);
    liste
        .into_iter()
        .map(|(devise, total)| json!({ "currency": devise, "amount_minor": total }))
        .collect()
}

/// Équivalents figés par semaine (lundi à dimanche), semaines vides comprises.
fn semaines(encaissements: &[Encaissement], contexte: &Contexte) -> Value {
    let reference = &contexte.devise_base;
    let lundi = lundi_de(contexte.aujourdhui);
    let mut totaux: BTreeMap<NaiveDate, i64> = (0..SEMAINES)
        .map(|rang| (lundi - Days::new(7 * rang), 0))
        .collect();
    let mut autres_references = false;
    for encaissement in encaissements {
        if encaissement.base != *reference {
            autres_references = true;
        } else if let Some(total) = totaux.get_mut(&lundi_de(encaissement.jour)) {
            *total += encaissement.equivalent;
        }
    }
    if totaux.values().all(|total| *total == 0) {
        return Value::Null;
    }
    let mut definition = format!(
        "Paiements validés de l'année, en équivalent {reference} figé au taux de chaque paiement."
    );
    if autres_references {
        definition.push_str(" Les paiements figés dans une autre devise de référence sont exclus.");
    }
    json!({
        "code": "collections",
        "type": "money",
        "currency": reference,
        "points": totaux.into_iter().map(|(debut, total)| json!({
            "from": debut, "to": debut + Days::new(6), "value": total,
        })).collect::<Vec<_>>(),
        "definition": definition,
        "href": lien(contexte, "finance"),
    })
}

fn lundi_de(jour: NaiveDate) -> NaiveDate {
    jour - Days::new(u64::from(jour.weekday().num_days_from_monday()))
}

async fn eleves(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
) -> Result<(i64, i64, i64), ErreurApi> {
    Ok(sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE p.gender = 'F'),
                count(*) FILTER (WHERE p.gender = 'M')
         FROM enrollments e
         JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE e.tenant_id = $1 AND e.academic_year_id = $2
           AND e.status IN ('active', 'completed') AND ($3 OR e.class_id = ANY($4))",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(portee.tout)
    .bind(&portee.classes)
    .fetch_one(&mut **op)
    .await?)
}

/// Appels attendus aujourd'hui : classes qui ont des élèves et, si leur emploi
/// du temps est publié, au moins un cours ce jour-là.
async fn appels(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
) -> Result<Appels, ErreurApi> {
    let (attendus, valides, commences, classes): (i64, i64, i64, Option<Vec<String>>) =
        sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE s.valide),
                    count(*) FILTER (WHERE NOT s.valide),
                    (array_agg(c.display_name ORDER BY c.display_name)
                        FILTER (WHERE s.valide IS NOT TRUE))[1:3]
             FROM classes c
             LEFT JOIN timetables t ON t.tenant_id = c.tenant_id AND t.class_id = c.id
                  AND t.id IN (SELECT timetable_id FROM emplois_en_vigueur($1, $5))
             LEFT JOIN (
                 SELECT class_id, bool_or(status IN ('submitted', 'locked')) AS valide
                 FROM attendance_sessions WHERE tenant_id = $1 AND session_date = $5
                 GROUP BY class_id
             ) s ON s.class_id = c.id
             WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND c.status <> 'archived'
               AND ($3 OR c.id = ANY($4))
               AND EXISTS (SELECT 1 FROM enrollments e WHERE e.tenant_id = c.tenant_id
                             AND e.class_id = c.id AND e.status = 'active')
               AND (t.id IS NULL OR EXISTS (
                     SELECT 1 FROM timetable_entries te
                     JOIN time_slots ts ON ts.tenant_id = te.tenant_id AND ts.id = te.time_slot_id
                     WHERE te.tenant_id = t.tenant_id AND te.timetable_id = t.id
                       AND ts.day_of_week = extract(isodow FROM $5::date)::int))",
        )
        .bind(op.acteur.tenant_id())
        .bind(contexte.annee_id)
        .bind(portee.tout)
        .bind(&portee.classes)
        .bind(contexte.aujourdhui)
        .fetch_one(&mut **op)
        .await?;
    Ok(Appels {
        attendus,
        valides,
        commences,
        classes_manquantes: classes.unwrap_or_default(),
    })
}

/// Derniers jours où des appels ont été validés, du plus récent au plus ancien.
async fn jours_de_classe(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
    nombre: i64,
) -> Result<Vec<JourDAppel>, ErreurApi> {
    Ok(sqlx::query_as(
        "SELECT f.session_date AS jour, count(DISTINCT f.id) AS appels, count(*) AS pointages,
                count(*) FILTER (WHERE r.status IN ('present', 'late')) AS presences,
                count(DISTINCT r.enrollment_id)
                    FILTER (WHERE r.status IN ('absent', 'absent_justified')) AS absents,
                count(DISTINCT r.enrollment_id)
                    FILTER (WHERE r.status = 'absent_justified') AS justifies,
                count(DISTINCT r.enrollment_id) FILTER (WHERE r.status = 'late') AS retards
         FROM appels_comptes($1) f
         JOIN attendance_records r ON r.tenant_id = f.tenant_id AND r.session_id = f.id
         WHERE f.academic_year_id = $2 AND ($3 OR f.class_id = ANY($4))
           AND f.session_date IN (
               SELECT DISTINCT d.session_date FROM attendance_sessions d
               WHERE d.tenant_id = $1 AND d.academic_year_id = $2
                 AND d.status IN ('submitted', 'locked') AND d.session_date <= $5
                 AND ($3 OR d.class_id = ANY($4))
               ORDER BY d.session_date DESC LIMIT $6)
         GROUP BY f.session_date ORDER BY f.session_date DESC",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(portee.tout)
    .bind(&portee.classes)
    .bind(contexte.aujourdhui)
    .bind(nombre)
    .fetch_all(&mut **op)
    .await?)
}

/// Une note est attendue pour chaque élève entré dans la classe au plus tard le jour de
/// l'évaluation (DM-INV-034) ; une absence saisie n'est pas une note manquante, et le
/// repêchage n'attend personne. Même compte que l'écran « Notes manquantes ».
async fn notes(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
    cours: &[Uuid],
) -> Result<Notes, ErreurApi> {
    type Ligne = (i64, i64, i64, i64, Option<String>, Option<NaiveDate>);
    let (attendues, manquantes, evaluations, classes, periode, fin): Ligne = sqlx::query_as(
        "WITH evaluees AS (
             SELECT e.id, cs.class_id, e.evaluation_date, p.name, p.end_date
             FROM academic_periods p
             JOIN evaluations e ON e.tenant_id = p.tenant_id AND e.period_id = p.id
             JOIN class_subjects cs ON cs.tenant_id = e.tenant_id AND cs.id = e.class_subject_id
             JOIN evaluation_categories k ON k.tenant_id = e.tenant_id AND k.id = e.category_id
                  AND k.kind <> 'remedial'
             WHERE p.tenant_id = $1 AND p.academic_year_id = $2 AND p.status = 'open'
               AND e.status <> 'draft' AND e.evaluation_date <= $5
               AND ($3 OR cs.id = ANY($4))
         ), inscrits AS (
             SELECT i.id, i.class_id, coalesce(
                        (SELECT max(h.start_date) FROM enrollment_class_history h
                         WHERE h.tenant_id = i.tenant_id AND h.enrollment_id = i.id
                           AND h.class_id = i.class_id), i.enrollment_date) AS entree
             FROM enrollments i
             WHERE i.tenant_id = $1 AND i.academic_year_id = $2 AND i.status = 'active'
         ), effectifs AS (
             SELECT class_id, entree, count(*) AS nombre FROM inscrits GROUP BY class_id, entree
         ), attendus AS (
             SELECT v.id, sum(x.nombre) AS nombre
             FROM evaluees v
             JOIN effectifs x ON x.class_id = v.class_id
                  AND x.entree <= v.evaluation_date
             GROUP BY v.id
         ), saisies AS (
             SELECT v.id, count(*) AS nombre
             FROM evaluees v
             JOIN marks m ON m.tenant_id = $1 AND m.evaluation_id = v.id
                  AND (m.score IS NOT NULL OR m.is_absent)
             JOIN inscrits i ON i.id = m.enrollment_id AND i.class_id = v.class_id
                  AND i.entree <= v.evaluation_date
             GROUP BY v.id
         ), bilan AS (
             SELECT v.class_id, a.nombre AS attendu, a.nombre - coalesce(s.nombre, 0) AS manque,
                    v.name, v.end_date
             FROM evaluees v JOIN attendus a ON a.id = v.id LEFT JOIN saisies s ON s.id = v.id
         )
         SELECT coalesce(sum(attendu), 0)::bigint, coalesce(sum(manque), 0)::bigint,
                count(*) FILTER (WHERE manque > 0),
                count(DISTINCT class_id) FILTER (WHERE manque > 0),
                (array_agg(name ORDER BY manque > 0 DESC, end_date))[1],
                (array_agg(end_date ORDER BY manque > 0 DESC, end_date))[1]
         FROM bilan",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(portee.tout)
    .bind(cours)
    .bind(contexte.aujourdhui)
    .fetch_one(&mut **op)
    .await?;
    Ok(Notes {
        attendues,
        manquantes,
        evaluations,
        classes,
        fin_de_periode: periode.zip(fin),
    })
}

async fn derniers_resultats(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
) -> Result<Option<Resultats>, ErreurApi> {
    let Some((Some(id), periode)) =
        resultats::derniere_periode_publiee(op, contexte, portee).await?
    else {
        return Ok(None);
    };
    Ok(resultats::synthese(op, contexte, portee, id).await?.map(
        |(bulletins, moyenne, reussite)| Resultats {
            periode,
            bulletins,
            moyenne,
            reussite,
        },
    ))
}

/// Une ligne par devise, plus une ligne sans devise pour compter les élèves
/// distincts ; ses montants, sans objet, ne sont pas lus.
async fn recouvrement(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
) -> Result<Recouvrement, ErreurApi> {
    type Ligne = (Option<String>, i64, i64, i64, i64, i64, i64, i64);
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT i.currency, coalesce(sum(i.total_minor), 0)::bigint,
                coalesce(sum(i.credited_minor), 0)::bigint,
                coalesce(sum(i.paid_minor), 0)::bigint, coalesce(sum(i.balance_minor), 0)::bigint,
                coalesce(sum(t.retard), 0)::bigint, count(*) FILTER (WHERE t.retard > 0),
                count(DISTINCT i.student_id) FILTER (WHERE t.retard > 0)
         FROM invoices i
         JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
         LEFT JOIN (
             SELECT invoice_id, sum(amount_minor - paid_minor) AS retard
             FROM echeances_en_vigueur
             WHERE tenant_id = $1 AND due_date < $5 AND paid_minor < amount_minor
             GROUP BY invoice_id
         ) t ON t.invoice_id = i.id AND i.status IN ('issued', 'partially_paid')
         WHERE i.tenant_id = $1 AND i.academic_year_id = $2
           AND i.status IN ('issued', 'partially_paid', 'paid')
           AND ($3 OR e.class_id = ANY($4))
         GROUP BY GROUPING SETS ((i.currency), ())",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(portee.tout)
    .bind(&portee.classes)
    .bind(contexte.aujourdhui)
    .fetch_all(&mut **op)
    .await?;
    let mut resultat = Recouvrement {
        devises: Vec::new(),
        eleves_en_retard: 0,
    };
    for (devise, facture, avoir, regle, reste, retard, factures_en_retard, eleves) in lignes {
        match devise {
            None => resultat.eleves_en_retard = eleves,
            Some(devise) => resultat.devises.push(LigneRecouvrement {
                devise,
                facture,
                avoir,
                regle,
                reste,
                retard,
                factures_en_retard,
            }),
        }
    }
    resultat
        .devises
        .sort_by_key(|ligne| ligne.devise != contexte.devise_base);
    if resultat.devises.is_empty() {
        resultat.devises.push(LigneRecouvrement {
            devise: contexte.devise_base.clone(),
            facture: 0,
            avoir: 0,
            regle: 0,
            reste: 0,
            retard: 0,
            factures_en_retard: 0,
        });
    }
    Ok(resultat)
}

/// Paiements validés depuis le début du mois ou des huit dernières semaines,
/// par jour et par mode : une lecture sert aux chiffres, au graphique et à la
/// caisse du jour.
async fn encaissements(
    op: &mut Operation<'_>,
    contexte: &Contexte,
) -> Result<Vec<Encaissement>, ErreurApi> {
    let depuis = (lundi_de(contexte.aujourdhui) - Days::new(7 * (SEMAINES - 1)))
        .min(debut_du_mois(contexte.aujourdhui));
    Ok(sqlx::query_as(
        "SELECT x.jour, m.name AS mode, x.devise, x.base, x.nombre, x.montant, x.equivalent
         FROM (
             SELECT (p.paid_at AT TIME ZONE $4)::date AS jour, p.payment_method_id,
                    p.currency AS devise, p.base_currency AS base, count(*) AS nombre,
                    sum(p.amount_minor)::bigint AS montant,
                    sum(p.base_amount_minor)::bigint AS equivalent
             FROM payments p
             WHERE p.tenant_id = $1 AND p.academic_year_id = $2 AND p.status = 'validated'
               AND p.paid_at >= ($3::date::timestamp AT TIME ZONE $4)
             GROUP BY 1, 2, 3, 4
         ) x
         JOIN payment_methods m ON m.tenant_id = $1 AND m.id = x.payment_method_id
         ORDER BY x.jour, m.name, x.devise DESC",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(depuis)
    .bind(&contexte.fuseau)
    .fetch_all(&mut **op)
    .await?)
}

async fn depenses_du_mois(
    op: &mut Operation<'_>,
    contexte: &Contexte,
) -> Result<Vec<Depense>, ErreurApi> {
    Ok(sqlx::query_as(
        "SELECT currency, sum(amount_minor)::bigint, count(*) FROM expenses
         WHERE tenant_id = $1 AND academic_year_id = $2 AND status = 'paid'
           AND paid_at >= ($3::date::timestamp AT TIME ZONE $4)
         GROUP BY currency",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(debut_du_mois(contexte.aujourdhui))
    .bind(&contexte.fuseau)
    .fetch_all(&mut **op)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_devise_de_reference_vient_en_tete_et_rien_vaut_zero() {
        let totaux = BTreeMap::from([("CDF", 5_000), ("USD", 100)]);
        assert_eq!(montants(&totaux, "USD")[0]["currency"], "USD");
        assert_eq!(montants(&totaux, "CDF")[0]["currency"], "CDF");
        assert_eq!(
            montants(&BTreeMap::new(), "USD"),
            vec![json!({ "currency": "USD", "amount_minor": 0 })]
        );
    }

    #[test]
    fn la_semaine_commence_le_lundi() {
        let jeudi = NaiveDate::from_ymd_opt(2026, 12, 24).expect("date");
        assert_eq!(
            lundi_de(jeudi),
            NaiveDate::from_ymd_opt(2026, 12, 21).expect("date")
        );
        assert_eq!(lundi_de(lundi_de(jeudi)), lundi_de(jeudi));
    }
}
