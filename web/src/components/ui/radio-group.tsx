"use client";

import * as React from "react";
import * as RadioGroupPrimitive from "@radix-ui/react-radio-group";
import { cn } from "@/lib/utils";

/** Groupe de boutons radio tokenisé (Radix RadioGroup). */
export function RadioGroup({
  className,
  ...props
}: React.ComponentProps<typeof RadioGroupPrimitive.Root>) {
  return (
    <RadioGroupPrimitive.Root
      data-slot="radio-group"
      className={cn("flex flex-col gap-3", className)}
      {...props}
    />
  );
}

export function RadioGroupItem({
  className,
  ...props
}: React.ComponentProps<typeof RadioGroupPrimitive.Item>) {
  return (
    <RadioGroupPrimitive.Item
      data-slot="radio-group-item"
      className={cn(
        [
          "relative inline-flex size-5.5 shrink-0 items-center justify-center rounded-full border-[1.5px] border-bordure-champ bg-fond after:absolute after:-inset-3",
          "hover:border-action disabled:cursor-not-allowed disabled:opacity-50",
          "data-[state=checked]:border-bouton data-[state=checked]:bg-bouton aria-invalid:border-danger",
        ].join(" "),
        className,
      )}
      {...props}
    >
      <RadioGroupPrimitive.Indicator
        aria-hidden="true"
        className="size-2 rounded-full bg-sur-bouton"
      />
    </RadioGroupPrimitive.Item>
  );
}
