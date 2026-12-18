import * as React from "react";
import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";
import { Loader2 } from "lucide-react";
import { cn } from "@/lib/utils";

/**
 * Bouton du design system (guide frontend § B.2).
 * États : survol, actif, focus visible, désactivé, chargement (désactivé +
 * indicateur animé, aucune double soumission). Un seul `primary` par écran.
 */
export const buttonVariants = cva(
  [
    "inline-flex min-h-11 items-center justify-center gap-2 rounded-md transition-colors md:min-h-0",
    "focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-focus",
    "disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50",
  ].join(" "),
  {
    variants: {
      variant: {
        primary: "bg-brand-700 text-surface hover:bg-brand-600 active:bg-brand-600",
        secondary:
          "border border-neutral-200 bg-surface text-neutral-950 hover:bg-neutral-50 active:bg-neutral-100",
        ghost: "text-brand-700 hover:bg-brand-50 active:bg-brand-50",
        destructive: "bg-danger-600 text-surface hover:bg-danger-600/90 active:bg-danger-600/90",
        link: "text-brand-700 underline-offset-4 hover:underline",
      },
      size: {
        sm: "h-8 px-3 text-small font-medium",
        md: "h-10 px-4 text-small font-semibold",
        lg: "h-12 px-5 text-body font-semibold",
      },
    },
    defaultVariants: {
      variant: "primary",
      size: "md",
    },
  },
);

export type ButtonProps = React.ComponentProps<"button"> &
  VariantProps<typeof buttonVariants> & {
    /** Rend un élément enfant (ex. `<a>`/`<Link>`) avec les styles du bouton. */
    asChild?: boolean;
    /** État de chargement : désactive le bouton et affiche `loadingText`. */
    loading?: boolean;
    /** Libellé affiché pendant le chargement (« Enregistrement… » par défaut). */
    loadingText?: string;
  };

export function Button({
  className,
  variant,
  size,
  asChild = false,
  loading = false,
  loadingText = "Enregistrement…",
  disabled,
  children,
  type,
  ...props
}: ButtonProps) {
  const classes = cn(buttonVariants({ variant, size }), className);

  if (asChild) {
    return (
      <Slot data-slot="button" className={classes} {...props}>
        {children}
      </Slot>
    );
  }

  return (
    <button
      data-slot="button"
      type={type ?? "button"}
      className={classes}
      disabled={disabled || loading}
      aria-busy={loading || undefined}
      {...props}
    >
      {loading ? (
        <>
          <Loader2 aria-hidden="true" className="size-5 animate-spin" />
          <span>{loadingText}</span>
        </>
      ) : (
        children
      )}
    </button>
  );
}
