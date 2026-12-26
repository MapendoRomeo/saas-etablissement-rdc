import { X } from "lucide-react";
import { Button } from "@/components/ui/button";

/** Filtre posé par un lien, et qu'on retire d'un clic. */
export function FiltrePose({
  libelle,
  valeur,
  surRetrait,
}: {
  libelle: string;
  valeur: string;
  surRetrait: () => void;
}) {
  return (
    <p className="flex flex-wrap items-center gap-2 self-start rounded-full bg-selection py-1.5 pr-1.5 pl-4 text-small">
      <span>
        {libelle} : <span className="font-semibold">{valeur}</span>
      </span>
      <Button
        variant="ghost"
        size="sm"
        aria-label={`Retirer ce filtre (${libelle.toLowerCase()})`}
        onClick={surRetrait}
      >
        <X aria-hidden="true" className="size-4" />
        Retirer
      </Button>
    </p>
  );
}
