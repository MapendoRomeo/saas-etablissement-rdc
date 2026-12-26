//! Moteur de calcul de la paie : pur, sans base de données ni horloge.
//!
//! Il n'applique que les rubriques saisies par l'établissement. Aucun taux
//! légal, barème ni plancher n'y figure : la question Q28 n'est pas tranchée.
//!
//! 1. **Salaire de base** : chaque jour calendaire couvert par un contrat vaut
//!    1/N du salaire mensuel en vigueur ce jour-là, N étant le nombre de jours
//!    du mois. Un mois complet à salaire constant donne exactement le salaire
//!    du contrat ; une embauche, un départ ou une révision en cours de mois se
//!    proratise d'elle-même. Le jour calendaire est retenu parce qu'il ne
//!    suppose ni calendrier de travail ni nombre légal de jours ouvrables.
//! 2. **Absences non payées** : salaire mensuel × jours ÷ jours de travail du
//!    mois, que l'école saisit ; jamais plus que le salaire de base dû. Un jour
//!    vaut donc autant pour qui arrive en cours de mois. Elles diminuent le
//!    brut : aucune cotisation ne porte sur un salaire qui n'est pas dû.
//! 3. **Gains** : montant fixe, versé en entier, pourcentage du salaire de base
//!    dû, ou prix d'une unité × quantité du mois. Brut = base − absences + gains.
//! 4. **Retenues** : montant fixe, pourcentage du salaire de base ou du brut,
//!    prix d'une unité × quantité du mois.
//! 5. **Avances** : de la plus ancienne à la plus récente, dans la limite de ce
//!    qui reste après les retenues ; le surplus reste dû au cycle suivant.
//! 6. **Contributions patronales** : informatives, jamais déduites du net.
//!
//! Une personne sans contrat ce mois-là ne reçoit rien, sauf une somme convenue et
//! motivée ([`Exceptionnel`]) : elle part telle quelle, sans rubrique ni avance.
//!
//! Tout montant est un entier en unité mineure, arrondi une seule fois par
//! rubrique, au plus proche. Un pourcentage s'applique à l'assiette arrondie
//! qu'affiche la fiche, pour que chaque ligne se vérifie à la main.

use chrono::{Datelike, Months, NaiveDate};
use kernel::Devise;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use uuid::Uuid;

use crate::format::{decimal_lisible, montant_lisible};

/// Mois civil payé : le salaire d'un contrat est mensuel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Periode {
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    /// Saisis par l'école, exigés seulement pour retenir une absence.
    pub jours_de_travail: Option<Decimal>,
}

impl Periode {
    /// `None` si les dates ne délimitent pas un mois civil entier.
    pub fn mois(debut: NaiveDate, fin: NaiveDate) -> Option<Self> {
        let suivant = debut.checked_add_months(Months::new(1))?;
        (debut.day() == 1 && fin.succ_opt()? == suivant).then_some(Self {
            debut,
            fin,
            jours_de_travail: None,
        })
    }

    pub fn jours(&self) -> i64 {
        (self.fin - self.debut).num_days() + 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatContrat {
    EnVigueur,
    Suspendu,
    Termine,
}

#[derive(Debug, Clone)]
pub struct Contrat {
    pub id: Uuid,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
    pub etat: EtatContrat,
    pub devise: Devise,
    /// Salaire mensuel à la signature, avant toute révision.
    pub salaire_mensuel: i64,
    /// Par date d'effet croissante ; à date égale, la dernière saisie prévaut.
    pub revisions: Vec<Revision>,
    pub rubriques: Vec<Rubrique>,
}

#[derive(Debug, Clone)]
pub struct Revision {
    pub effet: NaiveDate,
    pub salaire_mensuel: i64,
    pub devise: Devise,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nature {
    Gain,
    Retenue,
    Patronale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assiette {
    SalaireBase,
    Brut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Valeur {
    Fixe(i64),
    Pourcentage {
        taux: Decimal,
        assiette: Assiette,
    },
    ParUnite {
        prix: i64,
        devise: Devise,
        quantite: Decimal,
    },
}

/// Rubrique rattachée à un contrat pour une durée donnée, ou saisie à la
/// quantité pour le mois.
#[derive(Debug, Clone)]
pub struct Rubrique {
    pub id: Uuid,
    pub libelle: String,
    pub nature: Nature,
    /// `None` : montant fixe jamais renseigné pour ce contrat.
    pub valeur: Option<Valeur>,
    pub ordre: i32,
    pub effet_du: NaiveDate,
    pub effet_au: Option<NaiveDate>,
    pub motif: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Avance {
    pub id: Uuid,
    pub motif: String,
    pub devise: Devise,
    /// Reste dû, déduction faite des cycles approuvés mais pas encore versés.
    pub reste: i64,
    /// Retenue maximale par cycle, si l'avance est étalée.
    pub par_cycle: Option<i64>,
    pub demandee_le: NaiveDate,
}

/// Net avant avances déjà réglé pour la même période (cycle correctif).
#[derive(Debug, Clone, Copy)]
pub struct Reglement {
    /// Absent : c'était un versement exceptionnel.
    pub contrat: Option<Uuid>,
    pub devise: Devise,
    pub montant: i64,
}

/// Somme convenue avec une personne sans contrat ce mois-là (BR-PAY-02).
#[derive(Debug, Clone)]
pub struct Exceptionnel {
    pub montant: i64,
    pub devise: Devise,
    pub motif: String,
}

#[derive(Debug, Clone, Default)]
pub struct Employe {
    pub contrats: Vec<Contrat>,
    pub avances: Vec<Avance>,
    pub deja_regle: Option<Reglement>,
    /// Jours non payés du mois, un élément par absence saisie.
    pub absences: Vec<Decimal>,
    /// Rubriques à l'unité saisies pour le mois.
    pub quantites: Vec<Rubrique>,
    pub exceptionnel: Option<Exceptionnel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NatureLigne {
    Base,
    Absence,
    Gain,
    Retenue,
    Avance,
    Patronale,
}

impl NatureLigne {
    /// Valeur de `payroll_item_details.kind`.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Absence => "absence",
            Self::Gain => "earning",
            Self::Retenue => "deduction",
            Self::Avance => "advance",
            Self::Patronale => "employer_contribution",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ligne {
    pub nature: NatureLigne,
    pub libelle: String,
    pub rubrique: Option<Uuid>,
    pub avance: Option<Uuid>,
    pub taux: Option<Decimal>,
    /// Base d'un pourcentage, prix d'une unité, ou salaire mensuel d'une absence.
    pub assiette: Option<i64>,
    /// Jours d'absence ou unités payées.
    pub quantite: Option<Decimal>,
    pub montant: i64,
    pub note: Option<String>,
}

/// Bulletin calculé : `net = brut − retenues − avances − déjà réglé +
/// trop-perçu`, toujours positif ou nul.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bulletin {
    /// Absent pour un versement exceptionnel.
    pub contrat: Option<Uuid>,
    pub devise: Devise,
    pub jours_couverts: i64,
    pub jours_periode: i64,
    pub base: i64,
    pub brut: i64,
    pub retenues: i64,
    pub avances: i64,
    pub patronal: i64,
    pub deja_regle: i64,
    pub trop_percu: i64,
    pub net: i64,
    pub lignes: Vec<Ligne>,
    pub remarques: Vec<Remarque>,
}

impl Bulletin {
    /// Faux pour un cycle correctif qui ne change rien à cet employé.
    pub fn a_regulariser(&self) -> bool {
        self.net != 0 || self.trop_percu != 0
    }
}

/// Empêche l'approbation du cycle tant qu'elle n'est pas corrigée, ou
/// l'employé écarté avec un motif.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anomalie {
    SansContrat,
    /// Le versement exceptionnel n'a plus lieu d'être : la personne a un contrat.
    ExceptionnelAvecContrat,
    ContratSuspendu,
    ContratSansDateDeFin,
    ContratsChevauchants,
    DevisesMultiples,
    RevisionAutreDevise {
        effet: NaiveDate,
    },
    RubriqueSansMontant {
        libelle: String,
    },
    GainSurBrut {
        libelle: String,
    },
    JoursDeTravailManquants,
    NetNegatif {
        devise: Devise,
        brut: i64,
        retenues: i64,
    },
    MontantHorsLimite,
}

/// Point à vérifier, sans blocage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Remarque {
    VersementExceptionnel { motif: String },
    Prorata { jours: i64, sur: i64 },
    SalaireNul,
    AvancePlafonnee { motif: String },
    AvanceAutreDevise { motif: String, devise: Devise },
    TropPercu,
}

fn valeur_absolue_arrondie(numerateur: i128, denominateur: i128) -> Option<i64> {
    i64::try_from((2 * numerateur + denominateur) / (2 * denominateur)).ok()
}

/// `montant × part ÷ tout`, arrondi une fois au plus proche.
fn proportion(montant: i64, part: Decimal, tout: Decimal) -> Option<i64> {
    Decimal::from(montant)
        .checked_mul(part)?
        .checked_div(tout)?
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .to_i64()
}

impl Contrat {
    fn salaire_au(&self, jour: NaiveDate) -> i64 {
        self.revisions
            .iter()
            .rev()
            .find(|revision| revision.effet <= jour)
            .map_or(self.salaire_mensuel, |revision| revision.salaire_mensuel)
    }

    /// Jours de la période couverts par le contrat.
    fn couverture(&self, periode: Periode) -> Option<(NaiveDate, NaiveDate)> {
        let debut = self.debut.max(periode.debut);
        let fin = self.fin.map_or(periode.fin, |fin| fin.min(periode.fin));
        (debut <= fin).then_some((debut, fin))
    }
}

/// Calcule la paie d'un employé. `correctif` : le cycle ne verse que l'écart
/// avec ce qui a déjà été réglé et ne retient aucune nouvelle avance.
pub fn calculer(
    periode: Periode,
    employe: &Employe,
    correctif: bool,
) -> Result<Bulletin, Vec<Anomalie>> {
    let mut contrats: Vec<(&Contrat, NaiveDate, NaiveDate)> = employe
        .contrats
        .iter()
        .filter_map(|contrat| {
            let (debut, fin) = contrat.couverture(periode)?;
            Some((contrat, debut, fin))
        })
        .collect();
    contrats.sort_by_key(|(contrat, _, _)| contrat.debut);

    // Le dernier contrat du mois donne la devise et l'identité de la ligne. Un
    // employé déjà payé dont le contrat a disparu garde celui du cycle d'origine.
    let (contrat, devise) = match (contrats.last(), employe.deja_regle) {
        (Some(_), _) if employe.exceptionnel.is_some() => {
            return Err(vec![Anomalie::ExceptionnelAvecContrat]);
        }
        (Some((contrat, _, _)), _) => (Some(contrat.id), contrat.devise),
        (None, deja_regle) => match (&employe.exceptionnel, deja_regle) {
            (Some(somme), _) => return verser_somme(periode, somme, deja_regle),
            (None, Some(reglement)) => (reglement.contrat, reglement.devise),
            (None, None) => return Err(vec![Anomalie::SansContrat]),
        },
    };
    let anomalies = verifier_contrats(&contrats, employe.deja_regle, devise, periode);
    if !anomalies.is_empty() {
        return Err(anomalies);
    }

    let hors_limite = || vec![Anomalie::MontantHorsLimite];
    let mut remarques = Vec::new();
    let jours_periode = periode.jours();
    let (base, jours_couverts, note) =
        salaire_de_base(&contrats, jours_periode, devise).ok_or_else(hors_limite)?;
    let mut lignes = vec![Ligne {
        nature: NatureLigne::Base,
        libelle: "Salaire de base".into(),
        rubrique: None,
        avance: None,
        taux: None,
        assiette: None,
        quantite: None,
        montant: base,
        note,
    }];
    if jours_couverts < jours_periode && !contrats.is_empty() {
        remarques.push(Remarque::Prorata {
            jours: jours_couverts,
            sur: jours_periode,
        });
    }

    let mut totaux = Totaux {
        brut: base,
        ..Totaux::default()
    };
    let absence: Decimal = employe.absences.iter().sum();
    if absence > Decimal::ZERO && !contrats.is_empty() {
        let Some(travail) = periode.jours_de_travail else {
            return Err(vec![Anomalie::JoursDeTravailManquants]);
        };
        let ligne = ligne_d_absence(&contrats, base, absence, travail).ok_or_else(hors_limite)?;
        totaux.ajouter(&ligne).ok_or_else(hors_limite)?;
        lignes.push(ligne);
    }
    let mut anomalies = Vec::new();
    for rubrique in rubriques_applicables(&contrats, &employe.quantites) {
        match ligne_de_rubrique(rubrique, devise, base, totaux.brut) {
            Ok(ligne) => {
                totaux.ajouter(&ligne).ok_or_else(hors_limite)?;
                lignes.push(ligne);
            }
            Err(anomalie) => anomalies.push(anomalie),
        }
    }
    if !anomalies.is_empty() {
        return Err(anomalies);
    }
    let solde = totaux.brut - totaux.retenues;
    if solde < 0 {
        return Err(vec![Anomalie::NetNegatif {
            devise,
            brut: totaux.brut,
            retenues: totaux.retenues,
        }]);
    }
    if totaux.brut == 0 && !contrats.is_empty() {
        remarques.push(Remarque::SalaireNul);
    }

    let deja_regle = employe.deja_regle.map_or(0, |reglement| reglement.montant);
    let (mut avances, trop_percu) = (0, (deja_regle - solde).max(0));
    if correctif {
        if trop_percu > 0 {
            remarques.push(Remarque::TropPercu);
        }
    } else {
        let retenues = retenir_avances(&employe.avances, devise, solde, &mut remarques);
        avances = retenues.iter().map(|ligne| ligne.montant).sum();
        let rang = lignes
            .iter()
            .position(|ligne| ligne.nature == NatureLigne::Patronale)
            .unwrap_or(lignes.len());
        lignes.splice(rang..rang, retenues);
    }

    Ok(Bulletin {
        contrat,
        devise,
        jours_couverts,
        jours_periode,
        base,
        brut: totaux.brut,
        retenues: totaux.retenues,
        avances,
        patronal: totaux.patronal,
        deja_regle,
        trop_percu,
        net: solde - avances - deja_regle + trop_percu,
        lignes,
        remarques,
    })
}

/// La somme convenue, telle quelle : ni rubrique, ni avance retenue. Un correctif n'en
/// verse que l'écart avec ce qui est déjà réglé.
fn verser_somme(
    periode: Periode,
    somme: &Exceptionnel,
    deja_regle: Option<Reglement>,
) -> Result<Bulletin, Vec<Anomalie>> {
    if deja_regle.is_some_and(|reglement| reglement.devise != somme.devise) {
        return Err(vec![Anomalie::DevisesMultiples]);
    }
    let deja_regle = deja_regle.map_or(0, |reglement| reglement.montant);
    let trop_percu = (deja_regle - somme.montant).max(0);
    let mut remarques = vec![Remarque::VersementExceptionnel {
        motif: somme.motif.clone(),
    }];
    if trop_percu > 0 {
        remarques.push(Remarque::TropPercu);
    }
    Ok(Bulletin {
        contrat: None,
        devise: somme.devise,
        jours_couverts: 0,
        jours_periode: periode.jours(),
        base: 0,
        brut: somme.montant,
        retenues: 0,
        avances: 0,
        patronal: 0,
        deja_regle,
        trop_percu,
        net: somme.montant - deja_regle + trop_percu,
        lignes: vec![Ligne {
            nature: NatureLigne::Gain,
            libelle: "Versement exceptionnel".into(),
            rubrique: None,
            avance: None,
            taux: None,
            assiette: None,
            quantite: None,
            montant: somme.montant,
            note: Some(somme.motif.clone()),
        }],
        remarques,
    })
}

#[derive(Default)]
struct Totaux {
    brut: i64,
    retenues: i64,
    patronal: i64,
}

impl Totaux {
    fn ajouter(&mut self, ligne: &Ligne) -> Option<()> {
        let total = match ligne.nature {
            NatureLigne::Absence => {
                self.brut -= ligne.montant;
                return Some(());
            }
            NatureLigne::Retenue => &mut self.retenues,
            NatureLigne::Patronale => &mut self.patronal,
            _ => &mut self.brut,
        };
        *total = total.checked_add(ligne.montant)?;
        Some(())
    }
}

fn verifier_contrats(
    contrats: &[(&Contrat, NaiveDate, NaiveDate)],
    deja_regle: Option<Reglement>,
    devise: Devise,
    periode: Periode,
) -> Vec<Anomalie> {
    let mut anomalies = Vec::new();
    if contrats
        .iter()
        .any(|(c, _, _)| c.etat == EtatContrat::Suspendu)
    {
        anomalies.push(Anomalie::ContratSuspendu);
    }
    if contrats
        .iter()
        .any(|(c, _, _)| c.etat == EtatContrat::Termine && c.fin.is_none())
    {
        anomalies.push(Anomalie::ContratSansDateDeFin);
    }
    // La base n'interdit le chevauchement qu'entre contrats actifs ou
    // suspendus : un contrat terminé pourrait faire payer deux fois un jour.
    if contrats.windows(2).any(|paire| paire[1].1 <= paire[0].2) {
        anomalies.push(Anomalie::ContratsChevauchants);
    }
    if contrats.iter().any(|(c, _, _)| c.devise != devise)
        || deja_regle.is_some_and(|reglement| reglement.devise != devise)
    {
        anomalies.push(Anomalie::DevisesMultiples);
    }
    anomalies.extend(contrats.iter().flat_map(|(contrat, _, _)| {
        contrat
            .revisions
            .iter()
            .filter(|revision| revision.effet <= periode.fin && revision.devise != contrat.devise)
            .map(|revision| Anomalie::RevisionAutreDevise {
                effet: revision.effet,
            })
    }));
    anomalies
}

/// Montant dû, jours couverts et justification lisible du prorata.
fn salaire_de_base(
    contrats: &[(&Contrat, NaiveDate, NaiveDate)],
    jours_periode: i64,
    devise: Devise,
) -> Option<(i64, i64, Option<String>)> {
    let mut tranches: Vec<(i64, i64)> = Vec::new();
    for (contrat, debut, fin) in contrats {
        for jour in debut.iter_days().take_while(|jour| jour <= fin) {
            let salaire = contrat.salaire_au(jour);
            match tranches.last_mut() {
                Some((precedent, jours)) if *precedent == salaire => *jours += 1,
                _ => tranches.push((salaire, 1)),
            }
        }
    }
    let couverts = tranches.iter().map(|(_, jours)| jours).sum();
    let somme: i128 = tranches
        .iter()
        .map(|(salaire, jours)| i128::from(*salaire) * i128::from(*jours))
        .sum();
    let base = valeur_absolue_arrondie(somme, i128::from(jours_periode))?;
    let note = match tranches.as_slice() {
        [(_, jours)] if *jours == jours_periode => None,
        [] => None,
        [(salaire, jours)] => Some(format!(
            "{jours} jours sur {jours_periode}, salaire mensuel {}",
            montant_lisible(*salaire, devise)
        )),
        plusieurs => Some(format!(
            "{}, sur {jours_periode} jours",
            plusieurs
                .iter()
                .map(|(salaire, jours)| format!(
                    "{jours} jours à {}",
                    montant_lisible(*salaire, devise)
                ))
                .collect::<Vec<_>>()
                .join(" puis ")
        )),
    };
    Some((base, couverts, note))
}

/// Retenue des jours non payés. La note donne de quoi la refaire à la main.
fn ligne_d_absence(
    contrats: &[(&Contrat, NaiveDate, NaiveDate)],
    base: i64,
    jours: Decimal,
    travail: Decimal,
) -> Option<Ligne> {
    // Salaire du contrat, ou moyenne des jours couverts si une révision ou un
    // second contrat tombe dans le mois.
    let (somme, couverts) = contrats
        .iter()
        .flat_map(|(contrat, debut, fin)| {
            debut
                .iter_days()
                .take_while(move |jour| jour <= fin)
                .map(move |jour| i128::from(contrat.salaire_au(jour)))
        })
        .fold((0, 0), |(somme, jours), salaire| {
            (somme + salaire, jours + 1)
        });
    let mensuel = valeur_absolue_arrondie(somme, couverts)?;
    let due = proportion(mensuel, jours, travail)?;
    let devise = contrats.last()?.0.devise;
    Some(Ligne {
        nature: NatureLigne::Absence,
        libelle: "Absences non payées".into(),
        rubrique: None,
        avance: None,
        taux: None,
        assiette: Some(mensuel),
        quantite: Some(jours),
        montant: due.min(base),
        note: Some(format!(
            "Sur {} jours de travail, salaire mensuel {}{}",
            decimal_lisible(travail),
            montant_lisible(mensuel, devise),
            if due > base {
                " ; limitée au salaire de base"
            } else {
                ""
            }
        )),
    })
}

/// Rubriques en vigueur, une seule fois chacune : si une rubrique change de
/// valeur dans le mois ou figure sur deux contrats successifs, la dernière
/// valeur du mois s'applique. Les quantités du mois s'y ajoutent, chacune à son
/// prix. Ordre : gains, retenues, contributions.
fn rubriques_applicables<'a>(
    contrats: &[(&'a Contrat, NaiveDate, NaiveDate)],
    quantites: &'a [Rubrique],
) -> Vec<&'a Rubrique> {
    let mut retenues: Vec<(&Rubrique, (NaiveDate, NaiveDate))> = Vec::new();
    for (contrat, debut, fin) in contrats {
        for rubrique in &contrat.rubriques {
            if rubrique.effet_du > *fin || rubrique.effet_au.is_some_and(|au| au < *debut) {
                continue;
            }
            let rang = (contrat.debut, rubrique.effet_du);
            match retenues
                .iter_mut()
                .find(|(autre, _)| autre.id == rubrique.id)
            {
                Some(place) if place.1 < rang => *place = (rubrique, rang),
                Some(_) => {}
                None => retenues.push((rubrique, rang)),
            }
        }
    }
    let mut rubriques: Vec<&Rubrique> = retenues
        .into_iter()
        .map(|(rubrique, _)| rubrique)
        .chain(quantites)
        .collect();
    rubriques.sort_by(|a, b| (a.nature, a.ordre, &a.libelle).cmp(&(b.nature, b.ordre, &b.libelle)));
    rubriques
}

fn ligne_de_rubrique(
    rubrique: &Rubrique,
    devise: Devise,
    base: i64,
    brut: i64,
) -> Result<Ligne, Anomalie> {
    let nature = match rubrique.nature {
        Nature::Gain => NatureLigne::Gain,
        Nature::Retenue => NatureLigne::Retenue,
        Nature::Patronale => NatureLigne::Patronale,
    };
    let libelle = rubrique.libelle.clone();
    let (taux, assiette, quantite, montant) = match rubrique.valeur {
        None => return Err(Anomalie::RubriqueSansMontant { libelle }),
        Some(Valeur::Fixe(montant)) if montant < 0 => return Err(Anomalie::MontantHorsLimite),
        Some(Valeur::Fixe(montant)) => (None, None, None, montant),
        Some(Valeur::ParUnite { devise: autre, .. }) if autre != devise => {
            return Err(Anomalie::RubriqueSansMontant { libelle });
        }
        Some(Valeur::ParUnite { prix, quantite, .. }) => {
            let montant =
                proportion(prix, quantite, Decimal::ONE).ok_or(Anomalie::MontantHorsLimite)?;
            (None, Some(prix), Some(quantite), montant)
        }
        Some(Valeur::Pourcentage {
            assiette: Assiette::Brut,
            ..
        }) if rubrique.nature == Nature::Gain => return Err(Anomalie::GainSurBrut { libelle }),
        Some(Valeur::Pourcentage { taux, assiette }) => {
            let assiette = match assiette {
                Assiette::SalaireBase => base,
                Assiette::Brut => brut,
            };
            let montant = proportion(assiette, taux, Decimal::ONE_HUNDRED)
                .ok_or(Anomalie::MontantHorsLimite)?;
            (Some(taux), Some(assiette), None, montant)
        }
    };
    Ok(Ligne {
        nature,
        libelle,
        rubrique: Some(rubrique.id),
        avance: None,
        taux,
        assiette,
        quantite,
        montant,
        note: rubrique.motif.clone(),
    })
}

fn retenir_avances(
    avances: &[Avance],
    devise: Devise,
    solde: i64,
    remarques: &mut Vec<Remarque>,
) -> Vec<Ligne> {
    let mut avances: Vec<&Avance> = avances.iter().filter(|avance| avance.reste > 0).collect();
    avances.sort_by_key(|avance| (avance.demandee_le, avance.id));
    let mut disponible = solde;
    let mut lignes = Vec::new();
    for avance in avances {
        if avance.devise != devise {
            remarques.push(Remarque::AvanceAutreDevise {
                motif: avance.motif.clone(),
                devise: avance.devise,
            });
            continue;
        }
        let prevue = avance.par_cycle.unwrap_or(avance.reste).min(avance.reste);
        let montant = prevue.min(disponible);
        if montant < prevue {
            remarques.push(Remarque::AvancePlafonnee {
                motif: avance.motif.clone(),
            });
        }
        if montant <= 0 {
            continue;
        }
        disponible -= montant;
        let reste = avance.reste - montant;
        lignes.push(Ligne {
            nature: NatureLigne::Avance,
            libelle: format!("Avance du {}", avance.demandee_le.format("%d/%m/%Y")),
            rubrique: None,
            avance: Some(avance.id),
            taux: None,
            assiette: None,
            quantite: None,
            montant,
            note: Some(if reste == 0 {
                format!("{} ; avance soldée", avance.motif)
            } else {
                format!(
                    "{} ; reste dû {}",
                    avance.motif,
                    montant_lisible(reste, devise)
                )
            }),
        });
    }
    lignes
}
