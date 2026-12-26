/**
 * BFF — relais same-origin des invitations d'un établissement (US-03-05,
 * FR-IAM-001, UX-IAM-02).
 *
 * `GET /api/invitations` relaie `GET /api/v1/invitations` (permission
 * `user.read`) : une page d'invitations en attente, sans jeton.
 *
 * `POST /api/invitations` relaie `POST /api/v1/invitations` (permission
 * `user.create`) avec `Authorization: Bearer` et une saisie normalisée : seuls
 * `email`, `role_code` et `expires_in_hours` (facultatif) franchissent le BFF.
 * La réponse `201` est assainie : l'invitation et `invitation_email_sent`
 * sont relayés, mais le jeton brut `invitation_token` n'est JAMAIS renvoyé au
 * navigateur — le lien d'activation part uniquement par e-mail.
 */

import { reponseErreurBff } from "@/lib/auth/bff-session";
import {
  cheminListe,
  extraireSaisieInvitation,
  MESSAGE_INVITATION_INDISPONIBLE,
  relayerVersApiUtilisateurs,
  traiterReponseInvitationCreee,
  traiterReponseListeInvitations,
} from "@/lib/auth/bff-utilisateurs";

export async function GET(request: Request): Promise<Response> {
  return relayerVersApiUtilisateurs(
    request,
    cheminListe("/api/v1/invitations", request),
    { method: "GET" },
    traiterReponseListeInvitations,
    MESSAGE_INVITATION_INDISPONIBLE,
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
  const saisie = extraireSaisieInvitation(texte);
  if ("reponse" in saisie) return saisie.reponse;

  return relayerVersApiUtilisateurs(
    request,
    "/api/v1/invitations",
    { method: "POST", body: JSON.stringify(saisie.corps) },
    traiterReponseInvitationCreee,
    MESSAGE_INVITATION_INDISPONIBLE,
  );
}
