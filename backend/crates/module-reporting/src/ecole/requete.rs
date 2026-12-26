//! De l'inventaire à la requête : une ligne par ligne de table, chaque valeur déjà écrite
//! comme elle se lit dans un tableur français. Un identifiant est remplacé par ce qu'il
//! désigne ; les identifiants eux-mêmes viennent en dernières colonnes, pour relier les
//! tableaux entre eux.

use std::collections::HashMap;

use kernel::texte::normaliser;
use module_document::gestion::CATEGORIES;
use sqlx::PgConnection;
use uuid::Uuid;

use super::inventaire::{
    COLONNES_AJOUTEES, COMPTES_DESIGNES, DEVISES, LIBELLES, RATTACHEMENTS, REFERENCES, TABLES,
    TITRES_PROPRES, codes, developper, est_ecartee, titre,
};

/// Colonnes d'identité écrites dans le tableau de qui a une fiche de personne : élèves,
/// tuteurs, employés, enseignants.
const IDENTITE: &[&str] = &[
    "last_name",
    "middle_name",
    "first_name",
    "gender",
    "birth_date",
    "birth_place",
    "nationality",
    "phone",
    "email",
    "address",
];

/// Colonne de la base.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ColonneBase {
    pub table: String,
    pub nom: String,
    pub type_sql: String,
    /// Table que désigne cette colonne.
    pub cible: Option<String>,
}

pub type Structure = HashMap<String, Vec<ColonneBase>>;

/// Ce que l'école en contexte change à l'écriture.
#[derive(Debug, Clone)]
pub struct Ecole {
    pub id: Uuid,
    pub nom: String,
    pub statut: String,
    pub devise: String,
    pub fuseau: String,
    pub avec_documents: bool,
}

/// Ce que devient, à l'écriture, une valeur lue en base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ecriture {
    Telle,
    /// L'identifiant d'un compte s'écrit par son adresse.
    Compte,
    /// Le code d'une action du journal s'écrit en français.
    Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Colonne {
    pub titre: String,
    pub sql: String,
    pub ecriture: Ecriture,
}

/// Colonnes des tables de l'inventaire, telles que la base les a aujourd'hui.
pub async fn structure(conn: &mut PgConnection) -> Result<Structure, sqlx::Error> {
    let tables: Vec<&str> = TABLES.iter().map(|(nom, _)| *nom).collect();
    let colonnes: Vec<ColonneBase> = sqlx::query_as(
        "SELECT c.relname::text AS table, a.attname::text AS nom,
                format_type(a.atttypid, NULL) AS type_sql,
                (SELECT cible.relname::text
                   FROM pg_constraint k
                   CROSS JOIN LATERAL unnest(k.conkey, k.confkey) AS paire (ici, la)
                   JOIN pg_attribute f ON f.attrelid = k.confrelid AND f.attnum = paire.la
                   JOIN pg_class cible ON cible.oid = k.confrelid
                  WHERE k.contype = 'f' AND k.conrelid = c.oid AND paire.ici = a.attnum
                    AND f.attname = 'id'
                  LIMIT 1) AS cible
         FROM pg_class c
         JOIN pg_namespace n ON n.oid = c.relnamespace AND n.nspname = 'public'
         JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
         WHERE c.relkind IN ('r', 'p') AND c.relname = ANY($1)
         ORDER BY c.relname, a.attnum",
    )
    .bind(tables)
    .fetch_all(conn)
    .await?;
    let mut structure = Structure::new();
    for mut colonne in colonnes {
        if colonne.cible.is_none() {
            colonne.cible = REFERENCES
                .iter()
                .find(|(table, nom, _)| *table == colonne.table && *nom == colonne.nom)
                .map(|(_, _, cible)| (*cible).to_string());
        }
        structure
            .entry(colonne.table.clone())
            .or_default()
            .push(colonne);
    }
    Ok(structure)
}

/// `texte` entre apostrophes SQL.
fn litteral(texte: &str) -> String {
    format!("'{}'", texte.replace('\'', "''"))
}

/// `"classes c => x.class_id, …"` en jointures par la clé de l'école.
fn jointures(liste: &str) -> String {
    liste
        .split(',')
        .filter_map(|jointure| jointure.trim().split_once(" => "))
        .filter_map(|(table, reference)| {
            let alias = table.split_whitespace().nth(1)?;
            Some(format!(
                " JOIN {table} ON {alias}.tenant_id = x.tenant_id AND {alias}.id = {reference}"
            ))
        })
        .collect()
}

/// Ce que désigne `reference`, une ligne de `table`, et s'il s'agit d'un compte.
fn designer(table: &str, reference: &str, ecole: &Ecole) -> Option<(String, bool)> {
    let trouve = |liste: &[(&str, &'static str, &'static str)]| {
        liste
            .iter()
            .find(|(nom, _, _)| *nom == table)
            .map(|(_, texte, liees)| (*texte, *liees))
    };
    let (texte, liees, compte) = match (trouve(COMPTES_DESIGNES), trouve(LIBELLES)) {
        (Some((texte, liees)), _) => (texte, liees, true),
        (None, Some((texte, liees))) => (texte, liees, false),
        (None, None) => return None,
    };
    // `users` n'est pas lisible ici : l'adresse vient de `export_comptes_ecole`.
    if texte.contains("{ref}") {
        return Some((texte.replace("{ref}", reference), compte));
    }
    let texte = developper(texte).replace("{fuseau}", &ecole.fuseau.replace('\'', "''"));
    Some((
        format!(
            "(SELECT {texte} FROM {table} x{} WHERE x.tenant_id = t.tenant_id \
             AND x.id = {reference})",
            jointures(liees)
        ),
        compte,
    ))
}

/// Devise du montant `colonne`, et `true` si la table la donne déjà dans une colonne.
fn devise(table: &str, colonne: &str, colonnes: &[ColonneBase], ecole: &Ecole) -> (String, bool) {
    let propre = DEVISES
        .iter()
        .find(|(nom, portee, _)| *nom == table && *portee == colonne)
        .or_else(|| {
            DEVISES
                .iter()
                .find(|(nom, portee, _)| *nom == table && *portee == "*")
        });
    let Some((_, _, regle)) = propre else {
        let donnee = colonnes.iter().any(|c| c.nom == "currency");
        // Sans règle, la devise reste inconnue : un essai l'interdit pour chaque montant.
        return ("t.currency".to_string(), donnee);
    };
    let sql = match regle.split_once(" => ") {
        Some((source, reference)) if !regle.starts_with('(') => {
            let (cible, champ) = source.split_once('.').unwrap_or((source, "currency"));
            format!(
                "(SELECT x.{champ} FROM {cible} x WHERE x.tenant_id = t.tenant_id \
                 AND x.id = {reference})"
            )
        }
        _ => regle.replace("{base}", &litteral(&ecole.devise)),
    };
    (sql, *regle == "t.base_currency")
}

/// Montant en unité mineure, écrit dans sa devise : « 1250,50 » ou « 2500000 ».
fn montant(valeur: &str, devise: &str) -> String {
    format!(
        "CASE {devise} WHEN 'USD' THEN \
         replace(to_char({valeur} / 100.0, 'FM99999999999999990.00'), '.', ',') \
         ELSE {valeur}::text END"
    )
}

/// Valeur d'une colonne simple de l'alias `t` ou `p`.
fn valeur(alias: &str, table: &str, colonne: &ColonneBase, ecole: &Ecole) -> String {
    let champ = format!("{alias}.{}", colonne.nom);
    let categories: Vec<(&str, &str)>;
    let mots = if table == "documents" && colonne.nom == "category" {
        categories = CATEGORIES.iter().map(|c| (c.code, c.libelle)).collect();
        Some(categories.as_slice())
    } else {
        codes(&colonne.nom)
    };
    match colonne.type_sql.as_str() {
        "date" if colonne.nom == "month" => format!("to_char({champ}, 'MM/YYYY')"),
        "date" => format!("to_char({champ}, 'DD/MM/YYYY')"),
        "timestamp with time zone" => format!(
            "to_char({champ} AT TIME ZONE {}, 'DD/MM/YYYY HH24:MI')",
            litteral(&ecole.fuseau)
        ),
        "time without time zone" => format!("to_char({champ}, 'HH24:MI')"),
        "boolean" => format!("CASE WHEN {champ} THEN 'Oui' WHEN NOT {champ} THEN 'Non' END"),
        "numeric" => format!("replace(trim_scale({champ})::text, '.', ',')"),
        "text[]" => format!("array_to_string({champ}, ', ')"),
        "uuid[]" => format!(
            "(SELECT string_agg(c.display_name, ', ' ORDER BY c.display_name) FROM classes c \
             WHERE c.tenant_id = {alias}.tenant_id AND c.id = ANY({champ}))"
        ),
        "inet" => format!("host({champ})"),
        "text" => match mots {
            Some(mots) => {
                let cas: String = mots
                    .iter()
                    .map(|(code, mot)| format!(" WHEN {} THEN {}", litteral(code), litteral(mot)))
                    .collect();
                format!("CASE {champ}{cas} ELSE {champ} END")
            }
            None => champ,
        },
        _ => format!("{champ}::text"),
    }
}

/// `true` si la colonne sort dans le tableau de sa table.
pub fn est_exportee(table: &str, colonne: &str) -> bool {
    let propre = TITRES_PROPRES
        .iter()
        .any(|(t, c, _)| *t == table && *c == colonne);
    (propre || !est_ecartee(colonne)) && (colonne == "id" || titre(table, colonne).is_some())
}

/// Colonnes du tableau d'une table, dans l'ordre du fichier.
pub fn colonnes(table: &str, structure: &Structure, ecole: &Ecole) -> Vec<Colonne> {
    let base = structure.get(table).map(Vec::as_slice).unwrap_or_default();
    let personnes = structure
        .get("persons")
        .map(Vec::as_slice)
        .unwrap_or_default();
    let simple = |titre: String, sql: String| Colonne {
        titre,
        sql,
        ecriture: Ecriture::Telle,
    };
    let mut lisibles = Vec::new();
    let mut identifiants = Vec::new();
    let mut devise_ecrite = false;
    for colonne in base.iter().filter(|c| est_exportee(table, &c.nom)) {
        let champ = format!("t.{}", colonne.nom);
        if colonne.nom == "id" {
            identifiants.insert(
                0,
                simple("Identifiant".to_string(), "t.id::text".to_string()),
            );
            continue;
        }
        let Some(nom) = titre(table, &colonne.nom) else {
            continue;
        };
        if colonne.nom == "person_id" {
            for identite in personnes
                .iter()
                .filter(|c| IDENTITE.contains(&c.nom.as_str()))
            {
                let nom = titre("persons", &identite.nom).unwrap_or(&identite.nom);
                lisibles.push(simple(
                    nom.to_string(),
                    valeur("p", "persons", identite, ecole),
                ));
            }
            identifiants.push(simple(
                format!("{nom} (identifiant)"),
                format!("{champ}::text"),
            ));
            continue;
        }
        if let Some(cible) = &colonne.cible {
            let designation = designer(cible, &champ, ecole);
            let compte = matches!(designation, Some((_, true)));
            if let Some((sql, _)) = designation {
                lisibles.push(Colonne {
                    titre: nom.to_string(),
                    sql,
                    ecriture: if compte {
                        Ecriture::Compte
                    } else {
                        Ecriture::Telle
                    },
                });
            }
            // Un compte est désigné par son adresse : son identifiant est le même dans
            // toutes les écoles de la personne, et n'a pas à sortir de celle-ci.
            if !compte {
                identifiants.push(simple(
                    format!("{nom} (identifiant)"),
                    format!("{champ}::text"),
                ));
            }
            continue;
        }
        if let Some((_, _, genre, tables)) = RATTACHEMENTS
            .iter()
            .find(|(t, c, _, _)| *t == table && *c == colonne.nom)
        {
            let cas: String = tables
                .iter()
                .filter_map(|(code, cible)| {
                    let (sql, _) = designer(cible, &champ, ecole)?;
                    Some(format!(" WHEN {} THEN {sql}", litteral(code)))
                })
                .collect();
            lisibles.push(simple(
                "Lequel".to_string(),
                format!("CASE t.{genre}{cas} END"),
            ));
            identifiants.push(simple(nom.to_string(), format!("{champ}::text")));
            continue;
        }
        if (table, colonne.nom.as_str()) == ("audit_events", "action") {
            lisibles.push(Colonne {
                titre: nom.to_string(),
                sql: champ.clone(),
                ecriture: Ecriture::Action,
            });
            identifiants.push(simple(format!("{nom} (code)"), champ));
            continue;
        }
        if colonne.nom.ends_with("_minor") {
            let (sql, donnee) = devise(table, &colonne.nom, base, ecole);
            let commune = DEVISES
                .iter()
                .any(|(nom, portee, _)| *nom == table && *portee == "*");
            if commune && !donnee && !devise_ecrite {
                lisibles.push(simple("Devise".to_string(), sql.clone()));
                devise_ecrite = true;
            }
            lisibles.push(simple(nom.to_string(), montant(&champ, &sql)));
            if !commune && !donnee {
                lisibles.push(simple(format!("Devise : {nom}"), sql));
            }
            continue;
        }
        lisibles.push(simple(nom.to_string(), valeur("t", table, colonne, ecole)));
    }
    for (_, nom, sql) in COLONNES_AJOUTEES.iter().filter(|(t, _, _)| *t == table) {
        lisibles.push(simple((*nom).to_string(), avec_documents(sql, ecole)));
    }
    lisibles.append(&mut identifiants);
    lisibles
}

/// « Complexe scolaire Élimu » → « complexe-scolaire-elimu ».
pub fn nom_de_fichier(nom: &str) -> String {
    let propre: String = normaliser(nom)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect();
    let court: String = propre
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .take(60)
        .collect();
    if court.is_empty() {
        "ecole".to_string()
    } else {
        court.trim_end_matches('-').to_string()
    }
}

/// Complète un chemin de l'archive. Un document n'y a de fichier que si les documents sont
/// demandés ; il se range dans un dossier au nom de sa catégorie.
pub fn avec_documents(sql: &str, ecole: &Ecole) -> String {
    let dossiers: String = CATEGORIES
        .iter()
        .map(|c| {
            format!(
                " WHEN {} THEN {}",
                litteral(c.code),
                litteral(&nom_de_fichier(c.libelle))
            )
        })
        .collect();
    let demandes = if ecole.avec_documents {
        "true"
    } else {
        "false"
    };
    sql.replace(
        "{categorie}",
        &format!("CASE t.category{dossiers} ELSE 'autres' END"),
    )
    .replace("{documents}", demandes)
}

/// Lecture du tableau, du plus ancien au plus récent : les identifiants suivent le temps.
pub fn lecture(table: &str, colonnes: &[Colonne], structure: &Structure, ecole: &Ecole) -> String {
    let valeurs: Vec<&str> = colonnes.iter().map(|c| c.sql.as_str()).collect();
    let a_une_personne = structure
        .get(table)
        .is_some_and(|base| base.iter().any(|c| c.nom == "person_id"));
    let personne = if a_une_personne {
        " LEFT JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id"
    } else {
        ""
    };
    format!(
        "SELECT {} FROM {table} t{personne} WHERE t.tenant_id = '{}' ORDER BY t.id",
        valeurs.join(", "),
        ecole.id
    )
}

/// Factures que la plateforme a émises à l'école. Elles vivent hors des tables d'école :
/// chemin du tableau et titre.
pub const ABONNEMENT: (&str, &str) = (
    "7-finances/factures-de-l-abonnement",
    "Factures de l'abonnement à la plateforme",
);

/// Colonnes et lecture de [`ABONNEMENT`].
pub fn factures_d_abonnement() -> (Vec<Colonne>, String) {
    let jour = |champ: &str| format!("to_char((f ->> '{champ}')::date, 'DD/MM/YYYY')");
    let somme = |champ: &str| montant(&format!("(f ->> '{champ}')::bigint"), "f ->> 'currency'");
    let colonnes: Vec<Colonne> = [
        ("Numéro", "f ->> 'number'".to_string()),
        ("Description", "f ->> 'description'".to_string()),
        ("Début de la période", jour("period_start")),
        ("Fin de la période", jour("period_end")),
        ("Date d'émission", jour("issue_date")),
        ("Échéance", jour("due_date")),
        ("Devise", "f ->> 'currency'".to_string()),
        ("Montant", somme("amount_minor")),
        ("Avoirs", somme("credited_minor")),
        ("Payé", somme("paid_minor")),
        ("Reste dû", somme("balance_minor")),
    ]
    .into_iter()
    .map(|(titre, sql)| Colonne {
        titre: titre.to_string(),
        sql,
        ecriture: Ecriture::Telle,
    })
    .collect();
    let valeurs: Vec<&str> = colonnes.iter().map(|c| c.sql.as_str()).collect();
    let lecture = format!(
        "SELECT {} FROM jsonb_array_elements(saas_factures_etablissement(10000, 0) -> 'items') f",
        valeurs.join(", ")
    );
    (colonnes, lecture)
}
