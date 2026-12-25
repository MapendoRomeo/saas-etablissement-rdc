import * as React from "react";
import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";
import { Loader2 } from "lucide-react";
import { cn } from "@/lib/utils";

/**
 * Bouton du design system (direction artistique § 7). Une seule action
 * `primary` par écran ; `destructive` plein dans un dialogue de confirmation,
 * `danger` (texte) dans la page. La hauteur dépend du contexte, jamais de
 * l'importance : 40 px, 44 px (`lg`) dans un formulaire et au doigt.
 */
export const buttonVariants = cva(
  [
    "inline-flex min-h-11 shrink-0 items-center justify-center gap-2 rounded-full whitespace-nowrap transition-[background-color,color,transform,filter] duration-150 ease-out active:scale-[0.97] md:min-h-0 pointer-coarse:min-h-11",
    "disabled:pointer-events-none disabled:opacity-50 aria-disabled:pointer-events-none aria-disabled:opacity-50",
    "[&_svg]:shrink-0",
  ].join(" "),
  {
    variants: {
      variant: {
        primary: "bg-bouton text-sur-bouton hover:bg-bouton-survol active:bg-bouton-survol",
        secondary:
          "bg-survol text-texte-1 hover:bg-selection active:bg-selection",
        ghost: "text-action hover:bg-survol active:bg-survol",
        danger: "text-danger hover:bg-danger-fond active:bg-danger-fond",
        destructive:
          "bg-bouton-danger text-sur-bouton hover:brightness-90 active:brightness-90",
        link: "text-action underline-offset-4 hover:underline",
      },
      size: {
        sm: "h-8 px-3.5 text-small font-semibold",
        md: "h-10 px-4.5 text-small font-semibold",
        lg: "h-11 px-6 text-small font-semibold",
        /** Icône seule : `aria-label` obligatoire. */
        icone: "size-10 min-w-11 text-small md:min-w-0 pointer-coarse:min-w-11",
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
  onPointerDown,
  ...props
}: ButtonProps) {
  const classes = cn(buttonVariants({ variant, size }), className);

  if (asChild) {
    return (
      <Slot
        data-slot="button"
        className={classes}
        onPointerDown={onPointerDown}
        {...props}
      >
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
      onPointerDown={(evenement) => {
        onPointerDown?.(evenement);
        // Un bouton d'envoi ne prend pas le focus à l'appui : le champ quitté
        // se validerait aussitôt, son message d'erreur déplacerait le bouton
        // avant le relâchement et le clic tomberait à côté.
        if (type === "submit") evenement.preventDefault();
      }}
      {...props}
    >
      {loading ? (
        <>
          <Loader2 aria-hidden="true" className="size-4.5 animate-spin" />
          <span>{loadingText}</span>
        </>
      ) : (
        children
      )}
    </button>
  );
}
