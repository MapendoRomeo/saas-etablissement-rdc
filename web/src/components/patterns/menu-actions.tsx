"use client";

import * as React from "react";
import { useRouter } from "next/navigation";
import { Ellipsis, type LucideIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";

export type ActionMenu = {
  libelle: string;
  icone?: LucideIcon;
  /** Action, ou `href` pour ouvrir un écran. */
  surChoix?: () => void;
  href?: string;
  /** Placée en dernier, après un séparateur. */
  destructive?: boolean;
  desactivee?: boolean;
};

export type MenuActionsProps = {
  /** Nomme l'objet concerné, ex. « Actions pour KABEYA Ruth ». */
  libelle: string;
  /** Les valeurs fausses sont ignorées : `peut("…") && { … }`. */
  actions: readonly (ActionMenu | false | null | undefined)[];
  /** Bouton neutre à contour, dans un en-tête de page. */
  contour?: boolean;
};

/** Menu « … » d'une ligne ou d'un en-tête ; absent s'il est vide. */
export function MenuActions({
  libelle,
  actions,
  contour = false,
}: MenuActionsProps) {
  const router = useRouter();
  const retenues = actions.filter((action): action is ActionMenu =>
    Boolean(action),
  );
  if (retenues.length === 0) return null;
  const ordinaires = retenues.filter((action) => !action.destructive);
  const destructives = retenues.filter((action) => action.destructive);

  const ligne = (action: ActionMenu) => {
    const Icone = action.icone;
    return (
      <DropdownMenuItem
        key={action.libelle}
        destructif={action.destructive}
        disabled={action.desactivee}
        onSelect={() => {
          if (action.href) router.push(action.href);
          action.surChoix?.();
        }}
      >
        {Icone ? <Icone aria-hidden="true" strokeWidth={1.75} /> : null}
        {action.libelle}
      </DropdownMenuItem>
    );
  };

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          variant={contour ? "secondary" : "ghost"}
          size="icone"
          aria-label={libelle}
          className={contour ? undefined : "text-texte-2 hover:text-texte-1"}
        >
          <Ellipsis aria-hidden="true" className="size-4.5" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        {ordinaires.map(ligne)}
        {ordinaires.length > 0 && destructives.length > 0 ? (
          <DropdownMenuSeparator />
        ) : null}
        {destructives.map(ligne)}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
