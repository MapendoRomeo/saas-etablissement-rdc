import type { ReactNode } from "react";
import { CadreFeuille } from "@/features/auth/cadre";
import { DessinBureau } from "@/features/auth/dessins";

/* Pages ouvertes à qui n'a pas de compte : aucune session n'y est lue. */
export default function DispositionPublique({
  children,
}: {
  children: ReactNode;
}) {
  return (
    <CadreFeuille
      dessin={<DessinBureau className="absolute inset-0 size-full" />}
    >
      {children}
    </CadreFeuille>
  );
}
