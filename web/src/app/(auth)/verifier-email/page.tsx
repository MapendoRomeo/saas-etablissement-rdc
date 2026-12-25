import type { Metadata } from "next";
import { Suspense } from "react";
import { EnteteEtape } from "@/features/auth/cadre";
import { VerificationEmail } from "@/features/auth/verification-email";
import {
  extraireJetonVerification,
  type ParametresRecherche,
} from "@/features/auth/invitation-token";

export const metadata: Metadata = {
  title: "Vérifier votre adresse e-mail",
  description:
    "Confirmez votre adresse e-mail pour sécuriser l'accès à votre établissement.",
};

async function ContenuVerification({
  searchParams,
}: {
  searchParams: Promise<ParametresRecherche>;
}) {
  const token = extraireJetonVerification(await searchParams);
  return <VerificationEmail token={token} />;
}

export default function VerifierEmailPage({
  searchParams,
}: {
  searchParams: Promise<ParametresRecherche>;
}) {
  return (
    <Suspense
      fallback={
        <div className="flex flex-col gap-8">
          <EnteteEtape titre="Vérifier votre adresse e-mail" />
          <p role="status" className="text-small text-texte-2">
            Vérification en cours…
          </p>
        </div>
      }
    >
      <ContenuVerification searchParams={searchParams} />
    </Suspense>
  );
}
