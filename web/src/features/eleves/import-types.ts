/** Formes de l'API d'import d'élèves (`/students/imports`). */

import type { ClassRef, LigneEleve } from "@/features/eleves/types";

/** `imported` : confirmé une fois au moins ; des lignes peuvent encore attendre. */
export type StatutImport = "draft" | "imported" | "cancelled";

export type Import = {
  id: string;
  file_name: string;
  status: StatutImport;
  academic_year: { id: string; name: string };
  created_at: string;
  created_by: { user_id: string; label: string | null };
  confirmed_at: string | null;
  cancelled_at: string | null;
  imported_count: number;
  /** Lignes ni importées ni laissées de côté. */
  pending_count: number;
};

export type EtatLigne = "ready" | "duplicate" | "error" | "skipped" | "imported";

export type ResumeImport = Import & {
  version: number;
  /** Titres de colonnes que l'import ne connaît pas. */
  ignored_columns: string[];
  /** Le même fichier a déjà été importé. */
  already_imported_at: string | null;
  counts: Record<EtatLigne | "total", number>;
  /** Lignes prêtes qui portent une remarque : `state=noticed` les montre. */
  noticed: number;
  /** Lignes prêtes dont l'élève sera enregistré sans être inscrit. */
  without_class: number;
  unknown_classes: { label: string; count: number }[];
  full_classes: {
    class: ClassRef;
    capacity: number;
    student_count: number;
    requested: number;
  }[];
  /** L'école refuse de dépasser la capacité d'une classe. */
  capacity_blocked: boolean;
};

export type Constat = {
  /** Clé de la colonne, celle de `values`. */
  field: string;
  /** Titre de la colonne dans le modèle. */
  column: string;
  message: string;
};

/** Un élève de l'école, ou une autre ligne du même fichier. */
export type DoublonDeLigne = {
  student: LigneEleve | null;
  line: number | null;
  display_name?: string;
  reasons: string[];
};

export type LigneImport = {
  /** Numéro de la ligne dans le fichier. */
  line: number;
  version: number;
  state: EtatLigne;
  decision: "create" | "skip" | null;
  display_name: string;
  /** Texte lu dans chaque colonne remplie. */
  values: Record<string, string>;
  errors: Constat[];
  notices: Constat[];
  duplicates: DoublonDeLigne[];
  /** La fiche créée. */
  student: LigneEleve | null;
};
