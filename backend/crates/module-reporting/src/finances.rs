//! Finances bi-devises (FR-RPT-005) : facturé, encaissé, reste dû, dépenses.
//!
//! Chaque montant reste dans sa devise. La seule addition entre devises porte
//! sur les équivalents figés à l'opération (`base_amount_minor`) : aucun taux
//! n'est appliqué ici (modèle de domaine § 9.1).

use std::collections::BTreeMap;

use chrono::{Datelike, Days, NaiveDate};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::contexte::{Contexte, Filtres, Portee, date_fr};
use crate::rapport::{Cellule, Ligne, Nature, Rapport, Tableau, colonne};

/// Ce que l'acteur peut voir : l'encaissement se lit par élève donc par
/// classe ; une dépense n'a pas de classe et demande un accès complet.
struct Acces {
    factures: Portee,
    paiements: Portee,
    depenses: bool,
}

/// Paramètres communs aux requêtes, calculés une fois.
struct Cadre<'a> {
    tenant_id: Uuid,
    contexte: &'a Contexte,
    du: NaiveDate,
    au: NaiveDate,
    devise: Option<&'static str>,
    mode: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Flux {
    facture: i64,
    avoir: i64,
    reste_du: i64,
    encaisse: i64,
    encaisse_base: i64,
    rembourse: i64,
    rembourse_base: i64,
    depense: i64,
    depense_base: i64,
}

impl Flux {
    fn cumuler(&mut self, autre: Self) {
        self.facture += autre.facture;
        self.avoir += autre.avoir;
        self.reste_du += autre.reste_du;
        self.encaisse += autre.encaisse;
        self.encaisse_base += autre.encaisse_base;
        self.rembourse += autre.rembourse;
        self.rembourse_base += autre.rembourse_base;
        self.depense += autre.depense;
        self.depense_base += autre.depense_base;
    }

    fn net(self) -> i64 {
        self.encaisse - self.rembourse - self.depense
    }

    fn net_base(self) -> i64 {
        self.encaisse_base - self.rembourse_base - self.depense_base
    }
}

type LigneFlux = (NaiveDate, String, String, i64, i64, i64, i64, i64);

pub async fn construire(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    filtres: &Filtres,
    listes: bool,
) -> Result<Rapport, ErreurApi> {
    let factures = Portee::classes_entieres(&op.perimetre("invoice.read").await?);
    let paiements = Portee::classes_entieres(&op.perimetre("payment.read").await?);
    let depenses_permises = op.peut("expense.read") && op.perimetre("expense.read").await?.complet;
    let (factures, nom_classe) = factures.restreindre(op, contexte, filtres.classe).await?;
    let (paiements, _) = paiements.restreindre(op, contexte, filtres.classe).await?;
    let (du, au) = intervalle(contexte, filtres);
    let cadre = Cadre {
        tenant_id: op.acteur.tenant_id(),
        contexte,
        du,
        au,
        devise: filtres.devise.map(kernel::Devise::code),
        mode: filtres.mode_paiement,
    };
    let nom_mode = nom_du_mode(op, &cadre).await?;
    let acces = Acces {
        factures,
        paiements,
        // Une dépense ne se rattache ni à une classe ni à un mode d'encaissement.
        depenses: depenses_permises && filtres.classe.is_none() && filtres.mode_paiement.is_none(),
    };

    let flux = flux_mensuels(op, &cadre, &acces).await?;
    let mut par_devise: BTreeMap<String, Flux> = BTreeMap::new();
    let mut par_base: BTreeMap<String, Flux> = BTreeMap::new();
    for ((_, devise, base), flux) in &flux {
        par_devise.entry(devise.clone()).or_default().cumuler(*flux);
        if !base.is_empty() {
            par_base.entry(base.clone()).or_default().cumuler(*flux);
        }
    }

    let mut tableaux = vec![
        synthese(&par_devise, acces.depenses),
        par_mois(&flux, acces.depenses),
        equivalents(&flux, &par_base, acces.depenses),
        par_mode(op, &cadre, &acces).await?,
    ];
    if filtres.mode_paiement.is_none() {
        tableaux.push(par_classe(op, &cadre, &acces).await?);
    }
    tableaux.retain(|tableau| !tableau.lignes.is_empty());
    let annules = paiements_annules(op, &cadre, &acces).await?;
    if listes {
        tableaux.push(journal(op, &cadre, &acces).await?);
    }

    let mut lisibles = vec![match (filtres.du, filtres.au) {
        (None, None) => format!("Année {}, à ce jour", contexte.annee_nom),
        (Some(du), None) => format!("Depuis le {}", date_fr(du)),
        (None, Some(au)) => format!("Jusqu'au {}", date_fr(au)),
        (Some(du), Some(au)) => format!("Du {} au {}", date_fr(du), date_fr(au)),
    }];
    lisibles.extend(nom_classe.map(|nom| format!("Classe : {nom}")));
    lisibles.extend(nom_mode.map(|nom| format!("Mode : {nom}")));
    lisibles.extend(cadre.devise.map(|code| format!("Devise : {code}")));
    let mut avis = Vec::new();
    if tableaux.is_empty() {
        avis.push("Aucune opération dans cet intervalle.".to_string());
    }
    if annules > 0 {
        avis.push(format!(
            "{annules} paiement{} annulé{} dans cet intervalle : non compté{}.",
            if annules > 1 { "s" } else { "" },
            if annules > 1 { "s" } else { "" },
            if annules > 1 { "s" } else { "" },
        ));
    }
    if !acces.depenses {
        avis.push(if depenses_permises {
            "Les dépenses ne sont pas présentées avec un filtre de classe ou de mode.".into()
        } else {
            "Les dépenses ne sont pas présentées : votre rôle n'y donne pas accès.".into()
        });
    }
    Ok(Rapport {
        code: "finance",
        titre: "Finances",
        filtres: lisibles,
        tableaux,
        listes: vec![("payments", "Journal des encaissements")],
        definitions: definitions(&contexte.devise_base),
        avis,
    })
}

/// Une inscription se paie souvent avant la rentrée, et un impayé après la fin
/// de l'année : sans dates choisies, seule l'année de l'opération compte.
fn intervalle(contexte: &Contexte, filtres: &Filtres) -> (NaiveDate, NaiveDate) {
    (
        filtres.du.unwrap_or(contexte.annee_debut - Days::new(366)),
        filtres
            .au
            .unwrap_or(contexte.annee_fin.max(contexte.aujourdhui)),
    )
}

fn definitions(base: &str) -> Vec<(&'static str, String)> {
    vec![
        (
            "Facturé",
            "Total des factures émises dans l'intervalle, remises déduites, factures annulées \
             exclues, avant avoirs, dans la devise de la facture."
                .into(),
        ),
        (
            "Avoirs",
            "Corrections accordées à ce jour sur ces mêmes factures. Facturé − avoirs − réglé = \
             reste dû."
                .into(),
        ),
        (
            "Reste dû",
            "Solde actuel de ces mêmes factures. Un paiement en francs peut solder une facture \
             en dollars : « facturé − encaissé » n'est donc pas le reste dû."
                .into(),
        ),
        (
            "Encaissé",
            "Paiements validés reçus dans l'intervalle, dans la devise remise, trop-perçus \
             compris. Les paiements annulés n'y sont pas."
                .into(),
        ),
        (
            "Dépenses",
            "Dépenses payées dans l'intervalle, hors salaires versés par la paie.".into(),
        ),
        (
            "Solde de caisse",
            "Encaissé − remboursé − dépensé, par devise.".into(),
        ),
        (
            "Équivalent",
            format!(
                "Contre-valeur en {base} figée au taux du jour de chaque opération ; elle n'est \
                 jamais recalculée."
            ),
        ),
    ]
}

async fn nom_du_mode(
    op: &mut Operation<'_>,
    cadre: &Cadre<'_>,
) -> Result<Option<String>, ErreurApi> {
    let Some(mode) = cadre.mode else {
        return Ok(None);
    };
    sqlx::query_scalar("SELECT name FROM payment_methods WHERE tenant_id = $1 AND id = $2")
        .bind(cadre.tenant_id)
        .bind(mode)
        .fetch_optional(&mut **op)
        .await?
        .map(Some)
        .ok_or_else(|| ErreurApi::introuvable("Mode de paiement introuvable."))
}

/// Flux par (mois, devise, devise de référence figée). Une facture n'a pas
/// d'équivalent : sa devise de référence est vide.
async fn flux_mensuels(
    op: &mut Operation<'_>,
    cadre: &Cadre<'_>,
    acces: &Acces,
) -> Result<BTreeMap<(NaiveDate, String, String), Flux>, ErreurApi> {
    let mut flux: BTreeMap<(NaiveDate, String, String), Flux> = BTreeMap::new();
    // Colonnes : mois, devise, référence, montant, équivalent, reste dû, avoirs, nature.
    let lignes: Vec<LigneFlux> = sqlx::query_as(
        "SELECT date_trunc('month', i.issue_date)::date, i.currency, '',
                sum(i.total_minor)::bigint, 0::bigint, sum(i.balance_minor)::bigint,
                sum(i.credited_minor)::bigint, 1::bigint
         FROM invoices i
         JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
         WHERE i.tenant_id = $1 AND i.academic_year_id = $2
           AND i.status IN ('issued', 'partially_paid', 'paid')
           AND i.issue_date BETWEEN $3 AND $4 AND $10::uuid IS NULL
           AND ($5 OR e.class_id = ANY($6)) AND ($9::text IS NULL OR i.currency = $9)
         GROUP BY 1, 2
         UNION ALL
         SELECT date_trunc('month', p.paid_at AT TIME ZONE $12)::date, p.currency, p.base_currency,
                sum(p.amount_minor)::bigint, sum(p.base_amount_minor)::bigint, 0::bigint,
                0::bigint, 2::bigint
         FROM payments p
         WHERE p.tenant_id = $1 AND p.academic_year_id = $2 AND p.status = 'validated'
           AND p.paid_at >= ($3::date::timestamp AT TIME ZONE $12)
           AND p.paid_at < (($4::date + 1)::timestamp AT TIME ZONE $12)
           AND ($7 OR EXISTS (
               SELECT 1 FROM enrollments e WHERE e.tenant_id = p.tenant_id
                 AND e.student_id = p.student_id AND e.academic_year_id = p.academic_year_id
                 AND e.class_id = ANY($8)))
           AND ($9::text IS NULL OR p.currency = $9)
           AND ($10::uuid IS NULL OR p.payment_method_id = $10)
         GROUP BY 1, 2, 3
         UNION ALL
         SELECT date_trunc('month', r.paid_at AT TIME ZONE $12)::date, r.currency, p.base_currency,
                sum(r.amount_minor)::bigint, sum(r.base_amount_minor)::bigint, 0::bigint,
                0::bigint, 3::bigint
         FROM refunds r
         JOIN payments p ON p.tenant_id = r.tenant_id AND p.id = r.payment_id
         WHERE r.tenant_id = $1 AND p.academic_year_id = $2 AND r.status = 'paid'
           AND r.paid_at >= ($3::date::timestamp AT TIME ZONE $12)
           AND r.paid_at < (($4::date + 1)::timestamp AT TIME ZONE $12)
           AND ($7 OR EXISTS (
               SELECT 1 FROM enrollments e WHERE e.tenant_id = p.tenant_id
                 AND e.student_id = p.student_id AND e.academic_year_id = p.academic_year_id
                 AND e.class_id = ANY($8)))
           AND ($9::text IS NULL OR r.currency = $9)
           AND ($10::uuid IS NULL OR p.payment_method_id = $10)
         GROUP BY 1, 2, 3
         UNION ALL
         SELECT date_trunc('month', d.paid_at AT TIME ZONE $12)::date, d.currency, $13,
                sum(d.amount_minor)::bigint, sum(d.base_amount_minor)::bigint, 0::bigint,
                0::bigint, 4::bigint
         FROM expenses d
         WHERE $11 AND d.tenant_id = $1 AND d.academic_year_id = $2 AND d.status = 'paid'
           AND d.paid_at >= ($3::date::timestamp AT TIME ZONE $12)
           AND d.paid_at < (($4::date + 1)::timestamp AT TIME ZONE $12)
           AND ($9::text IS NULL OR d.currency = $9)
         GROUP BY 1, 2",
    )
    .bind(cadre.tenant_id)
    .bind(cadre.contexte.annee_id)
    .bind(cadre.du)
    .bind(cadre.au)
    .bind(acces.factures.tout)
    .bind(&acces.factures.classes)
    .bind(acces.paiements.tout)
    .bind(&acces.paiements.classes)
    .bind(cadre.devise)
    .bind(cadre.mode)
    .bind(acces.depenses)
    .bind(&cadre.contexte.fuseau)
    .bind(&cadre.contexte.devise_base)
    .fetch_all(&mut **op)
    .await?;
    for (mois, devise, base, montant, equivalent, reste_du, avoir, nature) in lignes {
        let ajout = match nature {
            1 => Flux {
                facture: montant,
                avoir,
                reste_du,
                ..Flux::default()
            },
            2 => Flux {
                encaisse: montant,
                encaisse_base: equivalent,
                ..Flux::default()
            },
            3 => Flux {
                rembourse: montant,
                rembourse_base: equivalent,
                ..Flux::default()
            },
            _ => Flux {
                depense: montant,
                depense_base: equivalent,
                ..Flux::default()
            },
        };
        flux.entry((mois, devise, base)).or_default().cumuler(ajout);
    }
    Ok(flux)
}

fn synthese(par_devise: &BTreeMap<String, Flux>, depenses: bool) -> Tableau {
    // Une ligne par devise : l'USD et le CDF ne s'additionnent pas.
    let mut colonnes = vec![
        colonne("currency", "Devise", Nature::Texte),
        colonne("invoiced", "Facturé", Nature::Montant),
        colonne("credited", "Avoirs", Nature::Montant),
        colonne("balance", "Reste dû", Nature::Montant),
        colonne("collected", "Encaissé", Nature::Montant),
        colonne("refunded", "Remboursé", Nature::Montant),
    ];
    if depenses {
        colonnes.push(colonne("expenses", "Dépenses", Nature::Montant));
        colonnes.push(colonne("net", "Solde de caisse", Nature::Montant));
    }
    let lignes = par_devise
        .iter()
        .rev()
        .map(|(devise, flux)| {
            let mut cellules = vec![
                Cellule::texte(devise),
                Cellule::montant(flux.facture, devise),
                Cellule::montant(flux.avoir, devise),
                Cellule::montant(flux.reste_du, devise),
                Cellule::montant(flux.encaisse, devise),
                Cellule::montant(flux.rembourse, devise),
            ];
            if depenses {
                cellules.push(Cellule::montant(flux.depense, devise));
                cellules.push(Cellule::montant(flux.net(), devise));
            }
            Ligne::nouvelle(cellules)
        })
        .collect();
    Tableau::nouveau("summary", "Synthèse par devise", colonnes, lignes)
}

fn par_mois(flux: &BTreeMap<(NaiveDate, String, String), Flux>, depenses: bool) -> Tableau {
    let mut mois: BTreeMap<(NaiveDate, String), Flux> = BTreeMap::new();
    for ((jour, devise, _), valeurs) in flux {
        mois.entry((*jour, devise.clone()))
            .or_default()
            .cumuler(*valeurs);
    }
    let mut colonnes = vec![
        colonne("month", "Mois", Nature::Mois),
        colonne("invoiced", "Facturé", Nature::Montant),
        colonne("collected", "Encaissé", Nature::Montant),
        colonne("refunded", "Remboursé", Nature::Montant),
    ];
    if depenses {
        colonnes.push(colonne("expenses", "Dépenses", Nature::Montant));
    }
    let lignes = mois
        .into_iter()
        .map(|((jour, devise), flux)| {
            let mut cellules = vec![
                Cellule::Jour(jour),
                Cellule::montant(flux.facture, &devise),
                Cellule::montant(flux.encaisse, &devise),
                Cellule::montant(flux.rembourse, &devise),
            ];
            if depenses {
                cellules.push(Cellule::montant(flux.depense, &devise));
            }
            Ligne::nouvelle(cellules)
        })
        .collect();
    Tableau::nouveau("by_month", "Par mois et par devise", colonnes, lignes)
}

/// Vue consolidée : seulement des équivalents déjà figés, par devise de
/// référence (elle a pu changer au cours de la vie de l'établissement).
fn equivalents(
    flux: &BTreeMap<(NaiveDate, String, String), Flux>,
    par_base: &BTreeMap<String, Flux>,
    depenses: bool,
) -> Tableau {
    let mut mois: BTreeMap<(NaiveDate, String), Flux> = BTreeMap::new();
    for ((jour, _, base), valeurs) in flux {
        if !base.is_empty() {
            mois.entry((*jour, base.clone()))
                .or_default()
                .cumuler(*valeurs);
        }
    }
    let mut colonnes = vec![
        colonne("month", "Mois", Nature::Mois),
        colonne("collected", "Encaissé", Nature::Montant),
        colonne("refunded", "Remboursé", Nature::Montant),
    ];
    if depenses {
        colonnes.push(colonne("expenses", "Dépenses", Nature::Montant));
        colonnes.push(colonne("net", "Solde", Nature::Montant));
    }
    let cellules = |premiere: Cellule, flux: &Flux, base: &str| {
        let mut cellules = vec![
            premiere,
            Cellule::montant(flux.encaisse_base, base),
            Cellule::montant(flux.rembourse_base, base),
        ];
        if depenses {
            cellules.push(Cellule::montant(flux.depense_base, base));
            cellules.push(Cellule::montant(flux.net_base(), base));
        }
        Ligne::nouvelle(cellules)
    };
    let lignes = mois
        .iter()
        .map(|((jour, base), flux)| cellules(Cellule::Jour(*jour), flux, base))
        .collect();
    let totaux = par_base
        .iter()
        .map(|(base, flux)| cellules(Cellule::texte("Total général"), flux, base))
        .collect();
    let tableau = Tableau::nouveau(
        "equivalents",
        "Toutes devises, en équivalent figé",
        colonnes,
        lignes,
    )
    .avec_totaux(totaux);
    // Un axe ne porte qu'une unité.
    if par_base.len() == 1 {
        tableau.avec_graphique("month", "collected")
    } else {
        tableau
    }
}

async fn par_mode(
    op: &mut Operation<'_>,
    cadre: &Cadre<'_>,
    acces: &Acces,
) -> Result<Tableau, ErreurApi> {
    let modes: Vec<(String, String, String, i64, i64, i64)> = sqlx::query_as(
        "SELECT m.name, x.currency, x.base_currency, x.nombre, x.montant, x.equivalent
         FROM (
             SELECT p.payment_method_id, p.currency, p.base_currency, count(*) AS nombre,
                    sum(p.amount_minor)::bigint AS montant,
                    sum(p.base_amount_minor)::bigint AS equivalent
             FROM payments p
             WHERE p.tenant_id = $1 AND p.academic_year_id = $2 AND p.status = 'validated'
               AND p.paid_at >= ($3::date::timestamp AT TIME ZONE $9)
               AND p.paid_at < (($4::date + 1)::timestamp AT TIME ZONE $9)
               AND ($5 OR EXISTS (
                   SELECT 1 FROM enrollments e WHERE e.tenant_id = p.tenant_id
                     AND e.student_id = p.student_id AND e.academic_year_id = p.academic_year_id
                     AND e.class_id = ANY($6)))
               AND ($7::text IS NULL OR p.currency = $7)
               AND ($8::uuid IS NULL OR p.payment_method_id = $8)
             GROUP BY 1, 2, 3
         ) x
         JOIN payment_methods m ON m.tenant_id = $1 AND m.id = x.payment_method_id
         ORDER BY m.name, x.currency DESC, x.base_currency",
    )
    .bind(cadre.tenant_id)
    .bind(cadre.contexte.annee_id)
    .bind(cadre.du)
    .bind(cadre.au)
    .bind(acces.paiements.tout)
    .bind(&acces.paiements.classes)
    .bind(cadre.devise)
    .bind(cadre.mode)
    .bind(&cadre.contexte.fuseau)
    .fetch_all(&mut **op)
    .await?;
    let lignes = modes
        .into_iter()
        .map(|(mode, devise, base, nombre, montant, equivalent)| {
            Ligne::nouvelle(vec![
                Cellule::Texte(mode),
                Cellule::Entier(nombre),
                Cellule::montant(montant, &devise),
                Cellule::montant(equivalent, &base),
            ])
        })
        .collect();
    Ok(Tableau::nouveau(
        "by_method",
        "Encaissements par mode de paiement",
        vec![
            colonne("method", "Mode", Nature::Texte),
            colonne("count", "Paiements", Nature::Entier),
            colonne("collected", "Encaissé", Nature::Montant),
            colonne("equivalent", "Équivalent", Nature::Montant),
        ],
        lignes,
    ))
}

type LigneClasse = (Uuid, String, String, i64, i64, i64, i64, i64, i64, i64);

async fn par_classe(
    op: &mut Operation<'_>,
    cadre: &Cadre<'_>,
    acces: &Acces,
) -> Result<Tableau, ErreurApi> {
    // Retard : même règle que le module des finances, échéance par échéance.
    let classes: Vec<LigneClasse> = sqlx::query_as(
        "SELECT c.id, c.display_name, i.currency, sum(i.total_minor)::bigint,
                sum(i.credited_minor)::bigint, sum(i.paid_minor)::bigint,
                sum(i.balance_minor)::bigint,
                coalesce(sum(t.retard), 0)::bigint, count(*) FILTER (WHERE t.retard > 0),
                count(*)
         FROM invoices i
         JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
         JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
         LEFT JOIN (
             SELECT invoice_id, sum(amount_minor - paid_minor) AS retard
             FROM echeances_en_vigueur
             WHERE tenant_id = $1 AND due_date < $8 AND paid_minor < amount_minor
             GROUP BY invoice_id
         ) t ON t.invoice_id = i.id AND i.status IN ('issued', 'partially_paid')
         WHERE i.tenant_id = $1 AND i.academic_year_id = $2
           AND i.status IN ('issued', 'partially_paid', 'paid')
           AND i.issue_date BETWEEN $3 AND $4 AND ($5 OR e.class_id = ANY($6))
           AND ($7::text IS NULL OR i.currency = $7)
         GROUP BY c.id, c.display_name, i.currency
         ORDER BY c.display_name, i.currency DESC",
    )
    .bind(cadre.tenant_id)
    .bind(cadre.contexte.annee_id)
    .bind(cadre.du)
    .bind(cadre.au)
    .bind(acces.factures.tout)
    .bind(&acces.factures.classes)
    .bind(cadre.devise)
    .bind(cadre.contexte.aujourdhui)
    .fetch_all(&mut **op)
    .await?;
    let mut totaux: BTreeMap<String, [i64; 7]> = BTreeMap::new();
    let mut lignes = Vec::with_capacity(classes.len());
    for (id, nom, devise, facture, avoir, paye, reste, retard, en_retard, nombre) in classes {
        let valeurs = [nombre, facture, avoir, paye, reste, retard, en_retard];
        let total = totaux.entry(devise.clone()).or_default();
        for (cumul, valeur) in total.iter_mut().zip(valeurs) {
            *cumul += valeur;
        }
        lignes.push(
            ligne_recouvrement(Cellule::Texte(nom), &devise, valeurs).avec_lien(
                cadre
                    .contexte
                    .lien_web(&format!("/finances/factures?class_id={id}")),
            ),
        );
    }
    Ok(Tableau::nouveau(
        "by_class",
        "Recouvrement par classe",
        vec![
            colonne("class", "Classe", Nature::Texte),
            colonne("invoices", "Factures", Nature::Entier),
            colonne("invoiced", "Facturé", Nature::Montant),
            colonne("credited", "Avoirs", Nature::Montant),
            colonne("paid", "Réglé", Nature::Montant),
            colonne("balance", "Reste dû", Nature::Montant),
            colonne("overdue", "En retard", Nature::Montant),
            colonne("overdue_count", "Factures en retard", Nature::Entier),
            colonne("rate", "Recouvrement", Nature::Pourcentage),
        ],
        lignes,
    )
    .avec_totaux(
        totaux
            .into_iter()
            .rev()
            .map(|(devise, valeurs)| {
                ligne_recouvrement(
                    Cellule::Texte(format!("Total général {devise}")),
                    &devise,
                    valeurs,
                )
            })
            .collect(),
    ))
}

fn ligne_recouvrement(premiere: Cellule, devise: &str, valeurs: [i64; 7]) -> Ligne {
    let [nombre, facture, avoir, paye, reste, retard, en_retard] = valeurs;
    Ligne::nouvelle(vec![
        premiere,
        Cellule::Entier(nombre),
        Cellule::montant(facture, devise),
        Cellule::montant(avoir, devise),
        Cellule::montant(paye, devise),
        Cellule::montant(reste, devise),
        Cellule::montant(retard, devise),
        Cellule::Entier(en_retard),
        // Un avoir n'est plus à recouvrer.
        Cellule::part(paye, facture - avoir),
    ])
}

async fn paiements_annules(
    op: &mut Operation<'_>,
    cadre: &Cadre<'_>,
    acces: &Acces,
) -> Result<i64, ErreurApi> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM payments p
         WHERE p.tenant_id = $1 AND p.academic_year_id = $2 AND p.status = 'reversed'
           AND p.paid_at >= ($3::date::timestamp AT TIME ZONE $9)
           AND p.paid_at < (($4::date + 1)::timestamp AT TIME ZONE $9)
           AND ($5 OR EXISTS (
               SELECT 1 FROM enrollments e WHERE e.tenant_id = p.tenant_id
                 AND e.student_id = p.student_id AND e.academic_year_id = p.academic_year_id
                 AND e.class_id = ANY($6)))
           AND ($7::text IS NULL OR p.currency = $7)
           AND ($8::uuid IS NULL OR p.payment_method_id = $8)",
    )
    .bind(cadre.tenant_id)
    .bind(cadre.contexte.annee_id)
    .bind(cadre.du)
    .bind(cadre.au)
    .bind(acces.paiements.tout)
    .bind(&acces.paiements.classes)
    .bind(cadre.devise)
    .bind(cadre.mode)
    .bind(&cadre.contexte.fuseau)
    .fetch_one(&mut **op)
    .await?)
}

type LigneJournal = (
    Uuid,
    NaiveDate,
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    i64,
    String,
    i64,
    String,
);

async fn journal(
    op: &mut Operation<'_>,
    cadre: &Cadre<'_>,
    acces: &Acces,
) -> Result<Tableau, ErreurApi> {
    let paiements: Vec<LigneJournal> = sqlx::query_as(
        "SELECT p.id, (p.paid_at AT TIME ZONE $9)::date, p.number,
                concat_ws(' ', pe.last_name, pe.middle_name, pe.first_name), c.display_name,
                m.name, p.reference, p.amount_minor, p.currency, p.base_amount_minor,
                p.base_currency
         FROM payments p
         JOIN payment_methods m ON m.tenant_id = p.tenant_id AND m.id = p.payment_method_id
         JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
         JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
         LEFT JOIN (
             SELECT DISTINCT ON (student_id) student_id, class_id FROM enrollments
             WHERE tenant_id = $1 AND academic_year_id = $2
             ORDER BY student_id, (status = 'active') DESC, enrollment_date DESC
         ) e ON e.student_id = p.student_id
         LEFT JOIN classes c ON c.tenant_id = p.tenant_id AND c.id = e.class_id
         WHERE p.tenant_id = $1 AND p.academic_year_id = $2 AND p.status = 'validated'
           AND p.paid_at >= ($3::date::timestamp AT TIME ZONE $9)
           AND p.paid_at < (($4::date + 1)::timestamp AT TIME ZONE $9)
           AND ($5 OR EXISTS (
               SELECT 1 FROM enrollments v WHERE v.tenant_id = p.tenant_id
                 AND v.student_id = p.student_id AND v.academic_year_id = p.academic_year_id
                 AND v.class_id = ANY($6)))
           AND ($7::text IS NULL OR p.currency = $7)
           AND ($8::uuid IS NULL OR p.payment_method_id = $8)
         ORDER BY p.paid_at DESC, p.number LIMIT 20001",
    )
    .bind(cadre.tenant_id)
    .bind(cadre.contexte.annee_id)
    .bind(cadre.du)
    .bind(cadre.au)
    .bind(acces.paiements.tout)
    .bind(&acces.paiements.classes)
    .bind(cadre.devise)
    .bind(cadre.mode)
    .bind(&cadre.contexte.fuseau)
    .fetch_all(&mut **op)
    .await?;
    let lignes = paiements
        .into_iter()
        .map(
            |(id, jour, numero, eleve, classe, mode, reference, montant, devise, eq, base)| {
                Ligne::nouvelle(vec![
                    Cellule::Jour(jour),
                    Cellule::Texte(numero),
                    Cellule::Texte(eleve),
                    classe.into(),
                    Cellule::Texte(mode),
                    reference.into(),
                    Cellule::montant(montant, &devise),
                    Cellule::montant(eq, &base),
                ])
                .avec_lien(format!("/finances/paiements/{id}"))
            },
        )
        .collect();
    Ok(Tableau::nouveau(
        "payments",
        "Journal des encaissements",
        vec![
            colonne("date", "Date", Nature::Date),
            colonne("number", "Paiement", Nature::Texte),
            colonne("student", "Élève", Nature::Texte),
            colonne("class", "Classe", Nature::Texte),
            colonne("method", "Mode", Nature::Texte),
            colonne("reference", "Référence", Nature::Texte),
            colonne("collected", "Encaissé", Nature::Montant),
            colonne("equivalent", "Équivalent", Nature::Montant),
        ],
        lignes,
    ))
}

/// Premier jour du mois d'une date.
pub fn debut_du_mois(jour: NaiveDate) -> NaiveDate {
    jour.with_day(1).unwrap_or(jour)
}
