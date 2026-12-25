import type { Metadata } from "next";
import Link from "next/link";
import { Button } from "@/components/ui/button";
import { CadreFeuille, EnteteEtape } from "@/features/auth/cadre";
import { DessinPageArrachee } from "@/features/auth/dessins";

export const metadata: Metadata = { title: "Page introuvable" };

export default function PageIntrouvable() {
  return (
    <CadreFeuille
      dessin={<DessinPageArrachee className="absolute inset-0 size-full" />}
    >
      <div className="flex flex-col gap-8">
        <EnteteEtape titre="Cette page n'existe pas">
          L&apos;adresse est peut-être incomplète, ou l&apos;élément a été
          supprimé.
        </EnteteEtape>
        <div>
          <Button asChild size="lg">
            <Link href="/espace">Retour à l&apos;accueil</Link>
          </Button>
        </div>
      </div>
    </CadreFeuille>
  );
}
