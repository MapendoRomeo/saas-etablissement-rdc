"use client";

import * as React from "react";
import { Alerte } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import { renvoyerVerificationEmail } from "@/lib/api/auth";
import { useSession } from "@/lib/session/session";

/**
 * Adresse jamais prouvée (UX-AUTH-06). Les comptes activés par invitation le sont ; ceux
 * d'avant cette règle ne reçoivent aucun message. Le lien demandé ici ouvre
 * `/verifier-email`.
 */
export function AdresseAVerifier() {
  const { user } = useSession();
  const [etat, setEtat] = React.useState<
    "repos" | "envoi" | "envoye" | "echec"
  >("repos");
  if (user.email_verified !== false) return null;

  if (etat === "envoye") {
    return (
      <Alerte ton="succes" titre="Lien de vérification demandé">
        <p>
          Ouvrez le message reçu à {user.email} : son lien est valable
          vingt-quatre heures. Rien reçu ? Regardez dans les indésirables.
        </p>
      </Alerte>
    );
  }
  return (
    <Alerte
      ton="attention"
      titre="Votre adresse e-mail n'est pas encore vérifiée"
      action={
        <Button
          type="button"
          variant="secondary"
          size="sm"
          loading={etat === "envoi"}
          loadingText="Envoi…"
          onClick={async () => {
            setEtat("envoi");
            const resultat = await renvoyerVerificationEmail(user.email);
            setEtat(resultat.ok ? "envoye" : "echec");
          }}
        >
          Recevoir un lien de vérification
        </Button>
      }
    >
      <p>
        Tant qu&apos;elle ne l&apos;est pas, aucun message de l&apos;école ne
        part à {user.email}.
      </p>
      {etat === "echec" ? (
        <p role="alert" className="text-danger">
          La demande n&apos;est pas passée. Recommencez dans un instant.
        </p>
      ) : null}
    </Alerte>
  );
}
