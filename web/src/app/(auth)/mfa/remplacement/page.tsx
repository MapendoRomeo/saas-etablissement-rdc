import type { Metadata } from "next";
import { Suspense } from "react";
import { EnteteEtape } from "@/features/auth/cadre";
import { ConfigurationMfa } from "@/features/auth/configuration-mfa";
import {
  extraireJetonRemplacement,
  type ParametresRecherche,
} from "@/features/auth/invitation-token";
import { LienRemplacement } from "@/features/auth/lien-remplacement";

/* Remplacer un second facteur (US-02-08) : depuis « Mon compte », avec un code, ou
 * par le lien que le support envoie à qui n'a plus ni téléphone ni code. */

export const metadata: Metadata = {
  title: "Remplacer votre second facteur",
  description:
    "Activez un nouveau second facteur si vous avez changé ou perdu votre téléphone.",
};

async function Contenu({
  searchParams,
}: {
  searchParams: Promise<ParametresRecherche>;
}) {
  const parametres = await searchParams;
  return parametres.token === undefined ? (
    <ConfigurationMfa remplacement />
  ) : (
    <LienRemplacement token={extraireJetonRemplacement(parametres)} />
  );
}

export default function RemplacementMfaPage({
  searchParams,
}: {
  searchParams: Promise<ParametresRecherche>;
}) {
  return (
    <Suspense
      fallback={
        <div className="flex flex-col gap-8">
          <EnteteEtape titre="Remplacer votre second facteur" />
          <p role="status" className="text-small text-texte-2">
            Chargement en cours…
          </p>
        </div>
      }
    >
      <Contenu searchParams={searchParams} />
    </Suspense>
  );
}
