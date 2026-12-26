"use client";

import * as React from "react";
import { CloudOff, Lock } from "lucide-react";
import { formatTime } from "@/lib/format";
import { useAnnee } from "@/lib/session/annee";
import { cn } from "@/lib/utils";

function sabonnerConnexion(surChangement: () => void) {
  window.addEventListener("online", surChangement);
  window.addEventListener("offline", surChangement);
  return () => {
    window.removeEventListener("online", surChangement);
    window.removeEventListener("offline", surChangement);
  };
}

/** `true` si l'appareil se sait hors connexion. */
export function useHorsConnexion(): boolean {
  return React.useSyncExternalStore(
    sabonnerConnexion,
    () => !navigator.onLine,
    () => false,
  );
}

function Bandeau({
  icone: Icone,
  className,
  children,
}: {
  icone: typeof Lock;
  className: string;
  children: React.ReactNode;
}) {
  return (
    <div
      role="status"
      data-coque="bandeau"
      className={cn(
        "flex min-h-10 items-center gap-2 px-4 py-2 text-small md:px-6 xl:px-8",
        className,
      )}
    >
      <Icone aria-hidden="true" strokeWidth={1.75} className="size-4.5 shrink-0" />
      <p className="text-texte-1">{children}</p>
    </div>
  );
}

/** Un seul bandeau à la fois : la connexion prime sur la lecture seule. */
export function Bandeaux() {
  const horsConnexion = useHorsConnexion();
  const { annee, lectureSeule } = useAnnee();
  const [depuis, setDepuis] = React.useState<Date | null>(null);
  const [etait, setEtait] = React.useState(false);
  if (etait !== horsConnexion) {
    setEtait(horsConnexion);
    setDepuis(horsConnexion ? new Date() : null);
  }

  if (horsConnexion) {
    return (
      <Bandeau icone={CloudOff} className="bg-alerte-fond text-alerte">
        Hors connexion{depuis ? ` depuis ${formatTime(depuis)}` : ""}. Les
        données affichées peuvent dater ; aucun enregistrement n&apos;est
        possible avant le retour du réseau.
      </Bandeau>
    );
  }
  if (lectureSeule && annee) {
    return (
      <Bandeau icone={Lock} className="bg-info-fond text-info">
        L&apos;année {annee.name} est clôturée : elle se consulte sans pouvoir
        être modifiée.
      </Bandeau>
    );
  }
  return null;
}
