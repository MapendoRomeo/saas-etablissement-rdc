"use client";

import * as React from "react";
import * as MenuPrimitive from "@radix-ui/react-dropdown-menu";
import { Check } from "lucide-react";
import { cn } from "@/lib/utils";

/**
 * Menu déroulant (guide frontend § B.9) : flèches, saisie rapide et Échap. Il
 * grandit depuis le bouton qui l'ouvre.
 */
export const DropdownMenu = MenuPrimitive.Root;
export const DropdownMenuTrigger = MenuPrimitive.Trigger;
export const DropdownMenuGroup = MenuPrimitive.Group;
export const DropdownMenuRadioGroup = MenuPrimitive.RadioGroup;

export function DropdownMenuContent({
  className,
  sideOffset = 6,
  collisionPadding = 8,
  onCloseAutoFocus,
  ...props
}: React.ComponentProps<typeof MenuPrimitive.Content>) {
  return (
    <MenuPrimitive.Portal>
      <MenuPrimitive.Content
        data-slot="dropdown-menu-content"
        sideOffset={sideOffset}
        collisionPadding={collisionPadding}
        onCloseAutoFocus={(evenement) => {
          onCloseAutoFocus?.(evenement);
          // L'action a ouvert un dialogue : lui reprendre le focus ferait
          // signaler en erreur son premier champ, encore vide.
          if (document.activeElement?.closest('[role="dialog"], [role="alertdialog"]')) {
            evenement.preventDefault();
          }
        }}
        className={cn(
          "z-50 max-h-(--radix-dropdown-menu-content-available-height) min-w-56 origin-(--radix-dropdown-menu-content-transform-origin) overflow-y-auto rounded-lg bg-eleve p-1.5 text-texte-1 shadow-menu outline-none data-[state=closed]:animate-disparition data-[state=open]:animate-apparition",
          className,
        )}
        {...props}
      />
    </MenuPrimitive.Portal>
  );
}

const classesEntree = [
  "relative flex min-h-11 cursor-pointer select-none items-center gap-3 rounded-md px-3 py-1.5 text-small font-medium outline-none md:min-h-10 pointer-coarse:min-h-11",
  "data-[highlighted]:trait-actif data-[highlighted]:bg-survol",
  "data-[disabled]:pointer-events-none data-[disabled]:text-texte-3",
  "[&_svg]:size-4.5 [&_svg]:shrink-0 [&_svg]:text-texte-2",
].join(" ");

export function DropdownMenuItem({
  className,
  destructif = false,
  ...props
}: React.ComponentProps<typeof MenuPrimitive.Item> & { destructif?: boolean }) {
  return (
    <MenuPrimitive.Item
      data-slot="dropdown-menu-item"
      className={cn(
        classesEntree,
        destructif &&
          "text-danger data-[highlighted]:bg-danger-fond data-[highlighted]:before:border-danger [&_svg]:text-danger",
        className,
      )}
      {...props}
    />
  );
}

export function DropdownMenuRadioItem({
  className,
  children,
  ...props
}: React.ComponentProps<typeof MenuPrimitive.RadioItem>) {
  return (
    <MenuPrimitive.RadioItem
      data-slot="dropdown-menu-radio-item"
      className={cn(
        classesEntree,
        "pr-10 data-[state=checked]:bg-selection",
        className,
      )}
      {...props}
    >
      {children}
      <MenuPrimitive.ItemIndicator className="absolute right-3">
        <Check
          aria-hidden="true"
          strokeWidth={2.25}
          className="text-sur-selection!"
        />
      </MenuPrimitive.ItemIndicator>
    </MenuPrimitive.RadioItem>
  );
}

export function DropdownMenuLabel({
  className,
  ...props
}: React.ComponentProps<typeof MenuPrimitive.Label>) {
  return (
    <MenuPrimitive.Label
      className={cn(
        "px-3 pt-2 pb-1.5 text-micro font-semibold text-texte-2",
        className,
      )}
      {...props}
    />
  );
}

export function DropdownMenuSeparator({
  className,
  ...props
}: React.ComponentProps<typeof MenuPrimitive.Separator>) {
  return (
    <MenuPrimitive.Separator
      className={cn("mx-3 my-1.5 h-px bg-separateur", className)}
      {...props}
    />
  );
}
