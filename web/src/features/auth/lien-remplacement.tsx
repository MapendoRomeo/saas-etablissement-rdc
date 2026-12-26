"use client";

import * as React from "react";
import Link from "next/link";
import { Alerte } from "@/components/patterns/alerte";
import { ErrorState } from "@/components/patterns/error-state";
import { Button } from "@/components/ui/button";
import { BoutonEtape, CLASSES_BOUTON } from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { ChampMotDePasse } from "@/features/auth/champ-mot-de-passe";
import {
  ConfigurationMfa,
  type TicketEnrolement,
} from "@/features/auth/configuration-mfa";
import { Issue } from "@/features/auth/issue";
import { ouvrirLienRemplacement } from "@/lib/api/auth";

/**
 * Lien envoyé par le support à qui n'a plus ni téléphone ni code de secours
 * (US-02-08) : la personne donne son mot de passe, puis active un nouveau second
 * facteur par le parcours habituel. L'ancien sert jusque-là. Le jeton n'est ni
 * affiché ni gardé.
 */

const FINS = {
  invalide: {
    titre: "Ce lien n'est plus valable.",
    description:
      "Il a déjà servi, un autre l'a remplacé, ou votre mot de passe a changé depuis. Demandez-en un nouveau au support.",
  },
  expire: {
    titre: "Ce lien a expiré.",
    description:
      "Il était valable une heure. Demandez-en un nouveau au support.",
  },
};

const REFUS: Record<string, string> = {
  INVALID_CREDENTIALS: "Mot de passe incorrect.",
  ACCOUNT_DISABLED: "Ce compte est désactivé. Contactez votre établissement.",
  NO_ACTIVE_MEMBERSHIP:
    "Ce compte n'a plus accès à aucun établissement. Contactez le vôtre.",
  TENANT_INACTIVE: "Votre établissement n'est pas ouvert. Contactez-le.",
};

export function LienRemplacement({ token }: { token: string }) {
  const [fin, setFin] = React.useState<keyof typeof FINS | null>(
    token ? null : "invalide",
  );
  const [enrolement, setEnrolement] = React.useState<TicketEnrolement | null>(
    null,
  );
  const [motDePasse, setMotDePasse] = React.useState("");
  const [erreur, setErreur] = React.useState<string | null>(null);
  const [attente, setAttente] = React.useState<string | null>(null);
  const [panne, setPanne] = React.useState<{ requestId?: string } | null>(null);
  const [enEnvoi, setEnEnvoi] = React.useState(false);

  async function envoyer() {
    if (enEnvoi) return;
    setErreur(null);
    setAttente(null);
    setPanne(null);
    if (motDePasse === "") {
      setErreur("Le mot de passe est obligatoire.");
      return;
    }
    setEnEnvoi(true);
    const resultat = await ouvrirLienRemplacement(token, motDePasse);
    setEnEnvoi(false);
    if (resultat.ok) {
      setMotDePasse("");
      setEnrolement(resultat.donnees);
      return;
    }
    const { code } = resultat;
    if (code === "MFA_REPLACEMENT_LINK_INVALID") setFin("invalide");
    else if (code === "MFA_REPLACEMENT_LINK_EXPIRED") setFin("expire");
    else if (REFUS[code]) setErreur(REFUS[code]);
    else if (code === "TOO_MANY_ATTEMPTS") {
      const secondes = resultat.retryAfterSeconds;
      setAttente(
        secondes
          ? `Réessayez dans ${secondes} ${secondes > 1 ? "secondes" : "seconde"}.`
          : "Réessayez dans quelques instants.",
      );
    } else setPanne({ requestId: resultat.requestId });
  }

  if (enrolement) {
    return <ConfigurationMfa remplacement enrolement={enrolement} />;
  }
  if (fin) {
    return (
      <Issue slot="lien-remplacement-fini" issue={{ ton: "erreur", ...FINS[fin] }}>
        <Button asChild className={CLASSES_BOUTON}>
          <Link href="/connexion">Retour à la connexion</Link>
        </Button>
      </Issue>
    );
  }
  return (
    <div className="flex flex-col gap-8">
      <EnteteEtape titre="Remplacer votre second facteur">
        Donnez votre mot de passe, puis préparez votre nouveau téléphone.
      </EnteteEtape>
      <form
        noValidate
        onSubmit={(evenement) => {
          evenement.preventDefault();
          void envoyer();
        }}
        className="flex flex-col gap-5"
      >
        {panne ? (
          <ErrorState
            description="Réessayez. Si le problème persiste, communiquez la référence suivante à votre support."
            requestId={panne.requestId}
            onRetry={() => void envoyer()}
          />
        ) : null}
        {attente ? (
          <Alerte ton="danger" titre="Trop d'essais.">
            {attente}
          </Alerte>
        ) : null}
        <ChampMotDePasse
          id="password"
          label="Mot de passe"
          autoComplete="current-password"
          valeur={motDePasse}
          erreur={erreur ?? undefined}
          disabled={enEnvoi}
          onChange={(valeur) => {
            setMotDePasse(valeur);
            setErreur(null);
          }}
        />
        <BoutonEtape
          type="submit"
          loading={enEnvoi}
          loadingText="Vérification en cours…"
          className="mt-2"
        >
          Continuer
        </BoutonEtape>
      </form>
    </div>
  );
}
