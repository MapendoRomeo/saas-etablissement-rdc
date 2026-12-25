"use client";

import * as React from "react";
import * as SelectPrimitive from "@radix-ui/react-select";
import { Check, ChevronDown, ChevronUp } from "lucide-react";
import {
  CLASSES_CONTOUR_CHAMP,
  CLASSES_HAUTEUR_CHAMP,
} from "@/components/ui/champ-classes";
import { cn } from "@/lib/utils";

/**
 * Sélecteur (Radix Select) tokenisé — listes courtes (guide frontend § B.4).
 * Navigation clavier, `aria-expanded`, états normal/survol/focus/désactivé/erreur.
 * La liste grandit depuis le champ ; l'option choisie garde un fond.
 */
export const Select = SelectPrimitive.Root;
export const SelectGroup = SelectPrimitive.Group;
export const SelectValue = SelectPrimitive.Value;

export function SelectTrigger({
  className,
  children,
  ...props
}: React.ComponentProps<typeof SelectPrimitive.Trigger>) {
  return (
    <SelectPrimitive.Trigger
      data-slot="select-trigger"
      className={cn(
        "group/select flex w-full items-center justify-between gap-2 px-3.5 text-left data-[placeholder]:text-texte-3 [&>span]:truncate",
        CLASSES_HAUTEUR_CHAMP,
        CLASSES_CONTOUR_CHAMP,
        className,
      )}
      {...props}
    >
      {children}
      <SelectPrimitive.Icon asChild>
        <ChevronDown
          aria-hidden="true"
          className="size-4 shrink-0 text-texte-2 transition-transform duration-200 ease-out group-data-[state=open]/select:rotate-180"
        />
      </SelectPrimitive.Icon>
    </SelectPrimitive.Trigger>
  );
}

export function SelectContent({
  className,
  children,
  position = "popper",
  sideOffset = 6,
  collisionPadding = 8,
  ...props
}: React.ComponentProps<typeof SelectPrimitive.Content>) {
  return (
    <SelectPrimitive.Portal>
      <SelectPrimitive.Content
        data-slot="select-content"
        position={position}
        sideOffset={sideOffset}
        collisionPadding={collisionPadding}
        className={cn(
          "z-50 min-w-32 origin-(--radix-select-content-transform-origin) overflow-hidden rounded-lg bg-eleve text-texte-1 shadow-menu data-[state=open]:animate-apparition",
          position === "popper" &&
            "max-h-[min(22rem,var(--radix-select-content-available-height))] w-max max-w-[min(26rem,calc(100vw-1rem))] min-w-(--radix-select-trigger-width)",
          className,
        )}
        {...props}
      >
        <SelectPrimitive.ScrollUpButton className="flex cursor-default items-center justify-center py-1">
          <ChevronUp aria-hidden="true" className="size-4 text-texte-2" />
        </SelectPrimitive.ScrollUpButton>
        <SelectPrimitive.Viewport className="flex flex-col gap-0.5 p-1.5">
          {children}
        </SelectPrimitive.Viewport>
        <SelectPrimitive.ScrollDownButton className="flex cursor-default items-center justify-center py-1">
          <ChevronDown aria-hidden="true" className="size-4 text-texte-2" />
        </SelectPrimitive.ScrollDownButton>
      </SelectPrimitive.Content>
    </SelectPrimitive.Portal>
  );
}

export function SelectLabel({
  className,
  ...props
}: React.ComponentProps<typeof SelectPrimitive.Label>) {
  return (
    <SelectPrimitive.Label
      data-slot="select-label"
      className={cn(
        "px-3 pt-2 pb-1.5 text-micro font-semibold text-texte-2",
        className,
      )}
      {...props}
    />
  );
}

export function SelectItem({
  className,
  children,
  ...props
}: React.ComponentProps<typeof SelectPrimitive.Item>) {
  return (
    <SelectPrimitive.Item
      data-slot="select-item"
      className={cn(
        [
          "relative flex min-h-11 shrink-0 cursor-pointer select-none items-center gap-2 rounded-md px-3 py-1.5 pr-10 text-small text-texte-1 outline-none md:min-h-10 pointer-coarse:min-h-11",
          "data-[disabled]:pointer-events-none data-[disabled]:text-texte-3",
          "data-[highlighted]:trait-actif data-[highlighted]:bg-survol data-[state=checked]:bg-selection data-[state=checked]:font-semibold data-[state=checked]:text-sur-selection",
        ].join(" "),
        className,
      )}
      {...props}
    >
      <SelectPrimitive.ItemText>{children}</SelectPrimitive.ItemText>
      <SelectPrimitive.ItemIndicator className="absolute right-3 flex items-center">
        <Check aria-hidden="true" strokeWidth={2.25} className="size-4.5" />
      </SelectPrimitive.ItemIndicator>
    </SelectPrimitive.Item>
  );
}
