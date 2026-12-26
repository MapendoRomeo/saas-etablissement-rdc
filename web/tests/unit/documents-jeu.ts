import type {
  DocumentRecu,
  ReglagesDocuments,
} from "@/features/documents/types";

export function documentRecu(
  partiel: Partial<DocumentRecu> = {},
): DocumentRecu {
  return {
    id: "d-1",
    title: "Attestation de naissance",
    category: "certificate",
    category_label: "Attestation ou certificat",
    original_filename: "attestation.pdf",
    mime_type: "application/pdf",
    size_bytes: 1_468_006,
    access_level: "staff",
    sensitive: false,
    status: "available",
    scan: { state: "clean", message: "Fichier contrôlé." },
    owner: { type: "student", id: "e-1", label: "KABEYA Ruth", year_id: null },
    uploaded_by: { user_id: "u-1", label: "Jean Mukendi" },
    created_at: "2026-12-20T08:30:00Z",
    scanned_at: "2026-12-20T08:31:00Z",
    can_download: true,
    can_delete: true,
    can_rescan: false,
    ...partiel,
  };
}

export const enAnalyse = (partiel: Partial<DocumentRecu> = {}) =>
  documentRecu({
    status: "uploaded",
    scan: { state: "pending", message: "Analyse antivirus en cours." },
    can_download: false,
    ...partiel,
  });

export const REGLAGES: ReglagesDocuments = {
  max_size_bytes: 20 * 1024 * 1024,
  mime_types: [
    { code: "application/pdf", label: "PDF" },
    { code: "image/jpeg", label: "JPEG" },
    { code: "image/png", label: "PNG" },
  ],
  categories: [
    {
      code: "certificate",
      label: "Attestation ou certificat",
      owner_types: ["student", "employee", "school"],
      sensitive: false,
    },
    {
      code: "contract",
      label: "Contrat signé",
      owner_types: ["contract", "employee"],
      sensitive: true,
    },
    {
      code: "medical",
      label: "Document médical",
      owner_types: ["student", "justification"],
      sensitive: true,
    },
    {
      code: "receipt",
      label: "Pièce comptable",
      owner_types: ["expense", "payment", "discount"],
      sensitive: false,
    },
    {
      code: "discount_proof",
      label: "Justificatif de remise",
      owner_types: ["discount"],
      sensitive: false,
    },
    { code: "other", label: "Autre document", owner_types: [], sensitive: false },
  ],
  storage_available: true,
  scanner_available: true,
};

export const page = (items: DocumentRecu[]) => ({
  corps: { items, page: 1, page_size: 25, total: items.length },
});

/** Remplace `XMLHttpRequest` : l'envoi se pilote depuis le test. */
export class FauxEnvoi {
  static envois: FauxEnvoi[] = [];
  upload: { onprogress?: (e: ProgressEvent) => void } = {};
  onload?: () => void;
  onerror?: () => void;
  onabort?: () => void;
  status = 0;
  url = "";
  methode = "";
  entetes: Record<string, string> = {};
  corps: unknown;

  open(methode: string, url: string) {
    this.methode = methode;
    this.url = url;
  }
  setRequestHeader(nom: string, valeur: string) {
    this.entetes[nom] = valeur;
  }
  send(corps: unknown) {
    this.corps = corps;
    FauxEnvoi.envois.push(this);
  }
  abort() {
    this.onabort?.();
  }
  progresser(loaded: number, total: number) {
    this.upload.onprogress?.({
      lengthComputable: true,
      loaded,
      total,
    } as ProgressEvent);
  }
  terminer(statut: number) {
    this.status = statut;
    this.onload?.();
  }
}
