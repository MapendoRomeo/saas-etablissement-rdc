/**
 * BFF — relais same-origin de l'export du journal d'audit (US-03-07, US-18-03,
 * FR-AUD-004, UX-IAM-07).
 *
 * `GET /api/audit/export` relaie les mêmes filtres que la liste à
 * `GET /api/v1/audit/events/export` (permission `audit.read` ; chaque export
 * est journalisé `audit.exported`). `format=xlsx` rend un classeur Excel ; sans
 * lui, un CSV, relayé seulement s'il porte l'en-tête attendu. L'un et l'autre
 * partent en pièce jointe non mise en cache ; les refus (`403 FORBIDDEN`,
 * `422 EXPORT_TOO_LARGE`, `422 VALIDATION_ERROR`) sont relayés tels quels.
 */

import {
  construireCheminAudit,
  relayerVersApiAudit,
  traiterReponseExportAudit,
  MESSAGE_EXPORT_AUDIT_INDISPONIBLE,
} from "@/lib/auth/bff-audit";

export async function GET(request: Request): Promise<Response> {
  const params = new URL(request.url).searchParams;
  return relayerVersApiAudit(
    request,
    construireCheminAudit("/api/v1/audit/events/export", params),
    MESSAGE_EXPORT_AUDIT_INDISPONIBLE,
    traiterReponseExportAudit,
  );
}
