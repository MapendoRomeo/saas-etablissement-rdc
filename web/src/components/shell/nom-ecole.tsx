import { cn } from "@/lib/utils";

const PART = "min-w-0 overflow-hidden text-ellipsis whitespace-pre";

/**
 * Nom de l'école, toujours sur une ligne. Trop long, il se coupe au milieu :
 * deux écoles d'un même réseau ne diffèrent souvent que par leur dernier mot.
 */
export function NomEcole({
  nom,
  className,
}: {
  nom: string;
  className?: string;
}) {
  const fin = nom.lastIndexOf(" ") + 1;
  return (
    <span data-slot="ecole" className={cn("flex min-w-0", className)}>
      {/* Le début cède toute la place avant que le dernier mot ne se coupe. */}
      <span className={cn(PART, "shrink-[9999]")}>{nom.slice(0, fin)}</span>
      <span className={PART}>{nom.slice(fin)}</span>
    </span>
  );
}
