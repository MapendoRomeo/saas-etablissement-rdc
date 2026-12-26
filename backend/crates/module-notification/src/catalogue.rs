//! Types de notification connus, leur libellé et leurs réglages par défaut.
//!
//! Un module dépose librement un type (`domaine.evenement`), mais seuls les
//! types déclarés ici ont un libellé, une préférence et un envoi par e-mail. Un
//! test vérifie que chaque type déposé par le code du projet y figure.

use crate::push::Plateforme;

/// À qui un type s'adresse : n'afficher à un parent que ce qui le concerne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Public {
    Tous,
    Familles,
    Personnel,
}

/// Canaux qu'un destinataire ne peut pas couper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Obligation {
    Aucune,
    /// Toujours déposée dans la boîte ; l'e-mail reste facultatif.
    Boite,
    /// Boîte et e-mail (sécurité du compte).
    Totale,
}

#[derive(Debug, Clone, Copy)]
pub struct TypeNotification {
    pub code: &'static str,
    pub libelle: &'static str,
    pub description: &'static str,
    pub categorie: &'static str,
    pub public: Public,
    pub obligation: Obligation,
    pub email_par_defaut: bool,
    /// L'e-mail part même quand l'école n'est plus ouverte : c'est alors le seul
    /// moyen de la prévenir.
    pub ecole_fermee: bool,
}

impl TypeNotification {
    pub fn boite_imposee(&self) -> bool {
        self.obligation != Obligation::Aucune
    }

    pub fn email_impose(&self) -> bool {
        self.obligation == Obligation::Totale
    }

    /// Titre affiché par le téléphone, écran verrouillé compris. Figé ici, il ne
    /// porte ni nom, ni montant, ni note, et ne dit pas qu'une facture est en retard.
    pub fn titre_telephone(&self) -> &'static str {
        match self.code {
            TYPE_ANNONCE => "Nouvelle annonce",
            "attendance.absence" => "Absence signalée",
            "attendance.late" => "Retard signalé",
            "evaluation.published" => "Nouvelles notes",
            "reportcard.published" => "Nouveau bulletin",
            "invoice.issued" => "Nouvelle facture",
            "invoice.overdue"
            | "invoice.payment_plan"
            | "invoice.due_soon"
            | "invoice.reminder" => "Facture à consulter",
            "invoice.discount" => "Décision de l'école à consulter",
            "payroll.payslip_updated" => "Fiche de paie à consulter",
            _ => self.libelle,
        }
    }
}

/// Catégories, dans l'ordre d'affichage : `(code, libellé)`.
pub const CATEGORIES: &[(&str, &str)] = &[
    ("account", "Compte et sécurité"),
    ("school", "Vie de l'établissement"),
    ("enrollment", "Inscriptions"),
    ("attendance", "Présences"),
    ("grades", "Notes et bulletins"),
    ("finance", "Finances"),
    ("staff", "Personnel et paie"),
    ("documents", "Documents et exports"),
    ("subscription", "Abonnement"),
];

const fn declarer(
    code: &'static str,
    categorie: &'static str,
    public: Public,
    libelle: &'static str,
    description: &'static str,
) -> TypeNotification {
    TypeNotification {
        code,
        libelle,
        description,
        categorie,
        public,
        obligation: Obligation::Aucune,
        email_par_defaut: false,
        ecole_fermee: false,
    }
}

const fn par_email(mut type_notification: TypeNotification) -> TypeNotification {
    type_notification.email_par_defaut = true;
    type_notification
}

const fn meme_fermee(mut type_notification: TypeNotification) -> TypeNotification {
    type_notification.ecole_fermee = true;
    type_notification
}

const fn imposer(
    mut type_notification: TypeNotification,
    obligation: Obligation,
) -> TypeNotification {
    type_notification.obligation = obligation;
    type_notification
}

use Public::{Familles, Personnel, Tous};

pub const TYPE_ANNONCE: &str = "announcement.published";

pub const TYPES: &[TypeNotification] = &[
    imposer(
        par_email(declarer(
            "account.security",
            "account",
            Tous,
            "Sécurité du compte",
            "Connexion inhabituelle, mot de passe ou double authentification modifiés.",
        )),
        Obligation::Totale,
    ),
    imposer(
        par_email(declarer(
            "account.roles_changed",
            "account",
            Tous,
            "Droits d'accès modifiés",
            "Un rôle vous a été attribué ou retiré.",
        )),
        Obligation::Boite,
    ),
    imposer(
        par_email(declarer(
            TYPE_ANNONCE,
            "school",
            Tous,
            "Annonces de l'établissement",
            "Messages adressés par la direction à une classe ou à un groupe.",
        )),
        Obligation::Boite,
    ),
    declarer(
        "timetable.published",
        "school",
        Tous,
        "Emploi du temps publié",
        "Un emploi du temps qui vous concerne est publié ou modifié.",
    ),
    par_email(declarer(
        "enrollment.created",
        "enrollment",
        Familles,
        "Inscription enregistrée",
        "Un élève est inscrit dans une classe.",
    )),
    declarer(
        "enrollment.class_changed",
        "enrollment",
        Familles,
        "Changement de classe",
        "Un élève change de classe ou quitte l'établissement.",
    ),
    par_email(declarer(
        "attendance.absence",
        "attendance",
        Familles,
        "Absence d'un élève",
        "Une absence est enregistrée à l'appel.",
    )),
    declarer(
        "attendance.late",
        "attendance",
        Familles,
        "Retard d'un élève",
        "Un retard est enregistré à l'appel.",
    ),
    declarer(
        "attendance.justification_submitted",
        "attendance",
        Personnel,
        "Justificatif à traiter",
        "Un justificatif d'absence attend une décision.",
    ),
    par_email(declarer(
        "attendance.justification_reviewed",
        "attendance",
        Familles,
        "Justificatif traité",
        "Votre justificatif d'absence est accepté ou refusé.",
    )),
    declarer(
        "evaluation.published",
        "grades",
        Familles,
        "Notes publiées",
        "Les notes d'une évaluation sont disponibles.",
    ),
    declarer(
        "mark.corrected",
        "grades",
        Familles,
        "Note corrigée",
        "Une note déjà publiée a été corrigée.",
    ),
    imposer(
        declarer(
            "evaluation.marks_missing",
            "grades",
            Personnel,
            "Notes à compléter",
            "La direction vous rappelle des notes qui manquent encore dans vos évaluations.",
        ),
        Obligation::Boite,
    ),
    par_email(declarer(
        "reportcard.published",
        "grades",
        Familles,
        "Bulletin publié",
        "Un bulletin est disponible.",
    )),
    par_email(declarer(
        "reportcard.amended",
        "grades",
        Familles,
        "Bulletin corrigé",
        "Un bulletin publié est remplacé par une version corrigée.",
    )),
    par_email(declarer(
        "invoice.issued",
        "finance",
        Familles,
        "Facture émise",
        "Une nouvelle facture est disponible.",
    )),
    par_email(declarer(
        "invoice.due_soon",
        "finance",
        Familles,
        "Échéance qui approche",
        "Une facture est à régler dans les trois jours.",
    )),
    // L'école compte sur ce rappel et lit qui l'a reçu : la boîte ne se coupe pas,
    // l'e-mail si.
    imposer(
        par_email(declarer(
            "invoice.reminder",
            "finance",
            Familles,
            "Rappel de l'école",
            "L'école vous rappelle une facture qui n'est pas réglée.",
        )),
        Obligation::Boite,
    ),
    par_email(declarer(
        "invoice.overdue",
        "finance",
        Familles,
        "Échéance dépassée",
        "Une facture n'est pas réglée à son échéance.",
    )),
    par_email(declarer(
        "invoice.payment_plan",
        "finance",
        Familles,
        "Échéancier de paiement",
        "L'école accorde, change ou retire l'échéancier d'une facture.",
    )),
    par_email(declarer(
        "invoice.discount",
        "finance",
        Familles,
        "Remise sur les frais",
        "L'école accorde ou refuse une remise demandée pour votre enfant.",
    )),
    par_email(declarer(
        "payment.recorded",
        "finance",
        Familles,
        "Paiement enregistré",
        "Un paiement est encaissé et son reçu est disponible.",
    )),
    par_email(declarer(
        "payment.reversed",
        "finance",
        Familles,
        "Paiement annulé",
        "Un paiement enregistré est annulé.",
    )),
    declarer(
        "refund.requested",
        "finance",
        Personnel,
        "Remboursement à approuver",
        "Une demande de remboursement attend une décision.",
    ),
    declarer(
        "refund.decided",
        "finance",
        Tous,
        "Décision sur un remboursement",
        "Une demande de remboursement est approuvée ou refusée.",
    ),
    declarer(
        "discount.requested",
        "finance",
        Personnel,
        "Remise à approuver",
        "Une remise attend une décision.",
    ),
    declarer(
        "discount.decided",
        "finance",
        Personnel,
        "Décision sur une remise",
        "Une remise que vous avez demandée est approuvée ou refusée.",
    ),
    declarer(
        "expense.submitted",
        "finance",
        Personnel,
        "Dépense à approuver",
        "Une dépense attend une décision.",
    ),
    declarer(
        "expense.decided",
        "finance",
        Personnel,
        "Décision sur une dépense",
        "Une dépense que vous avez soumise est approuvée ou refusée.",
    ),
    par_email(declarer(
        "payroll.payslip_available",
        "staff",
        Personnel,
        "Fiche de paie disponible",
        "Votre fiche de paie peut être consultée.",
    )),
    par_email(declarer(
        "payroll.payslip_updated",
        "staff",
        Personnel,
        "Suivi de votre fiche de paie",
        "Votre salaire reste dû, il est enfin versé, ou votre fiche est annulée.",
    )),
    declarer(
        "payroll.run_approved",
        "staff",
        Personnel,
        "Paie approuvée",
        "Un cycle de paie approuvé peut être versé.",
    ),
    par_email(declarer(
        "payroll.payment_failed",
        "staff",
        Personnel,
        "Salaire à verser de nouveau",
        "Un virement de salaire n'a pas abouti : la fiche de paie reste due.",
    )),
    par_email(declarer(
        "payroll.paid_by_author",
        "staff",
        Personnel,
        "Paie versée sans troisième personne",
        "La personne qui a préparé une paie l'a aussi versée, avec un motif.",
    )),
    declarer(
        "payroll.run_reversed",
        "staff",
        Personnel,
        "Paie annulée",
        "L'annulation d'un cycle de paie que vous avez demandée est approuvée.",
    ),
    declarer(
        "payroll.advance_approved",
        "staff",
        Personnel,
        "Avance approuvée",
        "Une avance sur salaire que vous avez enregistrée est approuvée.",
    ),
    declarer(
        "assignment.changed",
        "staff",
        Personnel,
        "Affectation modifiée",
        "Un cours ou une classe vous est attribué ou retiré.",
    ),
    declarer(
        "contract.expiring",
        "staff",
        Personnel,
        "Contrat à échéance",
        "Un contrat de travail arrive à son terme.",
    ),
    declarer(
        "document.available",
        "documents",
        Tous,
        "Document disponible",
        "Un document partagé avec vous peut être téléchargé.",
    ),
    declarer(
        "document.rejected",
        "documents",
        Personnel,
        "Document refusé",
        "Un document que vous avez déposé n'a pas passé les contrôles.",
    ),
    declarer(
        "report.ready",
        "documents",
        Personnel,
        "Export terminé",
        "Un rapport demandé est prêt, ou n'a pas pu être préparé.",
    ),
    // Toutes les données de l'école : ses propriétaires l'apprennent même s'ils n'ont rien
    // demandé, et même si l'école est fermée.
    imposer(
        meme_fermee(par_email(declarer(
            "school.data_export",
            "documents",
            Personnel,
            "Copie des données de l'école",
            "La copie complète des données de l'école est prête, ou n'a pas pu être préparée.",
        ))),
        Obligation::Totale,
    ),
    par_email(declarer(
        "subscription.changed",
        "subscription",
        Personnel,
        "Abonnement de l'établissement",
        "Échéance, facture ou changement d'abonnement.",
    )),
    imposer(
        meme_fermee(par_email(declarer(
            "subscription.access_changed",
            "subscription",
            Personnel,
            "Accès de l'établissement",
            "L'accès de votre établissement est ouvert, suspendu, rétabli ou archivé.",
        ))),
        Obligation::Totale,
    ),
    imposer(
        meme_fermee(par_email(declarer(
            "platform.message",
            "subscription",
            Personnel,
            "Message de la plateforme",
            "Incident, interruption prévue ou nouveauté du service.",
        ))),
        Obligation::Boite,
    ),
    imposer(
        par_email(declarer(
            "support.access_requested",
            "subscription",
            Personnel,
            "Demande d'accès du support",
            "Le support demande à consulter le diagnostic de l'établissement.",
        )),
        Obligation::Boite,
    ),
];

pub fn trouver(code: &str) -> Option<&'static TypeNotification> {
    TYPES.iter().find(|type_connu| type_connu.code == code)
}

/// Libellé et catégorie d'affichage ; un type inconnu reste lisible.
pub fn presenter(code: &str) -> (String, &'static str) {
    match trouver(code) {
        Some(type_connu) => (type_connu.libelle.to_string(), type_connu.categorie),
        None => ("Information".to_string(), "school"),
    }
}

/// Canaux d'envoi réellement en service, pour que les clients n'affichent pas
/// un réglage sans effet.
#[derive(Debug, Clone, Default)]
pub struct Canaux {
    email: bool,
    telephones: Vec<Plateforme>,
}

impl Canaux {
    pub fn nouveau(email: bool, telephones: &[Plateforme]) -> Self {
        Self {
            email,
            telephones: telephones.to_vec(),
        }
    }

    pub fn depuis_env() -> Self {
        Self::nouveau(
            crate::smtp::email_configure(),
            &crate::push::plateformes_depuis_env(),
        )
    }

    pub fn email(&self) -> bool {
        self.email
    }

    /// Plateformes de téléphone servies ; aucune, le canal n'existe pas.
    pub fn telephones(&self) -> &[Plateforme] {
        &self.telephones
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    #[test]
    fn les_types_sont_uniques_et_bien_formes() {
        let codes: BTreeSet<&str> = TYPES.iter().map(|t| t.code).collect();
        assert_eq!(codes.len(), TYPES.len(), "type déclaré deux fois");
        for type_connu in TYPES {
            let segments: Vec<&str> = type_connu.code.split('.').collect();
            assert!(
                segments.len() >= 2
                    && segments.iter().all(|segment| {
                        !segment.is_empty()
                            && segment.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                    }),
                "code refusé par la base : {}",
                type_connu.code
            );
            assert!(
                CATEGORIES
                    .iter()
                    .any(|(code, _)| *code == type_connu.categorie),
                "catégorie inconnue : {}",
                type_connu.categorie
            );
        }
    }

    #[test]
    fn la_securite_du_compte_est_entierement_obligatoire() {
        let securite = trouver("account.security").expect("type déclaré");
        assert!(securite.boite_imposee() && securite.email_impose());
        let annonce = trouver(TYPE_ANNONCE).expect("type déclaré");
        assert!(annonce.boite_imposee() && !annonce.email_impose());
        // L'école lit « reçu par 2 personnes » : ce rappel ne se perd pas.
        let rappel = trouver("invoice.reminder").expect("type déclaré");
        assert!(rappel.boite_imposee() && !rappel.email_impose());
    }

    /// Il s'affiche écran verrouillé, sous les yeux de n'importe qui.
    #[test]
    fn le_titre_du_telephone_est_court_et_ne_dit_ni_montant_ni_dette() {
        for type_connu in TYPES {
            let titre = type_connu.titre_telephone();
            assert!((1..=40).contains(&titre.chars().count()), "{titre}");
            assert!(!titre.chars().any(|c| c.is_ascii_digit()), "{titre}");
            let minuscules = titre.to_lowercase();
            for indiscret in ["échéancier", "dépassé", "impayé", "solde", "dette"] {
                assert!(!minuscules.contains(indiscret), "{titre}");
            }
        }
    }

    /// Ni un refus, ni un salaire qui manque ne se lit sur un écran verrouillé.
    #[test]
    fn une_remise_decidee_et_un_salaire_reste_du_s_annoncent_sans_le_dire() {
        for (code, public, titre) in [
            (
                "invoice.discount",
                Familles,
                "Décision de l'école à consulter",
            ),
            (
                "payroll.payslip_updated",
                Personnel,
                "Fiche de paie à consulter",
            ),
        ] {
            let type_connu = trouver(code).expect("type déclaré");
            assert_eq!(type_connu.titre_telephone(), titre);
            assert_eq!(type_connu.public, public);
            assert!(!type_connu.boite_imposee(), "{code} se règle");
        }
    }

    fn sources(dossier: &Path, sortie: &mut Vec<PathBuf>) {
        for entree in std::fs::read_dir(dossier)
            .expect("dossier lisible")
            .flatten()
        {
            let chemin = entree.path();
            if chemin.is_dir() {
                sources(&chemin, sortie);
            } else if chemin
                .extension()
                .is_some_and(|extension| extension == "rs")
            {
                sortie.push(chemin);
            }
        }
    }

    fn sources_du_projet() -> Vec<PathBuf> {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut fichiers = Vec::new();
        for entree in std::fs::read_dir(crates)
            .expect("dossier des crates")
            .flatten()
        {
            let source = entree.path().join("src");
            if source.is_dir() {
                sources(&source, &mut fichiers);
            }
        }
        fichiers
    }

    /// Un type déclaré que personne ne dépose promet un message qui n'arrive
    /// jamais. Le code d'une action d'audit peut être le même : il ne compte pas.
    #[test]
    fn chaque_type_declare_est_depose_par_le_projet() {
        let textes: Vec<String> = sources_du_projet()
            .into_iter()
            .filter(|fichier| {
                let nom = fichier.file_name().and_then(|nom| nom.to_str());
                let nom = nom.unwrap_or_default();
                !["catalogue.rs", "audit_modules.rs", "audit_matrice.rs"].contains(&nom)
                    && !nom.ends_with("_tests.rs")
            })
            .filter_map(|fichier| std::fs::read_to_string(fichier).ok())
            .map(|texte| match texte.split_once("#[cfg(test)]") {
                Some((code, _)) => code.to_string(),
                None => texte,
            })
            .collect();
        let est_depose = |code: &str| {
            let motif = format!("\"{code}\"");
            textes.iter().any(|texte| {
                texte.match_indices(&motif).any(|(position, _)| {
                    let avant = texte[..position].trim_end();
                    let avant = avant.strip_suffix('(').unwrap_or(avant);
                    !avant.ends_with("auditer") && !avant.ends_with("action:")
                })
            })
        };
        let prevus = [TYPE_ANNONCE];
        let muets: Vec<&str> = TYPES
            .iter()
            .map(|type_connu| type_connu.code)
            .filter(|code| !prevus.contains(code) && !est_depose(code))
            .collect();
        assert!(muets.is_empty(), "types jamais déposés : {muets:?}");
    }

    /// Un type déposé sans être déclaré n'aurait ni libellé, ni préférence.
    #[test]
    fn chaque_type_depose_par_le_projet_est_declare() {
        let mut inconnus = BTreeSet::new();
        for fichier in sources_du_projet() {
            let texte = std::fs::read_to_string(&fichier).unwrap_or_default();
            // `type_code: "…"`, ou une constante `NOTIFICATION_…: &str = "…"`.
            let directs = texte.split("type_code: \"").skip(1);
            let constantes = texte
                .split("const NOTIFICATION_")
                .skip(1)
                .filter_map(|reste| reste.split_once("&str = \"").map(|(_, code)| code));
            for reste in directs.chain(constantes) {
                let code = reste.split('"').next().unwrap_or_default();
                let est_un_code = code.contains('.')
                    && code
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b"._".contains(&b));
                if est_un_code && trouver(code).is_none() {
                    inconnus.insert(format!("{code} ({})", fichier.display()));
                }
            }
        }
        assert!(
            inconnus.is_empty(),
            "types de notification non déclarés : {inconnus:?}"
        );
    }
}
