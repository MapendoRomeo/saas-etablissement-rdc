/** Copie des données d'une école (contrats § 4.11) et mots de l'écran. */

export type StatutCopie =
  | "queued"
  | "running"
  | "completed"
  | "failed"
  | "expired";

/** Ce que toute personne autorisée sait d'une copie, plateforme comprise. */
export type SuiviCopie = {
  id: string;
  status: StatutCopie;
  /** Qui l'a lancée : le propriétaire, ou la plateforme à sa demande. */
  origin: "owner" | "platform";
  documents: boolean;
  requested_at: string;
  completed_at: string | null;
  expires_at: string | null;
  error: string | null;
  /** Tous ses fichiers ont été demandés, pas seulement le premier. */
  downloaded: boolean;
};

export type FichierCopie = {
  sequence: number;
  file_name: string;
  size_bytes: number;
  downloaded_at: string | null;
};

/** La copie telle que le propriétaire de l'école la voit. */
export type Copie = SuiviCopie & {
  row_count: number;
  table_count: number;
  document_count: number;
  missing_count: number;
  files: FichierCopie[];
};

export type EtatDesCopies = {
  school: { name: string; status: string };
  contents: {
    students: number;
    employees: number;
    documents: number;
    photos: number;
    files_bytes: number;
  };
  /** Faux si le stockage des fichiers n'est pas configuré. */
  available: boolean;
  limit: number;
  items: Copie[];
};

export type EcoleFermee = {
  tenant_id: string;
  tenant_name: string;
  status: "suspended" | "archived";
};

export const CHEMIN_ECOLES_FERMEES = "/closed-schools";
export const PAGE_ECOLE_FERMEE = "/donnees-ecole";

export const enPreparation = ({ status }: Pick<SuiviCopie, "status">) =>
  status === "queued" || status === "running";

export function libelleEcoleFermee(statut: string): string {
  return statut === "archived" ? "École archivée" : "École suspendue";
}
