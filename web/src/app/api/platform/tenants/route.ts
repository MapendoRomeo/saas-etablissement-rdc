/**
 * BFF — relais same-origin du provisionnement et du cycle de vie des
 * établissements (US-05-01, US-05-02, FR-SAAS-001..005, UX-PLAT-01,
 * UX-PLT-04).
 *
 * `GET /api/platform/tenants` relaie `GET /api/v1/platform/tenants`
 * (`saas.tenant.read`) et renvoie une page assainie des établissements.
 * `POST /api/platform/tenants` relaie `POST /api/v1/platform/tenants`
 * (`saas.tenant.approve`) avec une saisie limitée à une liste blanche ; le
 * jeton brut `invitation_token` n'est jamais renvoyé au navigateur.
 */

import { reponseErreurBff } from "@/lib/auth/bff-session";
import {
  extraireSaisieProvisionnement,
  MESSAGE_CYCLE_VIE_INDISPONIBLE,
  MESSAGE_PROVISIONNEMENT_INDISPONIBLE,
  traiterReponseListeTenants,
  traiterReponseProvisionnement,
} from "@/lib/auth/bff-plateforme";
import {
  cheminListe,
  relayerVersApiUtilisateurs,
} from "@/lib/auth/bff-utilisateurs";

export async function GET(request: Request): Promise<Response> {
  return relayerVersApiUtilisateurs(
    request,
    cheminListe("/api/v1/platform/tenants", request),
    { method: "GET" },
    traiterReponseListeTenants,
    MESSAGE_CYCLE_VIE_INDISPONIBLE,
  );
}

export async function POST(request: Request): Promise<Response> {
  let texte: string;
  try {
    texte = await request.text();
  } catch {
    return reponseErreurBff(
      400,
      "VALIDATION_ERROR",
      "La requête est illisible.",
    );
  }
  const saisie = extraireSaisieProvisionnement(texte);
  if ("reponse" in saisie) return saisie.reponse;

  return relayerVersApiUtilisateurs(
    request,
    "/api/v1/platform/tenants",
    { method: "POST", body: JSON.stringify(saisie.corps) },
    traiterReponseProvisionnement,
    MESSAGE_PROVISIONNEMENT_INDISPONIBLE,
  );
}
