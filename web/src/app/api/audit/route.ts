/**
 * BFF — relais same-origin du journal d'audit de l'établissement (US-03-07,
 * US-18-03, FR-AUD-001, FR-AUD-002, FR-AUD-003, UX-IAM-07).
 *
 * `GET /api/audit` lit le cookie `HttpOnly` `saas_access` et relaie
 * `Authorization: Bearer` à `GET /api/v1/audit/events` (permission
 * `audit.read`). Seuls les filtres connus (`action`, `result`,
 * `actor_user_id`, `resource_type`, `resource_id`, `target_user_id`, `from`,
 * `to`, `page`, `page_size`) sont transmis ; la réponse est assainie
 * (événements et pagination). Sans cookie, `401 SESSION_INVALID` générique sans appel API ;
 * un `401` de l'API purge les cookies de session.
 */

import {
  construireCheminAudit,
  relayerVersApiAudit,
  traiterReponseListeAudit,
  MESSAGE_AUDIT_INDISPONIBLE,
} from "@/lib/auth/bff-audit";

export async function GET(request: Request): Promise<Response> {
  const params = new URL(request.url).searchParams;
  return relayerVersApiAudit(
    request,
    construireCheminAudit("/api/v1/audit/events", params),
    MESSAGE_AUDIT_INDISPONIBLE,
    traiterReponseListeAudit,
  );
}
