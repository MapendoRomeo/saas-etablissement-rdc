import { Suspense, type ReactNode } from "react";
import { CadreFeuille } from "@/features/auth/cadre";
import { DessinBureau } from "@/features/auth/dessins";
import { Etape } from "@/features/auth/etape";

/* Écrans hors session : la couverture et le dessin restent en place d'une
 * étape à l'autre, seul le contenu de la feuille change. */
export default function DispositionConnexion({
  children,
}: {
  children: ReactNode;
}) {
  return (
    <CadreFeuille dessin={<DessinBureau className="absolute inset-0 size-full" />}>
      <Suspense>
        <Etape>{children}</Etape>
      </Suspense>
    </CadreFeuille>
  );
}
