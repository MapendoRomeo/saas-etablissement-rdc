/**
 * Appels client du journal d'audit via le BFF Next.js (US-03-07, US-18-03,
 * FR-AUD-001..004, UX-IAM-07).
 *
 * Aucun composant de présentation n'appelle `fetch` directement : les relais
 * same-origin `/api/audit` et `/api/audit/export` transmettent aux endpoints
 * `/api/v1/audit/events` et `/api/v1/audit/events/export`. Les jetons de
 * session restent dans les cookies `HttpOnly` gérés par le BFF. Les erreurs
 * sont traduites à partir de leur code stable ; le message brut du serveur
 * n'est jamais affiché. Aucune fonction ne lève d'exception.
 */

/** Route BFF same-origin de la liste paginée du journal d'audit. */
export const ROUTE_BFF_AUDIT = "/api/audit";

/** Route BFF same-origin de l'export du journal d'audit. */
export const ROUTE_BFF_AUDIT_EXPORT = "/api/audit/export";

/** Taille de page demandée à l'API (1 à 100 côté serveur). */
export const TAILLE_PAGE_AUDIT = 20;

/** Plafond d'entrées d'un export (US-03-07, limite documentée). */
export const EXPORT_AUDIT_MAX_ENTREES = 5_000;

/** En-tête CSV attendu (BOM UTF-8 inclus). */
export const ENTETE_EXPORT_AUDIT =
  "﻿date,acteur,action,resultat,type_ressource,ressource_id,cible,role,portee,ip_address,appareil,avant,apres,request_id,metadonnees";

/** Résultat dérivé du code d'action côté API (US-18-03). */
export type ResultatAudit = "success" | "failure" | "refused";

/** Entrée du journal d'audit (lecture seule, append-only). */
export type EvenementAudit = {
  id: string;
  created_at: string;
  actor_user_id: string | null;
  actor_email: string | null;
  action: string;
  result: ResultatAudit;
  resource_type: string;
  resource_id: string | null;
  request_id: string | null;
  ip_address: string | null;
  device: string | null;
  before_data: Record<string, unknown> | null;
  after_data: Record<string, unknown> | null;
  metadata: Record<string, unknown>;
};

/** Pagination serveur du journal d'audit. */
export type PaginationAudit = {
  page: number;
  page_size: number;
  total: number;
  total_pages: number;
};

/** Filtres transmis au BFF (seuls les champs définis sont envoyés). */
export type FiltresAudit = {
  action?: string;
  result?: ResultatAudit;
  actor_user_id?: string;
  resource_type?: string;
  resource_id?: string;
  target_user_id?: string;
  from?: string;
  to?: string;
  page?: number;
  page_size?: number;
};

type EchecAppel = {
  ok: false;
  code: string;
  details: string[];
  requestId?: string;
};

/** Résultat normalisé de la liste du journal d'audit. */
export type ResultatListeAudit =
  | {
      ok: true;
      evenements: EvenementAudit[];
      pagination: PaginationAudit;
    }
  | EchecAppel;

/** Résultat normalisé de l'export CSV du journal d'audit. */
export type FormatExportAudit = "xlsx" | "csv";

export type ResultatExportAudit =
  | {
      ok: true;
      fichier: Blob;
      nomFichier: string;
      /** `null` pour un classeur : on ne l'ouvre pas pour compter ses lignes. */
      entrees: number | null;
    }
  | EchecAppel;

function texteOuIndefini(valeur: unknown): string | undefined {
  return typeof valeur === "string" && valeur.trim() !== ""
    ? valeur
    : undefined;
}

function detailsTexte(valeur: unknown): string[] {
  return Array.isArray(valeur)
    ? valeur.filter((element): element is string => typeof element === "string")
    : [];
}

function estOptionTexte(valeur: unknown): valeur is string | null {
  return (
    valeur === null ||
    (typeof valeur === "string" && valeur.trim() !== "")
  );
}

function estEntier(valeur: unknown, minimum: number): valeur is number {
  return (
    typeof valeur === "number" && Number.isInteger(valeur) && valeur >= minimum
  );
}

function estResultatAudit(valeur: unknown): valeur is ResultatAudit {
  return valeur === "success" || valeur === "failure" || valeur === "refused";
}

function estObjetOuNull(valeur: unknown): valeur is Record<string, unknown> | null {
  return (
    valeur === null ||
    (typeof valeur === "object" && valeur !== null && !Array.isArray(valeur))
  );
}

/** Construit la chaîne de requête des seuls filtres définis et non vides. */
export function construireParametresAudit(
  filtres: FiltresAudit,
): URLSearchParams {
  const params = new URLSearchParams();
  const textes: Array<[string, string | undefined]> = [
    ["action", filtres.action],
    ["result", filtres.result],
    ["actor_user_id", filtres.actor_user_id],
    ["resource_type", filtres.resource_type],
    ["resource_id", filtres.resource_id],
    ["target_user_id", filtres.target_user_id],
    ["from", filtres.from],
    ["to", filtres.to],
  ];
  for (const [cle, valeur] of textes) {
    if (typeof valeur === "string" && valeur.trim() !== "") {
      params.set(cle, valeur.trim());
    }
  }
  if (estEntier(filtres.page, 1)) params.set("page", String(filtres.page));
  if (estEntier(filtres.page_size, 1)) {
    params.set("page_size", String(filtres.page_size));
  }
  return params;
}

function normaliserEvenement(valeur: unknown): EvenementAudit | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const evenement = valeur as Record<string, unknown>;
  if (
    typeof evenement.id !== "string" ||
    evenement.id.trim() === "" ||
    typeof evenement.created_at !== "string" ||
    evenement.created_at.trim() === "" ||
    !estOptionTexte(evenement.actor_user_id) ||
    !estOptionTexte(evenement.actor_email) ||
    typeof evenement.action !== "string" ||
    evenement.action.trim() === "" ||
    !estResultatAudit(evenement.result) ||
    typeof evenement.resource_type !== "string" ||
    evenement.resource_type.trim() === "" ||
    !estOptionTexte(evenement.resource_id) ||
    !estOptionTexte(evenement.request_id) ||
    !estOptionTexte(evenement.ip_address) ||
    !estOptionTexte(evenement.device) ||
    !estObjetOuNull(evenement.before_data) ||
    !estObjetOuNull(evenement.after_data) ||
    typeof evenement.metadata !== "object" ||
    evenement.metadata === null ||
    Array.isArray(evenement.metadata)
  ) {
    return null;
  }
  return {
    id: evenement.id,
    created_at: evenement.created_at,
    actor_user_id: evenement.actor_user_id,
    actor_email: evenement.actor_email,
    action: evenement.action,
    result: evenement.result,
    resource_type: evenement.resource_type,
    resource_id: evenement.resource_id,
    request_id: evenement.request_id,
    ip_address: evenement.ip_address,
    device: evenement.device,
    before_data: evenement.before_data,
    after_data: evenement.after_data,
    metadata: evenement.metadata as Record<string, unknown>,
  };
}

function normaliserPagination(valeur: unknown): PaginationAudit | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const pagination = valeur as Record<string, unknown>;
  if (
    !estEntier(pagination.page, 1) ||
    !estEntier(pagination.page_size, 1) ||
    !estEntier(pagination.total, 0) ||
    !estEntier(pagination.total_pages, 0)
  ) {
    return null;
  }
  return {
    page: pagination.page,
    page_size: pagination.page_size,
    total: pagination.total,
    total_pages: pagination.total_pages,
  };
}

function resultatEchec(reponse: Response, corps: unknown): EchecAppel {
  const erreur =
    typeof corps === "object" && corps !== null
      ? (corps as Record<string, unknown>)
      : {};
  const code =
    texteOuIndefini(erreur.code) ??
    (reponse.status >= 500 ? "INTERNAL_ERROR" : "UNKNOWN_ERROR");
  return {
    ok: false,
    code,
    details: detailsTexte(erreur.details),
    requestId: texteOuIndefini(erreur.request_id),
  };
}

async function lireCorpsJson(reponse: Response): Promise<unknown> {
  try {
    return await reponse.json();
  } catch {
    return null;
  }
}

function nomFichierDepuisEntete(valeur: string | null): string | null {
  if (!valeur) return null;
  const correspondance = /filename="([A-Za-z0-9._-]+)"/.exec(valeur);
  return correspondance ? (correspondance[1] ?? null) : null;
}

function compterEntreesCsv(csv: string): number {
  const lignes = csv
    .replace(/^﻿/, "")
    .split("\n")
    .filter((ligne) => ligne.trim() !== "");
  return Math.max(0, lignes.length - 1);
}

/**
 * Charge une page du journal d'audit de l'établissement courant (permission
 * `audit.read`). Les entrées sont renvoyées de la plus récente à la plus
 * ancienne par l'API.
 */
export async function listerEvenementsAudit(
  filtres: FiltresAudit = {},
): Promise<ResultatListeAudit> {
  const interrogation = construireParametresAudit(filtres).toString();
  const url =
    interrogation === ""
      ? ROUTE_BFF_AUDIT
      : `${ROUTE_BFF_AUDIT}?${interrogation}`;
  let reponse: Response;
  try {
    reponse = await fetch(url, {
      method: "GET",
      headers: { Accept: "application/json" },
      cache: "no-store",
      credentials: "same-origin",
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }
  const corps = await lireCorpsJson(reponse);
  if (!reponse.ok) return resultatEchec(reponse, corps);
  if (typeof corps !== "object" || corps === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const enveloppe = corps as Record<string, unknown>;
  if (!Array.isArray(enveloppe.events)) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const pagination = normaliserPagination(enveloppe.pagination);
  if (!pagination) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const evenements: EvenementAudit[] = [];
  for (const element of enveloppe.events) {
    const evenement = normaliserEvenement(element);
    if (!evenement) {
      return { ok: false, code: "INTERNAL_ERROR", details: [] };
    }
    evenements.push(evenement);
  }
  return { ok: true, evenements, pagination };
}

/**
 * Exporte les entrées correspondant aux filtres courants, en classeur Excel ou
 * en CSV (permission `audit.read` ; l'export est lui-même journalisé
 * `audit.exported`). Refusé (`EXPORT_TOO_LARGE`) au-delà de 5 000 entrées :
 * affiner les filtres.
 */
export async function exporterEvenementsAudit(
  filtres: FiltresAudit = {},
  format: FormatExportAudit = "csv",
): Promise<ResultatExportAudit> {
  const parametres = construireParametresAudit(filtres);
  if (format === "xlsx") parametres.set("format", format);
  const interrogation = parametres.toString();
  const url =
    interrogation === ""
      ? ROUTE_BFF_AUDIT_EXPORT
      : `${ROUTE_BFF_AUDIT_EXPORT}?${interrogation}`;
  let reponse: Response;
  try {
    reponse = await fetch(url, {
      method: "GET",
      cache: "no-store",
      credentials: "same-origin",
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }
  if (!reponse.ok) {
    const corps = await lireCorpsJson(reponse);
    return resultatEchec(reponse, corps);
  }
  const nomFichier =
    nomFichierDepuisEntete(reponse.headers.get("content-disposition")) ??
    `journal-audit.${format}`;
  let texte: string;
  try {
    if (format === "xlsx") {
      return { ok: true, fichier: await reponse.blob(), nomFichier, entrees: null };
    }
    texte = await reponse.text();
  } catch {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  if (!texte.startsWith(ENTETE_EXPORT_AUDIT)) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return {
    ok: true,
    fichier: new Blob([texte], { type: "text/csv;charset=utf-8" }),
    nomFichier,
    entrees: compterEntreesCsv(texte),
  };
}
