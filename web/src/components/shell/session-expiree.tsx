"use client";

import * as React from "react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { naviguerVers, urlConnexion } from "@/lib/navigation";

export type DialogueSessionExpireeProps = {
  ouvert: boolean;
  /** Relit la session ; `true` si elle est de nouveau valable. */
  surVerification: () => Promise<boolean>;
};

/**
 * Session perdue en cours de travail : la page reste derrière le dialogue. Se
 * reconnecter dans un autre onglet conserve la saisie en cours ; la session est
 * revérifiée au retour sur celui-ci.
 */
export function DialogueSessionExpiree({
  ouvert,
  surVerification,
}: DialogueSessionExpireeProps) {
  React.useEffect(() => {
    if (!ouvert) return;
    const verifier = () => {
      if (document.visibilityState === "visible") void surVerification();
    };
    document.addEventListener("visibilitychange", verifier);
    return () => document.removeEventListener("visibilitychange", verifier);
  }, [ouvert, surVerification]);

  return (
    <Dialog open={ouvert}>
      <DialogContent
        size="sm"
        // Par-dessus le verrou d'inactivité (`z-60`), qui sinon la cacherait.
        className="z-70"
        hideCloseButton
        onEscapeKeyDown={(evenement) => evenement.preventDefault()}
        onInteractOutside={(evenement) => evenement.preventDefault()}
      >
        <DialogHeader className="pr-0">
          <DialogTitle>Votre session a expiré</DialogTitle>
          <DialogDescription>
            Reconnectez-vous pour continuer. Si une saisie est en cours,
            choisissez un nouvel onglet : elle vous attendra ici.
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button
            variant="secondary"
            onClick={() => window.open("/connexion", "_blank", "noopener")}
          >
            Nouvel onglet
          </Button>
          <Button onClick={() => naviguerVers(urlConnexion())}>
            Se reconnecter
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
