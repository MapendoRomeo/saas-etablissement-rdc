/**
 * BFF — relais same-origin du catalogue des permissions de tenant (US-03-02,
 * FR-IAM-004, FR-IAM-005).
 *
 * `GET /api/permissions` lit le cookie `HttpOnly` `saas_access` et relaie
 * `Authorization: Bearer` à `GET /api/v1/permissions`. Le BFF assainit la
 * réponse : seuls `code`, `domain`, `description` sont exposés et toute
 * permission `saas.*` est rejetée (`502`).
 */

import {
  relayerVersApi,
  traiterReponsePermissions,
} from "@/lib/auth/bff-roles-personnalises";

export async function GET(request: Request): Promise<Response> {
  return relayerVersApi(
    request,
    "/api/v1/permissions",
    { method: "GET" },
    traiterReponsePermissions,
  );
}
