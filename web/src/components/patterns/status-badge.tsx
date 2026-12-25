import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

/** Tons de statut du design system (UX-04). */
export type StatusTone = "success" | "warning" | "danger" | "info" | "neutral";

export const statusToneClasses: Record<StatusTone, string> = {
  success: "bg-succes-fond text-succes",
  warning: "bg-alerte-fond text-alerte",
  danger: "bg-danger-fond text-danger",
  info: "bg-info-fond text-info",
  neutral: "bg-survol text-texte-2",
};

export type StatusBadgeProps = {
  tone: StatusTone;
  icon: LucideIcon;
  /** Libellé textuel du statut — la couleur ne porte jamais le sens seule. */
  children: ReactNode;
  className?: string;
};

/**
 * Étiquette de statut à fond : une par fiche, à côté du contexte. Dans une
 * liste ou un tableau, employer `Statut`, sans fond.
 */
export function StatusBadge({
  tone,
  icon: Icon,
  children,
  className,
}: StatusBadgeProps) {
  return (
    <span
      data-slot="status-badge"
      className={cn(
        "inline-flex h-7 items-center gap-1.5 rounded-full px-2.5 text-caption font-semibold whitespace-nowrap",
        statusToneClasses[tone],
        className,
      )}
    >
      <Icon aria-hidden="true" strokeWidth={2} className="size-4 shrink-0" />
      {children}
    </span>
  );
}

const TONS_ICONE: Record<StatusTone, string> = {
  success: "text-succes",
  warning: "text-alerte",
  danger: "text-danger",
  info: "text-info",
  neutral: "text-texte-3",
};

export type StatutProps = {
  /** Absent : état normal (« Actif », « Présent »), en texte neutre. */
  ton?: StatusTone;
  icone?: LucideIcon;
  children: ReactNode;
  className?: string;
};

/**
 * Statut dans une liste ou un tableau : icône colorée et mot, sans fond. La
 * couleur signale l'exception ; un état normal s'écrit simplement.
 */
export function Statut({ ton, icone: Icone, children, className }: StatutProps) {
  if (!ton || !Icone) {
    return <span className={cn("text-texte-2", className)}>{children}</span>;
  }
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1.5 whitespace-nowrap text-texte-1",
        className,
      )}
    >
      <Icone
        aria-hidden="true"
        strokeWidth={1.75}
        className={cn("size-4 shrink-0", TONS_ICONE[ton])}
      />
      {children}
    </span>
  );
}
