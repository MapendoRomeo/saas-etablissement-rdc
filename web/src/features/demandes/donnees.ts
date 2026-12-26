/** Ce que contient une demande d'inscription d'école, et ce qu'elle devient. */

export const NIVEAUX = [
  { valeur: "maternelle", libelle: "Maternelle" },
  { valeur: "primaire", libelle: "Primaire" },
  { valeur: "secondaire", libelle: "Secondaire" },
] as const;

/** Les vingt-six provinces, écrites comme les attend l'API. */
export const PROVINCES = [
  "Bas-Uele",
  "Équateur",
  "Haut-Katanga",
  "Haut-Lomami",
  "Haut-Uele",
  "Ituri",
  "Kasaï",
  "Kasaï-Central",
  "Kasaï-Oriental",
  "Kinshasa",
  "Kongo-Central",
  "Kwango",
  "Kwilu",
  "Lomami",
  "Lualaba",
  "Mai-Ndombe",
  "Maniema",
  "Mongala",
  "Nord-Kivu",
  "Nord-Ubangi",
  "Sankuru",
  "Sud-Kivu",
  "Sud-Ubangi",
  "Tanganyika",
  "Tshopo",
  "Tshuapa",
] as const;

/** Relais sans session : dépôt, suivi par jeton, lien redemandé. */
export const ROUTE_DEPOT = "/api/school-applications";

/** Demandes lues et tranchées par la plateforme. */
export const CHEMIN_DEMANDES = "/platform/applications";

/** Texte libre, à la demande ou en réponse (`TAILLE_MESSAGE_MAX` de l'API). */
export const TAILLE_MESSAGE = 1000;

/** Une fois qu'on y a répondu, une demande s'efface ensuite (`CONSERVATION_JOURS` de l'API). */
export const CONSERVATION_JOURS = 90;

export type StatutDemande = "received" | "on_hold" | "accepted" | "refused";

/** Ce que voit le demandeur : rien de ce qu'il a saisi. */
export type SuiviDemande = {
  reference: string;
  status: StatutDemande;
  submitted_at: string;
  decided_at: string | null;
  reason: string | null;
  erased_on: string | null;
};

export type DoublonProbable = {
  kind: "school" | "application";
  id: string;
  name: string;
  status: string;
  same_name: boolean;
  same_email: boolean;
};

/** Ce que voit la plateforme. */
export type Demande = {
  id: string;
  reference: string;
  school_name: string;
  levels: string[];
  province: string;
  city: string;
  address: string;
  student_estimate: number;
  contact_name: string;
  contact_role: string;
  contact_email: string;
  contact_phone: string;
  /** Ce que la personne a ajouté en déposant sa demande. */
  message: string | null;
  /** Mises en attente auxquelles elle a répondu, de la première à la dernière. */
  exchanges: { question: string; answer: string; answered_at: string }[];
  status: StatutDemande;
  decision_reason: string | null;
  decided_by: { user_id: string; label: string } | null;
  decided_at: string | null;
  tenant_id: string | null;
  submitted_at: string;
  version: number;
  possible_duplicates: DoublonProbable[];
  erased_on: string | null;
};

/** « champ : message » de l'API, rangés sous leur champ ; les autres sont laissés. */
export function erreursParChamp<C extends string>(
  details: readonly string[],
  champs: Readonly<Record<C, unknown>>,
): Partial<Record<C, string>> {
  const rangees: Partial<Record<C, string>> = {};
  for (const detail of details) {
    const [champ, ...message] = detail.split(" : ");
    if (champ && champ in champs) rangees[champ as C] = message.join(" : ");
  }
  return rangees;
}

export function libelleNiveaux(niveaux: readonly string[]): string {
  return NIVEAUX.filter(({ valeur }) => niveaux.includes(valeur))
    .map(({ libelle }) => libelle)
    .join(", ");
}
