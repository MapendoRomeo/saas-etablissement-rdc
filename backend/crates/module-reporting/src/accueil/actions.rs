//! « À traiter » : ce qui attend une action de l'acteur, le plus urgent
//! d'abord. Une demande qu'il a lui-même créée n'y figure pas : la séparation
//! des tâches lui interdit de la décider.

use serde_json::{Value, json};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use super::chiffres::Mesures;
use super::{Portees, compter, enumerer};
use crate::contexte::{Contexte, date_fr};
use crate::rapport::montant_fr;

/// Rang d'affichage : bloque la journée, attend une décision, à organiser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Urgence {
    Aujourdhui,
    Decision,
    Organisation,
}

struct Action {
    code: &'static str,
    urgence: Urgence,
    titre: String,
    detail: Option<String>,
    nombre: i64,
    lien: String,
}

impl Action {
    fn en_json(&self) -> Value {
        json!({
            "code": self.code,
            "priority": if self.urgence == Urgence::Aujourdhui { "high" } else { "normal" },
            "title": self.titre,
            "detail": self.detail,
            "count": self.nombre,
            "href": self.lien,
        })
    }
}

pub async fn lister(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portees: &Portees,
    mesures: &Mesures,
) -> Result<Vec<Value>, ErreurApi> {
    let mut liste = Liste(Vec::new());
    caisses(op, contexte, &mut liste).await?;
    presences(mesures, &mut liste);
    approbations(op, portees, &mut liste).await?;
    notes_et_bulletins(op, contexte, portees, mesures, &mut liste).await?;
    affectations(op, contexte, portees, &mut liste).await?;
    factures(contexte, mesures, &mut liste);
    // Tri stable : à urgence égale, l'ordre d'écriture ci-dessus est conservé.
    liste.0.sort_by_key(|action| action.urgence);
    Ok(liste.0.iter().map(Action::en_json).collect())
}

struct Liste(Vec<Action>);

impl Liste {
    fn ajouter(
        &mut self,
        code: &'static str,
        urgence: Urgence,
        nombre: i64,
        titre: String,
        detail: Option<String>,
        lien: impl Into<String>,
    ) {
        if nombre > 0 {
            self.0.push(Action {
                code,
                urgence,
                titre,
                detail,
                nombre,
                lien: lien.into(),
            });
        }
    }
}

/// Une session de caisse se clôture le jour même.
async fn caisses(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    liste: &mut Liste,
) -> Result<(), ErreurApi> {
    if !op.peut("payment.create") {
        return Ok(());
    }
    let (nombre, noms): (i64, Option<Vec<String>>) = sqlx::query_as(
        "SELECT count(*), (array_agg(r.name ORDER BY s.opened_at))[1:3]
         FROM cash_sessions s
         JOIN cash_registers r ON r.tenant_id = s.tenant_id AND r.id = s.cash_register_id
         WHERE s.tenant_id = $1 AND s.status = 'open'
           AND (s.opened_at AT TIME ZONE $2)::date < $3",
    )
    .bind(op.acteur.tenant_id())
    .bind(&contexte.fuseau)
    .bind(contexte.aujourdhui)
    .fetch_one(&mut **op)
    .await?;
    liste.ajouter(
        "cash_session_open",
        Urgence::Aujourdhui,
        nombre,
        format!(
            "{} non clôturée{}",
            compter(nombre, "caisse", "caisses"),
            if nombre > 1 { "s" } else { "" }
        ),
        enumerer(&noms.unwrap_or_default(), nombre),
        "/finances/caisse",
    );
    Ok(())
}

fn presences(mesures: &Mesures, liste: &mut Liste) {
    let Some(appels) = &mesures.appels else {
        return;
    };
    let manquants = appels.attendus - appels.valides;
    let mut detail = enumerer(&appels.classes_manquantes, manquants);
    if appels.commences > 0
        && let Some(texte) = &mut detail
    {
        texte.push_str(&format!(
            " · {} commencé{}, à valider",
            appels.commences,
            if appels.commences > 1 { "s" } else { "" }
        ));
    }
    liste.ajouter(
        "attendance_missing",
        Urgence::Aujourdhui,
        manquants,
        format!(
            "{} sans appel validé aujourd'hui",
            compter(manquants, "classe", "classes")
        ),
        detail,
        "/scolarite/presences",
    );
}

/// Demandes à décider puis opérations approuvées à exécuter.
type Demandes = (
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
);

async fn approbations(
    op: &mut Operation<'_>,
    portees: &Portees,
    liste: &mut Liste,
) -> Result<(), ErreurApi> {
    // Paies, dépenses et taux sont communs à l'école : un rôle limité à une
    // classe n'y accède pas, le lien le mènerait à un refus.
    let mut droits = [
        "payroll.approve",
        "payroll.pay",
        "expense.manage",
        "exchange_rate.manage",
    ]
    .map(|permission| (permission, false));
    for (permission, partout) in &mut droits {
        *partout = op.perimetre(permission).await?.complet;
    }
    let droits = droits.map(|(_, partout)| partout);
    let remboursables = !portees.remboursements.est_vide();
    let remises = !portees.remises.est_vide();
    let justificatifs = !portees.justificatifs.est_vide();
    if !droits.contains(&true) && !remboursables && !remises && !justificatifs {
        return Ok(());
    }
    // CASE n'évalue pas une sous-requête interdite. Une paie dont l'annulation est
    // demandée ne se verse plus : elle attend la décision, pas l'argent.
    let (
        paies,
        avances,
        depenses,
        remboursements,
        taux,
        remises_en_attente,
        justifs,
        paies_a_verser,
        depenses_a_payer,
        remboursements_a_verser,
        salaires_dus,
    ): Demandes = sqlx::query_as(
        "SELECT
               CASE WHEN $3 THEN (SELECT count(*) FROM payroll_runs r WHERE r.tenant_id = $1
                 AND r.status = 'calculated' AND r.created_by <> $2) END,
               CASE WHEN $3 THEN (SELECT count(*) FROM employee_advances a WHERE a.tenant_id = $1
                 AND a.status = 'requested' AND a.requested_by <> $2) END,
               CASE WHEN $5 THEN (SELECT count(*) FROM expenses d WHERE d.tenant_id = $1
                 AND d.status = 'submitted' AND d.created_by <> $2
                 AND d.first_approved_by IS DISTINCT FROM $2) END,
               CASE WHEN $6 THEN (SELECT count(*) FROM refunds r WHERE r.tenant_id = $1
                 AND r.status = 'requested' AND r.requested_by <> $2 AND ($14 OR EXISTS (
                   SELECT 1 FROM payments p
                   JOIN enrollments e ON e.tenant_id = p.tenant_id AND e.student_id = p.student_id
                   WHERE p.tenant_id = r.tenant_id AND p.id = r.payment_id
                     AND e.status = 'active' AND e.class_id = ANY($15)))) END,
               CASE WHEN $7 THEN (SELECT count(*) FROM exchange_rates x WHERE x.tenant_id = $1
                 AND x.status = 'draft') END,
               CASE WHEN $8 THEN (SELECT count(*) FROM discounts r WHERE r.tenant_id = $1
                 AND r.status = 'pending' AND r.requested_by <> $2
                 AND ($9 OR EXISTS (SELECT 1 FROM enrollments e WHERE e.tenant_id = r.tenant_id
                       AND e.student_id = r.student_id AND e.status = 'active'
                       AND e.class_id = ANY($10)))) END,
               CASE WHEN $11 THEN (SELECT count(*) FROM absence_justifications j
                 JOIN enrollments e ON e.tenant_id = j.tenant_id AND e.id = j.enrollment_id
                 WHERE j.tenant_id = $1 AND j.status = 'pending'
                   AND ($12 OR e.class_id = ANY($13))) END,
               CASE WHEN $4 THEN (SELECT count(*) FROM payroll_runs r WHERE r.tenant_id = $1
                 AND r.status = 'approved' AND r.approved_by <> $2 AND r.created_by <> $2
                 AND NOT EXISTS (SELECT 1 FROM payroll_runs x WHERE x.tenant_id = r.tenant_id
                       AND x.reverses_run_id = r.id AND x.status <> 'cancelled')) END,
               CASE WHEN $5 THEN (SELECT count(*) FROM expenses d WHERE d.tenant_id = $1
                 AND d.status = 'approved') END,
               CASE WHEN $6 THEN (SELECT count(*) FROM refunds r WHERE r.tenant_id = $1
                 AND r.status = 'approved' AND ($14 OR EXISTS (
                   SELECT 1 FROM payments p
                   JOIN enrollments e ON e.tenant_id = p.tenant_id AND e.student_id = p.student_id
                   WHERE p.tenant_id = r.tenant_id AND p.id = r.payment_id
                     AND e.status = 'active' AND e.class_id = ANY($15)))) END,
               CASE WHEN $4 THEN (SELECT count(*) FROM payslips_due p
                 JOIN payroll_runs r ON r.tenant_id = p.tenant_id AND r.id = p.payroll_run_id
                 WHERE p.tenant_id = $1 AND r.approved_by <> $2 AND r.created_by <> $2
                   AND NOT EXISTS (SELECT 1 FROM payroll_runs x WHERE x.tenant_id = r.tenant_id
                         AND x.reverses_run_id = r.id AND x.status <> 'cancelled')) END",
    )
    .bind(op.acteur.tenant_id())
    .bind(op.acteur.user_id())
    .bind(droits[0])
    .bind(droits[1])
    .bind(droits[2])
    .bind(remboursables)
    .bind(droits[3])
    .bind(remises)
    .bind(portees.remises.tout)
    .bind(&portees.remises.classes)
    .bind(justificatifs)
    .bind(portees.justificatifs.tout)
    .bind(&portees.justificatifs.classes)
    .bind(portees.remboursements.tout)
    .bind(&portees.remboursements.classes)
    .fetch_one(&mut **op)
    .await?;
    let demandes: [(&'static str, Option<i64>, &str, &str, &str); 11] = [
        (
            "payslips_to_pay",
            salaires_dus,
            "salaire à verser de nouveau",
            "salaires à verser de nouveau",
            "/personnel/paie?status=partially_paid",
        ),
        (
            "payroll_to_approve",
            paies,
            "paie à approuver",
            "paies à approuver",
            "/personnel/paie",
        ),
        (
            "payroll_to_pay",
            paies_a_verser,
            "paie approuvée à verser",
            "paies approuvées à verser",
            "/personnel/paie",
        ),
        (
            "advances_to_approve",
            avances,
            "avance sur salaire à approuver",
            "avances sur salaire à approuver",
            "/personnel/paie/rubriques?onglet=avances&status=requested",
        ),
        (
            "exchange_rates_to_validate",
            taux,
            "taux de change à valider",
            "taux de change à valider",
            "/finances/taux",
        ),
        (
            "expenses_to_approve",
            depenses,
            "dépense à approuver",
            "dépenses à approuver",
            "/finances/depenses?status=submitted",
        ),
        (
            "refunds_to_approve",
            remboursements,
            "remboursement à approuver",
            "remboursements à approuver",
            "/finances/paiements?onglet=remboursements&status=requested",
        ),
        (
            "discounts_to_approve",
            remises_en_attente,
            "remise à décider",
            "remises à décider",
            "/finances/remises?status=pending",
        ),
        (
            "expenses_to_pay",
            depenses_a_payer,
            "dépense approuvée à payer",
            "dépenses approuvées à payer",
            "/finances/depenses?status=approved",
        ),
        (
            "refunds_to_pay",
            remboursements_a_verser,
            "remboursement approuvé à verser",
            "remboursements approuvés à verser",
            "/finances/paiements?onglet=remboursements&status=approved",
        ),
        (
            "justifications_to_review",
            justifs,
            "justificatif d'absence à examiner",
            "justificatifs d'absence à examiner",
            "/scolarite/presences?onglet=justificatifs&status=pending",
        ),
    ];
    for (code, nombre, singulier, pluriel, lien) in demandes {
        let nombre = nombre.unwrap_or(0);
        liste.ajouter(
            code,
            Urgence::Decision,
            nombre,
            compter(nombre, singulier, pluriel),
            None,
            lien,
        );
    }
    Ok(())
}

async fn notes_et_bulletins(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portees: &Portees,
    mesures: &Mesures,
    liste: &mut Liste,
) -> Result<(), ErreurApi> {
    if let Some(notes) = &mesures.notes {
        liste.ajouter(
            "marks_missing",
            Urgence::Decision,
            notes.manquantes,
            compter(notes.manquantes, "note manquante", "notes manquantes"),
            Some(format!(
                "{} dans {}{}",
                compter(notes.evaluations, "évaluation", "évaluations"),
                compter(notes.classes, "classe", "classes"),
                notes
                    .fin_de_periode
                    .as_ref()
                    .map(|(nom, fin)| format!(" · {nom}, jusqu'au {}", date_fr(*fin)))
                    .unwrap_or_default(),
            )),
            "/enseignement/notes-manquantes",
        );
    }
    if portees.publication.est_vide() && portees.generation.est_vide() {
        return Ok(());
    }
    // Statut, bulletins, classes, trois premiers noms, puis la première classe
    // et sa période, que le lien ouvre directement.
    type Lot = (String, i64, i64, Option<Vec<String>>, Uuid, Option<Uuid>);
    let lots: Vec<Lot> = sqlx::query_as(
        "SELECT status, sum(nombre)::bigint, count(DISTINCT classe),
                (array_agg(DISTINCT nom ORDER BY nom))[1:3],
                (array_agg(classe ORDER BY nom, fin))[1], (array_agg(periode ORDER BY nom, fin))[1]
         FROM (
             SELECT b.status, c.id AS classe, c.display_name AS nom, p.id AS periode,
                    p.end_date AS fin, count(*) AS nombre
             FROM classes c
             JOIN report_cards b ON b.tenant_id = c.tenant_id AND b.class_id = c.id
             LEFT JOIN academic_periods p ON p.tenant_id = b.tenant_id AND p.id = b.period_id
             WHERE c.tenant_id = $1 AND c.academic_year_id = $2
               AND ((b.status = 'reviewed' AND ($3 OR c.id = ANY($4)))
                 OR (b.status = 'generated' AND ($5 OR c.id = ANY($6))))
             GROUP BY b.status, c.id, c.display_name, p.id, p.end_date
         ) x
         GROUP BY status ORDER BY status DESC",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(portees.publication.tout)
    .bind(&portees.publication.classes)
    .bind(portees.generation.tout)
    .bind(&portees.generation.classes)
    .fetch_all(&mut **op)
    .await?;
    for (statut, nombre, classes, noms, classe, periode) in lots {
        let (code, titre) = if statut == "reviewed" {
            (
                "report_cards_to_publish",
                compter(nombre, "bulletin à publier", "bulletins à publier"),
            )
        } else {
            (
                "report_cards_to_review",
                compter(nombre, "bulletin à contrôler", "bulletins à contrôler"),
            )
        };
        // L'écran des bulletins nomme ainsi l'année, qui n'a pas de période.
        let periode = periode.map_or("annuel".to_string(), |id| id.to_string());
        liste.ajouter(
            code,
            Urgence::Decision,
            nombre,
            titre,
            enumerer(&noms.unwrap_or_default(), classes),
            contexte.lien_web(&format!(
                "/enseignement/bulletins?class_id={classe}&period_id={periode}"
            )),
        );
    }
    Ok(())
}

/// Au primaire et en maternelle, le titulaire enseigne toutes les matières :
/// une classe qui en a un n'a pas de cours sans enseignant.
async fn affectations(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portees: &Portees,
    liste: &mut Liste,
) -> Result<(), ErreurApi> {
    if portees.affectations.est_vide() || contexte.annee_statut != "active" {
        return Ok(());
    }
    type Manques = (i64, Option<Vec<String>>, i64, i64, Option<Vec<String>>);
    let (sans_titulaire, classes_t, cours, classes_cours, classes_c): Manques = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE sans_titulaire),
                (array_agg(nom ORDER BY nom) FILTER (WHERE sans_titulaire))[1:3],
                coalesce(sum(libres), 0)::bigint, count(*) FILTER (WHERE libres > 0),
                (array_agg(nom ORDER BY nom) FILTER (WHERE libres > 0))[1:3]
         FROM (
             SELECT c.display_name AS nom, h.id IS NULL AS sans_titulaire,
                    CASE WHEN h.id IS NOT NULL AND l.level_code <> 'secondaire' THEN 0
                         ELSE coalesce(x.libres, 0) END AS libres
             FROM classes c
             JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
             JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
             JOIN tenant_education_levels l
               ON l.tenant_id = y.tenant_id AND l.id = y.education_level_id
             LEFT JOIN homeroom_assignments h ON h.tenant_id = c.tenant_id AND h.class_id = c.id
                  AND h.status = 'active'
             LEFT JOIN (
                 SELECT cs.class_id, count(*) AS libres
                 FROM class_subjects cs
                 LEFT JOIN teaching_assignments ta ON ta.tenant_id = cs.tenant_id
                      AND ta.class_subject_id = cs.id AND ta.status = 'active'
                 WHERE cs.tenant_id = $1 AND cs.active AND ta.id IS NULL
                 GROUP BY cs.class_id
             ) x ON x.class_id = c.id
             WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND c.status <> 'archived'
               AND ($3 OR c.id = ANY($4))
         ) t",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(portees.affectations.tout)
    .bind(&portees.affectations.classes)
    .fetch_one(&mut **op)
    .await?;
    liste.ajouter(
        "courses_without_teacher",
        Urgence::Organisation,
        cours,
        format!("{} sans enseignant", compter(cours, "cours", "cours")),
        enumerer(&classes_c.unwrap_or_default(), classes_cours),
        "/personnel/affectations",
    );
    liste.ajouter(
        "classes_without_homeroom",
        Urgence::Organisation,
        sans_titulaire,
        format!(
            "{} sans titulaire",
            compter(sans_titulaire, "classe", "classes")
        ),
        enumerer(&classes_t.unwrap_or_default(), sans_titulaire),
        "/personnel/affectations",
    );
    Ok(())
}

fn factures(contexte: &Contexte, mesures: &Mesures, liste: &mut Liste) {
    let Some(recouvrement) = &mesures.recouvrement else {
        return;
    };
    let nombre: i64 = recouvrement
        .devises
        .iter()
        .map(|d| d.factures_en_retard)
        .sum();
    // Un montant par devise, jamais une somme.
    let montants: Vec<String> = recouvrement
        .devises
        .iter()
        .filter(|devise| devise.retard > 0)
        .filter_map(|ligne| Some(montant_fr(ligne.retard, ligne.devise.parse().ok()?)))
        .collect();
    liste.ajouter(
        "invoices_overdue",
        Urgence::Organisation,
        nombre,
        compter(nombre, "facture en retard", "factures en retard"),
        Some(format!(
            "{} · {}",
            compter(recouvrement.eleves_en_retard, "élève", "élèves"),
            montants.join(" et ")
        )),
        contexte.lien_web("/finances/factures?overdue=true"),
    );
}
