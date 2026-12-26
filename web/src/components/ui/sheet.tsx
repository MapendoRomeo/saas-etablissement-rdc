"use client";

import * as React from "react";
import * as DialogPrimitive from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import {
  CLASSES_FERMER,
  ContenuModal,
  DialogOverlay,
} from "@/components/ui/dialog";
import { cn } from "@/lib/utils";

/**
 * Feuille modale (guide frontend § D.3), pour un détail ou un formulaire court
 * sans quitter la liste : posée sur le côté, détachée des bords. Au téléphone,
 * elle monte du bas et se referme en tirant sa poignée. Focus piégé, rendu à
 * la fermeture, et Échap pour fermer.
 */
export const Sheet = DialogPrimitive.Root;
export const SheetTrigger = DialogPrimitive.Trigger;
export const SheetClose = DialogPrimitive.Close;

export type SheetContentProps = React.ComponentProps<
  typeof DialogPrimitive.Content
> & {
  cote?: "droite" | "gauche";
  /** Titre annoncé et affiché en tête du panneau. */
  titre: React.ReactNode;
  description?: React.ReactNode;
  /** Actions fixées en bas du panneau. */
  pied?: React.ReactNode;
};

/** En pixels : lâchée plus bas, la feuille se ferme ; sinon elle revient. */
const TIRE_POUR_FERMER = 96;

/** Poignée du téléphone : la feuille suit le doigt. Échap et la croix restent. */
function Poignee() {
  const refFermer = React.useRef<HTMLButtonElement>(null);
  const depart = React.useRef<number | null>(null);

  function suivre(evenement: React.PointerEvent<HTMLElement>, lachee = false) {
    const feuille = evenement.currentTarget.closest<HTMLElement>(
      "[data-slot='sheet-content']",
    );
    if (depart.current === null || !feuille) return;
    const ecart = Math.max(0, evenement.clientY - depart.current);
    if (!lachee) {
      feuille.style.transition = "none";
      feuille.style.translate = `0 ${ecart}px`;
      return;
    }
    depart.current = null;
    if (ecart > TIRE_POUR_FERMER) {
      refFermer.current?.click();
    } else {
      feuille.style.transition = "translate 240ms var(--ease-ressort)";
      feuille.style.translate = "";
    }
  }

  return (
    <div
      aria-hidden="true"
      onPointerDown={(evenement) => {
        depart.current = evenement.clientY;
        evenement.currentTarget.setPointerCapture(evenement.pointerId);
      }}
      onPointerMove={(evenement) => suivre(evenement)}
      onPointerUp={(evenement) => suivre(evenement, true)}
      onPointerCancel={(evenement) => suivre(evenement, true)}
      className="flex shrink-0 cursor-grab touch-none justify-center pt-2.5 pb-1 active:cursor-grabbing md:hidden"
    >
      <span className="h-1.5 w-10 rounded-full bg-separateur" />
      <DialogPrimitive.Close ref={refFermer} tabIndex={-1} className="hidden" />
    </div>
  );
}

export function SheetContent({
  cote = "droite",
  titre,
  description,
  pied,
  className,
  children,
  ...props
}: SheetContentProps) {
  return (
    <DialogPrimitive.Portal>
      <DialogOverlay />
      <ContenuModal
        focusCadre
        data-slot="sheet-content"
        {...(description ? {} : { "aria-describedby": undefined })}
        className={cn(
          "fixed inset-x-2 bottom-2 z-50 flex max-h-[calc(100dvh-3rem)] flex-col overflow-hidden rounded-feuille bg-eleve text-texte-1 shadow-dialogue outline-none",
          "data-[state=closed]:animate-panneau-bas-sortie data-[state=open]:animate-panneau-bas",
          "md:inset-y-2 md:max-h-none md:w-[calc(100vw-1rem)] md:max-w-dialog-md",
          cote === "droite"
            ? "md:right-2 md:left-auto md:data-[state=closed]:animate-panneau-droite-sortie md:data-[state=open]:animate-panneau-droite"
            : "md:right-auto md:left-2 md:data-[state=closed]:animate-panneau-gauche-sortie md:data-[state=open]:animate-panneau-gauche",
          className,
        )}
        {...props}
      >
        <Poignee />
        <div className="flex items-start gap-4 px-5 pt-2 pb-4 md:px-7 md:pt-7">
          <div className="flex min-w-0 flex-1 flex-col gap-1">
            <DialogPrimitive.Title className="text-title font-semibold text-balance">
              {titre}
            </DialogPrimitive.Title>
            {description ? (
              <DialogPrimitive.Description className="text-small text-texte-2">
                {description}
              </DialogPrimitive.Description>
            ) : null}
          </div>
          <DialogPrimitive.Close
            aria-label="Fermer"
            className={cn(CLASSES_FERMER, "-mt-1.5 -mr-1")}
          >
            <X aria-hidden="true" strokeWidth={1.9} className="size-4.5" />
          </DialogPrimitive.Close>
        </div>
        {/* La marge haute laisse voir le contour de focus du premier champ. */}
        <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-5 pt-1.5 pb-7 md:px-7">
          {children}
        </div>
        {pied ? (
          <div className="flex flex-col-reverse gap-2 border-t border-separateur px-5 py-4 md:flex-row md:justify-end md:px-7">
            {pied}
          </div>
        ) : null}
      </ContenuModal>
    </DialogPrimitive.Portal>
  );
}
