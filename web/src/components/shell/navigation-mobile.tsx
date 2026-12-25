"use client";

import * as React from "react";
import { usePathname } from "next/navigation";
import * as DialogPrimitive from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import { ContenuBarreLaterale } from "@/components/shell/barre-laterale";
import { ContenuModal, DialogOverlay } from "@/components/ui/dialog";

/** Navigation en panneau sous 1024 px ; se referme en changeant d'écran. */
export function SheetNavigation({
  ouverte,
  surChangement,
}: {
  ouverte: boolean;
  surChangement: (ouverte: boolean) => void;
}) {
  const chemin = usePathname();
  const [precedent, setPrecedent] = React.useState(chemin);
  if (precedent !== chemin) {
    setPrecedent(chemin);
    if (ouverte) surChangement(false);
  }

  return (
    <DialogPrimitive.Root open={ouverte} onOpenChange={surChangement}>
      <DialogPrimitive.Portal>
        <DialogOverlay />
        <ContenuModal
          aria-describedby={undefined}
          className="fixed inset-y-0 left-0 z-50 flex w-[calc(100vw-64px)] flex-col rounded-r-feuille bg-toile pt-1 outline-none data-[state=open]:animate-panneau-gauche md:w-70"
        >
          <DialogPrimitive.Title className="sr-only">
            Navigation
          </DialogPrimitive.Title>
          <ContenuBarreLaterale />
          <DialogPrimitive.Close
            aria-label="Fermer la navigation"
            className="absolute top-2 -right-12 inline-flex size-11 items-center justify-center rounded-full bg-eleve text-texte-1 shadow-menu"
          >
            <X aria-hidden="true" className="size-5" />
          </DialogPrimitive.Close>
        </ContenuModal>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
