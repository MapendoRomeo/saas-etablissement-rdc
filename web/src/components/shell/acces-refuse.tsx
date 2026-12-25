"use client";

import Link from "next/link";
import { EtatPage } from "@/components/shell/etat-page";
import { Button } from "@/components/ui/button";
import { pageAccueil, type MotifRefus } from "@/lib/navigation/plan";
import { useSession } from "@/lib/session/session";

/** Page 403 : dit ce qui ferme l'écran et vers qui se tourner. */
export function AccesRefuse({ motif = "role" }: { motif?: MotifRefus }) {
  const session = useSession();
  const roles = session.roles.map((role) => role.name).join(", ");
  return (
    <EtatPage
      titre={
        motif === "module"
          ? "Cet écran n'est pas compris dans l'abonnement"
          : "Vous n'avez pas accès à cette page"
      }
      actions={
        <Button asChild>
          <Link href={pageAccueil(session)}>Retour à l&apos;accueil</Link>
        </Button>
      }
    >
      {motif === "module" ? (
        <p>
          L&apos;abonnement de {session.tenant.name} n&apos;inclut pas ce
          module. La direction peut le faire ajouter ; les données déjà
          enregistrées sont conservées.
        </p>
      ) : (
        <p>
          {roles
            ? `Votre rôle (${roles}) ne permet pas d'ouvrir cet écran.`
            : "Aucun rôle ne vous est encore attribué dans cet établissement."}{" "}
          Si vous en avez besoin, demandez l&apos;accès à la direction de{" "}
          {session.tenant.name}.
        </p>
      )}
    </EtatPage>
  );
}
