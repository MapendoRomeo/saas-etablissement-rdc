//! Préparation de la copie par le worker.
//!
//! 1. Les tableaux sont lus d'un seul instant de la base, ligne après ligne, et compressés
//!    à mesure : la mémoire ne dépend pas du nombre d'élèves.
//! 2. Dès qu'une archive atteint [`Bornes::archive`], elle est déposée et une autre commence.
//! 3. Les documents suivent, par événements successifs : chacun travaille moins longtemps
//!    que le délai du worker, et le suivant reprend après le dernier fichier joint.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use edition::Archive;
use kernel::TenantId;
use kernel::texte::champ_csv;
use module_document::analyse::{Demande, Issue};
use module_document::fichier::{TAILLE_MAX, disposition};
use module_document::stockage::{ErreurStockage, Stockage};
use serde_json::json;
use sha2::{Digest, Sha256};
use socle::AppState;
use socle::audit_matrice::ACTIONS_AUDIT;
use socle::audit_modules::ACTIONS_MODULES;
use socle::journal_audit::{ContexteAudit, EntreeAudit, ecrire_evenement};
use socle::notifier::{Notification, notifier};
use sqlx::{AssertSqlSafe, PgConnection, Row};
use tenant_db::TenantDb;
use uuid::Uuid;

use super::inventaire::{
    CHEMIN_DOCUMENT, CHEMIN_IMAGE, CHEMIN_PHOTO, DOSSIERS, Sort, TABLES, sort_de, titre,
};
use super::requete::{
    ABONNEMENT, Colonne, Ecole, Ecriture, Structure, avec_documents, colonnes,
    factures_d_abonnement, lecture, nom_de_fichier, structure,
};
use super::{CONSERVATION_JOURS, EVENEMENT_COPIE, LIEN_ECOLE_FERMEE, LIEN_ECOLE_OUVERTE, raison};
use crate::arriere_plan::Fichiers;

const ESSAIS_MAX: i32 = 3;
/// Sans signe de vie depuis ce temps, celui qui avait pris le travail ne le finira pas.
const PRISE_SECONDES: i32 = 240;

/// Bornes d'une préparation ; un essai les abaisse pour en voir l'effet.
#[derive(Debug, Clone, Copy)]
pub struct Bornes {
    /// Taille à partir de laquelle une archive est déposée. Elle borne la mémoire de la
    /// copie, au double près le temps que l'archive grandisse. Un fichier plus gros se
    /// télécharge mal sur une liaison lente, sans reprise possible.
    pub archive: usize,
    /// Temps donné aux documents dans un événement, loin sous le délai du worker.
    pub documents: Duration,
    /// Rythme des signes de vie pendant la lecture des tableaux, qui ne se coupe pas.
    pub battement: Duration,
}

impl Default for Bornes {
    fn default() -> Self {
        Self {
            archive: 64 * 1024 * 1024,
            documents: Duration::from_secs(90),
            battement: Duration::from_secs(30),
        }
    }
}

/// Un tableur ouvre un million de lignes : au-delà de la moitié, le tableau est coupé.
const LIGNES_PAR_FICHIER: u64 = 500_000;
const LIGNES_LUES: usize = 2_000;
const SEPARATEUR: char = ';';
const FIN: &str = "\r\n";

#[derive(sqlx::FromRow)]
struct Travail {
    id: Uuid,
    with_documents: bool,
    step: String,
    step_cursor: Option<Uuid>,
    attempts: i32,
    requested_by: Uuid,
    /// Jour de la demande, à l'heure de l'école : `2026-12-26`.
    jour: String,
    /// Archives déjà déposées par les étapes précédentes.
    deposees: i32,
}

enum Prise {
    Libre(Travail),
    Occupee,
    Epuisee,
    Close,
}

/// Ce qu'une étape a joint, et ce qui reste.
#[derive(Default)]
struct Bilan {
    lignes: u64,
    tableaux: i32,
    documents: i32,
    absents: i32,
    /// Étape et dernier fichier joint ; vide quand tout est prêt.
    reste: Option<(&'static str, Option<Uuid>)>,
    /// Archives déposées depuis le début de la copie.
    deposees: i32,
}

fn base(erreur: sqlx::Error) -> String {
    format!("base de données : {erreur}")
}

fn copie_demandee(demande: &Demande<'_>) -> Result<Uuid, String> {
    demande
        .payload
        .get("export_id")
        .and_then(|valeur| valeur.as_str()?.parse().ok())
        .ok_or_else(|| "export_id absent de l'événement".to_string())
}

/// Prépare une étape de la copie. Une erreur demande un nouvel essai.
pub async fn traiter(
    etat: &AppState,
    fichiers: &Fichiers,
    demande: &Demande<'_>,
) -> Result<Issue, String> {
    traiter_avec(etat, fichiers, demande, Bornes::default()).await
}

/// Variante dont les bornes sont données (essais).
pub async fn traiter_avec(
    etat: &AppState,
    fichiers: &Fichiers,
    demande: &Demande<'_>,
    bornes: Bornes,
) -> Result<Issue, String> {
    let id = copie_demandee(demande)?;
    let tenant_id = demande.tenant_id;
    let db = &etat.tenant_db;
    let reporter = |delai_secondes, motif: &str| {
        Ok(Issue::Reporte {
            delai_secondes,
            motif: motif.to_string(),
        })
    };
    let Some(stockage) = fichiers else {
        if demandee_depuis_un_jour(db, tenant_id, id)
            .await
            .map_err(base)?
        {
            echouer(db, tenant_id, id).await.map_err(base)?;
            return Ok(Issue::Termine);
        }
        return reporter(600, "stockage S3 non configuré");
    };
    let travail = match prendre(db, tenant_id, id).await.map_err(base)? {
        Prise::Libre(travail) => travail,
        Prise::Occupee => return reporter(60, "copie déjà en préparation"),
        Prise::Epuisee => {
            echouer(db, tenant_id, id).await.map_err(base)?;
            return Ok(Issue::Termine);
        }
        Prise::Close => return Ok(Issue::Termine),
    };
    let debut = Instant::now();
    let motif = match avancer(db, stockage, tenant_id, &travail, bornes).await {
        Ok(bilan) => {
            tracing::info!(
                export_id = %id, step = %travail.step, rows = bilan.lignes,
                documents = bilan.documents, duration_ms = debut.elapsed().as_millis(),
                "ecole_copiee"
            );
            conclure(db, tenant_id, &travail, &bilan)
                .await
                .map_err(base)?;
            return Ok(Issue::Termine);
        }
        Err(motif) => motif,
    };
    if !prolonger(db, tenant_id, &travail).await.map_err(base)? {
        // Un autre worker l'a reprise : c'est à lui de la finir ou de l'abandonner.
        tracing::warn!(export_id = %id, %motif, "copie_reprise_ailleurs");
        return Ok(Issue::Termine);
    }
    if travail.attempts < ESSAIS_MAX {
        remettre_en_file(db, tenant_id, id).await.map_err(base)?;
        return Err(motif);
    }
    tracing::error!(export_id = %id, %motif, "copie_abandonnee");
    echouer(db, tenant_id, id).await.map_err(base)?;
    Ok(Issue::Termine)
}

/// À appeler quand la file abandonne l'événement.
pub async fn abandonner(db: &TenantDb, demande: &Demande<'_>) -> Result<(), String> {
    let id = copie_demandee(demande)?;
    echouer(db, demande.tenant_id, id).await.map_err(base)
}

async fn demandee_depuis_un_jour(
    db: &TenantDb,
    tenant_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let mut tx = db.begin(TenantId::from_uuid(tenant_id), None).await?;
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM school_exports WHERE tenant_id = $1 AND id = $2
                           AND requested_at < now() - interval '1 day')",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_one(&mut *tx)
    .await
}

async fn prendre(db: &TenantDb, tenant_id: Uuid, id: Uuid) -> Result<Prise, sqlx::Error> {
    let mut tx = db.begin(TenantId::from_uuid(tenant_id), None).await?;
    let ligne: Option<(String, i32, bool)> = sqlx::query_as(
        "SELECT status, attempts,
                coalesce(started_at > now() - make_interval(secs => $3), false)
         FROM school_exports WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(PRISE_SECONDES)
    .fetch_optional(&mut *tx)
    .await?;
    match ligne {
        Some((statut, _, true)) if statut == "running" => return Ok(Prise::Occupee),
        Some((statut, essais, _)) if statut == "queued" || statut == "running" => {
            if essais >= ESSAIS_MAX {
                return Ok(Prise::Epuisee);
            }
        }
        _ => return Ok(Prise::Close),
    }
    let travail = sqlx::query_as(
        "UPDATE school_exports
            SET status = 'running', started_at = now(), attempts = attempts + 1
          WHERE tenant_id = $1 AND id = $2
          RETURNING id, with_documents, step, step_cursor, attempts, requested_by,
                    files_done AS deposees,
                    to_char(requested_at AT TIME ZONE (SELECT timezone FROM tenant_courant()),
                            'YYYY-MM-DD') AS jour",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Prise::Libre(travail))
}

/// Prolonge la prise du travail ; `false` si un autre worker l'a repris entre-temps.
async fn prolonger(db: &TenantDb, tenant_id: Uuid, travail: &Travail) -> Result<bool, sqlx::Error> {
    let mut tx = db.begin(TenantId::from_uuid(tenant_id), None).await?;
    let tenue = sqlx::query(
        "UPDATE school_exports SET started_at = now()
         WHERE tenant_id = $1 AND id = $2 AND status = 'running' AND attempts = $3",
    )
    .bind(tenant_id)
    .bind(travail.id)
    .bind(travail.attempts)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    tx.commit().await?;
    Ok(tenue)
}

async fn remettre_en_file(db: &TenantDb, tenant_id: Uuid, id: Uuid) -> Result<(), sqlx::Error> {
    let mut tx = db.begin(TenantId::from_uuid(tenant_id), None).await?;
    sqlx::query(
        "UPDATE school_exports SET status = 'queued'
         WHERE tenant_id = $1 AND id = $2 AND status = 'running'",
    )
    .bind(tenant_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Propriétaires de l'école : la copie est à eux, qui que ce soit qui l'ait demandée.
pub async fn proprietaires(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT user_id FROM tenant_memberships
         WHERE tenant_id = $1 AND is_owner AND status = 'active' ORDER BY created_at, id",
    )
    .bind(tenant_id)
    .fetch_all(conn)
    .await
}

/// La page où le propriétaire trouve sa copie : une école fermée n'a plus la sienne.
async fn lien(conn: &mut PgConnection) -> Result<&'static str, sqlx::Error> {
    let ouverte: bool = sqlx::query_scalar("SELECT status = 'active' FROM tenant_courant()")
        .fetch_one(conn)
        .await?;
    Ok(if ouverte {
        LIEN_ECOLE_OUVERTE
    } else {
        LIEN_ECOLE_FERMEE
    })
}

/// Arrête la copie et le dit aux propriétaires ; sans effet si elle est déjà conclue. Les
/// archives déjà déposées sont effacées par le prochain entretien : elles sont échues.
async fn echouer(db: &TenantDb, tenant_id: Uuid, id: Uuid) -> Result<(), sqlx::Error> {
    let mut tx = db.begin(TenantId::from_uuid(tenant_id), None).await?;
    let echouee = sqlx::query(
        "UPDATE school_exports
            SET status = 'failed', error = 'EXPORT_FAILED', completed_at = now(), expires_at = now()
          WHERE tenant_id = $1 AND id = $2 AND status IN ('queued', 'running')",
    )
    .bind(tenant_id)
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if echouee {
        let (destinataires, lien) = (
            proprietaires(&mut tx, tenant_id).await?,
            lien(&mut tx).await?,
        );
        notifier(
            &mut tx,
            tenant_id,
            &destinataires,
            &Notification {
                type_code: "school.data_export",
                titre: "Copie des données non préparée",
                corps: raison("EXPORT_FAILED"),
                lien: Some(lien),
                donnees: json!({ "export_id": id }),
            },
        )
        .await?;
    }
    tx.commit().await
}

/// Archives en cours d'écriture.
struct Depot<'a> {
    db: &'a TenantDb,
    stockage: &'a Stockage,
    ecole: &'a Ecole,
    travail: &'a Travail,
    bornes: Bornes,
    archive: Archive,
    deposees: i32,
    /// Dernier signe de vie donné.
    battu: Instant,
}

impl Depot<'_> {
    /// Dit que la copie avance encore ; s'arrête si un autre worker l'a reprise.
    async fn battre(&mut self) -> Result<(), String> {
        if self.battu.elapsed() < self.bornes.battement {
            return Ok(());
        }
        if !prolonger(self.db, self.ecole.id, self.travail)
            .await
            .map_err(base)?
        {
            return Err("copie reprise par un autre worker".to_string());
        }
        self.battu = Instant::now();
        Ok(())
    }

    async fn deposer_si_pleine(&mut self) -> Result<(), String> {
        if self.archive.taille() >= self.bornes.archive {
            self.deposer().await?;
        }
        Ok(())
    }

    /// Dépose l'archive en cours, si elle contient quelque chose. La ligne est écrite avant
    /// l'envoi : quoi qu'il arrive ensuite, l'entretien saura quel fichier effacer.
    async fn deposer(&mut self) -> Result<(), String> {
        if self.archive.fichiers() == 0 {
            return Ok(());
        }
        let octets = std::mem::take(&mut self.archive).terminer();
        let numero = self.deposees + 1;
        let jour = &self.travail.jour;
        let nom = format!(
            "donnees-{}-{jour}-{numero}.zip",
            nom_de_fichier(&self.ecole.nom)
        );
        let chemin = format!("exports/{}/{}-{numero}.zip", &jour[..4], self.travail.id);
        let tenant = TenantId::from_uuid(self.ecole.id);
        let mut tx = self.db.begin(tenant, None).await.map_err(base)?;
        sqlx::query(
            "INSERT INTO school_export_files
                 (id, tenant_id, export_id, sequence, file_name, storage_path, size_bytes, sha256)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (tenant_id, export_id, sequence) DO UPDATE
                SET file_name = excluded.file_name, storage_path = excluded.storage_path,
                    size_bytes = excluded.size_bytes, sha256 = excluded.sha256",
        )
        .bind(Uuid::now_v7())
        .bind(self.ecole.id)
        .bind(self.travail.id)
        .bind(numero)
        .bind(&nom)
        .bind(&chemin)
        .bind(i64::try_from(octets.len()).unwrap_or(i64::MAX))
        .bind(hex::encode(Sha256::digest(&octets)))
        .execute(&mut *tx)
        .await
        .map_err(base)?;
        tx.commit().await.map_err(base)?;
        self.stockage
            .ecrire(
                tenant,
                &chemin,
                octets,
                "application/zip",
                &disposition(&nom),
            )
            .await
            .map_err(|erreur| erreur.to_string())?;
        self.deposees = numero;
        Ok(())
    }
}

async fn avancer(
    db: &TenantDb,
    stockage: &Stockage,
    tenant_id: Uuid,
    travail: &Travail,
    bornes: Bornes,
) -> Result<Bilan, String> {
    let debut = Instant::now();
    let ecole = ecole(db, tenant_id, travail.with_documents)
        .await
        .map_err(base)?;
    let mut depot = Depot {
        db,
        stockage,
        ecole: &ecole,
        travail,
        bornes,
        archive: Archive::nouvelle(),
        deposees: travail.deposees,
        battu: debut,
    };
    let mut bilan = Bilan::default();
    let mut etape = travail.step.as_str();
    let mut curseur = travail.step_cursor;
    if etape == "tables" {
        ecrire_tableaux(&mut depot, &mut bilan).await?;
        (etape, curseur) = ("documents", None);
    }
    if travail.with_documents {
        let echeance = debut + bornes.documents;
        let mut absents = Vec::new();
        // Des tableaux longs à lire laissent les documents à l'événement suivant.
        if travail.step == "tables" && Instant::now() >= echeance {
            bilan.reste = Some(("documents", None));
        } else if etape == "documents" {
            bilan.reste =
                joindre_documents(&mut depot, &mut bilan, &mut absents, curseur, echeance).await?;
            curseur = None;
        }
        if bilan.reste.is_none() {
            bilan.reste = joindre_photos(&mut depot, &mut bilan, curseur, echeance).await?;
        }
        if !absents.is_empty() {
            let numero = depot.deposees + 1;
            depot
                .archive
                .fichier(&format!("documents-absents-{numero}.txt"), |fichier| {
                    fichier.write_str(
                        "\u{FEFF}Ces documents sont inscrits dans 1-ecole/documents.csv, mais leur \
                     fichier n'a pas été retrouvé :\r\n",
                    )?;
                    absents
                        .iter()
                        .try_for_each(|titre| write!(fichier, "- {titre}{FIN}"))
                });
        }
    }
    depot.deposer().await?;
    bilan.deposees = depot.deposees;
    Ok(bilan)
}

async fn ecole(db: &TenantDb, tenant_id: Uuid, avec_documents: bool) -> Result<Ecole, sqlx::Error> {
    let mut tx = db.begin(TenantId::from_uuid(tenant_id), None).await?;
    let (nom, statut, devise, fuseau): (String, String, String, String) =
        sqlx::query_as("SELECT name, status, base_currency, timezone FROM tenant_courant()")
            .fetch_one(&mut *tx)
            .await?;
    Ok(Ecole {
        id: tenant_id,
        nom,
        statut,
        devise,
        fuseau,
        avec_documents,
    })
}

/// Un tableau écrit, pour le fichier d'explication.
struct Ecrit {
    chemin: String,
    lignes: u64,
}

async fn ecrire_tableaux(depot: &mut Depot<'_>, bilan: &mut Bilan) -> Result<(), String> {
    let ecole = depot.ecole;
    // Tous les tableaux d'un même instant : un paiement enregistré pendant la copie n'y
    // laisse pas un reçu sans son paiement. La lecture seule garantit que rien ne s'écrit.
    let mut tx = depot
        .db
        .pool()
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await
        .map_err(base)?;
    sqlx::query(
        "SELECT set_config('app.tenant_id', $1, true), set_config('app.user_id', '', true)",
    )
    .bind(ecole.id.to_string())
    .execute(&mut *tx)
    .await
    .map_err(base)?;
    let structure = structure(&mut tx).await.map_err(base)?;
    let comptes: Vec<(String, String)> =
        sqlx::query_as("SELECT user_id::text, email FROM export_comptes_ecole()")
            .fetch_all(&mut *tx)
            .await
            .map_err(base)?;
    let lexique = Lexique {
        comptes: comptes.into_iter().collect(),
        actions: ACTIONS_AUDIT
            .iter()
            .map(|action| (action.code, action.libelle))
            .chain(
                ACTIONS_MODULES
                    .iter()
                    .flat_map(|m| m.actions.iter().copied()),
            )
            .collect(),
    };

    let mut tableaux: Vec<(String, Vec<Colonne>, String)> = Vec::new();
    for (table, sort) in TABLES {
        if let Sort::Exportee(dossier, fichier, _) = sort {
            let colonnes = colonnes(table, &structure, ecole);
            let lecture = lecture(table, &colonnes, &structure, ecole);
            tableaux.push((format!("{dossier}/{fichier}"), colonnes, lecture));
        }
    }
    let (colonnes, lecture) = factures_d_abonnement();
    tableaux.push((ABONNEMENT.0.to_string(), colonnes, lecture));
    let mut ecrits = Vec::new();
    for (chemin, colonnes, lecture) in tableaux {
        let lignes = ecrire_tableau(depot, &mut tx, &lexique, (&chemin, &colonnes), &lecture)
            .await
            .map_err(|erreur| format!("{chemin} : {erreur}"))?;
        if lignes > 0 {
            bilan.tableaux += 1;
            bilan.lignes += lignes;
            ecrits.push(Ecrit { chemin, lignes });
        }
    }

    let images: Vec<(String, Vec<u8>)> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT {CHEMIN_IMAGE}, t.content FROM school_images t WHERE t.tenant_id = $1"
    )))
    .bind(ecole.id)
    .fetch_all(&mut *tx)
    .await
    .map_err(base)?;
    for (chemin, contenu) in images {
        depot.archive.joindre(&chemin, &contenu);
    }
    let explication = explication(ecole, depot.travail, &ecrits);
    depot
        .archive
        .fichier("LISEZ-MOI.txt", |fichier| fichier.write_str(&explication));
    let relations = relations(&structure, ecole);
    depot
        .archive
        .fichier("relations.csv", |fichier| fichier.write_str(&relations));
    Ok(())
}

/// Quelle colonne renvoie à quel tableau : de quoi reconstituer la base ailleurs.
fn relations(structure: &Structure, ecole: &Ecole) -> String {
    let fichier = |table: &str| match sort_de(table) {
        Some(Sort::Exportee(dossier, fichier, _)) => Some(format!("{dossier}/{fichier}.csv")),
        _ => None,
    };
    let mut texte = format!("\u{FEFF}Tableau;Colonne;Tableau désigné{FIN}");
    for (table, _) in TABLES {
        let (Some(source), Some(base)) = (fichier(table), structure.get(*table)) else {
            continue;
        };
        let titres = colonnes(table, structure, ecole);
        for colonne in base {
            let (Some(cible), Some(titre)) = (
                colonne.cible.as_deref().and_then(fichier),
                titre(table, &colonne.nom),
            ) else {
                continue;
            };
            let titre = format!("{titre} (identifiant)");
            if titres.iter().any(|c| c.titre == titre) {
                let _ = write!(texte, "{source};{titre};{cible}{FIN}");
            }
        }
    }
    texte
}

/// Ce qui se dit en français à la place d'un identifiant ou d'un code.
struct Lexique {
    comptes: HashMap<String, String>,
    actions: HashMap<&'static str, &'static str>,
}

impl Lexique {
    fn traduire<'a>(&'a self, ecriture: Ecriture, valeur: &'a str) -> &'a str {
        match ecriture {
            Ecriture::Telle => valeur,
            // Un agent de la plateforme a pu agir dans l'école sans en être membre.
            Ecriture::Compte => self
                .comptes
                .get(valeur)
                .map_or("Plateforme", String::as_str),
            Ecriture::Action => self.actions.get(valeur).copied().unwrap_or(valeur),
        }
    }
}

/// Écrit un tableau à mesure qu'il est lu ; rend son nombre de lignes. Vide, il n'a pas de
/// fichier.
async fn ecrire_tableau(
    depot: &mut Depot<'_>,
    conn: &mut PgConnection,
    lexique: &Lexique,
    (chemin, colonnes): (&str, &[Colonne]),
    lecture: &str,
) -> Result<u64, String> {
    let entete = colonnes
        .iter()
        .map(|c| champ_csv(&c.titre, SEPARATEUR))
        .collect::<Vec<_>>()
        .join(";");
    // Un curseur par tableau : une requête préparée garde la forme de sa première réponse.
    let curseur: String = chemin
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    sqlx::query(AssertSqlSafe(format!(
        "DECLARE c{curseur} NO SCROLL CURSOR FOR {lecture}"
    )))
    .execute(&mut *conn)
    .await
    .map_err(base)?;
    let suivantes = format!("FETCH {LIGNES_LUES} FROM c{curseur}");
    let mut lignes = 0_u64;
    loop {
        let lot = sqlx::query(AssertSqlSafe(suivantes.clone()))
            .fetch_all(&mut *conn)
            .await
            .map_err(base)?;
        let mut texte = String::with_capacity(lot.len() * 160);
        for ligne in &lot {
            if lignes.is_multiple_of(LIGNES_PAR_FICHIER) {
                depot.archive.ecrire(&texte);
                depot.archive.fermer();
                depot.deposer_si_pleine().await?;
                depot.archive.ouvrir(&match lignes / LIGNES_PAR_FICHIER {
                    0 => format!("{chemin}.csv"),
                    suite => format!("{chemin}-{}.csv", suite + 1),
                });
                texte = format!("\u{FEFF}{entete}{FIN}");
            }
            for (rang, colonne) in colonnes.iter().enumerate() {
                if rang > 0 {
                    texte.push(SEPARATEUR);
                }
                let valeur: Option<&str> = ligne
                    .try_get(rang)
                    .map_err(|erreur| format!("{} : {erreur}", colonne.titre))?;
                let Some(valeur) = valeur else { continue };
                texte.push_str(&neutraliser(lexique.traduire(colonne.ecriture, valeur)));
            }
            texte.push_str(FIN);
            lignes += 1;
        }
        depot.archive.ecrire(&texte);
        depot.battre().await?;
        if lot.len() < LIGNES_LUES {
            break;
        }
    }
    depot.archive.fermer();
    sqlx::query(AssertSqlSafe(format!("CLOSE c{curseur}")))
        .execute(&mut *conn)
        .await
        .map_err(base)?;
    depot.deposer_si_pleine().await?;
    Ok(lignes)
}

/// Un nombre négatif écrit ici n'est pas une formule ; tout autre texte qui en a l'air est
/// neutralisé, car il a pu être saisi par n'importe qui.
fn neutraliser(valeur: &str) -> String {
    let nombre = valeur.strip_prefix('-').is_some_and(|reste| {
        reste.starts_with(|c: char| c.is_ascii_digit())
            && reste.chars().all(|c| c.is_ascii_digit() || c == ',')
    });
    if nombre {
        valeur.to_string()
    } else {
        champ_csv(valeur, SEPARATEUR)
    }
}

/// Joint les documents disponibles à la suite de `curseur`.
async fn joindre_documents(
    depot: &mut Depot<'_>,
    bilan: &mut Bilan,
    absents: &mut Vec<String>,
    mut curseur: Option<Uuid>,
    echeance: Instant,
) -> Result<Option<(&'static str, Option<Uuid>)>, String> {
    let ecole = depot.ecole;
    let tenant = TenantId::from_uuid(ecole.id);
    let requete = format!(
        "SELECT t.id, {}, t.storage_path, t.title FROM documents t
          WHERE t.tenant_id = $1 AND t.status = 'available' AND ($2::uuid IS NULL OR t.id > $2)
          ORDER BY t.id LIMIT 50",
        avec_documents(CHEMIN_DOCUMENT, ecole)
    );
    loop {
        // La connexion n'est pas retenue pendant la lecture du stockage.
        let mut tx = depot.db.begin(tenant, None).await.map_err(base)?;
        let lot: Vec<(Uuid, String, String, String)> =
            sqlx::query_as(AssertSqlSafe(requete.clone()))
                .bind(ecole.id)
                .bind(curseur)
                .fetch_all(&mut *tx)
                .await
                .map_err(base)?;
        tx.commit().await.map_err(base)?;
        if lot.is_empty() {
            return Ok(None);
        }
        for (id, chemin, stocke, titre) in lot {
            let taille = usize::try_from(TAILLE_MAX).unwrap_or(usize::MAX);
            match depot.stockage.lire(tenant, &stocke, taille).await {
                Ok(contenu) => {
                    depot.archive.joindre(&chemin, &contenu);
                    bilan.documents += 1;
                }
                Err(ErreurStockage::Absent | ErreurStockage::TropGrand) => {
                    tracing::warn!(document_id = %id, "copie_document_absent");
                    absents.push(titre);
                    bilan.absents += 1;
                }
                Err(erreur) => return Err(erreur.to_string()),
            }
            curseur = Some(id);
            depot.deposer_si_pleine().await?;
            // Après un document au moins : chaque événement avance.
            if Instant::now() >= echeance {
                return Ok(Some(("documents", curseur)));
            }
        }
    }
}

async fn joindre_photos(
    depot: &mut Depot<'_>,
    bilan: &mut Bilan,
    mut curseur: Option<Uuid>,
    echeance: Instant,
) -> Result<Option<(&'static str, Option<Uuid>)>, String> {
    let ecole = depot.ecole;
    let requete = format!(
        "SELECT t.id, {}, t.content FROM student_photos t
          WHERE t.tenant_id = $1 AND ($2::uuid IS NULL OR t.id > $2) ORDER BY t.id LIMIT 50",
        avec_documents(CHEMIN_PHOTO, ecole)
    );
    loop {
        let mut tx = depot
            .db
            .begin(TenantId::from_uuid(ecole.id), None)
            .await
            .map_err(base)?;
        let lot: Vec<(Uuid, String, Vec<u8>)> = sqlx::query_as(AssertSqlSafe(requete.clone()))
            .bind(ecole.id)
            .bind(curseur)
            .fetch_all(&mut *tx)
            .await
            .map_err(base)?;
        tx.commit().await.map_err(base)?;
        if lot.is_empty() {
            return Ok(None);
        }
        for (id, chemin, contenu) in lot {
            depot.archive.joindre(&chemin, &contenu);
            bilan.documents += 1;
            curseur = Some(id);
        }
        depot.deposer_si_pleine().await?;
        if Instant::now() >= echeance {
            return Ok(Some(("photos", curseur)));
        }
    }
}

/// « Africa/Kinshasa » → « Kinshasa ».
fn ville(fuseau: &str) -> String {
    fuseau
        .rsplit('/')
        .next()
        .unwrap_or(fuseau)
        .replace('_', " ")
}

/// Le fichier `LISEZ-MOI.txt` : ce que contient la copie, comment la lire, et ce qui n'y
/// est pas.
fn explication(ecole: &Ecole, travail: &Travail, ecrits: &[Ecrit]) -> String {
    let etat = match ecole.statut.as_str() {
        "suspended" => "suspendue",
        "archived" => "archivée",
        _ => "ouverte",
    };
    let documents = if travail.with_documents {
        "Les documents déposés sont dans le dossier « documents » et les photos des élèves dans \
         « photos ». Ils peuvent se trouver dans les fichiers ZIP suivants."
    } else {
        "Les documents déposés et les photos n'ont pas été demandés : seule leur liste figure ici."
    };
    let mut lignes = vec![
        "COPIE DES DONNÉES DE L'ÉCOLE".to_string(),
        ecole.nom.clone(),
        format!(
            "École {etat}. Copie demandée le {}/{}/{}.",
            &travail.jour[8..],
            &travail.jour[5..7],
            &travail.jour[..4]
        ),
        String::new(),
        "GARDEZ-LA EN LIEU SÛR".to_string(),
        "Elle contient des données personnelles, des notes, des montants, des salaires et des \
         informations médicales. Ne la transmettez qu'aux personnes autorisées."
            .to_string(),
        String::new(),
        "LIRE LES TABLEAUX".to_string(),
        "- Un fichier CSV par sujet, qui s'ouvre dans Excel ou LibreOffice : texte UTF-8, \
         colonnes séparées par des points-virgules."
            .to_string(),
        format!(
            "- Dates en jour/mois/année, à l'heure de {}. Nombres avec une virgule. Chaque montant \
             est dans la monnaie de sa colonne « Devise ».",
            ville(&ecole.fuseau)
        ),
        "- Les dernières colonnes sont des identifiants. Ils relient les tableaux entre eux ; \
         « relations.csv » dit lequel renvoie à quel tableau. Après « Rattaché à », « Limité à » ou \
         « Type d'élément », c'est ce mot qui le dit."
            .to_string(),
        "- Un texte qui commence par =, +, - ou @ est précédé d'une apostrophe, pour qu'un \
         tableur ne le prenne pas pour une formule."
            .to_string(),
        format!(
            "- Au-delà de {} 000 lignes, un tableau continue dans un second fichier : notes.csv, \
             puis notes-2.csv.",
            LIGNES_PAR_FICHIER / 1_000
        ),
        "- Si la copie est en plusieurs fichiers ZIP, réunissez leur contenu dans un même dossier."
            .to_string(),
        "- « Plateforme » désigne quelqu'un qui a agi sans être membre de l'école.".to_string(),
        "- Entre accolades ou crochets, le détail tel que l'application l'enregistre : journal, \
         contenu d'un bulletin ou d'un reçu imprimé, règles de calcul."
            .to_string(),
        format!("- {documents}"),
        String::new(),
        "CONTENU".to_string(),
    ];
    let tableaux = TABLES
        .iter()
        .filter_map(|(_, sort)| match sort {
            Sort::Exportee(dossier, fichier, titre) => {
                Some((format!("{dossier}/{fichier}"), *titre))
            }
            Sort::Ecartee(_) => None,
        })
        .chain([(ABONNEMENT.0.to_string(), ABONNEMENT.1)])
        .collect::<Vec<_>>();
    for (dossier, titre) in DOSSIERS {
        lignes.push(format!("{dossier} : {titre}"));
        for (chemin, titre) in &tableaux {
            let Some(fichier) = chemin.strip_prefix(&format!("{dossier}/")) else {
                continue;
            };
            lignes.push(match ecrits.iter().find(|ecrit| ecrit.chemin == *chemin) {
                Some(Ecrit { lignes, .. }) => format!(
                    "  {fichier}.csv : {titre} ({lignes} {})",
                    if *lignes > 1 { "lignes" } else { "ligne" }
                ),
                None => format!("  {titre} : rien à copier"),
            });
        }
    }
    lignes.push(String::new());
    lignes.push("CE QUI N'Y EST PAS".to_string());
    lignes.push(
        "- Aucun mot de passe, aucune clé de connexion, et rien des autres établissements où une \
         même personne travaille ou inscrit ses enfants."
            .to_string(),
    );
    for (_, sort) in TABLES {
        if let Sort::Ecartee(raison) = sort {
            lignes.push(format!("- {raison}"));
        }
    }
    format!("\u{FEFF}{}{FIN}", lignes.join(FIN))
}

/// Range l'étape terminée : la suivante part, ou la copie est prête.
async fn conclure(
    db: &TenantDb,
    tenant_id: Uuid,
    travail: &Travail,
    bilan: &Bilan,
) -> Result<(), sqlx::Error> {
    let mut tx = db.begin(TenantId::from_uuid(tenant_id), None).await?;
    let (etape, curseur) = bilan.reste.unwrap_or(("photos", None));
    let conclue = sqlx::query(
        "UPDATE school_exports
            SET status = CASE WHEN $4 THEN 'completed' ELSE 'queued' END,
                step = $5, step_cursor = $6, files_done = $7, attempts = 0,
                row_count = row_count + $8, table_count = table_count + $9,
                document_count = document_count + $10, missing_count = missing_count + $11,
                completed_at = CASE WHEN $4 THEN now() END,
                expires_at = CASE WHEN $4 THEN now() + make_interval(days => $12) END
          WHERE tenant_id = $1 AND id = $2 AND status = 'running' AND attempts = $3",
    )
    .bind(tenant_id)
    .bind(travail.id)
    .bind(travail.attempts)
    .bind(bilan.reste.is_none())
    .bind(etape)
    .bind(curseur)
    .bind(bilan.deposees)
    .bind(i64::try_from(bilan.lignes).unwrap_or(i64::MAX))
    .bind(bilan.tableaux)
    .bind(bilan.documents)
    .bind(bilan.absents)
    .bind(CONSERVATION_JOURS)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if !conclue {
        // Un autre worker a repris le travail : c'est lui qui conclut.
        return Ok(());
    }
    if bilan.reste.is_some() {
        sqlx::query("SELECT outbox_publier($1, $2)")
            .bind(EVENEMENT_COPIE)
            .bind(json!({ "export_id": travail.id }))
            .execute(&mut *tx)
            .await?;
        return tx.commit().await;
    }
    let (fichiers, taille, lignes, documents): (i64, i64, i64, i32) = sqlx::query_as(
        "SELECT count(f.id), coalesce(sum(f.size_bytes), 0)::bigint, e.row_count, e.document_count
         FROM school_exports e
         LEFT JOIN school_export_files f ON f.tenant_id = e.tenant_id AND f.export_id = e.id
          AND f.sequence <= e.files_done
         WHERE e.tenant_id = $1 AND e.id = $2 GROUP BY e.row_count, e.document_count",
    )
    .bind(tenant_id)
    .bind(travail.id)
    .fetch_one(&mut *tx)
    .await?;
    let reference = format!("export:{}", travail.id);
    ecrire_evenement(
        &mut tx,
        &ContexteAudit {
            tenant_id,
            acteur: Some(travail.requested_by),
            request_id: &reference,
            ip: None,
            appareil: Some("worker"),
        },
        EntreeAudit {
            action: "school.data_exported",
            ressource_type: "school_export",
            ressource_id: Some(travail.id),
            avant: None,
            apres: Some(&json!({
                "files": fichiers, "size_bytes": taille, "rows": lignes, "documents": documents,
            })),
            metadata: &json!({}),
        },
    )
    .await?;
    let (destinataires, lien) = (
        proprietaires(&mut tx, tenant_id).await?,
        lien(&mut tx).await?,
    );
    notifier(
        &mut tx,
        tenant_id,
        &destinataires,
        &Notification {
            type_code: "school.data_export",
            titre: "Copie des données prête",
            corps: &format!(
                "La copie des données de l'école est prête à télécharger. Elle sera effacée dans \
                 {CONSERVATION_JOURS} jours. Si vous ne l'attendiez pas, demandez qui l'a préparée : \
                 le journal de l'école le dit."
            ),
            lien: Some(lien),
            donnees: json!({ "export_id": travail.id }),
        },
    )
    .await?;
    tx.commit().await
}

/// Efface les copies arrivées à échéance, ou abandonnées, et renvoie le nombre de fichiers.
/// Une ligne ne perd son chemin qu'après l'effacement : un échec est repris au passage
/// suivant.
pub async fn effacer_echues(db: &TenantDb, fichiers: &Fichiers) -> Result<usize, sqlx::Error> {
    let Some(stockage) = fichiers else {
        return Ok(0);
    };
    let etablissements: Vec<Uuid> = sqlx::query_scalar("SELECT etablissements_tous()")
        .fetch_all(db.pool())
        .await?;
    let mut effaces = 0;
    for tenant_id in etablissements {
        let tenant = TenantId::from_uuid(tenant_id);
        let mut tx = db.begin(tenant, None).await?;
        let echus: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT f.id, f.storage_path FROM school_export_files f
             JOIN school_exports e ON e.tenant_id = f.tenant_id AND e.id = f.export_id
             WHERE f.tenant_id = $1 AND f.storage_path IS NOT NULL AND e.expires_at <= now()
             ORDER BY f.id LIMIT 200",
        )
        .bind(tenant_id)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        for (id, chemin) in echus {
            if let Err(erreur) = stockage.vider(tenant, &chemin).await {
                tracing::error!(file_id = %id, %erreur, "copie_echue_non_effacee");
                return Ok(effaces);
            }
            let mut tx = db.begin(tenant, None).await?;
            sqlx::query(
                "UPDATE school_export_files SET storage_path = NULL
                 WHERE tenant_id = $1 AND id = $2",
            )
            .bind(tenant_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            effaces += 1;
        }
    }
    Ok(effaces)
}
