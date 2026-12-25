import type { StatutPresence } from "@/features/attendance/types";
import { cn } from "@/lib/utils";

/** Statut d'une case, ou rien tant que l'élève n'a pas été appelé. */
export type CaseRegistre = StatutPresence | null;

/* Pleine : l'élève est là. Vide, cernée : sa place est vide. Hachurée : il
 * reste à l'appeler. La forme suffit, sans la couleur. */
const CASES: Record<StatutPresence, string> = {
  present: "bg-succes",
  late: "bg-alerte",
  absent: "border-2 border-danger",
  absent_justified: "border-2 border-info",
};

/**
 * Registre d'une classe : une case par élève, dans l'ordre de la liste. Se
 * remplit pendant l'appel. Décoratif : le même bilan est écrit à côté.
 */
export function RegistreClasse({
  cases,
  haut = false,
  className,
}: {
  cases: readonly CaseRegistre[];
  /** Cases plus hautes, quand le registre est seul sur sa ligne. */
  haut?: boolean;
  className?: string;
}) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "flex w-full",
        cases.length > 40 ? "gap-px" : "gap-0.75",
        className,
      )}
    >
      {cases.map((statut, rang) => (
        <span
          key={rang}
          className={cn(
            "max-w-4 min-w-0 flex-1 rounded-[4px]",
            haut ? "h-6" : "h-4",
            statut ? CASES[statut] : "hachure text-texte-3/55",
          )}
        />
      ))}
    </span>
  );
}

/** Cases d'une classe dont on ne connaît que les totaux. */
export function casesDepuisTotaux(
  effectif: number,
  totaux: { present: number; late: number; absent: number; justified: number },
): CaseRegistre[] {
  const suite = (nombre: number, statut: CaseRegistre): CaseRegistre[] =>
    Array.from({ length: Math.max(0, nombre) }, () => statut);
  const { present, late, absent, justified } = totaux;
  return [
    ...suite(present, "present"),
    ...suite(late, "late"),
    ...suite(absent - justified, "absent"),
    ...suite(justified, "absent_justified"),
    ...suite(effectif - present - late - absent, null),
  ];
}
