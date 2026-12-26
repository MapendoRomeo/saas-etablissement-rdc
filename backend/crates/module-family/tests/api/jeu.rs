//! Jeu d'essai de l'espace famille : tout ce que les autres modules écrivent,
//! inséré directement en base.

use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole, EleveTest};
use uuid::Uuid;

/// Textes qui ne doivent jamais atteindre une famille.
pub const REMARQUE_INTERNE: &str = "remarque-interne-9f3a";
pub const DONNEE_MEDICALE: &str = "asthme-9f3a";

pub struct Jeu {
    pub banc: Banc,
    pub ecole: Ecole,
    categorie: Uuid,
    modele: Uuid,
    moyen: Uuid,
}

impl Jeu {
    pub async fn nouveau() -> Self {
        let banc = Banc::nouveau(module_family::routes()).await;
        let ecole = banc.ecole().await;
        let (categorie, modele, moyen) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let jeu = Self {
            banc,
            ecole,
            categorie,
            modele,
            moyen,
        };
        jeu.sql(
            "INSERT INTO evaluation_categories
                 (id, tenant_id, academic_year_id, code, name, kind)
             SELECT ($2 ->> 'id')::uuid, $1, ($2 ->> 'annee')::uuid, 'TJ', 'Travaux journaliers',
                    'continuous'",
            json!({ "id": categorie, "annee": jeu.ecole.annee }),
        )
        .await;
        jeu.sql(
            "INSERT INTO report_card_templates (id, tenant_id, name, created_by)
             SELECT ($2 ->> 'id')::uuid, $1, 'Modèle', ($2 ->> 'auteur')::uuid",
            json!({ "id": modele, "auteur": jeu.auteur() }),
        )
        .await;
        jeu.sql(
            "INSERT INTO payment_methods (id, tenant_id, code, name, kind)
             SELECT ($2 ->> 'id')::uuid, $1, 'ESP', 'Espèces', 'cash'",
            json!({ "id": moyen }),
        )
        .await;
        jeu
    }

    fn auteur(&self) -> Uuid {
        self.banc.directeur.user_id
    }

    /// Exécute une écriture : `$1` = établissement, `$2` = paramètres JSON.
    pub async fn sql(&self, requete: &'static str, parametres: Value) {
        sqlx::query(requete)
            .bind(self.banc.tenant)
            .bind(parametres)
            .execute(&self.banc.admin)
            .await
            .unwrap_or_else(|err| panic!("jeu d'essai : {err} — {requete}"));
    }

    pub async fn lire(&self, compte: &Compte, chemin: &str) -> (u16, Value) {
        let (statut, corps) = self.banc.appeler("GET", chemin, compte, None).await;
        (statut.as_u16(), corps)
    }

    /// `GET /family/children/{eleve}/{ressource}`, succès exigé.
    pub async fn ressource(&self, compte: &Compte, eleve: Uuid, ressource: &str) -> Value {
        let (statut, corps) = self
            .lire(
                compte,
                &format!("/api/v1/family/children/{eleve}/{ressource}"),
            )
            .await;
        assert_eq!(statut, 200, "{ressource} : {corps}");
        corps
    }

    pub async fn enfants(&self, compte: &Compte) -> Vec<Value> {
        let (statut, corps) = self.lire(compte, "/api/v1/family/children").await;
        assert_eq!(statut, 200, "{corps}");
        corps["items"].as_array().expect("items").clone()
    }

    /// Fait d'un compte existant le tuteur vérifié d'un élève.
    pub async fn rattacher(&self, compte: &Compte, eleve: Uuid) {
        let tuteur: Option<Uuid> = sqlx::query_scalar(
            "SELECT g.id FROM guardians g
             JOIN persons p ON p.tenant_id = g.tenant_id AND p.id = g.person_id
             WHERE p.tenant_id = $1 AND p.user_id = $2",
        )
        .bind(self.banc.tenant)
        .bind(compte.user_id)
        .fetch_optional(&self.banc.admin)
        .await
        .expect("tuteur");
        let tuteur = match tuteur {
            Some(tuteur) => tuteur,
            None => {
                let personne: Option<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM persons WHERE tenant_id = $1 AND user_id = $2",
                )
                .bind(self.banc.tenant)
                .bind(compte.user_id)
                .fetch_optional(&self.banc.admin)
                .await
                .expect("personne");
                let personne = match personne {
                    Some(personne) => personne,
                    None => {
                        self.banc
                            .personne("Parent", "Rattaché", Some(compte.user_id))
                            .await
                    }
                };
                let tuteur = Uuid::now_v7();
                self.sql(
                    "INSERT INTO guardians (id, tenant_id, person_id)
                     SELECT ($2 ->> 'id')::uuid, $1, ($2 ->> 'personne')::uuid",
                    json!({ "id": tuteur, "personne": personne }),
                )
                .await;
                tuteur
            }
        };
        self.sql(
            "INSERT INTO guardian_students
                 (id, tenant_id, guardian_id, student_id, relationship_type, verified_at, verified_by)
             SELECT gen_random_uuid(), $1, ($2 ->> 'tuteur')::uuid, ($2 ->> 'eleve')::uuid, 'father',
                    now(), ($2 ->> 'auteur')::uuid",
            json!({ "tuteur": tuteur, "eleve": eleve, "auteur": self.auteur() }),
        )
        .await;
    }

    /// Évaluation de mathématiques en classe A et la note d'un élève.
    pub async fn note(
        &self,
        eleve: &EleveTest,
        cours: Uuid,
        periode: Uuid,
        titre: &str,
        statuts: (&str, &str),
        note: Option<&str>,
    ) -> Uuid {
        let evaluation = Uuid::now_v7();
        self.sql(
            "INSERT INTO evaluations
                 (id, tenant_id, academic_year_id, class_subject_id, period_id, category_id, title,
                  evaluation_date, max_score, status, created_by)
             SELECT ($2 ->> 'id')::uuid, $1, ($2 ->> 'annee')::uuid, ($2 ->> 'cours')::uuid,
                    ($2 ->> 'periode')::uuid, ($2 ->> 'categorie')::uuid, $2 ->> 'titre',
                    DATE '2026-10-05', 20, $2 ->> 'statut', ($2 ->> 'auteur')::uuid",
            json!({
                "id": evaluation, "annee": self.ecole.annee, "cours": cours, "periode": periode,
                "categorie": self.categorie, "titre": titre, "statut": statuts.0,
                "auteur": self.auteur(),
            }),
        )
        .await;
        self.sql(
            "INSERT INTO marks
                 (id, tenant_id, evaluation_id, enrollment_id, score, is_absent, comment, status,
                  entered_by)
             SELECT gen_random_uuid(), $1, ($2 ->> 'evaluation')::uuid,
                    ($2 ->> 'inscription')::uuid, ($2 ->> 'note')::numeric, ($2 ->> 'note') IS NULL,
                    'Bon travail', $2 ->> 'statut', ($2 ->> 'auteur')::uuid",
            json!({
                "evaluation": evaluation, "inscription": eleve.inscription, "note": note,
                "statut": statuts.1, "auteur": self.auteur(),
            }),
        )
        .await;
        evaluation
    }

    /// Appel d'une journée, `il_y_a` jours avant aujourd'hui.
    pub async fn appel(&self, eleve: &EleveTest, il_y_a: i32, statut_appel: &str, statut: &str) {
        self.sql(
            "WITH seance AS (
                 INSERT INTO attendance_sessions
                     (id, tenant_id, academic_year_id, class_id, session_date, status, taken_by)
                 SELECT gen_random_uuid(), $1, e.academic_year_id, e.class_id,
                        (now() AT TIME ZONE 'Africa/Kinshasa')::date - ($2 ->> 'il_y_a')::int,
                        $2 ->> 'appel', ($2 ->> 'auteur')::uuid
                 FROM enrollments e
                 WHERE e.tenant_id = $1 AND e.id = ($2 ->> 'inscription')::uuid
                 ON CONFLICT ON CONSTRAINT attendance_sessions_unique
                 DO UPDATE SET status = EXCLUDED.status
                 RETURNING id)
             INSERT INTO attendance_records
                 (id, tenant_id, session_id, enrollment_id, status, minutes_late, note, recorded_by)
             SELECT gen_random_uuid(), $1, seance.id, ($2 ->> 'inscription')::uuid, $2 ->> 'statut',
                    CASE WHEN $2 ->> 'statut' = 'late' THEN 12 END, $2 ->> 'note',
                    ($2 ->> 'auteur')::uuid
             FROM seance",
            json!({
                "il_y_a": il_y_a, "appel": statut_appel, "statut": statut,
                "inscription": eleve.inscription, "note": REMARQUE_INTERNE,
                "auteur": self.auteur(),
            }),
        )
        .await;
    }

    /// Appel validé du cours de mathématiques de 07:30, `il_y_a` jours avant aujourd'hui.
    pub async fn appel_de_cours(&self, eleve: &EleveTest, il_y_a: i32, statut: &str) {
        self.sql(
            "WITH jour AS (
                 SELECT (now() AT TIME ZONE 'Africa/Kinshasa')::date - ($2 ->> 'il_y_a')::int AS date
             ), creneau AS (
                 INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label)
                 SELECT gen_random_uuid(), $1, extract(isodow FROM date), '07:30', '08:20',
                        '1re heure'
                 FROM jour RETURNING id
             ), seance AS (
                 INSERT INTO attendance_sessions
                     (id, tenant_id, academic_year_id, class_id, session_date, session_type,
                      time_slot_id, class_subject_id, status, taken_by)
                 SELECT gen_random_uuid(), $1, e.academic_year_id, e.class_id, jour.date, 'course',
                        creneau.id, ($2 ->> 'cours')::uuid, 'submitted', ($2 ->> 'auteur')::uuid
                 FROM jour, creneau, enrollments e
                 WHERE e.tenant_id = $1 AND e.id = ($2 ->> 'inscription')::uuid
                 RETURNING id)
             INSERT INTO attendance_records
                 (id, tenant_id, session_id, enrollment_id, status, recorded_by)
             SELECT gen_random_uuid(), $1, id, ($2 ->> 'inscription')::uuid, $2 ->> 'statut',
                    ($2 ->> 'auteur')::uuid
             FROM seance",
            json!({
                "il_y_a": il_y_a, "statut": statut, "inscription": eleve.inscription,
                "cours": self.ecole.cours_a[0], "auteur": self.auteur(),
            }),
        )
        .await;
    }

    /// Bulletin de la période 1 ; une révision suit la précédente.
    pub async fn bulletin(&self, eleve: &EleveTest, revision: i32, statut: &str) -> Uuid {
        let id = Uuid::now_v7();
        self.sql(
            "INSERT INTO report_cards
                 (id, tenant_id, number, enrollment_id, academic_year_id, class_id, period_id,
                  report_card_type, revision, supersedes_id, amendment_reason, template_id,
                  template_version, status, subject_count, general_total, general_max,
                  general_percentage, rank, class_size, decision, snapshot, checksum, generated_by,
                  published_at)
             SELECT ($2 ->> 'id')::uuid, $1, 'BUL-' || ($2 ->> 'id'), e.id, e.academic_year_id,
                    e.class_id, ($2 ->> 'periode')::uuid, 'periodic', r.revision,
                    (SELECT p.id FROM report_cards p
                      WHERE p.tenant_id = $1 AND p.enrollment_id = e.id
                        AND p.revision = r.revision - 1),
                    CASE WHEN r.revision > 1 THEN $2 ->> 'interne' END, ($2 ->> 'modele')::uuid, 1,
                    $2 ->> 'statut', 3, 141, 200, 70.5, 3, 28, 'Réussite',
                    jsonb_build_object('note', $2 ->> 'interne'), 'x', ($2 ->> 'auteur')::uuid,
                    CASE WHEN $2 ->> 'statut' IN ('published', 'amended') THEN now() END
             FROM enrollments e, (SELECT ($2 ->> 'revision')::int AS revision) r
             WHERE e.tenant_id = $1 AND e.id = ($2 ->> 'inscription')::uuid",
            json!({
                "id": id, "inscription": eleve.inscription, "periode": self.ecole.periodes[0],
                "revision": revision, "modele": self.modele, "statut": statut,
                "interne": REMARQUE_INTERNE, "auteur": self.auteur(),
            }),
        )
        .await;
        id
    }

    /// Facture à deux tranches de 100 et 200 USD, échues il y a dix jours et
    /// dans vingt jours. Un brouillon n'a pas de numéro.
    pub async fn facture(&self, eleve: &EleveTest, statut: &str, paye: i64) -> Uuid {
        let id = Uuid::now_v7();
        let parametres = json!({
            "id": id, "eleve": eleve.id, "inscription": eleve.inscription, "statut": statut,
            "numero": (statut != "draft").then(|| format!("FAC-{id}")), "paye": paye,
            "annee": self.ecole.annee, "auteur": self.auteur(), "motif": REMARQUE_INTERNE,
        });
        self.sql(
            "INSERT INTO invoices
                 (id, tenant_id, academic_year_id, student_id, enrollment_id, number, issue_date,
                  due_date, currency, subtotal_minor, total_minor, created_by)
             SELECT ($2 ->> 'id')::uuid, $1, ($2 ->> 'annee')::uuid, ($2 ->> 'eleve')::uuid,
                    ($2 ->> 'inscription')::uuid, $2 ->> 'numero', current_date - 40,
                    current_date + 20, 'USD', 30000, 30000, ($2 ->> 'auteur')::uuid",
            parametres.clone(),
        )
        .await;
        self.sql(
            "INSERT INTO invoice_installments
                 (id, tenant_id, invoice_id, sequence, label, due_date, amount_minor)
             SELECT gen_random_uuid(), $1, ($2 ->> 'id')::uuid, t.rang, t.libelle, t.echeance, t.montant
             FROM (VALUES (1, '1re tranche', current_date - 10, 10000),
                          (2, '2e tranche', current_date + 20, 20000))
                  AS t(rang, libelle, echeance, montant)",
            parametres.clone(),
        )
        .await;
        self.sql(
            "UPDATE invoices SET status = $2 ->> 'statut', paid_minor = ($2 ->> 'paye')::bigint,
                    void_reason = CASE WHEN $2 ->> 'statut' = 'void' THEN $2 ->> 'motif' END,
                    voided_by = CASE WHEN $2 ->> 'statut' = 'void' THEN ($2 ->> 'auteur')::uuid END
             WHERE tenant_id = $1 AND id = ($2 ->> 'id')::uuid",
            parametres.clone(),
        )
        .await;
        self.sql(
            "UPDATE invoice_installments
                SET paid_minor = greatest(0, least(amount_minor,
                    ($2 ->> 'paye')::bigint - CASE sequence WHEN 1 THEN 0 ELSE 10000 END))
              WHERE tenant_id = $1 AND invoice_id = ($2 ->> 'id')::uuid",
            parametres,
        )
        .await;
        id
    }

    /// Échéancier du solde actuel : `(jours depuis aujourd'hui, montant)`.
    pub async fn echeancier(&self, facture: Uuid, echeances: &[(i64, i64)]) {
        self.sql(
            "WITH accorde AS (
                 INSERT INTO payment_plans
                     (id, tenant_id, invoice_id, amount_minor, credited_minor, reason, granted_by)
                 SELECT gen_random_uuid(), tenant_id, id, balance_minor, credited_minor,
                        'Perte d''emploi du père', created_by
                   FROM invoices WHERE tenant_id = $1 AND id = ($2 ->> 'facture')::uuid
                 RETURNING id)
             INSERT INTO payment_plan_installments
                 (id, tenant_id, plan_id, sequence, due_date, amount_minor, before_minor)
             SELECT gen_random_uuid(), $1, accorde.id, v.rang::int,
                    current_date + (v.echeance ->> 0)::int, (v.echeance ->> 1)::bigint,
                    (sum((v.echeance ->> 1)::bigint) OVER (ORDER BY v.rang)
                     - (v.echeance ->> 1)::bigint)::bigint
             FROM accorde,
                  jsonb_array_elements($2 -> 'echeances') WITH ORDINALITY AS v(echeance, rang)",
            json!({ "facture": facture, "echeances": echeances }),
        )
        .await;
    }

    pub async fn paiement(&self, eleve: Uuid, montant: i64, statut: &str) -> (Uuid, Uuid) {
        let (paiement, recu) = (Uuid::now_v7(), Uuid::now_v7());
        let parametres = json!({
            "id": paiement, "recu": recu, "eleve": eleve, "montant": montant, "statut": statut,
            "annee": self.ecole.annee, "moyen": self.moyen, "auteur": self.auteur(),
            "motif": REMARQUE_INTERNE,
        });
        self.sql(
            "INSERT INTO payments
                 (id, tenant_id, academic_year_id, number, student_id, payer_name, amount_minor,
                  currency, payment_method_id, base_currency, base_amount_minor, cashier_user_id,
                  status, reversed_at, reversed_by, reversal_reason)
             SELECT ($2 ->> 'id')::uuid, $1, ($2 ->> 'annee')::uuid, 'PAI-' || ($2 ->> 'id'),
                    ($2 ->> 'eleve')::uuid, $2 ->> 'motif', ($2 ->> 'montant')::bigint, 'USD',
                    ($2 ->> 'moyen')::uuid, 'USD', ($2 ->> 'montant')::bigint,
                    ($2 ->> 'auteur')::uuid, $2 ->> 'statut', a.quand,
                    CASE WHEN a.quand IS NOT NULL THEN ($2 ->> 'auteur')::uuid END,
                    CASE WHEN a.quand IS NOT NULL THEN $2 ->> 'motif' END
             FROM (SELECT CASE WHEN $2 ->> 'statut' = 'reversed' THEN now() END AS quand) a",
            parametres.clone(),
        )
        .await;
        self.sql(
            "INSERT INTO receipts (id, tenant_id, payment_id, number, snapshot, checksum, issued_by)
             SELECT ($2 ->> 'recu')::uuid, $1, ($2 ->> 'id')::uuid, 'REC-' || ($2 ->> 'recu'), '{}',
                    'x', ($2 ->> 'auteur')::uuid",
            parametres,
        )
        .await;
        (paiement, recu)
    }

    /// Un cours de mathématiques le lundi de 08:00 à 08:45, salle 12.
    pub async fn emploi_du_temps(&self, classe: Uuid, cours: Uuid, statut: &str) {
        self.sql(
            "WITH creneau AS (
                 INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label)
                 SELECT gen_random_uuid(), $1, 1, TIME '08:00', TIME '08:45', '1re heure'
                 WHERE NOT EXISTS (SELECT 1 FROM time_slots WHERE tenant_id = $1)
                 RETURNING id),
             salle AS (
                 INSERT INTO rooms (id, tenant_id, code, name)
                 VALUES (gen_random_uuid(), $1, $2 ->> 'classe', 'Salle 12')
                 RETURNING id),
             emploi AS (
                 INSERT INTO timetables
                     (id, tenant_id, academic_year_id, class_id, status, published_at, created_by)
                 SELECT gen_random_uuid(), $1, ($2 ->> 'annee')::uuid, ($2 ->> 'classe')::uuid,
                        $2 ->> 'statut', CASE WHEN $2 ->> 'statut' = 'published' THEN now() END,
                        ($2 ->> 'auteur')::uuid
                 RETURNING id)
             INSERT INTO timetable_entries
                 (id, tenant_id, timetable_id, class_subject_id, teacher_id, room_id, time_slot_id)
             SELECT gen_random_uuid(), $1, emploi.id, ($2 ->> 'cours')::uuid,
                    ($2 ->> 'enseignant')::uuid, salle.id,
                    coalesce((SELECT id FROM creneau),
                             (SELECT id FROM time_slots WHERE tenant_id = $1 LIMIT 1))
             FROM emploi, salle",
            json!({
                "annee": self.ecole.annee, "classe": classe, "cours": cours, "statut": statut,
                "enseignant": self.ecole.enseignant_id, "auteur": self.auteur(),
            }),
        )
        .await;
    }

    /// Un dossier complet et visible : une donnée publiée par rubrique.
    pub async fn dossier_publie(&self, eleve: &EleveTest) {
        let cours = self.ecole.cours_a[0];
        self.note(
            eleve,
            cours,
            self.ecole.periodes[0],
            "Interrogation",
            ("published", "published"),
            Some("14.5"),
        )
        .await;
        self.appel(eleve, 3, "submitted", "absent").await;
        self.bulletin(eleve, 1, "published").await;
        self.facture(eleve, "issued", 0).await;
        self.paiement(eleve.id, 5_000, "validated").await;
        self.sql(
            "INSERT INTO student_medical_info (id, tenant_id, student_id, conditions, updated_by)
             SELECT gen_random_uuid(), $1, ($2 ->> 'eleve')::uuid, $2 ->> 'sante',
                    ($2 ->> 'auteur')::uuid",
            json!({ "eleve": eleve.id, "sante": DONNEE_MEDICALE, "auteur": self.auteur() }),
        )
        .await;
        self.sql(
            "UPDATE students SET notes = $2 ->> 'interne'
             WHERE tenant_id = $1 AND id = ($2 ->> 'eleve')::uuid",
            json!({ "eleve": eleve.id, "interne": REMARQUE_INTERNE }),
        )
        .await;
    }
}
