import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import { Button } from "@/components/ui/button";
import { ActivationForm } from "@/features/auth/activation-form";
import { CLASSES_BOUTON } from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { Issue } from "@/features/auth/issue";
import {
  extraireJetonInvitation,
  type ParametresRecherche,
} from "@/features/auth/invitation-token";

export const metadata: Metadata = {
  title: "Activer votre invitation",
  description:
    "Définissez le mot de passe de votre compte pour rejoindre votre établissement.",
};

async function ContenuActivation({
  searchParams,
}: {
  searchParams: Promise<ParametresRecherche>;
}) {
  const token = extraireJetonInvitation(await searchParams);
  if (!token) {
    return (
      <Issue
        issue={{
          ton: "erreur",
          titre: "Lien d'activation incomplet",
          description:
            "Ce lien ne contient pas de jeton d'invitation. Ouvrez le lien exact transmis par votre établissement.",
        }}
      >
        <Button asChild variant="secondary" className={CLASSES_BOUTON}>
          <Link href="/connexion">Retour à la connexion</Link>
        </Button>
      </Issue>
    );
  }
  return <ActivationForm token={token} />;
}

export default function ActivationPage({
  searchParams,
}: {
  searchParams: Promise<ParametresRecherche>;
}) {
  return (
    <Suspense
      fallback={
        <div className="flex flex-col gap-8">
          <EnteteEtape titre="Activer votre invitation" />
          <p role="status" className="text-small text-texte-2">
            Chargement du formulaire…
          </p>
        </div>
      }
    >
      <ContenuActivation searchParams={searchParams} />
    </Suspense>
  );
}
