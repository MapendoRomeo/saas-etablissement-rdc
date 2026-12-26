/**
 * Ce qu'une permission permet, en français et par domaine. L'API des rôles ne
 * renvoie que des codes (`student.read`) ; un directeur lit « Consulter les
 * élèves », rangé sous la couleur du cahier où il le fera. Les phrases sont
 * celles du catalogue de l'API (migration 0012). Un code absent d'ici
 * s'affiche tel quel ; seul un droit sans effet est masqué.
 */

import {
  BookOpen,
  CalendarCheck,
  FileText,
  GraduationCap,
  IdCard,
  LibraryBig,
  School,
  Settings,
  Shapes,
  Wallet,
  type LucideIcon,
} from "lucide-react";
import type { Aplat } from "@/components/patterns/aplats";

export type DomainePermissions = {
  cle: string;
  libelle: string;
  /** Couleur du cahier où ces droits s'exercent. */
  aplat: Aplat;
  icone: LucideIcon;
};

/* L'ordre est celui du menu. */
const DOMAINES = {
  eleves: {
    libelle: "Élèves et familles",
    aplat: "ciel",
    icone: GraduationCap,
  },
  classes: {
    libelle: "Classes et horaires",
    aplat: "menthe",
    icone: School,
  },
  presences: { libelle: "Présences", aplat: "menthe", icone: CalendarCheck },
  notes: { libelle: "Notes et bulletins", aplat: "lilas", icone: BookOpen },
  personnel: { libelle: "Personnel et paie", aplat: "rose", icone: IdCard },
  finances: { libelle: "Finances", aplat: "beurre", icone: Wallet },
  bibliotheque: { libelle: "Bibliothèque", aplat: "sauge", icone: LibraryBig },
  documents: {
    libelle: "Documents et rapports",
    aplat: "brume",
    icone: FileText,
  },
  administration: {
    libelle: "Administration",
    aplat: "brume",
    icone: Settings,
  },
  autres: { libelle: "Autres droits", aplat: "brume", icone: Shapes },
} as const satisfies Record<string, Omit<DomainePermissions, "cle">>;

type CleDomaine = keyof typeof DOMAINES;

const ORDRE = Object.keys(DOMAINES) as CleDomaine[];

/** Premier segment du code vers le domaine affiché. */
const PREFIXES: Record<string, CleDomaine> = {
  student: "eleves",
  enrollment: "eleves",
  parent: "eleves",
  academic: "classes",
  assignment: "classes",
  timetable: "classes",
  attendance: "presences",
  grade: "notes",
  exam: "notes",
  reportcard: "notes",
  employee: "personnel",
  teacher: "personnel",
  contract: "personnel",
  salary: "personnel",
  payroll: "personnel",
  fee: "finances",
  invoice: "finances",
  payment: "finances",
  expense: "finances",
  exchange_rate: "finances",
  library: "bibliotheque",
  loan: "bibliotheque",
  document: "documents",
  report: "documents",
  notification: "documents",
  tenant: "administration",
  user: "administration",
  role: "administration",
  audit: "administration",
};

const LIBELLES: Record<string, string> = {
  "academic.class.manage": "Créer et modifier les classes",
  "academic.class.read": "Consulter les classes",
  "academic.structure.manage": "Gérer les niveaux, sections et options",
  "academic.subject.manage": "Gérer les matières",
  "academic.timetable_slot.manage": "Gérer les créneaux horaires",
  "academic.year.manage": "Gérer les années scolaires",
  "assignment.manage": "Affecter aux classes et matières",
  "attendance.create": "Saisir les présences",
  "attendance.justify": "Justifier une absence",
  "attendance.read": "Consulter les présences",
  "attendance.update": "Modifier les présences",
  "audit.read": "Consulter le journal d'audit",
  "contract.create": "Créer un contrat",
  "contract.read": "Consulter les contrats",
  "contract.update": "Modifier un contrat",
  "document.delete": "Supprimer un document",
  "document.read": "Consulter les documents",
  "document.upload": "Téléverser un document",
  "employee.archive": "Archiver un employé",
  "employee.create": "Créer un employé",
  "employee.read": "Consulter les employés",
  "employee.update": "Modifier un employé",
  "enrollment.create": "Créer une inscription",
  "enrollment.read": "Consulter les inscriptions",
  "enrollment.transfer": "Transférer une inscription",
  "enrollment.update": "Modifier une inscription",
  "exam.create": "Créer un examen",
  "exam.read": "Consulter les examens",
  "exam.update": "Modifier un examen",
  "exchange_rate.manage": "Saisir et valider le taux de change",
  "expense.manage": "Gérer les dépenses",
  "expense.read": "Consulter les dépenses",
  "fee.manage": "Gérer la grille des frais",
  "fee.read": "Consulter la grille des frais",
  "grade.create": "Saisir des notes",
  "grade.publish": "Publier les notes",
  "grade.read": "Consulter les notes",
  "grade.update": "Modifier des notes",
  "invoice.create": "Créer une facture",
  "invoice.read": "Consulter les factures",
  "invoice.update": "Modifier une facture",
  "invoice.void": "Annuler une facture ou établir un avoir",
  "library.manage": "Gérer le catalogue et les ouvrages",
  "library.read": "Consulter le catalogue",
  "loan.create": "Enregistrer un prêt",
  "loan.return": "Enregistrer un retour de prêt",
  "notification.send": "Envoyer une notification",
  "notification.template.manage": "Gérer les modèles de notification",
  "parent.link.manage": "Lier ou délier un parent à un élève",
  "parent.read": "Consulter les parents et tuteurs",
  "payment.create": "Enregistrer un paiement",
  "payment.read": "Consulter les paiements",
  "payment.refund": "Rembourser un paiement",
  "payment.update": "Modifier un paiement",
  "payroll.approve": "Approuver une paie",
  "payroll.create": "Créer une paie",
  "payroll.pay": "Payer une paie",
  "payroll.read": "Consulter les paies",
  "report.export": "Exporter les rapports",
  "report.read": "Consulter les rapports",
  "reportcard.generate": "Générer les bulletins",
  "reportcard.publish": "Publier les bulletins",
  "reportcard.read": "Consulter les bulletins",
  "reportcard.template.manage": "Gérer les modèles de bulletin",
  "role.assign": "Attribuer ou retirer un rôle",
  "role.create": "Créer un rôle personnalisé",
  "role.delete": "Supprimer un rôle personnalisé",
  "role.read": "Consulter les rôles et permissions",
  "role.update": "Modifier un rôle personnalisé",
  "salary.manage": "Gérer les salaires",
  "salary.read": "Consulter les salaires",
  "student.archive": "Archiver un élève",
  "student.create": "Créer un élève",
  "student.medical.read": "Consulter le dossier médical d'un élève",
  "student.read": "Consulter les élèves",
  "student.restore": "Restaurer un élève archivé",
  "student.update": "Modifier un élève",
  "teacher.manage": "Gérer les enseignants",
  "teacher.read": "Consulter les enseignants",
  "tenant.settings.read": "Consulter les paramètres de l'établissement",
  "tenant.settings.update": "Modifier les paramètres de l'établissement",
  "tenant.subscription.read": "Consulter l'abonnement de l'établissement",
  "timetable.manage": "Élaborer l'emploi du temps",
  "timetable.publish": "Publier l'emploi du temps",
  "timetable.read": "Consulter l'emploi du temps",
  "user.create": "Inviter ou créer un utilisateur",
  "user.disable": "Désactiver un utilisateur",
  "user.read": "Consulter les comptes utilisateurs",
  "user.session.revoke": "Révoquer les sessions d'un utilisateur",
  "user.update": "Modifier un utilisateur",
};

/**
 * Droits du catalogue qu'aucun écran ni aucune route ne regarde (PRD § 9.1) : les
 * proposer promettrait un effet. Publier une évaluation dépend de « Publier les notes » ;
 * la bibliothèque et les modèles de notification n'ont pas encore d'écran.
 */
const SANS_EFFET = new Set([
  "exam.publish",
  "library.read",
  "library.manage",
  "loan.create",
  "loan.return",
  "notification.template.manage",
]);

export const aUnEffet = (code: string): boolean => !SANS_EFFET.has(code);

/** Phrase d'une permission, ou `null` si le catalogue a changé depuis. */
export function libellePermission(code: string): string | null {
  return LIBELLES[code] ?? null;
}

export type GroupePermissions<T> = DomainePermissions & { elements: T[] };

/** Range des permissions par domaine, dans l'ordre du menu, sans groupe vide. */
export function grouperPermissions<T>(
  elements: readonly T[],
  codeDe: (element: T) => string,
): GroupePermissions<T>[] {
  const parDomaine = new Map<CleDomaine, T[]>();
  for (const element of elements) {
    if (!aUnEffet(codeDe(element))) continue;
    const prefixe = codeDe(element).split(".")[0] ?? "";
    const cle = PREFIXES[prefixe] ?? "autres";
    const groupe = parDomaine.get(cle);
    if (groupe) groupe.push(element);
    else parDomaine.set(cle, [element]);
  }
  return ORDRE.flatMap((cle) => {
    const groupe = parDomaine.get(cle);
    return groupe ? [{ cle, ...DOMAINES[cle], elements: groupe }] : [];
  });
}
