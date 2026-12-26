import { ShieldCheck } from "lucide-react";
import { Statut } from "@/components/patterns/status-badge";

/** Marque d'un rôle qui agit sur l'argent : le serveur en décide, pas l'écran. */
export function MarqueSecondFacteur({ className }: { className?: string }) {
  return (
    <Statut ton="info" icone={ShieldCheck} className={className}>
      Second facteur obligatoire
    </Statut>
  );
}

/** Ce que ce rôle demandera à qui le porte, dit avant de le donner. */
export function AvisSecondFacteur() {
  return (
    <div className="flex flex-col gap-1">
      <MarqueSecondFacteur className="text-small" />
      <p className="text-caption text-texte-2">
        Ce rôle agit sur l&apos;argent : qui le reçoit active un second facteur
        à sa prochaine connexion.
      </p>
    </div>
  );
}
