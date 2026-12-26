//! La copie des données d'une école (FR-SAAS-005, FR-SBS-006, BR-TEN-05, BR-SBS-05,
//! NFR-020) : complète, lisible, sans secret ni donnée d'ailleurs, remise à son seul
//! propriétaire, que l'école soit ouverte ou fermée.

#[allow(dead_code)]
#[path = "../../module-document/tests/api/faux_services.rs"]
mod faux_services;

use std::collections::{BTreeSet, HashMap};
use std::future::poll_fn;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, HttpBody};
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use faux_services::FauxS3;
use kernel::TenantId;
use module_document::analyse::{Demande, Issue};
use module_document::stockage::Stockage;
use module_reporting::arriere_plan::Fichiers;
use module_reporting::ecole::inventaire::{DOSSIERS, Sort, TABLES, est_ecartee, titre};
use module_reporting::ecole::requete::{self, est_exportee};
use module_reporting::ecole::{Bornes, EVENEMENT_COPIE, abandonner, effacer_echues, traiter_avec};
use module_reporting::routes_avec;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use socle::banc::{Banc, Compte, Ecole, fichiers_de_l_archive};
use sqlx::AssertSqlSafe;
use tenant_db::isolation::MODULES_EXPOSES;
use tenant_db::storage::StorageConfig;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

const ROUTE: &str = "/api/v1/school/data-exports";
const INVENTAIRE: &str = include_str!("../../../../docs/security/isolation-coverage.md");
const SECRET: &str = "NE-DOIT-JAMAIS-SORTIR";

struct Atelier {
    banc: Banc,
    ecole: Ecole,
    s3: FauxS3,
    fichiers: Fichiers,
}

fn stockage(config: StorageConfig) -> Fichiers {
    Some(Arc::new(Stockage::nouveau(config).expect("client")))
}

/// Stockage configuré, mais que personne ne sert.
fn stockage_en_panne() -> Fichiers {
    stockage(
        StorageConfig::nouveau(
            "http://127.0.0.1:1",
            "us-east-1",
            "documents-test",
            "acces-de-test",
            "secret-de-test-non-reel",
        )
        .expect("configuration"),
    )
}

/// Lit l'adresse signée comme le ferait un navigateur, sans session.
async fn suivre(url: &str) -> (String, Vec<u8>) {
    let (hote, chemin) = url
        .strip_prefix("http://")
        .and_then(|reste| reste.split_once('/'))
        .expect("URL");
    let mut flux = tokio::net::TcpStream::connect(hote)
        .await
        .expect("connexion");
    let requete = format!("GET /{chemin} HTTP/1.1\r\nHost: {hote}\r\nConnection: close\r\n\r\n");
    flux.write_all(requete.as_bytes()).await.expect("envoi");
    let mut reponse = Vec::new();
    flux.read_to_end(&mut reponse).await.expect("réponse");
    let fin = reponse
        .windows(4)
        .position(|fenetre| fenetre == b"\r\n\r\n")
        .expect("en-têtes");
    let corps = reponse.split_off(fin + 4);
    (String::from_utf8(reponse).expect("en-têtes"), corps)
}

/// Un tableau de la copie : son en-tête, puis ses lignes par nom de colonne.
struct Tableau {
    entete: Vec<String>,
    lignes: Vec<HashMap<String, String>>,
}

fn champs(ligne: &str) -> Vec<String> {
    let (mut champs, mut champ, mut cite) = (Vec::new(), String::new(), false);
    let mut lettres = ligne.chars().peekable();
    while let Some(c) = lettres.next() {
        match c {
            '"' if cite && lettres.peek() == Some(&'"') => {
                champ.push('"');
                lettres.next();
            }
            '"' => cite = !cite,
            ';' if !cite => champs.push(std::mem::take(&mut champ)),
            _ => champ.push(c),
        }
    }
    champs.push(champ);
    champs
}

fn tableau(fichiers: &HashMap<String, Vec<u8>>, chemin: &str) -> Tableau {
    let octets = fichiers
        .get(chemin)
        .unwrap_or_else(|| panic!("{chemin} absent de {:?}", fichiers.keys()));
    let texte = std::str::from_utf8(octets).expect("UTF-8");
    let texte = texte.strip_prefix('\u{FEFF}').expect("marque UTF-8");
    let mut lignes = texte.split("\r\n").filter(|ligne| !ligne.is_empty());
    let entete = champs(lignes.next().expect("en-tête"));
    let lignes = lignes
        .map(|ligne| {
            let valeurs = champs(ligne);
            assert_eq!(valeurs.len(), entete.len(), "{chemin} : {ligne}");
            entete.iter().cloned().zip(valeurs).collect()
        })
        .collect();
    Tableau { entete, lignes }
}

/// Avec `COPIE_A_LIRE=<dossier>`, garde la copie pour l'ouvrir comme une école le ferait.
fn garder(fichiers: &HashMap<String, Vec<u8>>) {
    let Ok(dossier) = std::env::var("COPIE_A_LIRE") else {
        return;
    };
    for (nom, contenu) in fichiers {
        let chemin = std::path::Path::new(&dossier).join(nom);
        std::fs::create_dir_all(chemin.parent().expect("dossier")).expect("dossier");
        std::fs::write(chemin, contenu).expect("fichier");
    }
}

impl Atelier {
    async fn nouveau() -> Self {
        let s3 = FauxS3::demarrer().await;
        let fichiers = stockage(s3.config.clone());
        let banc = Banc::nouveau(routes_avec(fichiers.clone())).await;
        let ecole = banc.ecole().await;
        Self {
            banc,
            ecole,
            s3,
            fichiers,
        }
    }

    async fn sql(&self, requete: &'static str, references: &[Uuid]) {
        let mut preparee = sqlx::query(requete).bind(self.banc.tenant);
        for reference in references {
            preparee = preparee.bind(*reference);
        }
        preparee
            .execute(&self.banc.admin)
            .await
            .unwrap_or_else(|err| panic!("préparation : {err}\n{requete}"));
    }

    /// Dépose un document disponible, et son fichier si `contenu` est donné.
    async fn document(&self, titre: &str, contenu: Option<&[u8]>) -> Uuid {
        let id = Uuid::now_v7();
        let chemin = format!("documents/2026/{id}.pdf");
        sqlx::query(
            "INSERT INTO documents
                 (id, tenant_id, owner_type, owner_id, category, title, original_filename,
                  mime_type, size_bytes, storage_path, uploaded_by, status, scan_result,
                  scanned_at, checksum_sha256, access_level)
             VALUES ($1, $2, 'student', $3, 'school_record', $4, 'piece.pdf', 'application/pdf',
                     10, $5, $6, 'available', 'clean', now(), 'essai', 'staff')",
        )
        .bind(id)
        .bind(self.banc.tenant)
        .bind(self.ecole.eleves_a[0].id)
        .bind(titre)
        .bind(&chemin)
        .bind(self.banc.directeur.user_id)
        .execute(&self.banc.admin)
        .await
        .expect("document");
        if let (Some(contenu), Some(stockage)) = (contenu, &self.fichiers) {
            stockage
                .ecrire(
                    TenantId::from_uuid(self.banc.tenant),
                    &chemin,
                    contenu.to_vec(),
                    "application/pdf",
                    "attachment",
                )
                .await
                .expect("fichier");
        }
        id
    }

    async fn photo(&self, eleve: Uuid, contenu: &[u8]) {
        sqlx::query(
            "INSERT INTO student_photos (id, tenant_id, student_id, content, sha256, side, uploaded_by)
             VALUES (gen_random_uuid(), $1, $2, $3, repeat('a', 64), 256, $4)",
        )
        .bind(self.banc.tenant)
        .bind(eleve)
        .bind(contenu)
        .bind(self.banc.directeur.user_id)
        .execute(&self.banc.admin)
        .await
        .expect("photo");
    }

    async fn demander(&self, compte: &Compte, documents: bool) -> Uuid {
        let preuve = self.banc.confirmation(compte);
        let (statut, corps) = self
            .banc
            .appeler_avec(
                "POST",
                ROUTE,
                compte,
                Some(json!({ "documents": documents })),
                &[("X-Step-Up-Token", &preuve)],
            )
            .await;
        assert_eq!(statut, StatusCode::ACCEPTED, "{corps}");
        assert_eq!(corps["status"], "queued");
        corps["id"].as_str().expect("id").parse().expect("UUID")
    }

    /// Joue un événement comme le worker.
    async fn etape(&self, id: Uuid, bornes: Bornes, fichiers: &Fichiers) -> Result<Issue, String> {
        let payload = json!({ "export_id": id });
        let demande = Demande {
            event_id: Uuid::now_v7(),
            event_type: EVENEMENT_COPIE,
            tenant_id: self.banc.tenant,
            payload: &payload,
        };
        traiter_avec(&self.banc.etat, fichiers, &demande, bornes).await
    }

    async fn preparer(&self, id: Uuid) {
        assert_eq!(
            self.etape(id, Bornes::default(), &self.fichiers).await,
            Ok(Issue::Termine)
        );
    }

    async fn suivi(&self, compte: &Compte, id: Uuid) -> Value {
        let (statut, corps) = self.banc.appeler("GET", ROUTE, compte, None).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        trouver(&corps, id)
    }

    async fn telecharger(&self, compte: &Compte, id: Uuid, numero: i64) -> (StatusCode, Value) {
        let preuve = self.banc.confirmation(compte);
        self.banc
            .appeler_avec(
                "GET",
                &format!("{ROUTE}/{id}/files/{numero}/download"),
                compte,
                None,
                &[("X-Step-Up-Token", &preuve)],
            )
            .await
    }

    /// Tous les fichiers de la copie, réunis comme sur le poste de qui la reçoit.
    async fn ouvrir(&self, compte: &Compte, id: Uuid) -> HashMap<String, Vec<u8>> {
        let suivi = self.suivi(compte, id).await;
        assert_eq!(suivi["status"], "completed", "{suivi}");
        let mut tout = HashMap::new();
        for fichier in suivi["files"].as_array().expect("fichiers") {
            let numero = fichier["sequence"].as_i64().expect("numéro");
            let (statut, corps) = self.telecharger(compte, id, numero).await;
            assert_eq!(statut, StatusCode::OK, "{corps}");
            let (entetes, octets) = suivre(corps["url"].as_str().expect("adresse")).await;
            assert!(entetes.starts_with("HTTP/1.1 200"), "{entetes}");
            assert!(entetes.contains("application/zip"), "{entetes}");
            assert_eq!(octets.len() as i64, fichier["size_bytes"]);
            for (nom, contenu) in fichiers_de_l_archive(&octets) {
                assert!(
                    tout.insert(nom.clone(), contenu).is_none(),
                    "{nom} en double"
                );
            }
        }
        tout
    }

    async fn etat(&self, id: Uuid) -> (String, i32, Option<String>) {
        sqlx::query_as("SELECT status, attempts, error FROM school_exports WHERE id = $1")
            .bind(id)
            .fetch_one(&self.banc.admin)
            .await
            .expect("copie")
    }

    async fn passer(&self, statut: &str) {
        sqlx::query("UPDATE tenants SET status = $2 WHERE id = $1")
            .bind(self.banc.tenant)
            .bind(statut)
            .execute(&self.banc.admin)
            .await
            .expect("état de l'école");
    }

    /// Le porteur d'un ticket de sortie, comme la connexion le remet.
    async fn muni_d_un_ticket(&self, compte: &Compte) -> Compte {
        let empreinte: String = sqlx::query_scalar("SELECT iam_empreinte_mot_de_passe($1)")
            .bind(compte.user_id)
            .fetch_one(&self.banc.admin)
            .await
            .expect("empreinte");
        let maintenant = socle::session::maintenant_unix();
        let ticket = iam::sign_school_exit_ticket(
            self.banc.etat.auth.secret(),
            &iam::SchoolExitClaims {
                sub: compte.user_id,
                empreinte,
                iat: maintenant,
                exp: maintenant + 60,
            },
        );
        Compte {
            jeton: format!("Bearer {ticket}"),
            ..compte.clone()
        }
    }

    /// Compte de la plateforme, avec sa session dans une autre école.
    async fn plateforme(&self, role: &str) -> (Uuid, Compte) {
        let (tenant, compte) = self.banc.autre_etablissement().await;
        sqlx::query("INSERT INTO global_role_assignments (user_id, role_code) VALUES ($1, $2)")
            .bind(compte.user_id)
            .bind(role)
            .execute(&self.banc.admin)
            .await
            .expect("rôle de la plateforme");
        (tenant, compte)
    }
}

fn trouver(corps: &Value, id: Uuid) -> Value {
    corps["items"]
        .as_array()
        .expect("copies")
        .iter()
        .find(|copie| copie["id"] == json!(id))
        .cloned()
        .unwrap_or(Value::Null)
}

/// Tables d'école de `docs/security/isolation-coverage.md`.
fn tables_isolees() -> BTreeSet<&'static str> {
    let entre_accents = |cellule: &'static str| {
        cellule
            .trim()
            .strip_prefix('`')
            .and_then(|texte| texte.strip_suffix('`'))
    };
    INVENTAIRE
        .lines()
        .filter_map(|ligne| {
            let mut cellules = ligne.strip_prefix('|')?.split('|');
            let (code, table) = (
                entre_accents(cellules.next()?)?,
                entre_accents(cellules.next()?)?,
            );
            (code.contains('.') && !table.contains(' ')).then_some(table)
        })
        .collect()
}

#[test]
fn chaque_table_d_ecole_est_copiee_ou_ecartee_avec_sa_raison() {
    let isolees = tables_isolees();
    assert!(isolees.len() > 100, "inventaire illisible : {isolees:?}");
    let declarees: BTreeSet<&str> = MODULES_EXPOSES.iter().map(|module| module.table).collect();
    assert_eq!(isolees, declarees, "les deux inventaires d'isolation");
    let copie: BTreeSet<&str> = TABLES.iter().map(|(table, _)| *table).collect();
    assert_eq!(copie.len(), TABLES.len(), "table inscrite deux fois");
    let oubliees: Vec<_> = isolees.difference(&copie).collect();
    assert!(
        oubliees.is_empty(),
        "à inscrire dans module-reporting/src/ecole/inventaire.rs, exportées ou écartées avec une \
         raison : {oubliees:?}"
    );
    let disparues: Vec<_> = copie.difference(&isolees).collect();
    assert!(disparues.is_empty(), "tables inconnues : {disparues:?}");

    let mut chemins = BTreeSet::new();
    for (table, sort) in TABLES {
        match sort {
            Sort::Exportee(dossier, fichier, titre) => {
                assert!(DOSSIERS.iter().any(|(nom, _)| nom == dossier), "{table}");
                assert!(
                    chemins.insert((dossier, fichier)),
                    "{table} : fichier déjà pris"
                );
                assert!(!titre.is_empty(), "{table}");
            }
            Sort::Ecartee(raison) => assert!(raison.len() > 20, "{table} : raison trop courte"),
        }
    }
}

/// Une école ordinaire, pour composer les requêtes sans données.
fn ecole_vide() -> requete::Ecole {
    requete::Ecole {
        id: Uuid::now_v7(),
        nom: "École".to_string(),
        statut: "active".to_string(),
        devise: "USD".to_string(),
        fuseau: "Africa/Kinshasa".to_string(),
        avec_documents: true,
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_colonne_a_un_titre_francais_ou_une_raison_et_se_lit() {
    let atelier = Atelier::nouveau().await;
    let mut conn = atelier.banc.admin.acquire().await.expect("connexion");
    let structure = requete::structure(&mut conn).await.expect("structure");
    let ecole = ecole_vide();
    let mut manques = Vec::new();
    for (table, sort) in TABLES {
        let Sort::Exportee(..) = sort else { continue };
        let base = structure
            .get(*table)
            .unwrap_or_else(|| panic!("{table} n'existe pas"));
        let colonnes = requete::colonnes(table, &structure, &ecole);
        let titres: BTreeSet<&str> = colonnes.iter().map(|c| c.titre.as_str()).collect();
        assert_eq!(
            titres.len(),
            colonnes.len(),
            "{table} : deux colonnes de même titre"
        );
        for colonne in base {
            let nom = colonne.nom.as_str();
            if !est_exportee(table, nom) && !est_ecartee(nom) {
                manques.push(format!("{table}.{nom} : ni titre français, ni raison"));
            }
            // Écartée par son nom, `content` n'est qu'une image : un texte se perdrait.
            if nom == "content" && !est_exportee(table, nom) && colonne.type_sql != "bytea" {
                manques.push(format!(
                    "{table}.{nom} : un texte écarté sans qu'on le voie"
                ));
            }
            if est_exportee(table, nom)
                && ["token", "password", "secret"]
                    .iter()
                    .any(|mot| nom.contains(mot))
            {
                manques.push(format!("{table}.{nom} : un secret ne sort pas"));
            }
            // Sans clé étrangère, un identifiant sortirait brut là où un nom est attendu.
            if colonne.type_sql == "uuid"
                && colonne.cible.is_none()
                && est_exportee(table, nom)
                && !["id", "verification_code"].contains(&nom)
                && !titre(table, nom).is_some_and(|titre| titre.ends_with("(identifiant)"))
            {
                manques.push(format!(
                    "{table}.{nom} : ce qu'il désigne n'est pas déclaré"
                ));
            }
            if let Some(cible) = &colonne.cible
                && est_exportee(table, nom)
                && nom != "person_id"
                && !colonnes.iter().any(|c| {
                    c.sql.contains(&format!("FROM {cible} x"))
                        && c.sql.contains(&format!("t.{nom}"))
                })
                && cible != "users"
            {
                manques.push(format!(
                    "{table}.{nom} : ce que désigne {cible} n'est pas écrit"
                ));
            }
            if nom.ends_with("_minor")
                && est_exportee(table, nom)
                && !base.iter().any(|c| c.nom == "currency")
                && !colonnes
                    .iter()
                    .any(|c| c.titre.starts_with("Devise") || c.sql == "t.base_currency")
            {
                manques.push(format!("{table}.{nom} : devise inconnue"));
            }
        }
        // La requête se compose et s'exécute, même sur une école vide.
        let sql = requete::lecture(table, &colonnes, &structure, &ecole);
        sqlx::query(AssertSqlSafe(sql.clone()))
            .fetch_all(&mut *conn)
            .await
            .unwrap_or_else(|erreur| panic!("{table} : {erreur}\n{sql}"));
    }
    assert!(
        manques.is_empty(),
        "à trancher dans module-reporting/src/ecole/inventaire.rs :\n{}",
        manques.join("\n")
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_ecole_se_copie_en_entier_lisible_sans_secret_ni_donnee_d_ailleurs() {
    let atelier = Atelier::nouveau().await;
    let (banc, ecole) = (&atelier.banc, &atelier.ecole);
    let directeur = &banc.directeur;
    let eleve = &ecole.eleves_a[0];
    // Un nom piégé, une information médicale, deux devises, une note.
    atelier
        .sql(
            "UPDATE persons SET last_name = '=2+2', birth_date = DATE '2012-03-05', gender = 'F'
             WHERE tenant_id = $1 AND id = $2",
            &[eleve.personne],
        )
        .await;
    atelier
        .sql(
            "INSERT INTO student_medical_info (id, tenant_id, student_id, blood_type, allergies,
                                               updated_by)
             VALUES (gen_random_uuid(), $1, $2, 'O+', 'Arachide; pollen', $3)",
            &[eleve.id, directeur.user_id],
        )
        .await;
    let (especes, taux) = (Uuid::now_v7(), Uuid::now_v7());
    atelier
        .sql(
            "INSERT INTO exchange_rates (tenant_id, id, from_currency, to_currency, rate,
                                         effective_at, source, status, entered_by, validated_by,
                                         validated_at)
             VALUES ($1, $2, 'USD', 'CDF', 2800, now() - interval '1 day', 'BCC', 'locked', $3, $3,
                     now())",
            &[taux, directeur.user_id],
        )
        .await;
    atelier
        .sql(
            "INSERT INTO payment_methods (tenant_id, id, code, name, kind)
             VALUES ($1, $2, 'ESP', 'Espèces', 'cash')",
            &[especes],
        )
        .await;
    atelier
        .sql(
            "INSERT INTO payments (tenant_id, id, academic_year_id, number, student_id, payer_name,
                                   amount_minor, currency, payment_method_id, base_currency,
                                   base_amount_minor, cashier_user_id, paid_at, exchange_rate_id)
             SELECT $1, gen_random_uuid(), $2, 'PAY-' || devise, $3, 'Maman', montant, devise, $4,
                    'USD', converti, $5, TIMESTAMPTZ '2026-10-01 23:30:00+00',
                    CASE devise WHEN 'CDF' THEN $6 END
             FROM (VALUES ('USD', 125050, 125050), ('CDF', 2850000, 101786))
                  v (devise, montant, converti)",
            &[ecole.annee, eleve.id, especes, directeur.user_id, taux],
        )
        .await;
    // Des secrets de l'école, et une autre école où la même personne travaille aussi.
    atelier
        .sql(
            "INSERT INTO tenant_invitations (id, tenant_id, email, role_code, token_hash, expires_at,
                                             invited_by)
             VALUES (gen_random_uuid(), $1, 'invitee@example.rdc', 'ENSEIGNANT',
                     encode(sha256('jeton'::bytea), 'hex'), now() + interval '1 day', $2)",
            &[directeur.user_id],
        )
        .await;
    atelier
        .sql(
            "UPDATE tenant_memberships SET invited_by = $2 WHERE tenant_id = $1 AND user_id <> $2",
            &[directeur.user_id],
        )
        .await;
    let (ailleurs, voisin) = banc.autre_etablissement().await;
    sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status, joined_at)
         VALUES (gen_random_uuid(), $1, $2, 'active', now())",
    )
    .bind(ailleurs)
    .bind(ecole.enseignant.user_id)
    .execute(&banc.admin)
    .await
    .expect("seconde école");
    sqlx::query(
        "INSERT INTO persons (id, tenant_id, user_id, last_name, first_name, search_name)
         VALUES (gen_random_uuid(), $1, $2, $3, 'Ailleurs', 'ailleurs')",
    )
    .bind(ailleurs)
    .bind(ecole.enseignant.user_id)
    .bind(SECRET)
    .execute(&banc.admin)
    .await
    .expect("personne d'une autre école");
    sqlx::query("UPDATE users SET password_hash = $2, last_login_at = $3 WHERE id = $1")
        .bind(ecole.enseignant.user_id)
        .bind(SECRET)
        .bind(
            "2001-02-03T04:05:06Z"
                .parse::<chrono::DateTime<chrono::Utc>>()
                .expect("date"),
        )
        .execute(&banc.admin)
        .await
        .expect("mot de passe");
    let contenu = b"%PDF-1.7 le bulletin de l'an dernier";
    let document = atelier
        .document("Bulletin de l'an dernier", Some(contenu))
        .await;
    atelier.document("Fichier perdu", None).await;
    atelier.photo(eleve.id, b"\xFF\xD8\xFFphoto").await;

    // Ce que la copie contiendrait se lit avant de la demander.
    let (_, avant) = banc.appeler("GET", ROUTE, directeur, None).await;
    assert_eq!(avant["contents"]["documents"], 2);
    assert_eq!(avant["contents"]["photos"], 1);
    assert_eq!(
        (&avant["available"], &avant["items"]),
        (&json!(true), &json!([]))
    );

    let id = atelier.demander(directeur, true).await;
    atelier.preparer(id).await;
    let suivi = atelier.suivi(directeur, id).await;
    assert_eq!(
        (&suivi["document_count"], &suivi["missing_count"]),
        (&json!(2), &json!(1))
    );
    let fichiers = atelier.ouvrir(directeur, id).await;
    garder(&fichiers);

    let eleves = tableau(&fichiers, "3-eleves/eleves.csv");
    assert_eq!(
        eleves.entete[..4],
        ["Nom", "Postnom", "Prénom", "Sexe"],
        "les colonnes lisibles d'abord"
    );
    assert_eq!(
        eleves.entete.last().map(String::as_str),
        Some("Catégorie (identifiant)")
    );
    assert_eq!(
        eleves.lignes.len(),
        ecole.eleves_a.len() + ecole.eleves_b.len()
    );
    let ligne = eleves
        .lignes
        .iter()
        .find(|ligne| ligne["Identifiant"] == eleve.id.to_string())
        .expect("élève");
    assert_eq!(ligne["Nom"], "'=2+2", "aucune formule");
    assert_eq!(ligne["Date de naissance"], "05/03/2012");
    assert_eq!((&*ligne["Sexe"], &*ligne["État"]), ("Féminin", "Actif"));

    let sante = tableau(&fichiers, "3-eleves/sante.csv");
    assert_eq!(sante.lignes[0]["Allergies"], "Arachide; pollen");
    assert_eq!(sante.lignes[0]["Modifié par"], directeur.email);

    let paiements = tableau(&fichiers, "7-finances/paiements.csv");
    let montant = |numero: &str| {
        let paiement = paiements
            .lignes
            .iter()
            .find(|ligne| ligne["Numéro"] == numero)
            .expect("paiement");
        (paiement["Montant"].clone(), paiement["Devise"].clone())
    };
    assert_eq!(montant("PAY-USD"), ("1250,50".into(), "USD".into()));
    assert_eq!(montant("PAY-CDF"), ("2850000".into(), "CDF".into()));
    let paiement = &paiements.lignes[0];
    assert_eq!(
        paiement["Payé le"], "02/10/2026 00:30",
        "à l'heure de l'école"
    );
    assert_eq!(paiement["Mode de paiement"], "Espèces");
    assert!(paiement["Élève"].contains("=2+2"), "{}", paiement["Élève"]);
    assert_eq!(paiement["Élève (identifiant)"], eleve.id.to_string());

    // Un document est joint, son chemin est dans la liste ; un fichier perdu est dit.
    let documents = tableau(&fichiers, "1-ecole/documents.csv");
    let ligne = documents
        .lignes
        .iter()
        .find(|ligne| ligne["Identifiant"] == document.to_string())
        .expect("document");
    let chemin = &ligne["Fichier de l'archive"];
    assert!(
        chemin.starts_with("documents/dossier-scolaire/bulletin-de-l-an-dernier-"),
        "{chemin}"
    );
    assert_eq!(fichiers[chemin.as_str()], contenu);
    assert_eq!(ligne["Catégorie"], "Dossier scolaire");
    // À qui est cette pièce : son nom, pas seulement un identifiant.
    assert_eq!(ligne["Rattaché à"], "Élève");
    assert_eq!(ligne["Lequel"], paiement["Élève"]);
    let absents = fichiers
        .iter()
        .find(|(nom, _)| nom.starts_with("documents-absents"))
        .map(|(_, texte)| String::from_utf8_lossy(texte).into_owned())
        .expect("liste des absents");
    assert!(absents.contains("- Fichier perdu"), "{absents}");
    let photo = tableau(&fichiers, "3-eleves/photos.csv").lignes[0]["Fichier de l'archive"].clone();
    assert_eq!(fichiers[&photo], b"\xFF\xD8\xFFphoto");

    let explication = String::from_utf8_lossy(&fichiers["LISEZ-MOI.txt"]).into_owned();
    for attendu in [
        "COPIE DES DONNÉES DE L'ÉCOLE",
        "informations médicales",
        "eleves.csv : Élèves",
        "Avances sur salaire : rien à copier",
        "CE QUI N'Y EST PAS",
        "Aucun mot de passe",
        "à l'heure de Kinshasa",
        "500 000 lignes",
    ] {
        assert!(
            explication.contains(attendu),
            "{attendu} manque :\n{explication}"
        );
    }
    let journal = tableau(&fichiers, "9-comptes/journal.csv");
    let demande = journal
        .lignes
        .iter()
        .find(|ligne| ligne["Action (code)"] == "school.data_export_requested")
        .expect("demande au journal");
    assert_eq!(demande["Action"], "Copie des données de l'école demandée");
    assert_eq!(demande["Auteur"], directeur.email);
    let relations = tableau(&fichiers, "relations.csv");
    assert!(relations.lignes.iter().any(|ligne| {
        ligne["Tableau"] == "7-finances/paiements.csv"
            && ligne["Colonne"] == "Élève (identifiant)"
            && ligne["Tableau désigné"] == "3-eleves/eleves.csv"
    }));

    let comptes = tableau(&fichiers, "9-comptes/comptes.csv");
    let invite = comptes
        .lignes
        .iter()
        .find(|ligne| ligne["Compte"] == ecole.enseignant.email)
        .expect("compte de l'enseignant");
    assert_eq!(invite["Invité par"], directeur.email);

    // Rien d'une autre école, aucun secret, ni même l'heure d'une connexion faite ailleurs. Un
    // compte s'écrit par son adresse : son identifiant est le même dans toutes ses écoles.
    let interdits = [
        SECRET.to_string(),
        directeur.user_id.to_string(),
        ailleurs.to_string(),
        voisin.email.clone(),
        "03/02/2001".to_string(),
        hex::encode(Sha256::digest(b"jeton")),
        "documents/2026/".to_string(),
    ];
    for (nom, octets) in &fichiers {
        let texte = String::from_utf8_lossy(octets);
        for interdit in &interdits {
            assert!(
                !texte.contains(interdit.as_str()),
                "{interdit} est dans {nom}"
            );
        }
    }
    assert_eq!(banc.audits("school.data_export_requested").await, 1);
    assert_eq!(banc.audits("school.data_exported").await, 1);
    assert_eq!(banc.audits("school.data_export_downloaded").await, 1);
    let recues = banc.notifications(directeur, "school.data_export").await;
    assert_eq!(recues.len(), 1);
    assert_eq!(recues[0].1.as_deref(), Some("/configuration/donnees"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seul_le_proprietaire_identite_confirmee_demande_et_recoit() {
    let atelier = Atelier::nouveau().await;
    let banc = &atelier.banc;
    let directeur = &banc.directeur;
    let nomme = banc.compte("DIRECTEUR").await;
    let corps = || Some(json!({ "documents": false }));

    for methode in ["GET", "POST"] {
        let (statut, refus) = banc.appeler(methode, ROUTE, &nomme, corps()).await;
        assert_eq!(
            (statut, refus["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("OWNER_ONLY"))
        );
    }
    let (statut, refus) = banc.appeler("POST", ROUTE, directeur, corps()).await;
    assert_eq!(
        (statut, refus["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("STEP_UP_REQUIRED"))
    );
    let id = atelier.demander(directeur, false).await;
    // Un second clic n'en lance pas une autre.
    let preuve = banc.confirmation(directeur);
    let (statut, refus) = banc
        .appeler_avec(
            "POST",
            ROUTE,
            directeur,
            corps(),
            &[("X-Step-Up-Token", &preuve)],
        )
        .await;
    assert_eq!(
        (statut, refus["code"].as_str()),
        (StatusCode::CONFLICT, Some("EXPORT_IN_PROGRESS"))
    );
    let (statut, _) = atelier.telecharger(directeur, id, 1).await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "rien n'est encore déposé");
    atelier.preparer(id).await;

    // Prête, elle ne se prend pas non plus avec une session restée ouverte.
    let adresse = format!("{ROUTE}/{id}/files/1/download");
    let (statut, refus) = banc.appeler("GET", &adresse, directeur, None).await;
    assert_eq!(
        (statut, refus["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("STEP_UP_REQUIRED"))
    );
    let (statut, refus) = atelier.telecharger(&nomme, id, 1).await;
    assert_eq!(
        (statut, refus["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("OWNER_ONLY"))
    );
    let (_, voisin) = banc.autre_etablissement().await;
    assert_eq!(
        atelier.telecharger(&voisin, id, 1).await.0,
        StatusCode::NOT_FOUND
    );
    let (statut, corps) = atelier.telecharger(directeur, id, 1).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert!(
        corps["file_name"]
            .as_str()
            .is_some_and(|nom| nom.starts_with("donnees-ecole-du-banc-") && nom.ends_with("-1.zip"))
    );
    // Sans les documents, la liste reste, sans chemin.
    let fichiers = atelier.ouvrir(directeur, id).await;
    assert!(!fichiers.keys().any(|nom| nom.starts_with("documents/")));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_proprietaire_d_une_ecole_fermee_obtient_sa_copie_et_rien_d_autre() {
    let atelier = Atelier::nouveau().await;
    let banc = &atelier.banc;
    let directeur = &banc.directeur;
    let base = format!("/api/v1/closed-schools/{}/data-exports", banc.tenant);
    atelier.passer("archived").await;
    let porteur = atelier.muni_d_un_ticket(directeur).await;

    let (statut, corps) = banc
        .appeler("GET", "/api/v1/closed-schools", &porteur, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["items"][0]["status"], "archived");
    // Le ticket vaut identité confirmée : elle vient de l'être.
    let (statut, corps) = banc
        .appeler("POST", &base, &porteur, Some(json!({ "documents": false })))
        .await;
    assert_eq!(statut, StatusCode::ACCEPTED, "{corps}");
    let id: Uuid = corps["id"].as_str().expect("id").parse().expect("UUID");
    atelier.preparer(id).await;
    let recues = banc.notifications(directeur, "school.data_export").await;
    assert_eq!(recues[0].1.as_deref(), Some("/donnees-ecole"));

    let (_, corps) = banc.appeler("GET", &base, &porteur, None).await;
    assert_eq!(corps["school"]["status"], "archived");
    assert_eq!(trouver(&corps, id)["status"], "completed");
    let adresse = format!("{base}/{id}/files/1/download");
    let (statut, corps) = banc.appeler("GET", &adresse, &porteur, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let (_, octets) = suivre(corps["url"].as_str().expect("adresse")).await;
    let fichiers = fichiers_de_l_archive(&octets);
    assert!(
        String::from_utf8_lossy(&fichiers["LISEZ-MOI.txt"]).contains("École archivée"),
        "l'état de l'école est dit"
    );
    // La porte habituelle reste close, avec ce ticket comme avec l'ancienne session.
    for compte in [&porteur, directeur] {
        let (statut, _) = banc.appeler("GET", ROUTE, compte, None).await;
        assert_eq!(statut, StatusCode::UNAUTHORIZED);
        let (statut, _) = banc
            .appeler("GET", "/api/v1/reports/finance", compte, None)
            .await;
        assert_eq!(statut, StatusCode::UNAUTHORIZED);
    }

    // Connecté dans une autre école, il doit confirmer son identité.
    let (active, _) = banc.autre_etablissement().await;
    let appartenance = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status, joined_at)
         VALUES ($1, $2, $3, 'active', now())",
    )
    .bind(appartenance)
    .bind(active)
    .bind(directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("autre école");
    let session = socle::session::creer_session(
        &banc.etat,
        directeur.user_id,
        active,
        appartenance,
        None,
        Some("test"),
    )
    .await
    .unwrap_or_else(|_| panic!("session refusée"));
    let connecte = Compte {
        jeton: format!("Bearer {}", session.access_token),
        ..directeur.clone()
    };
    let (statut, refus) = banc.appeler("GET", &adresse, &connecte, None).await;
    assert_eq!(
        (statut, refus["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("STEP_UP_REQUIRED"))
    );
    let preuve = banc.confirmation(&connecte);
    let (statut, _) = banc
        .appeler_avec(
            "GET",
            &adresse,
            &connecte,
            None,
            &[("X-Step-Up-Token", &preuve)],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_plateforme_lance_la_copie_sur_demande_sans_jamais_la_recevoir() {
    let atelier = Atelier::nouveau().await;
    let banc = &atelier.banc;
    let (_, agent) = atelier.plateforme("SUPER_ADMIN").await;
    let (_, comptable) = atelier.plateforme("SUPER_COMPTABLE").await;
    let base = format!("/api/v1/platform/tenants/{}/data-exports", banc.tenant);
    let motif = "Lettre du promoteur reçue le 20 décembre 2026";
    let demande = |motif: &str| Some(json!({ "documents": false, "reason": motif }));
    atelier.passer("suspended").await;

    let preuve = banc.confirmation(&comptable);
    let (statut, _) = banc
        .appeler_avec(
            "POST",
            &base,
            &comptable,
            demande(motif),
            &[("X-Step-Up-Token", &preuve)],
        )
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, _) = banc.appeler("GET", &base, &comptable, None).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, refus) = banc.appeler("POST", &base, &agent, demande(motif)).await;
    assert_eq!(
        (statut, refus["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("STEP_UP_REQUIRED"))
    );
    let preuve = banc.confirmation(&agent);
    let entetes = [("X-Step-Up-Token", preuve.as_str())];
    let (statut, refus) = banc
        .appeler_avec("POST", &base, &agent, demande("  court "), &entetes)
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{refus}");
    let (statut, corps) = banc
        .appeler_avec("POST", &base, &agent, demande(motif), &entetes)
        .await;
    assert_eq!(statut, StatusCode::ACCEPTED, "{corps}");
    let id: Uuid = corps["id"].as_str().expect("id").parse().expect("UUID");
    atelier.preparer(id).await;

    // La plateforme sait où elle en est, et rien de plus.
    let (statut, corps) = banc.appeler("GET", &base, &agent, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let copie = trouver(&corps, id);
    assert_eq!(
        (
            &copie["status"],
            &copie["origin"],
            &copie["downloaded"],
            &corps["owners"]
        ),
        (
            &json!("completed"),
            &json!("platform"),
            &json!(false),
            &json!(1)
        )
    );
    for cache in ["files", "row_count", "document_count"] {
        assert_eq!(copie.get(cache), None, "{cache}");
    }
    assert!(!corps.to_string().contains(".zip"), "{corps}");
    for adresse in [
        format!("{base}/{id}/files/1/download"),
        format!(
            "/api/v1/closed-schools/{}/data-exports/{id}/files/1/download",
            banc.tenant
        ),
        format!("{ROUTE}/{id}/files/1/download"),
    ] {
        let (statut, _, _) = banc
            .appeler_brut("GET", &adresse, Some(&agent), None, &entetes)
            .await;
        assert_eq!(statut, StatusCode::NOT_FOUND, "{adresse}");
    }

    // Elle est au propriétaire, prévenu, et le journal de l'école dit qui l'a lancée.
    assert_eq!(
        banc.notifications(&banc.directeur, "school.data_export")
            .await
            .len(),
        1
    );
    assert_eq!(
        banc.notifications(&agent, "school.data_export").await.len(),
        0
    );
    let (acteur, trace): (Uuid, Value) = sqlx::query_as(
        "SELECT actor_user_id, after_data FROM audit_events
         WHERE tenant_id = $1 AND action = $2",
    )
    .bind(banc.tenant)
    .bind("support.data_export_requested")
    .fetch_one(&banc.admin)
    .await
    .expect("journal");
    assert_eq!((acteur, &trace["reason"]), (agent.user_id, &json!(motif)));
    let porteur = atelier.muni_d_un_ticket(&banc.directeur).await;
    let adresse = format!(
        "/api/v1/closed-schools/{}/data-exports/{id}/files/1/download",
        banc.tenant
    );
    let (statut, _) = banc.appeler("GET", &adresse, &porteur, None).await;
    assert_eq!(statut, StatusCode::OK);

    // Une école sans propriétaire n'a personne à qui la remettre.
    let (statut, _) = banc
        .appeler_avec(
            "POST",
            &format!("/api/v1/platform/tenants/{}/data-exports", Uuid::now_v7()),
            &agent,
            demande(motif),
            &entetes,
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    atelier
        .sql(
            "UPDATE tenant_memberships SET is_owner = false WHERE tenant_id = $1",
            &[],
        )
        .await;
    let (statut, refus) = banc
        .appeler_avec("POST", &base, &agent, demande(motif), &entetes)
        .await;
    assert_eq!(
        (statut, refus["code"].as_str()),
        (StatusCode::CONFLICT, Some("NO_OWNER"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_grosse_copie_avance_par_etapes_et_reprend_ou_elle_en_etait() {
    let atelier = Atelier::nouveau().await;
    let banc = &atelier.banc;
    let directeur = &banc.directeur;
    for rang in 0..3 {
        let contenu = format!("contenu {rang}");
        atelier
            .document(&format!("Pièce {rang}"), Some(contenu.as_bytes()))
            .await;
    }
    atelier.photo(atelier.ecole.eleves_a[0].id, b"photo").await;
    let id = atelier.demander(directeur, true).await;
    // Un document par événement, une archive par fichier : le pire découpage possible.
    let bornes = Bornes {
        archive: 1,
        documents: Duration::ZERO,
        ..Bornes::default()
    };
    let mut evenements = 0;
    while atelier.etat(id).await.0 != "completed" {
        evenements += 1;
        assert!(evenements < 12, "la copie n'avance pas");
        if evenements == 2 {
            // Le stockage tombe : l'essai est rendu, puis repris sans rien perdre.
            let echec = atelier.etape(id, bornes, &stockage_en_panne()).await;
            assert!(echec.is_err(), "{echec:?}");
            assert_eq!(atelier.etat(id).await, ("queued".into(), 1, None));
        }
        assert_eq!(
            atelier.etape(id, bornes, &atelier.fichiers).await,
            Ok(Issue::Termine)
        );
        let attendus: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox_events WHERE tenant_id = $1 AND event_type = $2",
        )
        .bind(banc.tenant)
        .bind(EVENEMENT_COPIE)
        .fetch_one(&banc.admin)
        .await
        .expect("événements");
        let fini = atelier.etat(id).await.0 == "completed";
        assert_eq!(attendus, if fini { evenements } else { evenements + 1 });
    }
    assert!(evenements >= 4, "{evenements} événements");
    let suivi = atelier.suivi(directeur, id).await;
    assert_eq!(
        (&suivi["document_count"], &suivi["missing_count"]),
        (&json!(4), &json!(0))
    );
    let archives = suivi["files"].as_array().expect("fichiers");
    assert!(archives.len() > 10, "{} archives", archives.len());
    let numeros: Vec<_> = archives.iter().map(|f| f["sequence"].as_i64()).collect();
    assert_eq!(
        numeros,
        (1..=archives.len() as i64).map(Some).collect::<Vec<_>>()
    );
    // Prendre le premier fichier n'est pas prendre la copie.
    let (statut, _) = atelier.telecharger(directeur, id, 1).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(atelier.suivi(directeur, id).await["downloaded"], false);
    let fichiers = atelier.ouvrir(directeur, id).await;
    assert_eq!(atelier.suivi(directeur, id).await["downloaded"], true);
    let pieces = fichiers
        .iter()
        .filter(|(nom, _)| nom.starts_with("documents/"));
    let mut contenus: Vec<_> = pieces.map(|(_, c)| String::from_utf8_lossy(c)).collect();
    contenus.sort();
    assert_eq!(contenus, ["contenu 0", "contenu 1", "contenu 2"]);
    assert!(fichiers.contains_key("LISEZ-MOI.txt"));
    // Rejouer un événement déjà traité ne change rien.
    atelier.preparer(id).await;
    assert_eq!(banc.audits("school.data_exported").await, 1);
}

/// La lecture des tableaux peut durer plus que le bail de son événement.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_longue_lecture_donne_signe_de_vie_et_s_efface_devant_qui_l_a_reprise() {
    let atelier = Atelier::nouveau().await;
    let admin = &atelier.banc.admin;
    let id = atelier.demander(&atelier.banc.directeur, false).await;
    // Le journal, un des derniers tableaux, est retenu : la copie s'arrête en chemin.
    let mut verrou = admin.begin().await.expect("transaction");
    sqlx::query("LOCK TABLE audit_events IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *verrou)
        .await
        .expect("verrou");
    let bornes = Bornes {
        battement: Duration::ZERO,
        ..Bornes::default()
    };
    let relais = async {
        let vivante = async || -> Option<bool> {
            sqlx::query_scalar(
                "SELECT e.started_at > a.xact_start FROM pg_stat_activity a, school_exports e
                 WHERE a.datname = current_database() AND a.wait_event_type = 'Lock'
                   AND a.query LIKE 'DECLARE c9_comptes_journal %' AND e.id = $1",
            )
            .bind(id)
            .fetch_optional(admin)
            .await
            .expect("activité")
        };
        let mut signe = None;
        for _ in 0..3_000 {
            signe = vivante().await;
            if signe.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(signe, Some(true), "un signe de vie depuis la prise");
        // Son événement repris par un autre worker : il attend au lieu de recommencer.
        assert!(matches!(
            atelier.etape(id, bornes, &atelier.fichiers).await,
            Ok(Issue::Reporte {
                delai_secondes: 60,
                ..
            })
        ));
        // Crue morte et reprise ailleurs, elle se retire sans rien conclure.
        sqlx::query("UPDATE school_exports SET attempts = attempts + 1 WHERE id = $1")
            .bind(id)
            .execute(admin)
            .await
            .expect("reprise");
        verrou.rollback().await.expect("verrou rendu");
    };
    let (issue, ()) = tokio::join!(atelier.etape(id, bornes, &atelier.fichiers), relais);
    assert_eq!(issue, Ok(Issue::Termine));
    assert_eq!(atelier.etat(id).await, ("running".into(), 2, None));
    let recues = atelier
        .banc
        .notifications(&atelier.banc.directeur, "school.data_export")
        .await;
    assert!(recues.is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_copie_impossible_se_dit_et_une_copie_echue_s_efface() {
    let atelier = Atelier::nouveau().await;
    let banc = &atelier.banc;
    let directeur = &banc.directeur;
    let id = atelier.demander(directeur, false).await;
    let panne = stockage_en_panne();
    for essai in 1..=3 {
        let issue = atelier.etape(id, Bornes::default(), &panne).await;
        assert_eq!(issue.is_err(), essai < 3, "essai {essai} : {issue:?}");
    }
    assert_eq!(
        atelier.etat(id).await,
        ("failed".into(), 3, Some("EXPORT_FAILED".into()))
    );
    let recues = banc.notifications(directeur, "school.data_export").await;
    assert!(
        recues[0].0.starts_with("Copie des données non préparée"),
        "{}",
        recues[0].0
    );
    let suivi = atelier.suivi(directeur, id).await;
    assert_eq!(suivi["files"], json!([]));
    assert!(
        suivi["error"]
            .as_str()
            .is_some_and(|raison| raison.contains("plusieurs essais"))
    );
    // Sans stockage configuré, elle attend ; la file qui abandonne le dit aussi.
    let id = atelier.demander(directeur, false).await;
    assert!(matches!(
        atelier.etape(id, Bornes::default(), &None).await,
        Ok(Issue::Reporte {
            delai_secondes: 600,
            ..
        })
    ));
    let payload = json!({ "export_id": id });
    let demande = Demande {
        event_id: Uuid::now_v7(),
        event_type: EVENEMENT_COPIE,
        tenant_id: banc.tenant,
        payload: &payload,
    };
    abandonner(&banc.etat.tenant_db, &demande)
        .await
        .expect("abandon");
    assert_eq!(atelier.etat(id).await.0, "failed");

    let id = atelier.demander(directeur, false).await;
    atelier.preparer(id).await;
    let db = &banc.etat.tenant_db;
    let cles = || -> Vec<(String, usize)> {
        let mut cles: Vec<_> = atelier
            .s3
            .cles()
            .into_iter()
            .map(|cle| {
                let taille = atelier
                    .s3
                    .objet(&cle)
                    .map_or(0, |objet| objet.contenu.len());
                (cle, taille)
            })
            .collect();
        cles.sort();
        cles
    };
    effacer_echues(db, &atelier.fichiers)
        .await
        .expect("entretien");
    assert!(
        cles().iter().any(|(_, taille)| *taille > 0),
        "encore valable"
    );
    let limite: i64 = sqlx::query_scalar(
        "SELECT extract(day FROM expires_at - completed_at)::bigint FROM school_exports WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&banc.admin)
    .await
    .expect("échéance");
    assert_eq!(limite, 7);
    atelier
        .sql(
            "UPDATE school_exports SET expires_at = now() - interval '1 second'
             WHERE tenant_id = $1 AND id = $2",
            &[id],
        )
        .await;
    let (statut, refus) = atelier.telecharger(directeur, id, 1).await;
    assert_eq!(
        (statut, refus["code"].as_str()),
        (StatusCode::CONFLICT, Some("EXPORT_EXPIRED"))
    );
    // L'entretien efface aussi quand l'école a fermé entre-temps.
    atelier.passer("archived").await;
    let effaces = effacer_echues(db, &atelier.fichiers)
        .await
        .expect("entretien");
    assert!(effaces >= 1, "{effaces}");
    assert!(
        cles().iter().all(|(_, taille)| *taille == 0),
        "{:?}",
        cles()
    );
    atelier.passer("active").await;
    assert_eq!(atelier.suivi(directeur, id).await["status"], "expired");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn cinq_copies_par_jour_sans_compter_celles_qui_ont_echoue() {
    let atelier = Atelier::nouveau().await;
    let directeur = &atelier.banc.directeur;
    for conclusion in [
        "UPDATE school_exports SET status = 'failed', error = 'EXPORT_FAILED'
         WHERE tenant_id = $1 AND id = $2",
        "UPDATE school_exports SET status = 'completed', completed_at = now(), expires_at = now()
         WHERE tenant_id = $1 AND id = $2",
    ] {
        for _ in 0..5 {
            let id = atelier.demander(directeur, false).await;
            atelier.sql(conclusion, &[id]).await;
        }
    }
    let preuve = atelier.banc.confirmation(directeur);
    let (statut, refus) = atelier
        .banc
        .appeler_avec(
            "POST",
            ROUTE,
            directeur,
            Some(json!({ "documents": false })),
            &[("X-Step-Up-Token", &preuve)],
        )
        .await;
    assert_eq!(
        (statut, refus["code"].as_str()),
        (StatusCode::CONFLICT, Some("TOO_MANY_EXPORTS"))
    );
}

/// Tailles des archives reçues par [`stockage_a_mesurer`].
type Recus = Arc<Mutex<Vec<usize>>>;

/// Sert à chaque lecture le même document de 200 Ko, et ne garde d'une archive que sa
/// taille : la mémoire mesurée est celle de la copie.
async fn mesurer(State(recus): State<Recus>, requete: Request) -> Body {
    if requete.method() == Method::GET {
        return Body::from(vec![0xA5_u8; 200 * 1024]);
    }
    let mut corps = requete.into_body();
    let mut taille = 0;
    while let Some(morceau) = poll_fn(|cx| Pin::new(&mut corps).poll_frame(cx)).await {
        let morceau = morceau.expect("envoi");
        taille += morceau.data_ref().map_or(0, |octets| octets.len());
    }
    recus.lock().expect("verrou").push(taille);
    Body::empty()
}

async fn stockage_a_mesurer() -> (Fichiers, Recus) {
    let recus = Recus::default();
    let ecoute = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("port");
    let adresse = ecoute.local_addr().expect("adresse");
    let app = Router::new().fallback(mesurer).with_state(recus.clone());
    tokio::spawn(async move { axum::serve(ecoute, app).await });
    let config = StorageConfig::nouveau(
        &format!("http://{adresse}"),
        "us-east-1",
        "documents-test",
        "acces-de-test",
        "secret-de-test-non-reel",
    )
    .expect("configuration");
    (stockage(config), recus)
}

/// À lancer à la main, avec `MESURE_COPIE=1` : deux mille élèves, 720 000 notes, 360 000
/// présences, 100 000 lignes de journal et 2 000 documents de 200 Ko.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn mesure_sur_deux_mille_eleves() {
    if std::env::var("MESURE_COPIE").is_err() {
        return;
    }
    let atelier = Atelier::nouveau().await;
    let ecole = &atelier.ecole;
    let auteur = atelier.banc.directeur.user_id;
    let categorie = Uuid::now_v7();
    atelier
        .sql(
            "INSERT INTO evaluation_categories (id, tenant_id, academic_year_id, code, name, kind,
                                                sequence)
             VALUES ($2, $1, $3, 'MESURE', 'Interrogations', 'continuous', 90)",
            &[categorie, ecole.annee],
        )
        .await;
    for (requete, references) in [
        (
            "INSERT INTO persons (id, tenant_id, last_name, middle_name, first_name, gender,
                                  birth_date, phone, address, search_name)
             SELECT md5($1::text || 'p' || n)::uuid, $1, 'Nom' || n, 'Postnom', 'Prénom ' || n, 'F',
                    DATE '2012-01-01' + n % 1000, '+243810000000', 'Avenue de l''École ' || n, 'nom'
             FROM generate_series(1, 2000) n",
            vec![],
        ),
        (
            "INSERT INTO students (id, tenant_id, person_id, matricule)
             SELECT md5($1::text || 's' || n)::uuid, $1, md5($1::text || 'p' || n)::uuid, 'M' || n
             FROM generate_series(1, 2000) n",
            vec![],
        ),
        (
            "INSERT INTO enrollments (id, tenant_id, academic_year_id, student_id, class_id,
                                      created_by, number, enrollment_date)
             SELECT md5($1::text || 'e' || n)::uuid, $1, $2, md5($1::text || 's' || n)::uuid, $3, $4,
                    'I' || n, DATE '2026-09-07' FROM generate_series(1, 2000) n",
            vec![ecole.annee, ecole.classe_a, auteur],
        ),
        (
            "INSERT INTO evaluations (id, tenant_id, academic_year_id, class_subject_id, period_id,
                                      category_id, title, evaluation_date, max_score, weight, status,
                                      created_by)
             SELECT md5($1::text || 'v' || n)::uuid, $1, $2, $3, $4, $5, 'Interrogation ' || n,
                    DATE '2026-09-10' + n % 50, 20, 1, 'open', $6 FROM generate_series(1, 360) n",
            vec![
                ecole.annee,
                ecole.cours_a[0],
                ecole.periodes[0],
                categorie,
                auteur,
            ],
        ),
        (
            "INSERT INTO marks (id, tenant_id, evaluation_id, enrollment_id, score, is_absent, status,
                                entered_by, entered_at)
             SELECT gen_random_uuid(), $1, md5($1::text || 'v' || v)::uuid,
                    md5($1::text || 'e' || n)::uuid, (n + v) % 21, false, 'draft', $2, now()
             FROM generate_series(1, 360) v, generate_series(1, 2000) n",
            vec![auteur],
        ),
        (
            "INSERT INTO attendance_sessions (id, tenant_id, academic_year_id, class_id, session_date,
                                              session_type, status, taken_by, taken_at)
             SELECT md5($1::text || 'a' || n)::uuid, $1, $2, $3, DATE '2026-09-07' + n, 'daily',
                    'submitted', $4, now() FROM generate_series(1, 180) n",
            vec![ecole.annee, ecole.classe_a, auteur],
        ),
        (
            "INSERT INTO attendance_records (id, tenant_id, session_id, enrollment_id, status,
                                             recorded_by, recorded_at)
             SELECT gen_random_uuid(), $1, md5($1::text || 'a' || a)::uuid,
                    md5($1::text || 'e' || n)::uuid, 'present', $2, now()
             FROM generate_series(1, 180) a, generate_series(1, 2000) n",
            vec![auteur],
        ),
        (
            "INSERT INTO audit_events (id, tenant_id, actor_user_id, action, resource_type, metadata)
             SELECT gen_random_uuid(), $1, $2, 'mark.entered', 'mark',
                    jsonb_build_object('evaluation', n, 'count', 40)
             FROM generate_series(1, 100000) n",
            vec![auteur],
        ),
        (
            "INSERT INTO documents (id, tenant_id, owner_type, category, title, original_filename,
                                    mime_type, size_bytes, storage_path, uploaded_by, status,
                                    scan_result, scanned_at, checksum_sha256)
             SELECT gen_random_uuid(), $1, 'school', 'other', 'Document ' || n, 'd.pdf',
                    'application/pdf', 204800, 'documents/2026/' || n || '.pdf', $2, 'available',
                    'clean', now(), 'essai' FROM generate_series(1, 2000) n",
            vec![auteur],
        ),
    ] {
        atelier.sql(requete, &references).await;
    }
    for table in ["marks", "attendance_records", "enrollments", "evaluations"] {
        sqlx::query(AssertSqlSafe(format!("ANALYZE {table}")))
            .execute(&atelier.banc.admin)
            .await
            .expect("statistiques");
    }
    let (fichiers, recus) = stockage_a_mesurer().await;
    let id = atelier.demander(&atelier.banc.directeur, true).await;
    let debut = std::time::Instant::now();
    let mut evenements = 0;
    while atelier.etat(id).await.0 != "completed" {
        let etape = std::time::Instant::now();
        let issue = atelier.etape(id, Bornes::default(), &fichiers).await;
        evenements += 1;
        println!(
            "événement {evenements} : {issue:?} en {:?}",
            etape.elapsed()
        );
        assert!(evenements < 40, "la copie n'avance pas");
    }
    let duree = debut.elapsed();
    let (lignes, documents): (i64, i32) =
        sqlx::query_as("SELECT row_count, document_count FROM school_exports WHERE id = $1")
            .bind(id)
            .fetch_one(&atelier.banc.admin)
            .await
            .expect("copie");
    println!(
        "copie : {duree:?} ; {lignes} lignes, {documents} documents, archives {:?}",
        recus.lock().expect("verrou")
    );
    assert!(lignes > 1_180_000 && documents == 2_000);
}
