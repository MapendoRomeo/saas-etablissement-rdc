export type TypeEntite =
  | "school"
  | "student"
  | "employee"
  | "contract"
  | "expense"
  | "justification"
  | "class"
  | "payment"
  | "discount";

export type NiveauAcces = "staff" | "family" | "restricted";

/** État d'analyse calculé par l'API, avec son message. */
export type EtatAnalyse =
  | "awaiting_upload"
  | "pending"
  | "unavailable"
  | "failed"
  | "clean"
  | "infected"
  | "rejected";

export type DocumentRecu = {
  id: string;
  title: string;
  category: string;
  category_label: string;
  original_filename: string;
  mime_type: string;
  size_bytes: number;
  access_level: NiveauAcces;
  /** Identité, santé ou contrat : signalé partout, réservé dès le dépôt. */
  sensitive: boolean;
  status: "pending" | "uploaded" | "available" | "quarantined";
  scan: { state: EtatAnalyse; message: string };
  owner: {
    type: TypeEntite;
    id: string | null;
    label: string | null;
    /** Année d'une remise ; `null` pour toute autre entité. */
    year_id: string | null;
  };
  /** Absent pour une famille. */
  uploaded_by: { user_id: string; label: string | null } | null;
  created_at: string;
  scanned_at: string | null;
  can_download: boolean;
  can_delete: boolean;
  can_rescan: boolean;
};

export type ReglagesDocuments = {
  max_size_bytes: number;
  mime_types: { code: string; label: string }[];
  /**
   * `owner_types` vide : la catégorie vaut pour toutes les entités. Une catégorie
   * réservée n'y figure que si la personne peut la lire.
   */
  categories: {
    code: string;
    label: string;
    owner_types: TypeEntite[];
    sensitive: boolean;
  }[];
  storage_available: boolean;
  scanner_available: boolean;
};

export type SaisieDocument = {
  owner_type: TypeEntite;
  owner_id: string | null;
  category: string;
  title: string | null;
  original_filename: string;
  mime_type: string;
  size_bytes: number;
  access_level: NiveauAcces | null;
};

export type DepotOuvert = {
  document: DocumentRecu;
  upload: {
    method: "PUT";
    url: string;
    headers: Record<string, string>;
    expires_in: number;
  };
};

export const LIBELLES_ENTITES: Record<TypeEntite, string> = {
  school: "Établissement",
  student: "Élève",
  employee: "Personnel",
  contract: "Contrat",
  expense: "Dépense",
  justification: "Justificatif d'absence",
  class: "Classe",
  payment: "Paiement",
  discount: "Remise",
};

/** Droit d'agir sur l'entité, que l'API exige en plus de celui de déposer. */
export const DROIT_DE_JOINDRE: Partial<Record<TypeEntite, string>> = {
  payment: "payment.create",
  discount: "fee.manage",
};

/**
 * Où voir l'entité liée. Une dépense et une remise n'ont pas de page à elles :
 * leur liste s'ouvre sur la bonne ligne.
 */
export function pageEntite({
  type,
  id,
  label,
  year_id: annee,
}: DocumentRecu["owner"]): string | null {
  const q = encodeURIComponent(label ?? "");
  switch (type) {
    case "student":
      return `/eleves/${id}`;
    case "employee":
      return `/personnel/${id}`;
    case "class":
      return `/scolarite/classes/${id}`;
    case "payment":
      return `/finances/paiements/${id}`;
    case "expense":
      return `/finances/depenses?q=${q}`;
    case "discount":
      return `/finances/remises?annee=${annee}&q=${q}`;
    default:
      return null;
  }
}

const LIBELLES_NIVEAUX: Record<NiveauAcces, string> = {
  staff: "Équipe",
  family: "Équipe et famille",
  // « Réservé » s'écrit déjà à côté du titre, avec son cadenas.
  restricted: "Personnes habilitées",
};

/** Qui lit un document ; une pièce sensible ne s'ouvre jamais à toute l'équipe. */
export const libelleAcces = ({
  access_level: niveau,
  sensitive,
}: Pick<DocumentRecu, "access_level" | "sensitive">): string =>
  sensitive && niveau === "family"
    ? "Personnes habilitées et famille"
    : LIBELLES_NIVEAUX[niveau];
