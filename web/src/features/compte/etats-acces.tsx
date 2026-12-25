"use client";

import type { ReactNode } from "react";
import { Alerte } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import { naviguerVers } from "@/lib/navigation";

/** Session perdue : une phrase qui dit pourquoi, un bouton qui dit la suite. */
export function SessionExpiree({ children }: { children: ReactNode }) {
  return (
    <div data-slot="session-expiree" className="max-w-texte">
      <Alerte
        ton="danger"
        titre="Votre session n'est pas valide."
        action={
          <Button type="button" onClick={() => naviguerVers("/connexion")}>
            Se connecter
          </Button>
        }
      >
        {children}
      </Alerte>
    </div>
  );
}

/** Droit manquant : ce que l'écran demande, sans message brut du serveur. */
export function AccesRefuse({ children }: { children: ReactNode }) {
  return (
    <div data-slot="acces-refuse" className="max-w-texte">
      <Alerte ton="danger" titre="Accès non autorisé">
        {children}
      </Alerte>
    </div>
  );
}
