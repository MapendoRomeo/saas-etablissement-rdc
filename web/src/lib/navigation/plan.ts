/**
 * Plan de navigation de l'application (UX § 5.2, US-19-02).
 *
 * Source unique de la barre latérale, du fil de contexte et du contrôle
 * d'accès aux pages. Une entrée est affichée si la page existe
 * (`pages.gen.ts`) et si l'utilisateur détient une des permissions citées.
 */

import {
  BookOpenCheck,
  BriefcaseBusiness,
  Building2,
  CalendarDays,
  ChartColumn,
  FolderOpen,
  GraduationCap,
  House,
  ShieldCheck,
  SlidersHorizontal,
  UsersRound,
  Wallet,
  type LucideIcon,
} from "lucide-react";
import { PAGES_EXISTANTES } from "@/lib/navigation/pages.gen";
import { permissionsDe } from "@/lib/session/permissions";
import type { Session } from "@/lib/session/types";

/** À qui s'adresse une section : l'équipe de l'école, ou les familles. */
export type PublicNavigation = "equipe" | "famille" | "tous";

export type EntreeNavigation = {
  href: string;
  libelle: string;
  /** Pages de détail rangées ailleurs dans l'URL (un reçu, sous Paiements). */
  couvre?: readonly string[];
  /** Une seule suffit ; vide : tout utilisateur connecté. */
  permissions: readonly string[];
  /** Il la faut toujours, en plus d'une des précédentes. */
  exige?: string;
  /** Réservée aux comptes rattachés à ce profil (employé, enseignant…). */
  profil?: keyof Session["profiles"];
  /** Module d'abonnement requis ; hérité de la section s'il y est défini. */
  module?: string;
  /** Réservée au propriétaire de l'école : aucun rôle ne l'ouvre. */
  proprietaire?: true;
};

/**
 * Pages d'écriture rangées sous une entrée de lecture : consulter une liste
 * n'ouvre pas son formulaire, même par une adresse tapée ou partagée.
 */
export const PAGES_ECRITURE: readonly {
  page: string;
  permissions: readonly string[];
}[] = [
  { page: "/eleves/nouveau", permissions: ["student.create"] },
  { page: "/eleves/import", permissions: ["student.create"] },
  { page: "/eleves/import/[id]", permissions: ["student.create"] },
  { page: "/eleves/[id]/modifier", permissions: ["student.update"] },
  { page: "/eleves/doublons", permissions: ["student.update"] },
  {
    page: "/eleves/inscriptions/lot",
    permissions: ["enrollment.create", "enrollment.transfer"],
  },
  { page: "/personnel/nouveau", permissions: ["employee.create"] },
  { page: "/finances/factures/facturer", permissions: ["invoice.create"] },
  { page: "/finances/paiements/nouveau", permissions: ["payment.create"] },
  {
    page: "/configuration/finances/frais/nouveau",
    permissions: ["fee.manage"],
  },
  {
    page: "/configuration/annees/nouvelle",
    permissions: ["academic.year.manage"],
  },
  {
    page: "/configuration/etablissement/identite",
    permissions: ["tenant.settings.update"],
  },
  {
    page: "/administration/utilisateurs/inviter",
    permissions: ["user.create"],
  },
  {
    page: "/roles/personnalises/nouveau",
    permissions: ["role.create"],
  },
  {
    page: "/plateforme/etablissements/nouveau",
    permissions: ["saas.tenant.approve"],
  },
];

export type SectionNavigation = {
  cle: string;
  libelle: string;
  icone: LucideIcon;
  public: PublicNavigation;
  module?: string;
  entrees: readonly EntreeNavigation[];
};

export const PLAN_NAVIGATION: readonly SectionNavigation[] = [
  {
    cle: "accueil",
    libelle: "Vue d'ensemble",
    icone: House,
    public: "equipe",
    entrees: [{ href: "/espace", libelle: "Vue d'ensemble", permissions: [] }],
  },
  {
    cle: "famille",
    libelle: "Famille",
    icone: UsersRound,
    public: "famille",
    module: "family",
    entrees: [{ href: "/famille", libelle: "Famille", permissions: [] }],
  },
  {
    cle: "eleves",
    libelle: "Élèves",
    icone: GraduationCap,
    public: "equipe",
    entrees: [
      { href: "/eleves", libelle: "Élèves", permissions: ["student.read"] },
      {
        href: "/eleves/inscriptions",
        libelle: "Inscriptions",
        permissions: ["enrollment.read"],
      },
      {
        href: "/eleves/familles",
        libelle: "Familles",
        permissions: ["parent.read"],
      },
    ],
  },
  {
    cle: "scolarite",
    libelle: "Scolarité",
    icone: CalendarDays,
    public: "equipe",
    entrees: [
      {
        href: "/scolarite/classes",
        libelle: "Classes",
        permissions: ["academic.class.read"],
      },
      {
        href: "/scolarite/emploi-du-temps",
        libelle: "Emploi du temps",
        permissions: ["timetable.read"],
        module: "timetable",
      },
      {
        href: "/scolarite/presences",
        libelle: "Présences",
        permissions: ["attendance.read"],
        module: "attendance",
      },
    ],
  },
  {
    cle: "enseignement",
    libelle: "Enseignement",
    icone: BookOpenCheck,
    public: "equipe",
    module: "assessment",
    entrees: [
      {
        href: "/enseignement/evaluations",
        libelle: "Évaluations",
        couvre: ["/enseignement/carnet", "/enseignement/notes-manquantes"],
        permissions: ["exam.read", "grade.read"],
      },
      {
        href: "/enseignement/resultats",
        libelle: "Résultats",
        permissions: ["grade.read"],
      },
      {
        href: "/enseignement/bulletins",
        libelle: "Bulletins",
        permissions: ["reportcard.read"],
      },
    ],
  },
  {
    cle: "personnel",
    libelle: "Personnel",
    icone: BriefcaseBusiness,
    public: "equipe",
    entrees: [
      {
        href: "/personnel",
        libelle: "Personnel",
        permissions: ["employee.read", "teacher.read"],
      },
      {
        href: "/personnel/affectations",
        libelle: "Affectations",
        permissions: ["assignment.manage", "teacher.read"],
      },
      {
        href: "/personnel/paie",
        libelle: "Paie",
        permissions: ["payroll.read"],
        module: "payroll",
      },
      {
        href: "/personnel/paie/rubriques",
        libelle: "Éléments de paie",
        permissions: ["payroll.read"],
        module: "payroll",
      },
    ],
  },
  {
    cle: "finances",
    libelle: "Finances",
    icone: Wallet,
    public: "equipe",
    module: "finance",
    entrees: [
      {
        href: "/finances",
        libelle: "Synthèse",
        permissions: ["invoice.read", "payment.read", "expense.read"],
      },
      {
        href: "/finances/factures",
        libelle: "Factures",
        permissions: ["invoice.read"],
      },
      {
        href: "/finances/remises",
        libelle: "Remises",
        permissions: ["invoice.read"],
      },
      {
        href: "/finances/paiements",
        libelle: "Paiements",
        couvre: ["/finances/recus"],
        permissions: ["payment.read"],
      },
      {
        href: "/finances/caisse",
        libelle: "Caisse",
        permissions: ["payment.create", "expense.read"],
      },
      {
        href: "/finances/depenses",
        libelle: "Dépenses",
        permissions: ["expense.read"],
      },
      {
        href: "/finances/taux",
        libelle: "Taux de change",
        permissions: ["exchange_rate.manage"],
      },
    ],
  },
  {
    cle: "rapports",
    libelle: "Rapports",
    icone: ChartColumn,
    public: "equipe",
    module: "reporting",
    entrees: [
      {
        href: "/rapports",
        libelle: "Rapports",
        exige: "report.read",
        // Les données d'un rapport au moins, sinon la page serait vide.
        permissions: [
          "enrollment.read",
          "attendance.read",
          "grade.read",
          "invoice.read",
          "employee.read",
          "payroll.read",
        ],
      },
    ],
  },
  {
    cle: "documents",
    libelle: "Documents",
    icone: FolderOpen,
    public: "equipe",
    module: "documents",
    entrees: [
      {
        href: "/documents",
        libelle: "Documents",
        permissions: ["document.read"],
      },
    ],
  },
  {
    cle: "configuration",
    libelle: "Configuration",
    icone: SlidersHorizontal,
    public: "equipe",
    entrees: [
      {
        href: "/configuration",
        libelle: "Mise en service",
        permissions: ["tenant.settings.read"],
      },
      {
        href: "/configuration/etablissement",
        libelle: "Établissement",
        permissions: ["tenant.settings.read"],
      },
      {
        href: "/configuration/annees",
        libelle: "Années scolaires",
        permissions: ["academic.year.manage"],
      },
      {
        href: "/configuration/structure",
        libelle: "Structure",
        permissions: ["academic.structure.manage"],
      },
      {
        href: "/configuration/matieres",
        libelle: "Matières",
        permissions: ["academic.subject.manage"],
      },
      {
        href: "/configuration/listes",
        libelle: "Catégories et contrats",
        permissions: ["student.update", "fee.manage", "contract.create"],
      },
      {
        href: "/configuration/salles",
        libelle: "Horaires et salles",
        permissions: [
          "academic.timetable_slot.manage",
          "academic.structure.manage",
        ],
      },
      {
        href: "/configuration/notation",
        libelle: "Notation",
        permissions: ["academic.structure.manage", "reportcard.template.manage"],
        module: "assessment",
      },
      {
        href: "/configuration/bulletins",
        libelle: "Bulletins",
        permissions: ["reportcard.template.manage"],
        module: "assessment",
      },
      {
        href: "/configuration/finances",
        libelle: "Frais scolaires",
        permissions: ["fee.read", "fee.manage"],
        module: "finance",
      },
      {
        href: "/configuration/abonnement",
        libelle: "Abonnement",
        permissions: ["tenant.subscription.read"],
      },
      {
        href: "/configuration/donnees",
        libelle: "Données de l'école",
        permissions: [],
        proprietaire: true,
      },
    ],
  },
  {
    cle: "administration",
    libelle: "Administration",
    icone: ShieldCheck,
    public: "equipe",
    entrees: [
      {
        href: "/administration/utilisateurs",
        libelle: "Utilisateurs",
        permissions: ["user.read"],
      },
      { href: "/roles", libelle: "Rôles", permissions: ["role.read"] },
      {
        href: "/administration/audit",
        libelle: "Journal d'audit",
        permissions: ["audit.read"],
      },
    ],
  },
  {
    cle: "plateforme",
    libelle: "Plateforme",
    icone: Building2,
    public: "tous",
    entrees: [
      {
        href: "/plateforme",
        libelle: "Vue d'ensemble",
        permissions: ["saas.stats.read"],
      },
      {
        href: "/plateforme/etablissements",
        libelle: "Établissements",
        permissions: ["saas.tenant.read"],
      },
      {
        href: "/plateforme/demandes",
        libelle: "Demandes",
        permissions: ["saas.tenant.read"],
      },
      {
        href: "/plateforme/plans",
        libelle: "Offres",
        permissions: ["saas.plan.manage"],
      },
      {
        href: "/plateforme/abonnements",
        libelle: "Abonnements",
        permissions: ["saas.subscription.read"],
      },
      {
        href: "/plateforme/factures",
        libelle: "Facturation",
        permissions: ["saas.billing.read"],
      },
      {
        href: "/plateforme/resultat",
        libelle: "Dépenses et résultat",
        permissions: ["saas.expense.manage"],
      },
      {
        href: "/plateforme/messages",
        libelle: "Messages aux écoles",
        permissions: ["saas.settings.manage"],
      },
      {
        href: "/plateforme/support",
        libelle: "Accès support",
        permissions: ["saas.support.access"],
      },
      {
        href: "/plateforme/comptes",
        libelle: "Comptes",
        permissions: ["saas.admin.manage"],
      },
      {
        href: "/plateforme/journal",
        libelle: "Journal",
        permissions: ["saas.admin.manage"],
      },
      {
        href: "/plateforme/parametres",
        libelle: "Paramètres",
        permissions: ["saas.settings.manage"],
      },
    ],
  },
];

/** Écrans personnels, ouverts depuis le menu du compte et la cloche. */
export const ENTREES_COMPTE: readonly EntreeNavigation[] = [
  { href: "/compte", libelle: "Mon compte", permissions: [] },
  {
    href: "/compte/service",
    libelle: "Mon service",
    permissions: [],
    profil: "teacher_id",
  },
  { href: "/compte/sessions", libelle: "Sessions et appareils", permissions: [] },
  {
    href: "/compte/fiches-de-paie",
    libelle: "Mes fiches de paie",
    permissions: [],
    module: "payroll",
    profil: "employee_id",
  },
  { href: "/notifications", libelle: "Notifications", permissions: [] },
];

const ROLES_FAMILLE = new Set(["PARENT", "ELEVE"]);

/** Parent ou élève sans autre fonction dans l'établissement. */
export function estFamilleSeule(session: Session): boolean {
  return (
    !session.is_owner &&
    session.roles.length > 0 &&
    session.roles.every((role) => ROLES_FAMILLE.has(role.code))
  );
}

/**
 * Compte de la plateforme : aucun rôle dans l'établissement où il est connecté,
 * donc ni année scolaire, ni tâche à y trouver.
 */
export function estPlateformeSeule(session: Session): boolean {
  return (
    !session.is_owner &&
    session.roles.length === 0 &&
    session.permissions.length === 0 &&
    session.platform_permissions.length > 0
  );
}

function estRattacheAFamille(session: Session): boolean {
  return (
    session.profiles.guardian_id !== null ||
    session.profiles.student_id !== null ||
    session.roles.some((role) => ROLES_FAMILLE.has(role.code))
  );
}

export function pageExiste(
  href: string,
  pages: readonly string[] = PAGES_EXISTANTES,
): boolean {
  return pages.includes(href);
}

/** Ce qui ferme un écran : l'abonnement de l'école, ou le rôle. */
export type MotifRefus = "module" | "role";

function motifRefus(
  entree: Pick<
    EntreeNavigation,
    "permissions" | "exige" | "profil" | "module" | "proprietaire"
  >,
  session: Session,
  section?: SectionNavigation | null,
): MotifRefus | null {
  const requis = entree.module ?? section?.module;
  if (requis && session.modules && !session.modules.includes(requis)) {
    return "module";
  }
  if (entree.profil && session.profiles[entree.profil] === null) return "role";
  if (entree.proprietaire && !session.is_owner) return "role";
  const { peut, peutUn } = permissionsDe(session);
  if (entree.exige && !peut(entree.exige)) return "role";
  return entree.permissions.length === 0 || peutUn(entree.permissions)
    ? null
    : "role";
}

/** `/eleves/[id]/modifier` reconnaît `/eleves/42/modifier`. */
function correspond(page: string, chemin: string): boolean {
  const segments = chemin.split("/");
  const modele = page.split("/");
  return (
    segments.length === modele.length &&
    modele.every((nom, rang) => nom.startsWith("[") || nom === segments[rang])
  );
}

/** Écrans personnels disponibles, pour le menu du compte. */
export function entreesCompte(
  session: Session,
  pages: readonly string[] = PAGES_EXISTANTES,
): EntreeNavigation[] {
  return ENTREES_COMPTE.filter(
    (entree) =>
      pageExiste(entree.href, pages) && motifRefus(entree, session) === null,
  );
}

/** Sections et entrées visibles pour cette session. */
export function navigationVisible(
  session: Session,
  pages: readonly string[] = PAGES_EXISTANTES,
): SectionNavigation[] {
  const famille = estRattacheAFamille(session);
  // Un parent détient `student.read` pour ses enfants : sans ce filtre, il
  // verrait les écrans de gestion de l'école.
  const horsEquipe = estFamilleSeule(session) || estPlateformeSeule(session);
  return PLAN_NAVIGATION.flatMap((section) => {
    if (section.public === "famille" && !famille) return [];
    if (section.public === "equipe" && horsEquipe) return [];
    const entrees = section.entrees.filter(
      (entree) =>
        pageExiste(entree.href, pages) &&
        motifRefus(entree, session, section) === null,
    );
    return entrees.length > 0 ? [{ ...section, entrees }] : [];
  });
}

export type Cahier =
  | "sarcelle"
  | "ciel"
  | "menthe"
  | "lilas"
  | "rose"
  | "beurre"
  | "peche"
  | "brume";

/* Un domaine, un cahier (direction artistique § 1). */
const CAHIERS: Readonly<Record<string, Cahier>> = {
  eleves: "ciel",
  scolarite: "menthe",
  enseignement: "lilas",
  personnel: "rose",
  finances: "beurre",
  famille: "peche",
  rapports: "brume",
  documents: "brume",
  configuration: "brume",
  administration: "brume",
  plateforme: "brume",
};

/** Couleur du cahier ouvert à cette adresse. */
export function cahierDe(chemin: string): Cahier {
  const cle = trouverPosition(chemin)?.section?.cle;
  return (cle && CAHIERS[cle]) || "sarcelle";
}

export type PositionNavigation = {
  section: SectionNavigation | null;
  entree: EntreeNavigation;
};

/** Entrée du plan qui couvre un chemin : la plus précise l'emporte. */
export function trouverPosition(chemin: string): PositionNavigation | null {
  let meilleure: PositionNavigation | null = null;
  let precision = 0;
  const candidats: PositionNavigation[] = [
    ...PLAN_NAVIGATION.flatMap((section) =>
      section.entrees.map((entree) => ({ section, entree })),
    ),
    ...ENTREES_COMPTE.map((entree) => ({ section: null, entree })),
  ];
  for (const candidat of candidats) {
    const { href, couvre = [] } = candidat.entree;
    for (const racine of [href, ...couvre]) {
      if (chemin !== racine && !chemin.startsWith(`${racine}/`)) continue;
      if (racine.length > precision) {
        precision = racine.length;
        meilleure = candidat;
      }
    }
  }
  return meilleure;
}

/** Motif pour lequel le plan ferme ce chemin à l'utilisateur, ou `null`. */
export function refusAcces(
  chemin: string,
  session: Session,
): MotifRefus | null {
  const position = trouverPosition(chemin);
  if (!position) return null;
  const { entree, section } = position;
  if (section?.public === "equipe" && estFamilleSeule(session)) {
    return entree.href === "/espace" ? null : "role";
  }
  const ecriture = PAGES_ECRITURE.find(({ page }) => correspond(page, chemin));
  return (
    motifRefus(entree, session, section) ??
    (ecriture ? motifRefus(ecriture, session) : null)
  );
}

/** `true` si l'utilisateur peut ouvrir ce chemin ; pour afficher un lien. */
export function accesAutorise(chemin: string, session: Session): boolean {
  return refusAcces(chemin, session) === null;
}

/** Première page à ouvrir après connexion. */
export function pageAccueil(session: Session): string {
  if (estPlateformeSeule(session)) {
    const sections = navigationVisible(session);
    const plateforme = sections.find(({ cle }) => cle === "plateforme");
    return plateforme?.entrees[0]?.href ?? "/espace";
  }
  return estFamilleSeule(session) && pageExiste("/famille")
    ? "/famille"
    : "/espace";
}
