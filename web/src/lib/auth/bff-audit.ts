/**
 * BFF — assainissement des réponses du journal d'audit (US-03-07, US-18-03,
 * FR-AUD-001, FR-AUD-002, FR-AUD-003, FR-AUD-004, UX-IAM-07).
 *
 * Le navigateur ne reçoit que les champs nécessaires aux écrans
 * `/administration/audit` : chaque événement est réduit à son identifiant, sa
 * date, son acteur (identifiant et e-mail résolu côté API), son action, son
 * résultat (`success`, `failure` ou `refused`), sa ressource, son `request_id`,
 * son IP, son appareil, ses valeurs avant/après (déjà masquées à l'écriture)
 * et ses métadonnées (objet JSON), accompagné de la pagination serveur. Les
 * filtres transmis à l'API sont limités à une liste blanche (`action`,
 * `result`, `actor_user_id`, `resource_type`, `resource_id`, `target_user_id`,
 * `from`, `to`, `page`, `page_size`) : toute autre clé est ignorée, aucune
 * donnée sensible ne transite par les filtres.
 *
 * Une réponse `401` de l'API devient `401 SESSION_INVALID` avec purge des
 * cookies `HttpOnly` ; une panne amont devient `503` générique ; une réponse
 * inattendue ou illisible devient `502` générique ; les erreurs métier
 * (`403 FORBIDDEN`, `422 VALIDATION_ERROR`, `422 EXPORT_TOO_LARGE`) sont
 * relayées telles quelles. L'export CSV n'est relayé que s'il porte l'en-tête
 * attendu (BOM UTF-8 + colonnes du journal), avec `Content-Type: text/csv`,
 * `Content-Disposition: attachment` et `Cache-Control: no-store`. Un classeur
 * Excel se reconnaît à son type et passe en octets, sans être décodé.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  reponseErreurBff,
  reponseIndisponible,
  reponseJson,
  reponseSessionInvalideAvecPurge,
  relayerErreurApi,
} from "@/lib/auth/bff-session";
import { avecSession } from "@/lib/auth/rafraichissement";

export const MESSAGE_AUDIT_INDISPONIBLE =
  "Le journal d'audit est momentanément indisponible.";
export const MESSAGE_EXPORT_AUDIT_INDISPONIBLE =
  "L'export du journal d'audit est momentanément indisponible.";

/** En-tête CSV attendu (BOM UTF-8 inclus) — tout autre corps est un `502`. */
export const ENTETE_CSV_AUDIT =
  "﻿date,acteur,action,resultat,type_ressource,ressource_id,cible,role,portee,ip_address,appareil,avant,apres,request_id,metadonnees";
export const NOM_FICHIER_EXPORT_AUDIT = "journal-audit.csv";
export const NOM_CLASSEUR_AUDIT = "journal-audit.xlsx";
export const TYPE_CLASSEUR =
  "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

const PARAMS_AUDIT_AUTORISES = new Set([
  "action",
  "result",
  "actor_user_id",
  "resource_type",
  "resource_id",
  "target_user_id",
  "from",
  "to",
  "format",
  "page",
  "page_size",
]);

const TAILLE_VALEUR_FILTRE_MAX = 128;

export type ResultatAuditBff = "success" | "failure" | "refused";

export type EvenementAuditBff = {
  id: string;
  created_at: string;
  actor_user_id: string | null;
  actor_email: string | null;
  action: string;
  result: ResultatAuditBff;
  resource_type: string;
  resource_id: string | null;
  request_id: string | null;
  ip_address: string | null;
  device: string | null;
  before_data: Record<string, unknown> | null;
  after_data: Record<string, unknown> | null;
  metadata: Record<string, unknown>;
};

export type PaginationAuditBff = {
  page: number;
  page_size: number;
  total: number;
  total_pages: number;
};

function estTexteNonVide(valeur: unknown): valeur is string {
  return typeof valeur === "string" && valeur.trim() !== "";
}

function estOptionTexte(valeur: unknown): valeur is string | null {
  return valeur === null || estTexteNonVide(valeur);
}

function estEntier(valeur: unknown, minimum: number): valeur is number {
  return typeof valeur === "number" && Number.isInteger(valeur) && valeur >= minimum;
}

function estResultatAudit(valeur: unknown): valeur is ResultatAuditBff {
  return valeur === "success" || valeur === "failure" || valeur === "refused";
}

function estObjetOuNull(
  valeur: unknown,
): valeur is Record<string, unknown> | null {
  return (
    valeur === null ||
    (typeof valeur === "object" && valeur !== null && !Array.isArray(valeur))
  );
}

/**
 * Extrait les seuls paramètres de filtre connus du journal d'audit : les clés
 * inconnues, vides ou trop longues sont ignorées (défense en profondeur).
 */
export function extraireParametresAudit(
  params: URLSearchParams | string,
): URLSearchParams {
  const source =
    typeof params === "string" ? new URLSearchParams(params) : params;
  const filtres = new URLSearchParams();
  for (const [cle, valeur] of source.entries()) {
    if (!PARAMS_AUDIT_AUTORISES.has(cle)) continue;
    const nettoyee = valeur.trim();
    if (nettoyee === "" || nettoyee.length > TAILLE_VALEUR_FILTRE_MAX) continue;
    filtres.set(cle, nettoyee);
  }
  return filtres;
}

/** Construit le chemin API du journal d'audit avec les seuls filtres admis. */
export function construireCheminAudit(
  cheminBase: string,
  params: URLSearchParams | string,
): string {
  const interrogation = extraireParametresAudit(params).toString();
  return interrogation === "" ? cheminBase : `${cheminBase}?${interrogation}`;
}

/**
 * Assainit un événement d'audit : `null` si un champ obligatoire manque ou si
 * les métadonnées ne sont pas un objet JSON.
 */
export function assainirEvenementAudit(
  valeur: unknown,
): EvenementAuditBff | null {
  if (typeof valeur !== "object" || valeur === null || Array.isArray(valeur)) {
    return null;
  }
  const objet = valeur as Record<string, unknown>;
  if (
    !estTexteNonVide(objet.id) ||
    !estTexteNonVide(objet.created_at) ||
    !estOptionTexte(objet.actor_user_id) ||
    !estOptionTexte(objet.actor_email) ||
    !estTexteNonVide(objet.action) ||
    !estResultatAudit(objet.result) ||
    !estTexteNonVide(objet.resource_type) ||
    !estOptionTexte(objet.resource_id) ||
    !estOptionTexte(objet.request_id) ||
    !estOptionTexte(objet.ip_address) ||
    !estOptionTexte(objet.device) ||
    !estObjetOuNull(objet.before_data) ||
    !estObjetOuNull(objet.after_data) ||
    typeof objet.metadata !== "object" ||
    objet.metadata === null ||
    Array.isArray(objet.metadata)
  ) {
    return null;
  }
  return {
    id: objet.id,
    created_at: objet.created_at,
    actor_user_id: objet.actor_user_id,
    actor_email: objet.actor_email,
    action: objet.action,
    result: objet.result,
    resource_type: objet.resource_type,
    resource_id: objet.resource_id,
    request_id: objet.request_id,
    ip_address: objet.ip_address,
    device: objet.device,
    before_data: objet.before_data,
    after_data: objet.after_data,
    metadata: objet.metadata as Record<string, unknown>,
  };
}

function lireObjetJson(texteApi: string): Record<string, unknown> | null {
  let corps: unknown;
  try {
    corps = JSON.parse(texteApi);
  } catch {
    return null;
  }
  if (typeof corps !== "object" || corps === null || Array.isArray(corps)) {
    return null;
  }
  return corps as Record<string, unknown>;
}

function traiterErreurAmont(
  texteApi: string,
  statusApi: number,
  messageIndisponible: string,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi >= 500) {
    return reponseErreurBff(503, "SERVICE_UNAVAILABLE", messageIndisponible);
  }
  if (lireObjetJson(texteApi) === null) {
    return reponseIndisponible();
  }
  return relayerErreurApi(statusApi, texteApi);
}

/**
 * Relais serveur vers l'API : lit le cookie `HttpOnly` `saas_access`, appelle
 * `cheminApi` en `GET` avec `Authorization: Bearer`, puis confie la réponse au
 * traiteur fourni. Sans cookie, `401 SESSION_INVALID` sans appel API ; API
 * injoignable ou illisible → `503`/`502` génériques.
 */
export async function relayerVersApiAudit(
  request: Request,
  cheminApi: string,
  messageIndisponible: string,
  traiter: (texteApi: string, statusApi: number) => Response,
): Promise<Response> {
  return avecSession(request, messageIndisponible, async (accessToken) => {
    let reponseApi: Response;
    try {
      reponseApi = await appelerApi(request, cheminApi, {
        headers: { Authorization: `Bearer ${accessToken}` },
      });
    } catch {
      return reponseErreurBff(503, "SERVICE_UNAVAILABLE", messageIndisponible);
    }
    if (
      reponseApi.status === 200 &&
      reponseApi.headers.get("content-type") === TYPE_CLASSEUR
    ) {
      return new Response(reponseApi.body, {
        status: 200,
        headers: {
          "Content-Type": TYPE_CLASSEUR,
          "Content-Disposition": `attachment; filename="${NOM_CLASSEUR_AUDIT}"`,
          "Cache-Control": "no-store",
        },
      });
    }
    let texte: string;
    try {
      texte = await reponseApi.text();
    } catch {
      return reponseErreurBff(502, "INTERNAL_ERROR", messageIndisponible);
    }
    return traiter(texte, reponseApi.status);
  });
}

/**
 * Traite `GET /api/v1/audit/events` : ne relaie que `{ events, pagination }`
 * assainis (aucun champ inattendu).
 */
export function traiterReponseListeAudit(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_AUDIT_INDISPONIBLE,
    );
  }
  const donnees = lireObjetJson(texteApi);
  if (
    !donnees ||
    !Array.isArray(donnees.events) ||
    typeof donnees.pagination !== "object" ||
    donnees.pagination === null ||
    Array.isArray(donnees.pagination)
  ) {
    return reponseIndisponible();
  }
  const paginationBrute = donnees.pagination as Record<string, unknown>;
  if (
    !estEntier(paginationBrute.page, 1) ||
    !estEntier(paginationBrute.page_size, 1) ||
    !estEntier(paginationBrute.total, 0) ||
    !estEntier(paginationBrute.total_pages, 0)
  ) {
    return reponseIndisponible();
  }
  const events: EvenementAuditBff[] = [];
  for (const element of donnees.events) {
    const evenement = assainirEvenementAudit(element);
    if (!evenement) return reponseIndisponible();
    events.push(evenement);
  }
  const pagination: PaginationAuditBff = {
    page: paginationBrute.page,
    page_size: paginationBrute.page_size,
    total: paginationBrute.total,
    total_pages: paginationBrute.total_pages,
  };
  return reponseJson(200, { events, pagination });
}

/**
 * Traite `GET /api/v1/audit/events/export` : ne relaie le CSV que s'il porte
 * l'en-tête attendu, en pièce jointe non mise en cache.
 */
export function traiterReponseExportAudit(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_EXPORT_AUDIT_INDISPONIBLE,
    );
  }
  if (!texteApi.startsWith(ENTETE_CSV_AUDIT)) {
    return reponseIndisponible();
  }
  return new Response(texteApi, {
    status: 200,
    headers: {
      "Content-Type": "text/csv; charset=utf-8",
      "Content-Disposition": `attachment; filename="${NOM_FICHIER_EXPORT_AUDIT}"`,
      "Cache-Control": "no-store",
    },
  });
}
