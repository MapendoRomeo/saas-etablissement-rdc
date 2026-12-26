/**
 * Mots français de la documentation : étiquette d'un module, résumé d'une
 * route, et ligne de `contrats-modules.md` qui la décrit quand la fonction qui
 * répond n'a pas de commentaire.
 */

import { readFileSync } from "node:fs";
import { join } from "node:path";

import { RACINE, arreter } from "./lecture-code.mjs";

const CONTRATS = join(RACINE, "docs", "architecture", "contrats-modules.md");
const PREFIXE = "/api/v1";

export const ETIQUETTES = {
  socle: ["Comptes, rôles et journal", "Connexion, sessions, membres, rôles, plateforme et journal d'audit."],
  "module-tenant": ["École et calendrier", "Identité de l'école, campus, numérotation, années et périodes."],
  "module-academic": ["Structure pédagogique", "Cycles, grades, sections, classes, matières et cours."],
  "module-people": ["Élèves et familles", "Élèves, tuteurs et inscriptions."],
  "module-staff": ["Personnel", "Employés, enseignants, contrats et affectations."],
  "module-timetable": ["Emploi du temps", "Salles, créneaux et emplois du temps."],
  "module-attendance": ["Présences", "Appels, assiduité et justificatifs."],
  "module-assessment": ["Évaluations et notes", "Barèmes, évaluations, notes et résultats."],
  "module-reportcard": ["Bulletins", "Bulletins, contrôles, publication et modèle."],
  "module-finance": ["Facturation", "Taux, frais, remises, factures, avoirs et soldes."],
  "module-cash": ["Caisse et paiements", "Caisses, paiements, reçus, remboursements et dépenses."],
  "module-payroll": ["Paie", "Rubriques, avances, variables, cycles et fiches de paie."],
  "module-document": ["Documents", "Dépôt, analyse et téléchargement des pièces."],
  "module-notification": ["Notifications", "Boîte, préférences, annonces et téléphones."],
  "module-reporting": ["Rapports", "Tableau de bord, rapports et exports."],
  "module-platform": ["Plateforme et abonnements", "Offres, abonnements, factures de la plateforme et support."],
  "module-family": ["Espace famille", "Ce qu'un parent ou un élève consulte."],
  "module-sync": ["Synchronisation mobile", "Saisies faites hors ligne et données du périmètre."],
};

/** Fins de chemin qui disent un geste sur la ressource, et non une autre ressource. */
const GESTES = new Set([
  "accept", "activate", "amend", "approve", "archive", "calculate", "cancel", "change-class", "close", "complete", "compute",
  "correct", "deactivate", "download", "duplicate", "end", "export", "initialize", "issue", "lock", "open", "pay",
  "publish", "reactivate", "rebill", "reject", "reopen", "repay", "restore", "reverse", "review", "revoke", "scan",
  "submit", "suspend", "transfer", "validate", "verify", "void", "withdraw",
]);

/**
 * Ressource d'un chemin sans ses identifiants : `[une, plusieurs]`, ou un seul
 * texte. « POST x » ou « x/{}/y » précisent un cas. Une route sans ressource
 * connue prend la première phrase du commentaire de sa fonction.
 */
const RESSOURCES = {
  "auth/change-password": "son mot de passe",
  "auth/login": "un compte par e-mail et mot de passe",
  "auth/logout": "la session",
  "auth/mfa": "l'état du second facteur",
  "auth/mfa/confirm": "l'ajout d'un second facteur",
  "auth/mfa/enroll": "l'ajout d'un second facteur",
  "auth/mfa/recovery-codes": "les codes de secours",
  "auth/mfa/replacement": "le lien de remplacement du second facteur",
  "auth/mfa/verify": "le second facteur d'une connexion",
  "auth/refresh": "la session",
  "auth/request-password-reset": "un lien de réinitialisation du mot de passe",
  "auth/resend-verification": "l'e-mail de vérification",
  "auth/reset-password": "son mot de passe",
  "auth/select-tenant": "son établissement après la connexion",
  "auth/session": "la session en cours",
  "auth/sessions": ["une de ses sessions", "ses sessions"],
  "auth/sessions/revoke-others": "ses autres sessions",
  "auth/step-up": "son identité",
  "auth/switch-tenant": "d'établissement",
  "auth/verify-email": "son adresse e-mail",
  "audit/events": "les événements du journal d'audit",
  invitations: ["une invitation", "les invitations en attente"],
  permissions: "les permissions",
  "platform/accounts/mfa-replacement": "le remplacement d'un second facteur",
  "platform/tenants": ["un établissement", "les établissements"],
  "platform/tenants/invitation": "l'invitation du premier administrateur",
  roles: "les rôles fournis",
  "roles/custom": ["un rôle personnalisé", "les rôles personnalisés"],
  "tenant/education-levels": "les niveaux d'enseignement",
  users: ["un membre", "les membres"],
  "users/password-reset": "un lien de réinitialisation à un membre",
  "users/roles": ["un rôle à un membre", "les rôles d'un membre"],
  "users/sessions": "les sessions d'un membre",
  "academics/class-subjects": ["un cours d'une classe", "les cours d'une classe"],
  "academics/classes": ["une classe", "les classes"],
  "academics/classes/students": "les élèves d'une classe",
  "academics/classes/subjects": ["un cours à une classe", "les cours d'une classe"],
  "academics/classes/subjects/apply-offering": "l'offre de matières à une classe",
  "academics/cycles": ["un cycle", "les cycles"],
  "academics/grades": ["un grade", "les grades"],
  "academics/offerings": "l'offre de matières",
  "academics/offerings/copy": "l'offre de matières d'une autre année",
  "academics/periods": ["une période", "les périodes"],
  "academics/periods/status": "le statut d'une période",
  "academics/sections": ["une section", "les sections"],
  "academics/structure": "la structure pédagogique",
  "academics/subjects": ["une matière", "les matières"],
  "academics/years": ["une année scolaire", "les années scolaires"],
  "academics/years/periods": "une période d'une année scolaire",
  "academics/years/template": "un modèle d'année scolaire",
  "assessment/appreciations": "l'échelle d'appréciations",
  "assessment/categories": ["une catégorie d'évaluation", "les catégories d'évaluation"],
  "assessment/courses": ["un cours à noter", "les cours à noter"],
  "assessment/decision-rules": ["une règle de décision", "les règles de décision"],
  "assessment/evaluations": ["une évaluation", "les évaluations"],
  "assessment/evaluations/marks": "les notes d'une évaluation",
  "assessment/marks": "une note publiée",
  "assessment/marks/history": "l'historique d'une note",
  "assessment/results": "les résultats d'une classe",
  "assessment/schemes": ["un barème", "les barèmes"],
  "attendance/classes/summary": "l'assiduité d'une classe",
  "attendance/lessons": "les cours où faire l'appel",
  "attendance/justifications": ["un justificatif d'absence", "les justificatifs d'absence"],
  "attendance/sessions": ["une feuille d'appel", "les feuilles d'appel"],
  "attendance/sessions/records": "les présences d'une feuille d'appel",
  "attendance/students/history": "l'assiduité d'un élève",
  "attendance/today": "les appels du jour",
  documents: ["un document", "les documents"],
  "POST documents": "le dépôt d'un document",
  "documents/complete": "le dépôt d'un document",
  "documents/scan": "l'analyse d'un document",
  "documents/settings": "les règles de dépôt des documents",
  downloads: "un document par lien signé",
  "POST downloads": "un lien de téléchargement signé",
  enrollments: ["une inscription", "les inscriptions"],
  "enrollments/batch": "des inscriptions en lot",
  "enrollments/batch/change-class": "de classe des élèves en lot",
  "enrollments/change-class": "la classe d'un élève",
  "enrollments/fees": "les frais applicables à une inscription",
  "family/children": ["un enfant suivi", "les enfants suivis"],
  "family/children/attendance": "l'assiduité d'un enfant",
  "family/children/finance": "les factures et paiements d'un enfant",
  "family/children/marks": "les notes publiées d'un enfant",
  "family/children/report-cards": "les bulletins publiés d'un enfant",
  "family/children/timetable": "l'emploi du temps d'un enfant",
  "finance/balances": ["le solde d'un élève", "les soldes ouverts"],
  "finance/balances/overview": "la synthèse des soldes",
  "finance/balances/students": "le relevé d'un élève",
  "finance/cash-registers": ["une caisse", "les caisses"],
  "finance/cash-registers/cashiers": "les personnes proposées comme caissiers",
  "finance/cash-sessions": ["une session de caisse", "les sessions de caisse"],
  "finance/cash-sessions/current": "les sessions de caisse ouvertes",
  "finance/credit-notes/pdf": "un avoir en PDF",
  "finance/discounts": ["une remise", "les remises"],
  "finance/exchange-rates": ["un taux de change", "les taux de change"],
  "finance/exchange-rates/current": "le taux de change en vigueur",
  "finance/expense-categories": ["une catégorie de dépenses", "les catégories de dépenses"],
  "finance/expenses": ["une dépense", "les dépenses"],
  "finance/fees": ["un frais", "les frais"],
  "finance/fees/versions": "les versions d'un frais",
  "finance/invoices": ["une facture", "les factures"],
  "finance/invoices/batch": "une classe ou un grade",
  "finance/invoices/batch/preview": "l'aperçu d'une facturation en lot",
  "finance/invoices/credit-notes": "un avoir",
  "finance/invoices/payment-plan": "un échéancier de paiement",
  "finance/invoices/pdf": "une facture en PDF",
  "finance/payment-methods": ["un mode de paiement", "les modes de paiement"],
  "finance/payments": ["un paiement", "les paiements"],
  "finance/payments/allocations": "le crédit d'un paiement à des factures",
  "finance/payments/counter": "la situation d'un élève au guichet",
  "finance/payments/credits": "les crédits disponibles",
  "finance/receipts": ["un reçu", "les reçus"],
  "finance/receipts/pdf": "un reçu en PDF",
  "finance/refunds": ["un remboursement", "les remboursements"],
  guardians: ["un tuteur", "les tuteurs"],
  "guardians/account": "l'accès d'un tuteur",
  "guardians/links": ["un lien entre tuteur et élève", "les liens entre tuteurs et élèves"],
  me: "le compte connecté et ses droits",
  notifications: ["une notification", "les notifications"],
  "notifications/announcements": ["une annonce", "les annonces"],
  "notifications/announcements/preview": "le nombre de destinataires d'une annonce",
  "notifications/announcements/targets": "les cibles possibles d'une annonce",
  "notifications/count": "les notifications non lues",
  "notifications/devices": ["un téléphone", "les téléphones"],
  "notifications/preferences": "les préférences de notification",
  "notifications/read": "une notification comme lue",
  "notifications/read-all": "toutes les notifications comme lues",
  "payroll/advances": ["une avance sur salaire", "les avances sur salaire"],
  "payroll/components": ["une rubrique de paie", "les rubriques de paie"],
  "payroll/components/apply": "une rubrique à tous les contrats",
  "payroll/contracts/components": ["une rubrique d'un contrat", "les rubriques d'un contrat"],
  "POST payroll/contracts/components": "une rubrique à un contrat",
  "payroll/employees": "le personnel à payer",
  "payroll/me/payslips": "ses propres fiches de paie",
  "payroll/payslips": ["une fiche de paie", "les fiches de paie"],
  "payroll/payslips/payment": "une fiche de paie",
  "payroll/payslips/payment/fail": "un virement renvoyé par la banque",
  "payroll/payslips/pdf": "une fiche de paie en PDF",
  "payroll/runs": ["un cycle de paie", "les cycles de paie"],
  "payroll/runs/items": "les lignes d'un cycle de paie",
  "payroll/variables": ["une absence ou une quantité du mois", "les absences et quantités du mois"],
  "platform/invoices": ["une facture d'abonnement", "les factures d'abonnement"],
  "platform/invoices/credit-notes": "un avoir sur une facture d'abonnement",
  "platform/invoices/exchange-rates": ["un taux de la plateforme", "les taux de la plateforme"],
  "platform/invoices/payments": "une facture d'abonnement",
  "platform/plans": ["une offre", "les offres"],
  "platform/subscriptions": ["un abonnement", "les abonnements"],
  "platform/subscriptions/{}/{}": "l'état d'un abonnement",
  "platform/subscriptions/modules": "les modules d'un abonnement",
  "platform/subscriptions/plan": "l'offre d'un abonnement",
  "platform/subscriptions/run-due": "les échéances des abonnements",
  "platform/subscriptions/unsubscribed": "les établissements sans abonnement",
  "platform/support": ["un accès de support", "les accès de support"],
  "platform/support/diagnostic": "le diagnostic d'un établissement",
  "report-cards": ["un bulletin", "les bulletins"],
  "report-cards/annual": "la synthèse annuelle d'une classe",
  "report-cards/appraisal": "l'appréciation d'un bulletin",
  "report-cards/checks": "les bulletins avant leur génération",
  "report-cards/generate": "les bulletins d'une classe",
  "report-cards/pdf": "les bulletins d'une classe en PDF",
  "report-cards/{}/pdf": "un bulletin en PDF",
  "report-cards/publish": "des bulletins",
  "report-cards/review": "des bulletins",
  "report-cards/template": "le modèle de bulletin",
  reports: ["un rapport", "les rapports"],
  "reports/dashboard": "le tableau de bord",
  "reports/export": "un rapport en CSV ou en PDF",
  "reports/exports": ["un export en arrière-plan", "ses exports"],
  "reports/exports/download": "un export prêt",
  school: "l'identité de l'école",
  "school/campuses": ["un campus", "les campus"],
  "school/images": "le logo ou la signature de l'école",
  "school/numbering": "la numérotation des documents",
  "school/setup": "l'avancement de la configuration",
  "staff/accounts": "les comptes à rattacher",
  "staff/assignments/courses": ["un enseignant à un cours", "les affectations de cours"],
  "staff/assignments/courses/end": "une affectation de cours",
  "staff/assignments/homeroom": ["un titulaire de classe", "les titulaires de classe"],
  "staff/assignments/homeroom/end": "un titulariat",
  "staff/assignments/overview": "les affectations par classe",
  "staff/contract-types": ["un type de contrat", "les types de contrat"],
  "staff/contracts": ["un contrat", "les contrats"],
  "staff/contracts/salary-revisions": ["une révision de salaire", "les révisions de salaire"],
  "staff/employees": ["un employé", "les employés"],
  "staff/employees/account": "le compte d'un employé",
  "staff/employees/contracts": ["un contrat", "les contrats d'un employé"],
  "staff/employees/status": "le statut d'un employé",
  "staff/employees/status-impact": "l'effet d'un changement de statut",
  "staff/functions": "les fonctions du personnel",
  "staff/me/workload": "sa propre charge horaire",
  "staff/teachers": ["un enseignant", "les enseignants"],
  "staff/teachers/workload": "la charge horaire d'un enseignant",
  students: ["un élève", "les élèves"],
  "students/account": "l'accès d'un élève",
  "students/categories": ["une catégorie d'élèves", "les catégories d'élèves"],
  "students/guardians": "un tuteur à un élève",
  "students/medical": "la fiche médicale d'un élève",
  "subscriptions/current": "l'abonnement de l'établissement",
  "subscriptions/invoices": "les factures d'abonnement de l'établissement",
  "subscriptions/modules": "les modules ouverts",
  "subscriptions/support": ["d'une demande d'accès du support", "les demandes d'accès du support"],
  "sync/pull": "les données modifiées",
  "sync/push": "les saisies faites hors ligne",
  "timetable/classes": "l'emploi du temps d'une classe",
  "timetable/classes/draft": "le brouillon d'une classe",
  "timetable/classes/entries": "un cours dans l'emploi du temps",
  "timetable/classes/history": "les versions d'un emploi du temps",
  "timetable/classes/options": "les choix possibles pour une case",
  "timetable/classes/review": "l'emploi du temps avant publication",
  "timetable/entries": "un cours de l'emploi du temps",
  "timetable/me": "son propre emploi du temps",
  "timetable/overview": "l'avancement des emplois du temps",
  "timetable/rooms": ["une salle", "les salles"],
  "timetable/rooms/week": "la semaine d'une salle",
  "timetable/slots": ["un créneau", "les créneaux"],
  "timetable/slots/day": "les créneaux d'une journée",
  "timetable/slots/duplicate": "les créneaux d'une journée",
  "timetable/teachers": "l'emploi du temps d'un enseignant",
};

/** Verbe tiré du nom de la fonction, dont le code n'a pas les accents. */
const VERBES = {
  accepter: "Accepter", accorder: "Accorder", activer: "Activer", affecter: "Affecter", ajouter: "Ajouter",
  attribuer: "Attribuer", autoriser: "Autoriser", basculer: "Changer", confirmer: "Confirmer", connecter: "Connecter",
  deconnexion: "Fermer", demarrer: "Commencer", mettre: "Remplacer", rafraichir: "Renouveler",
  reactiver: "Réactiver", reinitialiser: "Réinitialiser", renouveler: "Renouveler", renvoyer: "Renvoyer", revoquer: "Révoquer",
  selectionner: "Choisir", step: "Confirmer", suspendre: "Suspendre",
  amender: "Amender", annuler: "Annuler", abandonner: "Abandonner", apercu: "Calculer", appliquer: "Appliquer",
  approuver: "Approuver", archiver: "Archiver", calculer: "Calculer", changer: "Changer", cloturer: "Clôturer",
  composer: "Composer", compter: "Compter", contre: "Contre-passer", copier: "Ouvrir", corriger: "Corriger",
  creer: "Créer", decider: "Décider", definir: "Définir", demander: "Demander", deposer: "Déposer",
  desactiver: "Désactiver", designer: "Désigner", detacher: "Détacher", dupliquer: "Dupliquer",
  emettre: "Émettre", encaisser: "Encaisser", enregistrer: "Enregistrer", envoyer: "Envoyer",
  exporter: "Exporter", facturer: "Facturer", finaliser: "Finaliser", generer: "Générer",
  imprimer: "Télécharger", initialiser: "Initialiser", inscrire: "Inscrire", lister: "Lister",
  marquer: "Marquer", modifier: "Modifier", ouvrir: "Ouvrir", payer: "Payer", pdf: "Télécharger",
  planifier: "Placer", previsualiser: "Calculer", proposer: "Proposer", publier: "Publier",
  rattacher: "Rattacher", recevoir: "Envoyer", refaire: "Refaire", refuser: "Refuser", relancer: "Relancer",
  relire: "Relire", rembourser: "Rembourser", remplacer: "Remplacer", reprendre: "Reprendre",
  restaurer: "Restaurer", retirer: "Retirer", rouvrir: "Rouvrir", saisir: "Saisir", signaler: "Signaler",
  soumettre: "Soumettre", souscrire: "Souscrire", supprimer: "Supprimer", telecharger: "Télécharger",
  terminer: "Terminer", tout: "Marquer", traiter: "Traiter", transferer: "Transférer",
  transitionner: "Changer", valider: "Valider", verifier: "Vérifier", verrouiller: "Verrouiller",
  verser: "Verser",
};

const statique = (chemin) =>
  chemin.slice(PREFIXE.length + 1).split("/").filter((segment) => !segment.startsWith("{"));

const majuscule = (texte) => texte.charAt(0).toUpperCase() + texte.slice(1);

/** « `POST /x` : crée… » ou « `POST /x` — crée… » → « crée… ». */
const sansChemin = (doc) => doc.replace(/^`(?:GET|POST|PUT|PATCH|DELETE)\b[^`]*`\s*(?:[—:.,]\s*)?/, "");

const premierePhrase = (texte) =>
  texte.replaceAll("\n", " ").replace(/\s*\([^)]*\)/g, "").split(/\.(?:\s|$)| : | ; /)[0].trim();

/** « Clôturer une session de caisse ». */
export function resume(route, doc) {
  const segments = statique(route.chemin);
  const [mot, ...suite] = route.gestionnaire.split("::").at(-1).split("_");
  const complet = route.chemin.slice(PREFIXE.length + 1).replace(/\{[^}]*\}/g, "{}");
  const gestes = [...segments].reverse().findIndex((segment) => !GESTES.has(segment));
  const cles = segments.slice(0, gestes + 1).map((_, i) => segments.slice(0, segments.length - i).join("/"));
  const cle = [`${route.methode} ${cles[0]}`, complet, ...cles].find((c) => c in RESSOURCES);
  if (!cle) return majuscule(premierePhrase(sansChemin(doc)) || [mot, ...suite].join(" "));
  const ressource = RESSOURCES[cle];
  const lecture = route.methode === "GET" && !(mot in VERBES);
  if (Array.isArray(ressource)) {
    const plusieurs = mot === "lister" || (lecture && !complet.endsWith("{}"));
    return `${lecture ? "Lire" : (VERBES[mot] ?? majuscule(mot))} ${ressource[plusieurs ? 1 : 0]}`;
  }
  // « Lister la numérotation » se dit « lire » : il n'y en a qu'une.
  const seule = mot === "lister" && !/^(les|ses) /.test(ressource);
  return `${lecture || seule ? "Lire" : (VERBES[mot] ?? majuscule(mot))} ${ressource}`;
}

/**
 * Lignes de `contrats-modules.md` qui citent chaque route. Le document abrège :
 * « `GET|POST /finance/refunds` + `/approve|reject` », « `POST …/{id}/close` ».
 * Une suite abrégée s'essaie après chaque début du dernier chemin complet :
 * seule compte celle qui tombe sur une vraie route.
 */
export function lireContrats() {
  const texte = readFileSync(CONTRATS, "utf8").replaceAll("\r\n", "\n");
  const sections = Object.fromEntries(
    texte.split(/^## /m).slice(1).map((section) => [/^\d+/.exec(section)?.[0], section]),
  );
  if (!sections[2] || !sections[4]) arreter("contrats-modules.md n'a plus ses sections 2 et 4.");
  const lignes = new Map();
  for (const ligne of sections[4].split("\n")) {
    let courant = [];
    let methodes = ["*"];
    for (const [, code] of ligne.matchAll(/`([^`]+)`/g)) {
      const [, verbes, chemin = ""] =
        /^((?:GET|POST|PUT|PATCH|DELETE)(?:\|\w+)*)?(?:(?:^|\s+)((?:\/|…)[^\s?]*).*)?$/.exec(code) ?? [];
      if (!chemin && !(verbes && courant.length > 0)) continue;
      const abrege = !/^\//.test(chemin) || (courant.length > 0 && !verbes && !/^\/\w+\/\w/.test(chemin));
      if (verbes) methodes = verbes.split("|");
      else if (!abrege) methodes = ["*"];
      const suite = chemin.replace(/^…/, "");
      if (!abrege) courant = suite.split("/").slice(1);
      const debuts = abrege ? courant.map((_, i) => `/${courant.slice(0, courant.length - i).join("/")}`) : [""];
      for (const complet of debuts.flatMap((d) => [d + suite, `${d}/{}${suite}`]).flatMap(alternatives)) {
        for (const methode of methodes) {
          const route = `${methode} ${complet.replace(/\{[^}]*\}/g, "{}")}`;
          if (!lignes.has(route)) lignes.set(route, ligne.replace(/^\s*(?:- )?/, "").trim());
        }
      }
    }
  }
  // Le tableau seulement : les exemples qui le suivent portent des noms de personnes.
  const conventions = sections[2].split("\n").filter((ligne) => ligne.startsWith("|")).join("\n");
  return { conventions, lignes };
}

/** « /x/{logo|signature} » ou « /x/approve|reject » : un chemin par choix, et celui du code. */
function alternatives(chemin) {
  const choix = /\{([^}]*\|[^}]*)\}|([\w-]+(?:\|[\w-]+)+)/.exec(chemin);
  if (!choix) return [chemin];
  return [...(choix[1] ?? choix[2]).split("|"), ...(choix[1] ? ["{}"] : [])].flatMap((un) =>
    alternatives(chemin.slice(0, choix.index) + un + chemin.slice(choix.index + choix[0].length)),
  );
}

/**
 * Commentaire de la fonction, à défaut la ligne du contrat qui cite la route ou,
 * si elle n'en cite que le début, celle de sa ressource.
 */
export function description(route, doc, lignes) {
  if (sansChemin(doc)) return doc;
  const segments = route.chemin.slice(PREFIXE.length + 1).replace(/\{[^}]*\}/g, "{}").split("/");
  for (let fin = segments.length; fin > 0; fin -= 1) {
    const chemin = `/${segments.slice(0, fin).join("/")}`;
    const ligne = [route.methode, "*", ...(fin < segments.length ? ["GET", "POST", "PUT"] : [])]
      .map((methode) => lignes.get(`${methode} ${chemin}`))
      .find(Boolean);
    if (ligne) return ligne;
  }
  const debut = `/${segments.slice(0, 2).join("/")}/`;
  return [...lignes].find(([cle]) => cle.slice(cle.indexOf("/")).startsWith(debut))?.[1] ?? "";
}
