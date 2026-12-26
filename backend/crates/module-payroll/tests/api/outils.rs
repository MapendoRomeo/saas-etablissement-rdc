//! Établissement d'essai : trois personnes distinctes pour créer, approuver et
//! verser, et des employés posés directement en base (autre module).

use axum::http::StatusCode;
use chrono::{Datelike, Months, NaiveDate};
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use uuid::Uuid;

pub const CYCLES: &str = "/api/v1/payroll/runs";
pub const RUBRIQUES: &str = "/api/v1/payroll/components";
pub const AVANCES: &str = "/api/v1/payroll/advances";
pub const MES_FICHES: &str = "/api/v1/payroll/me/payslips";
pub const VARIABLES: &str = "/api/v1/payroll/variables";
/// Ce que dit la banque ; l'employé ne doit jamais le lire.
pub const MOTIF_BANCAIRE: &str = "Compte bancaire clôturé";

/// Contrôle à l'œil : `PAIE_APERCU=<dossier>` y dépose le PDF.
pub fn garder_apercu(nom: &str, pdf: &[u8]) {
    if let Some(dossier) = std::env::var_os("PAIE_APERCU") {
        std::fs::write(std::path::Path::new(&dossier).join(nom), pdf).expect("aperçu");
    }
}

pub struct Paie {
    pub banc: Banc,
    /// Crée et calcule.
    pub comptable: Compte,
    /// Approuve, sans `salary.read`.
    pub directeur: Compte,
    /// Verse : une autre comptable.
    pub payeuse: Compte,
    /// Dernier mois civil écoulé : les tests ne dépendent pas de la date.
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub mode: Uuid,
    pub type_contrat: Uuid,
}

impl Paie {
    pub async fn nouvelle() -> Self {
        let banc = Banc::nouveau(module_payroll::routes().merge(module_document::routes())).await;
        let comptable = banc.compte("COMPTABLE").await;
        let directeur = banc.compte("DIRECTEUR").await;
        let payeuse = banc.compte("COMPTABLE").await;
        let jour: NaiveDate =
            sqlx::query_scalar("SELECT (now() AT TIME ZONE 'Africa/Kinshasa')::date")
                .fetch_one(&banc.admin)
                .await
                .expect("date");
        let mois = jour.with_day(1).expect("premier du mois");
        let (mode, type_contrat) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO payment_methods (id, tenant_id, code, name, kind)
             VALUES ($1, $2, 'VIR', 'Virement bancaire', 'transfer')",
        )
        .bind(mode)
        .bind(banc.tenant)
        .execute(&banc.admin)
        .await
        .expect("mode de paiement");
        sqlx::query(
            "INSERT INTO contract_types (id, tenant_id, code, name)
             VALUES ($1, $2, 'CDI', 'Durée indéterminée')",
        )
        .bind(type_contrat)
        .bind(banc.tenant)
        .execute(&banc.admin)
        .await
        .expect("type de contrat");
        Self {
            debut: mois - Months::new(1),
            fin: mois.pred_opt().expect("veille"),
            banc,
            comptable,
            directeur,
            payeuse,
            mode,
            type_contrat,
        }
    }

    pub fn jours(&self) -> i64 {
        (self.fin - self.debut).num_days() + 1
    }

    pub async fn employe(&self, nom: &str, prenom: &str, compte: Option<Uuid>) -> Uuid {
        let personne = self.banc.personne(nom, prenom, compte).await;
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO employees
                 (id, tenant_id, person_id, employee_number, function_title, hire_date)
             VALUES ($1, $2, $3, $4, 'Enseignant', DATE '2024-09-02')",
        )
        .bind(id)
        .bind(self.banc.tenant)
        .bind(personne)
        .bind(&id.simple().to_string()[20..])
        .execute(&self.banc.admin)
        .await
        .expect("employé");
        id
    }

    pub async fn contrat_date(
        &self,
        employe: Uuid,
        (debut, fin): (NaiveDate, Option<NaiveDate>),
        salaire: i64,
        devise: &str,
        statut: &str,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO contracts
                 (id, tenant_id, employee_id, contract_type_id, start_date, end_date,
                  base_salary_minor, currency, status, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(self.banc.tenant)
        .bind(employe)
        .bind(self.type_contrat)
        .bind(debut)
        .bind(fin)
        .bind(salaire)
        .bind(devise)
        .bind(statut)
        .bind(self.banc.directeur.user_id)
        .execute(&self.banc.admin)
        .await
        .expect("contrat");
        id
    }

    /// Contrat actif bien avant la période.
    pub async fn contrat(&self, employe: Uuid, salaire: i64, devise: &str) -> Uuid {
        let debut = self.debut - Months::new(12);
        self.contrat_date(employe, (debut, None), salaire, devise, "active")
            .await
    }

    /// Employé sous contrat en dollars, sans compte.
    pub async fn salarie(&self, nom: &str, salaire: i64) -> (Uuid, Uuid) {
        let employe = self.employe(nom, "Essai", None).await;
        (employe, self.contrat(employe, salaire, "USD").await)
    }

    /// Écriture d'un compte qui a confirmé son identité.
    pub async fn poster(&self, chemin: &str, compte: &Compte, corps: Value) -> (StatusCode, Value) {
        let confirmation = self.banc.confirmation(compte);
        self.banc
            .appeler_avec(
                "POST",
                chemin,
                compte,
                Some(corps),
                &[("X-Step-Up-Token", &confirmation)],
            )
            .await
    }

    pub async fn lire(&self, chemin: &str, compte: &Compte) -> (StatusCode, Value) {
        self.banc.appeler("GET", chemin, compte, None).await
    }

    /// Lecture réussie par la comptable.
    pub async fn voir(&self, chemin: &str) -> Value {
        let (statut, corps) = self.lire(chemin, &self.comptable).await;
        assert_eq!(statut, StatusCode::OK, "{chemin} : {corps}");
        corps
    }

    pub async fn rubrique(&self, corps: Value) -> Uuid {
        let (statut, corps) = self.poster(RUBRIQUES, &self.comptable, corps).await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        uuid(&corps["id"])
    }

    /// Rubrique en pourcentage, rattachée au contrat depuis son début.
    pub async fn pourcentage(&self, contrat: Uuid, code: &str, nature: &str, taux: &str) -> Uuid {
        let id = self
            .rubrique(json!({
                "code": code, "name": format!("Rubrique {code}"), "kind": nature,
                "calculation_type": "percentage", "default_percentage": taux,
            }))
            .await;
        self.rattacher(contrat, json!({ "component_id": id })).await;
        id
    }

    pub async fn rattacher(&self, contrat: Uuid, mut corps: Value) -> Value {
        if corps["effective_from"].is_null() {
            corps["effective_from"] = json!(self.debut - Months::new(6));
        }
        if corps["reason"].is_null() {
            corps["reason"] = json!("Règle de l'école");
        }
        let chemin = format!("/api/v1/payroll/contracts/{contrat}/components");
        let (statut, corps) = self.poster(&chemin, &self.comptable, corps).await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        corps
    }

    /// Avance demandée par la comptable et approuvée par la direction.
    pub async fn avance(&self, employe: Uuid, montant: i64) -> Uuid {
        let (statut, corps) = self
            .poster(
                AVANCES,
                &self.comptable,
                json!({
                    "employee_id": employe, "amount_minor": montant, "currency": "USD",
                    "request_date": self.debut, "reason": "Soins de santé",
                }),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        let id = uuid(&corps["id"]);
        let chemin = format!("{AVANCES}/{id}/approve");
        let (statut, corps) = self.poster(&chemin, &self.directeur, json!({})).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        id
    }

    pub async fn reste(&self, avance: Uuid) -> (i64, String) {
        sqlx::query_as("SELECT remaining_minor, status FROM employee_advances WHERE id = $1")
            .bind(avance)
            .fetch_one(&self.banc.admin)
            .await
            .expect("avance")
    }

    pub async fn taux(&self, valeur: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO exchange_rates
                 (id, tenant_id, from_currency, to_currency, rate, effective_at, source, status,
                  entered_by, validated_by, validated_at)
             VALUES ($1, $2, 'USD', 'CDF', $3::numeric, now() - interval '1 day', 'Essai',
                     'validated', $4, $4, now())",
        )
        .bind(id)
        .bind(self.banc.tenant)
        .bind(valeur)
        .bind(self.banc.directeur.user_id)
        .execute(&self.banc.admin)
        .await
        .expect("taux");
        id
    }

    pub fn mois(&self) -> Value {
        json!({ "period_start": self.debut, "period_end": self.fin })
    }

    /// « 2026-11 » : mois des absences et des heures.
    pub fn mois_saisi(&self) -> String {
        self.debut.format("%Y-%m").to_string()
    }

    /// Absence ou quantité du mois ; un autre `month` peut être donné.
    pub async fn saisie(&self, mut corps: Value) -> (StatusCode, Value) {
        if corps["month"].is_null() {
            corps["month"] = json!(self.mois_saisi());
        }
        let cle = Uuid::now_v7().to_string();
        self.saisie_par(&self.comptable, corps, &cle).await
    }

    pub async fn saisie_par(
        &self,
        compte: &Compte,
        corps: Value,
        cle: &str,
    ) -> (StatusCode, Value) {
        let entetes = [("Idempotency-Key", cle)];
        self.banc
            .appeler_avec("POST", VARIABLES, compte, Some(corps), &entetes)
            .await
    }

    pub async fn saisir(&self, corps: Value) -> Value {
        let (statut, corps) = self.saisie(corps).await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        corps
    }

    /// Comptable dont le rôle ne vaut que pour une classe.
    pub async fn comptable_limitee(&self) -> Compte {
        let compte = self.banc.compte("COMPTABLE").await;
        sqlx::query(
            "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
             SELECT gen_random_uuid(), tenant_id, id, 'class', $3
             FROM membership_role_assignments WHERE tenant_id = $1 AND membership_id = $2",
        )
        .bind(self.banc.tenant)
        .bind(compte.membership_id)
        .bind(self.banc.ecole().await.classe_a)
        .execute(&self.banc.admin)
        .await
        .expect("portée");
        compte
    }

    pub async fn cycle(&self) -> Uuid {
        let (statut, corps) = self.poster(CYCLES, &self.comptable, self.mois()).await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        uuid(&corps["id"])
    }

    pub async fn calculer(&self, cycle: Uuid) -> Value {
        self.calculer_avec(cycle, json!({})).await
    }

    pub async fn calculer_avec(&self, cycle: Uuid, corps: Value) -> Value {
        let chemin = format!("{CYCLES}/{cycle}/calculate");
        let (statut, corps) = self.poster(&chemin, &self.comptable, corps).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    }

    pub async fn version(&self, cycle: Uuid) -> i64 {
        sqlx::query_scalar("SELECT version FROM payroll_runs WHERE id = $1")
            .bind(cycle)
            .fetch_one(&self.banc.admin)
            .await
            .expect("version")
    }

    pub async fn approuver_par(&self, cycle: Uuid, compte: &Compte) -> (StatusCode, Value) {
        let corps = json!({ "version": self.version(cycle).await });
        self.poster(&format!("{CYCLES}/{cycle}/approve"), compte, corps)
            .await
    }

    pub async fn approuver(&self, cycle: Uuid) -> Value {
        let (statut, corps) = self.approuver_par(cycle, &self.directeur).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    }

    pub async fn verser_par(&self, cycle: Uuid, compte: &Compte, cle: &str) -> (StatusCode, Value) {
        let corps = self.versement(cycle).await;
        self.verser_avec(cycle, compte, corps, cle).await
    }

    pub async fn versement(&self, cycle: Uuid) -> Value {
        json!({
            "version": self.version(cycle).await, "payment_method_id": self.mode,
            "reference": "VIR-2026-0042",
        })
    }

    pub async fn verser_avec(
        &self,
        cycle: Uuid,
        compte: &Compte,
        corps: Value,
        cle: &str,
    ) -> (StatusCode, Value) {
        self.banc
            .appeler_avec(
                "POST",
                &format!("{CYCLES}/{cycle}/pay"),
                compte,
                Some(corps),
                &[
                    ("Idempotency-Key", cle),
                    ("X-Step-Up-Token", &self.banc.confirmation(compte)),
                ],
            )
            .await
    }

    pub async fn verser(&self, cycle: Uuid) -> Value {
        let cle = Uuid::now_v7().to_string();
        let (statut, corps) = self.verser_par(cycle, &self.payeuse, &cle).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    }

    /// Verse le cycle, sauf ces paies dont la banque refuse le virement.
    pub async fn verser_sauf(&self, cycle: Uuid, refusees: &[Uuid]) -> Value {
        let mut corps = self.versement(cycle).await;
        corps["failures"] = refusees
            .iter()
            .map(|paie| json!({ "item_id": paie, "reason": MOTIF_BANCAIRE }))
            .collect();
        let cle = Uuid::now_v7().to_string();
        let (statut, corps) = self.verser_avec(cycle, &self.payeuse, corps, &cle).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    }

    /// `action` : « payment » verse la fiche, « payment/fail » signale un retour.
    pub async fn sur_la_fiche(
        &self,
        fiche: Uuid,
        action: &str,
        compte: &Compte,
        corps: Value,
        cle: &str,
    ) -> (StatusCode, Value) {
        self.banc
            .appeler_avec(
                "POST",
                &format!("/api/v1/payroll/payslips/{fiche}/{action}"),
                compte,
                Some(corps),
                &[
                    ("Idempotency-Key", cle),
                    ("X-Step-Up-Token", &self.banc.confirmation(compte)),
                ],
            )
            .await
    }

    pub async fn verser_fiche(&self, fiche: Uuid) -> Value {
        let corps = json!({ "payment_method_id": self.mode, "reference": "VIR-2026-0043" });
        let cle = Uuid::now_v7().to_string();
        let (statut, corps) = self
            .sur_la_fiche(fiche, "payment", &self.payeuse, corps, &cle)
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        corps
    }

    pub async fn signaler_retour(&self, fiche: Uuid) -> Value {
        let cle = Uuid::now_v7().to_string();
        let motif = json!({ "reason": MOTIF_BANCAIRE });
        let (statut, corps) = self
            .sur_la_fiche(fiche, "payment/fail", &self.payeuse, motif, &cle)
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    }

    /// Fiches du cycle, dans l'ordre alphabétique des employés.
    pub async fn fiches(&self, cycle: Uuid) -> Vec<Uuid> {
        let lignes = self.lignes(cycle).await;
        lignes
            .iter()
            .map(|ligne| uuid(&ligne["payslip"]["id"]))
            .collect()
    }

    /// Annulation demandée par la comptable : rend le cycle inverse.
    pub async fn demander_annulation(&self, cycle: Uuid) -> Uuid {
        let chemin = format!("{CYCLES}/{cycle}/cancel");
        let motif = json!({ "reason": "Primes du mois erronées" });
        let (statut, corps) = self.poster(&chemin, &self.comptable, motif).await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        uuid(&corps["id"])
    }

    /// Demandée par la comptable, approuvée par la direction.
    pub async fn annuler(&self, cycle: Uuid) -> Uuid {
        let inverse = self.demander_annulation(cycle).await;
        assert_eq!(self.approuver(inverse).await["status"], "applied");
        inverse
    }

    /// Cycle créé, calculé, approuvé et versé.
    pub async fn cycle_verse(&self) -> Uuid {
        let cycle = self.cycle().await;
        self.calculer(cycle).await;
        self.approuver(cycle).await;
        self.verser(cycle).await;
        cycle
    }

    /// Lignes du cycle, dans l'ordre alphabétique des employés.
    pub async fn lignes(&self, cycle: Uuid) -> Vec<Value> {
        let corps = self
            .voir(&format!("{CYCLES}/{cycle}/items?page_size=100"))
            .await;
        corps["items"].as_array().expect("lignes").clone()
    }
}

pub fn uuid(valeur: &Value) -> Uuid {
    valeur
        .as_str()
        .and_then(|texte| texte.parse().ok())
        .unwrap_or_else(|| panic!("identifiant attendu : {valeur}"))
}

pub fn codes(cycle: &Value, severite: &str) -> Vec<String> {
    cycle["findings"]
        .as_array()
        .expect("constats")
        .iter()
        .filter(|constat| constat["severity"] == severite)
        .map(|constat| constat["code"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// Chemins des champs `*_minor` renseignés : doit être vide sans `salary.read`.
pub fn montants_visibles(valeur: &Value) -> Vec<String> {
    match valeur {
        Value::Object(champs) => champs
            .iter()
            .flat_map(|(cle, contenu)| {
                if cle.ends_with("_minor") && !contenu.is_null() {
                    vec![format!("{cle} = {contenu}")]
                } else {
                    montants_visibles(contenu)
                }
            })
            .collect(),
        Value::Array(elements) => elements.iter().flat_map(montants_visibles).collect(),
        _ => Vec::new(),
    }
}
