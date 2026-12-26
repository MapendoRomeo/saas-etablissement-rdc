//! Banc d'essai des modules métier (tests d'intégration uniquement).
//!
//! ```ignore
//! let banc = Banc::nouveau(module_finance::routes()).await;
//! let ecole = banc.ecole().await;
//! let comptable = banc.compte("COMPTABLE").await;
//! let (statut, corps) = banc.appeler("GET", "/api/v1/finance/fees", &comptable, None).await;
//! ```
//!
//! Chaque banc crée son propre établissement : les tests d'une même base
//! tournent en parallèle sans se voir. Exige `DATABASE_URL` (rôle propriétaire).
//! Chaque réponse est comparée à la documentation de l'API (`banc/contrat.rs`).

mod contrat;

use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use kernel::TenantId;
use serde_json::Value;
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tokio::sync::OnceCell;
use tower::ServiceExt;
use uuid::Uuid;

use crate::garde_fous::GardeFous;
use crate::mail::{TransportCapture, TransportEmail};
use crate::metrics::Metrics;
use crate::state::{AppState, AuthConfig, ReadinessConfig};

const MOT_DE_PASSE_APP_RW: &str = "app_rw_test_password";
static PREPARATION: OnceCell<()> = OnceCell::const_new();

/// Fait passer par [`contrat`] les réponses d'une application de test. Un test
/// tourne dans un fil à son nom ; `main` est un programme : le serveur compilé
/// avec les tests, ou une mesure de vitesse (`benches/`), que la CI lance aussi.
pub(crate) fn observer(app: Router) -> Router {
    if std::thread::current().name() == Some("main") {
        return app;
    }
    app.layer(axum::middleware::from_fn(contrat::observer))
}

/// Compte de test avec une session ouverte.
#[derive(Debug, Clone)]
pub struct Compte {
    pub user_id: Uuid,
    pub membership_id: Uuid,
    pub email: String,
    /// Valeur de l'en-tête `Authorization`.
    pub jeton: String,
}

#[derive(Debug, Clone)]
pub struct EleveTest {
    pub id: Uuid,
    pub personne: Uuid,
    pub inscription: Uuid,
    pub nom: String,
}

/// Jeu scolaire cohérent : année active en deux semestres de deux périodes,
/// une section du secondaire, deux classes, trois cours par classe, six
/// élèves, deux enseignants, un parent et un compte élève.
#[derive(Debug, Clone)]
pub struct Ecole {
    pub annee: Uuid,
    pub semestres: [Uuid; 2],
    /// P1 et P2 (semestre 1) ouvertes, P3 et P4 planifiées.
    pub periodes: [Uuid; 4],
    pub niveau: Uuid,
    pub cycle: Uuid,
    pub grade: Uuid,
    pub section: Uuid,
    pub classe_a: Uuid,
    pub classe_b: Uuid,
    /// Mathématiques (coef. 2), Français (1), Informatique (1,5, optionnel).
    pub matieres: [Uuid; 3],
    pub offres: [Uuid; 3],
    pub cours_a: [Uuid; 3],
    pub cours_b: [Uuid; 3],
    pub eleves_a: Vec<EleveTest>,
    pub eleves_b: Vec<EleveTest>,
    /// Enseigne Mathématiques et Français en classe A.
    pub enseignant: Compte,
    pub enseignant_id: Uuid,
    /// Titulaire de la classe B et enseignant d'Informatique en classe A.
    pub enseignant_b: Compte,
    pub enseignant_b_id: Uuid,
    /// Parent vérifié de `eleves_a[0]` ; lien NON vérifié avec `eleves_a[1]`.
    pub parent: Compte,
    pub tuteur_id: Uuid,
    /// Compte de l'élève `eleves_a[0]`.
    pub eleve: Compte,
}

pub struct Banc {
    /// Connexion propriétaire : préparation et vérifications en base.
    pub admin: PgPool,
    pub etat: AppState,
    pub app: Router,
    pub emails: Arc<TransportCapture>,
    pub tenant: Uuid,
    /// Propriétaire de l'établissement : toutes les permissions.
    pub directeur: Compte,
}

impl Banc {
    pub async fn nouveau(modules: Router<AppState>) -> Self {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL requis par le banc d'essai");
        let admin = PgPoolOptions::new()
            .max_connections(3)
            .connect(&url)
            .await
            .expect("connexion propriétaire");
        PREPARATION
            .get_or_init(|| async {
                let _garde = crate::test_support::verrouiller_provisionnement().await;
                let dossier = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
                Migrator::new(dossier)
                    .await
                    .expect("lecture des migrations")
                    .run(&admin)
                    .await
                    .expect("application des migrations");
                sqlx::query("ALTER ROLE app_rw WITH LOGIN PASSWORD 'app_rw_test_password'")
                    .execute(&admin)
                    .await
                    .expect("mot de passe de test de app_rw");
            })
            .await;
        let app_rw = PgPoolOptions::new()
            .max_connections(4)
            .connect_with(
                PgConnectOptions::from_str(&url)
                    .expect("DATABASE_URL invalide")
                    .username("app_rw")
                    .password(MOT_DE_PASSE_APP_RW),
            )
            .await
            .expect("connexion app_rw");
        let emails = Arc::new(TransportCapture::default());
        let mailer: Arc<dyn TransportEmail> = emails.clone();
        let etat = AppState {
            tenant_db: TenantDb::new(app_rw),
            readiness: ReadinessConfig::default(),
            metrics: Arc::new(Metrics::default()),
            mailer,
            auth: AuthConfig::pour_tests_avec_cle_mfa(),
            garde_fous: Arc::new(GardeFous::pour_tests()),
        };
        let app = crate::composer(etat.clone(), modules);
        let tenant = creer_tenant(&admin).await;
        let directeur = creer_compte(&admin, &etat, tenant, true, None).await;
        Self {
            admin,
            etat,
            app,
            emails,
            tenant,
            directeur,
        }
    }

    /// Nouveau membre actif portant un rôle système.
    pub async fn compte(&self, role: &str) -> Compte {
        creer_compte(
            &self.admin,
            &self.etat,
            self.tenant,
            false,
            Some((role, self.directeur.user_id)),
        )
        .await
    }

    /// Membre actif dont le rôle système ne vaut que pour une classe.
    pub async fn compte_limite(&self, role: &str, classe: Uuid) -> Compte {
        let compte = self.compte(role).await;
        sqlx::query(
            "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
             SELECT gen_random_uuid(), tenant_id, id, 'class', $2
             FROM membership_role_assignments WHERE membership_id = $1",
        )
        .bind(compte.membership_id)
        .bind(classe)
        .execute(&self.admin)
        .await
        .expect("portée");
        compte
    }

    /// Membre actif sans aucun rôle.
    pub async fn compte_sans_role(&self) -> Compte {
        creer_compte(&self.admin, &self.etat, self.tenant, false, None).await
    }

    /// Propriétaire d'un AUTRE établissement, pour les tests d'isolation.
    pub async fn autre_etablissement(&self) -> (Uuid, Compte) {
        let tenant = creer_tenant(&self.admin).await;
        let compte = creer_compte(&self.admin, &self.etat, tenant, true, None).await;
        (tenant, compte)
    }

    /// Jeton d'une identité que ce compte vient de confirmer (`X-Step-Up-Token`).
    pub fn confirmation(&self, compte: &Compte) -> String {
        let maintenant = crate::session::maintenant_unix();
        let secret = self.etat.auth.secret();
        let acces = compte.jeton.strip_prefix("Bearer ").expect("jeton d'accès");
        let session = iam::verify_access_token(secret, acces, maintenant).expect("session");
        iam::sign_step_up_token(
            secret,
            &iam::StepUpClaims {
                sub: session.sub,
                sid: session.sid,
                tenant_id: session.tenant_id,
                par_code: false,
                jti: Uuid::now_v7(),
                iat: maintenant,
                exp: maintenant + 300,
            },
        )
    }

    pub async fn appeler(
        &self,
        methode: &str,
        chemin: &str,
        compte: &Compte,
        corps: Option<Value>,
    ) -> (StatusCode, Value) {
        self.appeler_avec(methode, chemin, compte, corps, &[]).await
    }

    /// Variante avec en-têtes supplémentaires (`Idempotency-Key`…).
    pub async fn appeler_avec(
        &self,
        methode: &str,
        chemin: &str,
        compte: &Compte,
        corps: Option<Value>,
        entetes: &[(&str, &str)],
    ) -> (StatusCode, Value) {
        let (statut, _, octets) = self
            .appeler_brut(methode, chemin, Some(compte), corps, entetes)
            .await;
        let valeur = if octets.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&octets).unwrap_or_else(|_| {
                panic!("réponse non JSON : {}", String::from_utf8_lossy(&octets))
            })
        };
        (statut, valeur)
    }

    /// Réponse brute : PDF, CSV, ou appel sans session (`compte: None`).
    pub async fn appeler_brut(
        &self,
        methode: &str,
        chemin: &str,
        compte: Option<&Compte>,
        corps: Option<Value>,
        entetes: &[(&str, &str)],
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut requete = Request::builder().method(methode).uri(chemin);
        if let Some(compte) = compte {
            requete = requete.header(header::AUTHORIZATION, &compte.jeton);
        }
        for (nom, valeur) in entetes {
            requete = requete.header(*nom, *valeur);
        }
        let corps = match corps {
            Some(valeur) => {
                requete = requete.header(header::CONTENT_TYPE, "application/json");
                Body::from(valeur.to_string())
            }
            None => Body::empty(),
        };
        let reponse = self
            .app
            .clone()
            .oneshot(requete.body(corps).expect("requête"))
            .await
            .expect("réponse");
        let (statut, entetes) = (reponse.status(), reponse.headers().clone());
        let octets = axum::body::to_bytes(reponse.into_body(), usize::MAX)
            .await
            .expect("corps");
        (statut, entetes, octets.to_vec())
    }

    /// Contrôle la pagination d'une liste (US-25-01) et en rend tous les
    /// éléments : cent au plus par page, total exact même après la dernière, et
    /// aucun élément perdu ni répété d'une page à l'autre.
    pub async fn parcourir(&self, chemin: &str, compte: &Compte, total: usize) -> Vec<Value> {
        let lire = async |page: &str| {
            let lien = if chemin.contains('?') { '&' } else { '?' };
            let adresse = format!("{chemin}{lien}{page}");
            let (statut, corps) = self.appeler("GET", &adresse, compte, None).await;
            assert_eq!(statut, StatusCode::OK, "{adresse} : {corps}");
            assert_eq!(corps["total"], total, "{adresse}");
            let elements = corps["items"].as_array().expect("items").clone();
            (elements, corps["page_size"].as_i64())
        };
        let (premiers, taille) = lire("page=1").await;
        assert_eq!((premiers.len(), taille), (total.min(100), Some(100)));
        assert_eq!(lire("page_size=1000").await, (premiers.clone(), taille));
        assert_eq!(lire("page=9999").await.0, Vec::<Value>::new());
        let mut elements = Vec::new();
        for page in 1..=total.div_ceil(40) {
            elements.extend(lire(&format!("page={page}&page_size=40")).await.0);
        }
        assert_eq!(elements.len(), total, "{chemin}");
        assert_eq!(elements[..premiers.len()], premiers, "ordre instable");
        let distincts: std::collections::HashSet<String> =
            elements.iter().map(Value::to_string).collect();
        assert_eq!(distincts.len(), total, "élément répété : {chemin}");
        elements
    }

    /// Nombre d'événements d'audit d'une action dans l'établissement du banc.
    pub async fn audits(&self, action: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE tenant_id = $1 AND action = $2")
            .bind(self.tenant)
            .bind(action)
            .fetch_one(&self.admin)
            .await
            .expect("lecture de l'audit")
    }

    /// Notifications d'un type reçues par ce compte dans l'établissement du
    /// banc, de la plus ancienne à la plus récente : `(texte, lien, données)`.
    pub async fn notifications(
        &self,
        compte: &Compte,
        type_code: &str,
    ) -> Vec<(String, Option<String>, Value)> {
        sqlx::query_as(
            "SELECT title || ' ' || body, link, data FROM notifications
             WHERE tenant_id = $1 AND recipient_user_id = $2 AND notification_type = $3
             ORDER BY created_at, id",
        )
        .bind(self.tenant)
        .bind(compte.user_id)
        .bind(type_code)
        .fetch_all(&self.admin)
        .await
        .expect("lecture des notifications")
    }

    /// Crée une personne et la rattache éventuellement à un compte.
    pub async fn personne(&self, nom: &str, prenom: &str, compte: Option<Uuid>) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO persons (id, tenant_id, user_id, last_name, first_name, search_name)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(self.tenant)
        .bind(compte)
        .bind(nom)
        .bind(prenom)
        .bind(format!("{nom} {prenom}").to_lowercase())
        .execute(&self.admin)
        .await
        .expect("personne");
        id
    }

    async fn inserer(&self, sql: &'static str, id: Uuid, refs: &[Uuid], textes: &[&str]) {
        let mut requete = sqlx::query(sql).bind(id).bind(self.tenant);
        for reference in refs {
            requete = requete.bind(*reference);
        }
        for texte in textes {
            requete = requete.bind(*texte);
        }
        requete
            .execute(&self.admin)
            .await
            .unwrap_or_else(|err| panic!("jeu scolaire : {err} — {sql}"));
    }

    /// Date du jour dans le fuseau de l'établissement, décalée de quelques jours.
    pub async fn jour(&self, decalage: i64) -> chrono::NaiveDate {
        let jour: chrono::NaiveDate = sqlx::query_scalar(
            "SELECT (now() AT TIME ZONE timezone)::date FROM tenants WHERE id = $1",
        )
        .bind(self.tenant)
        .fetch_one(&self.admin)
        .await
        .expect("date du jour");
        jour + chrono::TimeDelta::days(decalage)
    }

    /// Fait remplacer un enseignant dans un cours, ou comme titulaire si `cours` est vide,
    /// du premier au dernier jour, comptés depuis aujourd'hui.
    pub async fn remplacer(
        &self,
        (classe, cours): (Uuid, Option<Uuid>),
        remplace: Uuid,
        remplacant: Uuid,
        (premier, dernier): (i64, i64),
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO assignment_replacements
                 (id, tenant_id, academic_year_id, class_id, class_subject_id, replaced_id,
                  substitute_id, start_date, end_date, reason, created_by)
             SELECT $1, $2, c.academic_year_id, c.id, $4, $5, $6, $7, $8, 'Formation', $9
             FROM classes c WHERE c.tenant_id = $2 AND c.id = $3",
        )
        .bind(id)
        .bind(self.tenant)
        .bind(classe)
        .bind(cours)
        .bind(remplace)
        .bind(remplacant)
        .bind(self.jour(premier).await)
        .bind(self.jour(dernier).await)
        .bind(self.directeur.user_id)
        .execute(&self.admin)
        .await
        .expect("remplacement");
        id
    }

    /// Enseignant employé, avec son compte et son profil.
    pub async fn enseignant(&self, nom: &str, prenom: &str, code: &str) -> (Compte, Uuid) {
        let compte = self.compte("ENSEIGNANT").await;
        let personne = self.personne(nom, prenom, Some(compte.user_id)).await;
        let (employe, enseignant) = (Uuid::now_v7(), Uuid::now_v7());
        self.inserer(
            "INSERT INTO employees (id, tenant_id, person_id, employee_number, function_title, hire_date)
             VALUES ($1, $2, $3, $4, 'Enseignant', DATE '2024-09-02')",
            employe,
            &[personne],
            &[code],
        )
        .await;
        self.inserer(
            "INSERT INTO teachers (id, tenant_id, person_id, employee_id, code, teacher_type)
             VALUES ($1, $2, $3, $4, $5, 'secondary')",
            enseignant,
            &[personne, employe],
            &[code],
        )
        .await;
        (compte, enseignant)
    }

    async fn eleves(&self, annee: Uuid, classe: Uuid, noms: &[(&str, &str)]) -> Vec<EleveTest> {
        let mut eleves = Vec::new();
        for (nom, prenom) in noms {
            let personne = self.personne(nom, prenom, None).await;
            let (id, inscription) = (Uuid::now_v7(), Uuid::now_v7());
            let numero = id.simple().to_string();
            self.inserer(
                "INSERT INTO students (id, tenant_id, person_id, matricule)
                 VALUES ($1, $2, $3, $4)",
                id,
                &[personne],
                &[&numero[20..]],
            )
            .await;
            self.inserer(
                "INSERT INTO enrollments
                     (id, tenant_id, academic_year_id, student_id, class_id, created_by, number,
                      enrollment_date)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, DATE '2026-09-07')",
                inscription,
                &[annee, id, classe, self.directeur.user_id],
                &[&numero],
            )
            .await;
            self.inserer(
                "INSERT INTO enrollment_class_history
                     (id, tenant_id, enrollment_id, class_id, changed_by, start_date)
                 VALUES ($1, $2, $3, $4, $5, DATE '2026-09-07')",
                Uuid::now_v7(),
                &[inscription, classe, self.directeur.user_id],
                &[],
            )
            .await;
            eleves.push(EleveTest {
                id,
                personne,
                inscription,
                nom: format!("{nom} {prenom}"),
            });
        }
        eleves
    }

    /// Crée le jeu scolaire de référence dans l'établissement du banc.
    pub async fn ecole(&self) -> Ecole {
        let ids = || Uuid::now_v7();
        let auteur = self.directeur.user_id;
        let annee = ids();
        self.inserer(
            "INSERT INTO academic_years (id, tenant_id, name, start_date, end_date, status)
             VALUES ($1, $2, '2026-2027', DATE '2026-09-07', DATE '2027-07-02', 'active')",
            annee,
            &[],
            &[],
        )
        .await;
        let semestres = [ids(), ids()];
        let periodes = [ids(), ids(), ids(), ids()];
        for (id, numero, sql) in [
            (
                semestres[0],
                "1",
                "INSERT INTO academic_periods (id, tenant_id, academic_year_id, name, sequence, period_type, start_date, end_date, status) VALUES ($1, $2, $3, 'Semestre ' || $4, $4::int, 'semester', DATE '2026-09-07', DATE '2027-01-30', 'open')",
            ),
            (
                semestres[1],
                "2",
                "INSERT INTO academic_periods (id, tenant_id, academic_year_id, name, sequence, period_type, start_date, end_date, status) VALUES ($1, $2, $3, 'Semestre ' || $4, $4::int, 'semester', DATE '2027-02-01', DATE '2027-07-02', 'planned')",
            ),
        ] {
            self.inserer(sql, id, &[annee], &[numero]).await;
        }
        for (rang, (debut, fin, statut)) in [
            ("2026-09-07", "2026-11-07", "open"),
            ("2026-11-08", "2027-01-30", "open"),
            ("2027-02-01", "2027-04-10", "planned"),
            ("2027-04-11", "2027-07-02", "planned"),
        ]
        .into_iter()
        .enumerate()
        {
            let numero = (rang + 1).to_string();
            self.inserer(
                "INSERT INTO academic_periods
                     (id, tenant_id, academic_year_id, parent_period_id, name, sequence,
                      period_type, start_date, end_date, status)
                 VALUES ($1, $2, $3, $4, 'Période ' || $5, $5::int, 'term', $6::date, $7::date, $8)",
                periodes[rang],
                &[annee, semestres[rang / 2]],
                &[&numero, debut, fin, statut],
            )
            .await;
        }
        let niveau: Uuid = sqlx::query_scalar(
            "SELECT id FROM tenant_education_levels
             WHERE tenant_id = $1 AND level_code = 'secondaire'",
        )
        .bind(self.tenant)
        .fetch_one(&self.admin)
        .await
        .expect("niveau secondaire");
        let (cycle, grade, section) = (ids(), ids(), ids());
        self.inserer(
            "INSERT INTO cycles (id, tenant_id, education_level_id, code, name)
             VALUES ($1, $2, $3, 'LONG', 'Cycle long')",
            cycle,
            &[niveau],
            &[],
        )
        .await;
        self.inserer(
            "INSERT INTO grades (id, tenant_id, cycle_id, code, name, requires_section)
             VALUES ($1, $2, $3, 'S1', '1re année secondaire', true)",
            grade,
            &[cycle],
            &[],
        )
        .await;
        self.inserer(
            "INSERT INTO sections (id, tenant_id, education_level_id, code, name)
             VALUES ($1, $2, $3, 'ELEC', 'Électronique')",
            section,
            &[niveau],
            &[],
        )
        .await;
        self.inserer(
            "INSERT INTO grade_sections (id, tenant_id, grade_id, section_id)
             VALUES ($1, $2, $3, $4)",
            ids(),
            &[grade, section],
            &[],
        )
        .await;
        let (classe_a, classe_b) = (ids(), ids());
        for (classe, parallele) in [(classe_a, "A"), (classe_b, "B")] {
            self.inserer(
                "INSERT INTO classes
                     (id, tenant_id, academic_year_id, grade_id, section_id, parallel_code,
                      display_name, capacity)
                 VALUES ($1, $2, $3, $4, $5, $6, '1re Électronique ' || $6, 40)",
                classe,
                &[annee, grade, section],
                &[parallele],
            )
            .await;
        }
        let (matieres, offres) = ([ids(), ids(), ids()], [ids(), ids(), ids()]);
        let (cours_a, cours_b) = ([ids(), ids(), ids()], [ids(), ids(), ids()]);
        for (rang, (code, nom, coefficient, optionnel)) in [
            ("MATH", "Mathématiques", "2", "false"),
            ("FR", "Français", "1", "false"),
            ("INFO", "Informatique", "1.5", "true"),
        ]
        .into_iter()
        .enumerate()
        {
            self.inserer(
                "INSERT INTO subjects (id, tenant_id, code, name, default_coefficient)
                 VALUES ($1, $2, $3, $4, $5::numeric)",
                matieres[rang],
                &[],
                &[code, nom, coefficient],
            )
            .await;
            self.inserer(
                "INSERT INTO subject_offerings
                     (id, tenant_id, academic_year_id, grade_id, section_id, subject_id, coefficient,
                      weekly_hours)
                 VALUES ($1, $2, $3, $4, $5, $6, $7::numeric, 4)",
                offres[rang],
                &[annee, grade, section, matieres[rang]],
                &[coefficient],
            )
            .await;
            for (cours, classe) in [(cours_a[rang], classe_a), (cours_b[rang], classe_b)] {
                self.inserer(
                    "INSERT INTO class_subjects
                         (id, tenant_id, class_id, subject_offering_id, is_optional)
                     VALUES ($1, $2, $3, $4, $5::boolean)",
                    cours,
                    &[classe, offres[rang]],
                    &[optionnel],
                )
                .await;
            }
        }
        let eleves_a = self
            .eleves(
                annee,
                classe_a,
                &[
                    ("Kabila", "Aline"),
                    ("Mbuyi", "Benoît"),
                    ("Ilunga", "Chantal"),
                    ("Tshibangu", "David"),
                ],
            )
            .await;
        let eleves_b = self
            .eleves(
                annee,
                classe_b,
                &[("Lukusa", "Esther"), ("Mutombo", "Fabrice")],
            )
            .await;
        let (enseignant, enseignant_id) = self.enseignant("Kalala", "Grâce", "ENS-A").await;
        let (enseignant_b, enseignant_b_id) = self.enseignant("Ngoy", "Henri", "ENS-B").await;
        for (cours, professeur) in [
            (cours_a[0], enseignant_id),
            (cours_a[1], enseignant_id),
            (cours_a[2], enseignant_b_id),
        ] {
            self.inserer(
                "INSERT INTO teaching_assignments
                     (id, tenant_id, academic_year_id, class_subject_id, teacher_id, created_by,
                      start_date)
                 VALUES ($1, $2, $3, $4, $5, $6, DATE '2026-09-07')",
                ids(),
                &[annee, cours, professeur, auteur],
                &[],
            )
            .await;
        }
        self.inserer(
            "INSERT INTO homeroom_assignments
                 (id, tenant_id, academic_year_id, class_id, teacher_id, created_by, start_date)
             VALUES ($1, $2, $3, $4, $5, $6, DATE '2026-09-07')",
            ids(),
            &[annee, classe_b, enseignant_b_id, auteur],
            &[],
        )
        .await;
        let parent = self.compte("PARENT").await;
        let personne = self.personne("Kabila", "Irène", Some(parent.user_id)).await;
        let tuteur_id = ids();
        self.inserer(
            "INSERT INTO guardians (id, tenant_id, person_id) VALUES ($1, $2, $3)",
            tuteur_id,
            &[personne],
            &[],
        )
        .await;
        self.inserer(
            "INSERT INTO guardian_students
                 (id, tenant_id, guardian_id, student_id, verified_by, relationship_type, is_primary,
                  verified_at)
             VALUES ($1, $2, $3, $4, $5, 'mother', true, now())",
            ids(),
            &[tuteur_id, eleves_a[0].id, auteur],
            &[],
        )
        .await;
        self.inserer(
            "INSERT INTO guardian_students (id, tenant_id, guardian_id, student_id, relationship_type)
             VALUES ($1, $2, $3, $4, 'other')",
            ids(),
            &[tuteur_id, eleves_a[1].id],
            &[],
        )
        .await;
        let eleve = self.compte("ELEVE").await;
        self.inserer(
            "UPDATE persons SET user_id = $3 WHERE id = $1 AND tenant_id = $2",
            eleves_a[0].personne,
            &[eleve.user_id],
            &[],
        )
        .await;
        Ecole {
            annee,
            semestres,
            periodes,
            niveau,
            cycle,
            grade,
            section,
            classe_a,
            classe_b,
            matieres,
            offres,
            cours_a,
            cours_b,
            eleves_a,
            eleves_b,
            enseignant,
            enseignant_id,
            enseignant_b,
            enseignant_b_id,
            parent,
            tuteur_id,
            eleve,
        }
    }
}

async fn creer_tenant(admin: &PgPool) -> Uuid {
    let tenant = TenantId::new().as_uuid();
    sqlx::query(
        "INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, 'École du banc', 'active')",
    )
    .bind(tenant)
    .bind(format!("banc-{}", tenant.simple()))
    .execute(admin)
    .await
    .expect("établissement");
    sqlx::query(
        "INSERT INTO tenant_education_levels (id, tenant_id, level_code)
         SELECT gen_random_uuid(), $1, unnest(ARRAY['maternelle', 'primaire', 'secondaire'])",
    )
    .bind(tenant)
    .execute(admin)
    .await
    .expect("niveaux");
    tenant
}

async fn creer_compte(
    admin: &PgPool,
    etat: &AppState,
    tenant: Uuid,
    proprietaire: bool,
    role: Option<(&str, Uuid)>,
) -> Compte {
    let (user_id, membership_id) = (Uuid::now_v7(), Uuid::now_v7());
    let email = format!("banc-{}@example.rdc", user_id.simple());
    // La session est ouverte directement : ce mot de passe n'est pas utilisable.
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, '!', 'active')",
    )
    .bind(user_id)
    .bind(&email)
    .execute(admin)
    .await
    .expect("compte");
    sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status, is_owner, joined_at)
         VALUES ($1, $2, $3, 'active', $4, now())",
    )
    .bind(membership_id)
    .bind(tenant)
    .bind(user_id)
    .bind(proprietaire)
    .execute(admin)
    .await
    .expect("appartenance");
    if let Some((role, auteur)) = role {
        sqlx::query(
            "INSERT INTO membership_role_assignments
                 (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
             VALUES ($1, $2, $3, 'system', $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(tenant)
        .bind(membership_id)
        .bind(role)
        .bind(auteur)
        .execute(admin)
        .await
        .expect("rôle");
    }
    let jetons =
        crate::session::creer_session(etat, user_id, tenant, membership_id, None, Some("test"))
            .await
            .unwrap_or_else(|_| panic!("session refusée"));
    Compte {
        user_id,
        membership_id,
        email,
        jeton: format!("Bearer {}", jetons.access_token),
    }
}

/// Textes imprimés dans un PDF produit par `edition`, dans l'ordre d'écriture :
/// ce que lit la personne qui le reçoit. Les textes d'essai restent en Latin-1.
pub fn textes_du_pdf(pdf: &[u8]) -> Vec<String> {
    let position = |contenu: &[u8], motif: &[u8]| {
        contenu
            .windows(motif.len())
            .position(|fenetre| fenetre == motif)
    };
    let mut textes = Vec::new();
    let mut reste = pdf;
    while let Some(debut) = position(reste, b"\nstream\n") {
        let suite = &reste[debut + 8..];
        let fin = position(suite, b"\nendstream").expect("flux fermé");
        if let Ok(page) = miniz_oxide::inflate::decompress_to_vec_zlib(&suite[..fin]) {
            textes.extend(
                page.split(|octet| *octet == b'\n')
                    .filter_map(|ligne| ligne.strip_suffix(b" Tj"))
                    .map(texte_affiche),
            );
        }
        reste = &suite[fin..];
    }
    textes
}

/// Opérande d'un affichage : `(texte)` ou `<hexadécimal>`.
fn texte_affiche(operande: &[u8]) -> String {
    let contenu = &operande[1..operande.len() - 1];
    if operande.starts_with(b"<") {
        return contenu
            .chunks(2)
            .filter_map(|paire| u8::from_str_radix(std::str::from_utf8(paire).ok()?, 16).ok())
            .map(char::from)
            .collect();
    }
    let sans_echappement = contenu.iter().filter(|octet| **octet != b'\\');
    sans_echappement.map(|octet| char::from(*octet)).collect()
}

/// Feuilles d'un classeur Excel produit par `edition`, dans leur ordre : leur nom,
/// puis leurs lignes telles qu'elles sont écrites (titre, rappel des filtres,
/// en-tête, contenu, totaux). Une cellule absente est vide ; une date est son
/// numéro de jour.
pub fn feuilles_du_classeur(classeur: &[u8]) -> Vec<(String, Vec<Vec<String>>)> {
    let fichiers: std::collections::HashMap<String, String> = fichiers_de_l_archive(classeur)
        .into_iter()
        .map(|(nom, contenu)| (nom, String::from_utf8(contenu).expect("texte UTF-8")))
        .collect();
    let entre = |texte: &str, debut: &str, fin: &str| {
        let (_, suite) = texte.split_once(debut)?;
        suite.split_once(fin).map(|(valeur, _)| texte_xml(valeur))
    };
    let cellules = |ligne: &str| {
        let mut cellules: Vec<String> = Vec::new();
        for cellule in ligne.split("<c r=\"").skip(1) {
            let lettres = cellule.bytes().take_while(u8::is_ascii_uppercase);
            let colonne = lettres.fold(0, |rang, l| rang * 26 + usize::from(l - b'A') + 1);
            cellules.resize(colonne, String::new());
            cellules[colonne - 1] = entre(cellule, "<v>", "</v>")
                .or_else(|| entre(cellule, "\"preserve\">", "</t>"))
                .unwrap_or_default();
        }
        cellules
    };
    let noms = fichiers["xl/workbook.xml"]
        .split("<sheet name=\"")
        .skip(1)
        .filter_map(|suite| suite.split_once('"'));
    noms.enumerate()
        .map(|(rang, (nom, _))| {
            let feuille = &fichiers[&format!("xl/worksheets/sheet{}.xml", rang + 1)];
            let lignes = feuille.split("<row ").skip(1).map(cellules).collect();
            (texte_xml(nom), lignes)
        })
        .collect()
}

/// Fichiers d'une archive ZIP écrite par `edition`, lus l'un après l'autre : compressés,
/// ou rangés tels quels.
pub fn fichiers_de_l_archive(archive: &[u8]) -> std::collections::HashMap<String, Vec<u8>> {
    let nombre = |octets: &[u8]| {
        let chiffres = octets.iter().rev();
        chiffres.fold(0, |somme, octet| somme << 8 | usize::from(*octet))
    };
    let mut fichiers = std::collections::HashMap::new();
    let mut reste = archive;
    while reste.starts_with(b"PK\x03\x04") {
        let (taille, nom) = (nombre(&reste[18..22]), nombre(&reste[26..28]));
        let debut = 30 + nom + nombre(&reste[28..30]);
        let range = &reste[debut..debut + taille];
        let contenu = match nombre(&reste[8..10]) {
            0 => range.to_vec(),
            _ => miniz_oxide::inflate::decompress_to_vec(range).expect("fichier compressé"),
        };
        fichiers.insert(
            String::from_utf8_lossy(&reste[30..30 + nom]).into_owned(),
            contenu,
        );
        reste = &reste[debut + taille..];
    }
    fichiers
}

fn texte_xml(texte: &str) -> String {
    let texte = texte.replace("&lt;", "<").replace("&gt;", ">");
    texte.replace("&quot;", "\"").replace("&amp;", "&")
}
