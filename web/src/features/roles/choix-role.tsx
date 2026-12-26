import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import type { OptionRole } from "@/features/roles/options-role";

/** Liste des rôles à donner ; celui que l'école ne peut pas donner dit pourquoi. */
export function ChoixRole({
  options,
  valeur,
  surChangement,
  dejaChoisis = [],
  ...champ
}: {
  options: OptionRole[];
  /** Clé du rôle choisi, vide si aucun. */
  valeur: string;
  surChangement: (cle: string) => void;
  /** Rôles pris ailleurs dans la même saisie. */
  dejaChoisis?: string[];
  id?: string;
  "aria-invalid"?: true;
  "aria-describedby"?: string;
  "aria-required"?: true;
}) {
  return (
    <Select value={valeur} onValueChange={surChangement}>
      <SelectTrigger {...champ}>
        <SelectValue placeholder="Choisir un rôle" />
      </SelectTrigger>
      <SelectContent>
        {options.map(({ cle, name, indisponible }) => (
          <SelectItem
            key={cle}
            value={cle}
            disabled={Boolean(indisponible) || dejaChoisis.includes(cle)}
          >
            {indisponible ? (
              <span className="flex max-w-80 flex-col py-0.5">
                <span>{name}</span>
                <span className="text-caption whitespace-normal">
                  {indisponible}
                </span>
              </span>
            ) : (
              name
            )}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
