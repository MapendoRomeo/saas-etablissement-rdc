import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

/** Tons de statut du design system (guide frontend § B.5, UX-04). */
export type StatusTone = "success" | "warning" | "danger" | "info" | "neutral";

export const statusToneClasses: Record<StatusTone, string> = {
  success: "bg-success-bg text-success-600",
  warning: "bg-warning-bg text-warning-600",
  danger: "bg-danger-bg text-danger-600",
  info: "bg-info-bg text-info-600",
  neutral: "bg-neutral-100 text-neutral-700",
};

export type StatusBadgeProps = {
  tone: StatusTone;
  icon: LucideIcon;
  /** Libellé textuel du statut — la couleur ne porte jamais le sens seule. */
  children: ReactNode;
  className?: string;
};

/**
 * Badge de statut : icône + libellé + couleur (UX-04, guide frontend § B.5).
 * Rayon `radius.sm`, typo `text-caption` 500, hauteur 24 px.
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
        "inline-flex h-6 items-center gap-1 rounded-sm px-2 text-caption font-medium",
        statusToneClasses[tone],
        className,
      )}
    >
      <Icon aria-hidden="true" className="size-5 shrink-0" />
      {children}
    </span>
  );
}
